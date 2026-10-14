//! Memory cards (SPEC §7): a process's map as a stack of cards, one per mapped object,
//! striped by role and sized by the volume rule.
//!
//! Everything here is plain data, computed on the link thread; the tower system only turns
//! a finished [`Stack`] into card parts.

use procscape_protocol::{
    PathId, Region,
    classify::{Role, classify},
};

/// Most cards a tower shows; beyond it consecutive cards merge.
pub const MAX_CARDS: usize = 64;
/// Volume exponent: `v = (size / ref)^γ` compresses the ~10⁵× spread of region sizes.
const GAMMA: f64 = 1.0 / 3.0;
/// Height of a card of volume 1 at the nominal width.
const CARD_HEIGHT: f64 = 0.25;
/// Width multiplier bounds over the nominal footprint.
const MIN_WIDTH: f64 = 0.6;
const MAX_WIDTH: f64 = 3.0;
/// Thinnest card drawn.
const MIN_CARD_HEIGHT: f64 = 0.06;
/// A card taller than this at its widest is drawn broken, this tall.
const BREAK_HEIGHT: f64 = 4.0;
/// Lowest a crowded tower pushes the break height before scaling every card down.
const MIN_BREAK_HEIGHT: f64 = 1.0;
/// Tallest a tower stands, so it and its lid fit under the floor above.
pub const TOWER_CAP: f32 = 16.0;
/// Median tower height after calibration.
const NOMINAL_HEIGHT: f64 = 8.0;
/// Guard regions hold no memory; each counts as one page so it reads as present.
const GUARD_BYTES: u64 = 4096;
/// Bisection steps for the searches below; each halves a bracket far wider than needed.
const SEARCH_STEPS: u32 = 40;

/// One role's share of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stripe {
    /// What the memory is for.
    pub role: Role,
    /// Bytes it stands for (guards count as one page).
    pub bytes: u64,
}

/// One card: a mapped object, a lone region, or several merged cards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// Start address of its first region; the card's identity for stable slots.
    pub start: u64,
    /// Stripes bottom to top.
    pub stripes: Vec<Stripe>,
}

impl Card {
    fn new(start: u64, stripe: Stripe) -> Self {
        Self {
            start,
            stripes: vec![stripe],
        }
    }

    /// Total bytes the card stands for.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.stripes.iter().map(|s| s.bytes).sum()
    }

    /// Adds memory on top, widening the last stripe when the role repeats.
    fn push(&mut self, stripe: Stripe) {
        match self.stripes.last_mut() {
            Some(last) if last.role == stripe.role => last.bytes += stripe.bytes,
            _ => self.stripes.push(stripe),
        }
    }

    /// Adds memory to the stripe of its role, or a new stripe on top.
    fn absorb(&mut self, stripe: Stripe) {
        match self.stripes.iter_mut().find(|s| s.role == stripe.role) {
            Some(same) => same.bytes += stripe.bytes,
            None => self.stripes.push(stripe),
        }
    }
}

/// Cards for a map sorted by address: consecutive regions of one file (same device, inode
/// and path) form one card; every other region is its own. The path matters as well: every
/// `anon_inode:` mapping shares one inode, and so do the buffers of one GPU device node.
/// Over [`MAX_CARDS`], consecutive cards merge into cards that keep one stripe per role
/// inside them. Empty regions hold nothing and draw nothing, so they are skipped.
pub fn cards<'a>(regions: &[Region], path: impl Fn(PathId) -> &'a str) -> Vec<Card> {
    let mut cards: Vec<Card> = Vec::new();
    let mut object = None;
    for r in regions.iter().filter(|r| !r.is_empty()) {
        let role = classify(r.perms, path(r.path), r.len()).role;
        let bytes = if role == Role::Guard {
            GUARD_BYTES
        } else {
            r.len()
        };
        let stripe = Stripe { role, bytes };
        let key = (r.inode != 0).then_some((r.dev, r.inode, r.path));
        match cards.last_mut() {
            Some(card) if key.is_some() && key == object => card.push(stripe),
            _ => cards.push(Card::new(r.start, stripe)),
        }
        object = key;
    }
    merge(cards, MAX_CARDS)
}

/// Merges consecutive cards into at most `cap`, evenly by count.
fn merge(cards: Vec<Card>, cap: usize) -> Vec<Card> {
    let n = cards.len();
    if n <= cap {
        return cards;
    }
    let mut merged: Vec<Card> = Vec::with_capacity(cap);
    for (i, card) in cards.into_iter().enumerate() {
        let group = i * cap / n;
        if group < merged.len() {
            let target = &mut merged[group];
            for stripe in card.stripes {
                target.absorb(stripe);
            }
        } else {
            merged.push(card);
        }
    }
    merged
}

/// Where one card sits in its tower.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    /// Height of the card's bottom above the tower base.
    pub bottom: f32,
    /// Height of its slot; the card is drawn this tall less the gap above it.
    pub height: f32,
    /// Width multiplier over the nominal footprint.
    pub width: f32,
    /// Drawn shorter than its true size, with a translucent join.
    pub broken: bool,
}

/// A tower's cards laid out under the volume rule.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    /// One slot per card, bottom to top.
    pub slots: Vec<Slot>,
    /// Total height.
    pub height: f32,
    /// Card heights were scaled down to fit [`TOWER_CAP`].
    pub clipped: bool,
}

/// Card volume under the reference size.
#[allow(clippy::cast_precision_loss)]
fn volume(bytes: u64, reference: f64) -> f64 {
    (bytes as f64 / reference).powf(GAMMA)
}

/// Height of a card of volume `v` at width multiplier `m`.
fn height_at(v: f64, m: f64) -> f64 {
    (CARD_HEIGHT * v / (m * m)).max(MIN_CARD_HEIGHT)
}

/// Lays cards out under the volume rule. A card grows evenly (`m = v^⅓`) within the width
/// bounds and breaks past [`BREAK_HEIGHT`]. A tower over [`TOWER_CAP`] first widens its
/// cards, then lowers the break height, and only then scales every card down.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn stack(cards: &[Card], reference: f64) -> Stack {
    let volumes: Vec<f64> = cards.iter().map(|c| volume(c.bytes(), reference)).collect();
    let even: Vec<f64> = volumes
        .iter()
        .map(|v| v.cbrt().clamp(MIN_WIDTH, MAX_WIDTH))
        .collect();
    let cap = f64::from(TOWER_CAP);

    // Widen every card by a common factor, each within the bound, as little as fits.
    let total = |k: f64, brk: f64| -> f64 {
        volumes
            .iter()
            .zip(&even)
            .map(|(&v, &m)| height_at(v, (m * k).min(MAX_WIDTH)).min(brk))
            .sum()
    };
    let widest = MAX_WIDTH / MIN_WIDTH;
    let k = if total(1.0, BREAK_HEIGHT) <= cap {
        1.0
    } else if total(widest, BREAK_HEIGHT) > cap {
        widest
    } else {
        search(1.0, widest, |k| total(k, BREAK_HEIGHT) <= cap)
    };
    // Then break the largest cards lower.
    let brk = if total(k, BREAK_HEIGHT) <= cap {
        BREAK_HEIGHT
    } else if total(k, MIN_BREAK_HEIGHT) > cap {
        MIN_BREAK_HEIGHT
    } else {
        search(BREAK_HEIGHT, MIN_BREAK_HEIGHT, |b| total(k, b) <= cap)
    };
    let full = total(k, brk);
    let scale = if full > cap { cap / full } else { 1.0 };

    let mut bottom = 0.0;
    let slots = volumes
        .iter()
        .zip(&even)
        .map(|(&v, &m)| {
            let m = (m * k).min(MAX_WIDTH);
            let h = height_at(v, m);
            let slot = Slot {
                bottom: bottom as f32,
                height: (h.min(brk) * scale) as f32,
                width: m as f32,
                broken: h > brk,
            };
            bottom += h.min(brk) * scale;
            slot
        })
        .collect();
    Stack {
        slots,
        height: bottom as f32,
        clipped: scale < 1.0,
    }
}

/// Bisects from `fails` toward `holds` for the value nearest `fails` where `ok` holds;
/// `ok` must hold at `holds` and change only once between them.
fn search(fails: f64, holds: f64, ok: impl Fn(f64) -> bool) -> f64 {
    let (mut bad, mut good) = (fails, holds);
    for _ in 0..SEARCH_STEPS {
        let mid = (bad + good) * 0.5;
        if ok(mid) {
            good = mid;
        } else {
            bad = mid;
        }
    }
    good
}

/// A tower's height before [`TOWER_CAP`] applies. The cap only shortens towers taller than
/// it, which is above the nominal height, so this compares to the nominal height exactly as
/// the capped height does, for a fraction of the work.
fn uncapped_height(cards: &[Card], reference: f64) -> f64 {
    cards
        .iter()
        .map(|c| {
            let v = volume(c.bytes(), reference);
            height_at(v, v.cbrt().clamp(MIN_WIDTH, MAX_WIDTH)).min(BREAK_HEIGHT)
        })
        .sum()
}

/// The reference size that stands the median tower at the nominal height (SPEC §7), or
/// `None` when no tower has cards. Towers without cards do not count. When the median tower
/// cannot stand that tall at any reference (too few cards), the median card size is the
/// reference: a typical card then has volume 1.
#[must_use]
pub fn calibrate(towers: &[&[Card]]) -> Option<f64> {
    let towers: Vec<&[Card]> = towers.iter().copied().filter(|c| !c.is_empty()).collect();
    if towers.is_empty() {
        return None;
    }
    let median = |log_ref: f64| -> f64 {
        let reference = log_ref.exp2();
        let mut heights: Vec<f64> = towers
            .iter()
            .map(|c| uncapped_height(c, reference))
            .collect();
        heights.sort_unstable_by(f64::total_cmp);
        heights[heights.len() / 2]
    };
    // A larger reference shrinks every card; search its logarithm across all byte sizes.
    let (mut lo, mut hi) = (0.0_f64, 64.0_f64);
    if median(lo) <= NOMINAL_HEIGHT {
        let mut sizes: Vec<u64> = towers
            .iter()
            .flat_map(|c| c.iter().map(Card::bytes))
            .collect();
        sizes.sort_unstable();
        #[allow(clippy::cast_precision_loss)]
        return Some(sizes[sizes.len() / 2] as f64);
    }
    for _ in 0..SEARCH_STEPS {
        let mid = (lo + hi) * 0.5;
        if median(mid) > NOMINAL_HEIGHT {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(((lo + hi) * 0.5).exp2())
}

#[cfg(test)]
mod tests {
    use super::*;
    use procscape_protocol::Perms;

    const R: u8 = Perms::READ;
    const W: u8 = Perms::WRITE;
    const X: u8 = Perms::EXEC;
    const MIB: u64 = 1 << 20;

    fn region(start: u64, len: u64, perms: u8, inode: u64, path: u32) -> Region {
        Region {
            start,
            end: start + len,
            perms: Perms(perms),
            offset: 0,
            dev: if inode == 0 { 0 } else { 0x803 },
            inode,
            path: PathId(path),
        }
    }

    const PATHS: [&str; 3] = ["/usr/lib/libc.so.6", "/usr/lib/libm.so.6", "[heap]"];

    fn path(id: PathId) -> &'static str {
        id.0.checked_sub(1).map_or("", |i| PATHS[i as usize])
    }

    #[test]
    fn should_make_one_striped_card_per_mapped_file() {
        let page = 4096;
        let map = [
            region(0x1000, page, R, 11, 1),
            region(0x2000, 4 * page, R | X, 11, 1),
            region(0x6000, page, 0, 11, 1),
            region(0x7000, page, R | W, 11, 1),
            // Another file right after: a new card.
            region(0x8000, page, R | X, 12, 2),
            // Anonymous regions are each their own card, even when adjacent.
            region(0x9000, page, R | W, 0, 0),
            region(0xa000, page, R | W, 0, 0),
            region(0xb000, 8 * page, R | W, 0, 3),
        ];
        let cards = cards(&map, path);
        assert_eq!(cards.len(), 5);
        let roles: Vec<Role> = cards[0].stripes.iter().map(|s| s.role).collect();
        assert_eq!(
            roles,
            [Role::ReadOnly, Role::Code, Role::Guard, Role::Writable]
        );
        assert_eq!(cards[0].start, 0x1000);
        assert_eq!(cards[0].stripes[2].bytes, GUARD_BYTES);
        assert_eq!(cards[4].stripes[0].role, Role::Heap);
    }

    #[test]
    fn should_merge_past_the_cap_keeping_every_role() {
        let map: Vec<Region> = (0..200u64)
            .map(|i| region(i * 0x1000, 0x1000, if i % 2 == 0 { R | W } else { R }, 0, 0))
            .collect();
        let cards = cards(&map, path);
        assert_eq!(cards.len(), MAX_CARDS);
        assert!(cards.iter().all(|c| c.stripes.len() == 2));
        assert_eq!(cards.iter().map(Card::bytes).sum::<u64>(), 200 * 0x1000);
    }

    fn card(bytes: u64) -> Card {
        Card::new(
            0,
            Stripe {
                role: Role::Writable,
                bytes,
            },
        )
    }

    #[test]
    fn should_grow_a_card_evenly_within_the_width_bounds() {
        let reference = MIB as f64;
        let one = stack(&[card(MIB)], reference).slots[0];
        assert!((one.width - 1.0).abs() < 1e-6);
        assert!((one.height - 0.25).abs() < 1e-6);
        let tiny = stack(&[card(16)], reference).slots[0];
        assert!((tiny.width - 0.6).abs() < 1e-6, "{tiny:?}");
        let huge = stack(&[card(1 << 50)], reference).slots[0];
        assert!((huge.width - 3.0).abs() < 1e-6, "{huge:?}");
    }

    #[test]
    fn should_break_a_card_too_tall_at_its_widest() {
        let s = stack(&[card(1 << 60)], 1.0);
        assert!(s.slots[0].broken);
        assert!((s.height - 4.0).abs() < 1e-4, "{s:?}");
        assert!(!s.clipped);
    }

    #[test]
    fn should_hold_a_crowded_tower_to_the_cap_and_mark_it_clipped() {
        let cards = vec![card(1 << 40); MAX_CARDS];
        let s = stack(&cards, 1.0);
        assert!(s.height <= TOWER_CAP + 1e-3, "{}", s.height);
        assert!(s.clipped);
        let modest = vec![card(MIB); 8];
        let s = stack(&modest, MIB as f64);
        assert!(!s.clipped);
        assert!(s.slots.windows(2).all(|w| w[1].bottom > w[0].bottom));
    }

    #[test]
    fn should_widen_before_breaking_a_tower_over_the_cap() {
        // 64 cards of 5 MiB at even growth: 1.2 wide and 0.3 tall each, 19 in all.
        let cards = vec![card(5 * MIB); MAX_CARDS];
        let even = stack(&cards[..1], MIB as f64).slots[0];
        let s = stack(&cards, MIB as f64);
        assert!((s.height - TOWER_CAP).abs() < 1e-3, "{}", s.height);
        assert!(
            s.slots
                .iter()
                .all(|c| !c.broken && c.width > even.width + 0.05)
        );
        assert!(!s.clipped);
    }

    #[test]
    fn should_calibrate_the_median_tower_to_the_nominal_height() {
        let small = vec![card(64 * 1024); 10];
        let middle = vec![card(MIB); 30];
        let large = vec![card(64 * MIB); 60];
        let reference = calibrate(&[&small, &middle, &large, &[]]).unwrap();
        let h = stack(&middle, reference).height;
        assert!((h - 8.0).abs() < 0.01, "median tower stands {h}");
    }

    #[test]
    fn should_have_no_reference_without_cards() {
        assert_eq!(calibrate(&[&[], &[]]), None);
    }

    #[test]
    fn should_fall_back_to_the_median_card_when_towers_are_too_short_to_calibrate() {
        // One card each can stand at most 4: the median tower can never reach 8.
        let towers = [vec![card(MIB)], vec![card(4 * MIB)], vec![card(64 * MIB)]];
        let refs: Vec<&[Card]> = towers.iter().map(Vec::as_slice).collect();
        assert_eq!(calibrate(&refs), Some((4 * MIB) as f64));
    }

    #[test]
    fn should_split_unrelated_objects_that_share_an_inode() {
        // Two io_uring rings: every anon_inode mapping shares the anon_inodefs inode.
        let ring = |start| Region {
            path: PathId(1),
            ..region(start, 4096, R | W | Perms::SHARED, 7, 1)
        };
        let paths = ["anon_inode:[io_uring]", "anon_inode:[perf_event]"];
        let lookup = |id: PathId| paths[id.0 as usize - 1];
        let perf = Region {
            path: PathId(2),
            ..ring(0x3000)
        };
        assert_eq!(cards(&[ring(0x1000), ring(0x2000), perf], lookup).len(), 2);
    }

    #[test]
    fn should_skip_empty_regions() {
        let map = [region(0x1000, 0, R, 0, 0), region(0x1000, 4096, R, 0, 0)];
        let cards = cards(&map, path);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].bytes(), 4096);
    }
}

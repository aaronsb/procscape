//! Memory cards (SPEC §7): a process's map as a stack of cards, one per mapped object,
//! striped by role and sized by the volume rule.
//!
//! The volume rule sizes cards; [`crate::slots`] keeps them in place (ADR-300).
//!
//! Everything here is plain data, computed on the link thread; the tower system only turns
//! a finished stack into card parts.

use procscape_protocol::{
    PathId, Perms, Region,
    classify::{Class, Role, classify},
};

/// Most cards a tower shows; beyond it consecutive cards merge at the tower's layout.
pub const MAX_CARDS: usize = 64;
/// Volume exponent: `v = (size / ref)^γ` compresses the ~10⁵× spread of region sizes.
const GAMMA: f64 = 1.0 / 3.0;
/// Height of a card of volume 1 at the nominal width.
const CARD_HEIGHT: f64 = 0.25;
/// Width multiplier bounds over the nominal footprint.
pub(crate) const MIN_WIDTH: f64 = 0.6;
pub(crate) const MAX_WIDTH: f64 = 3.0;
/// Thinnest card drawn.
const MIN_CARD_HEIGHT: f64 = 0.06;
/// A card taller than this at its widest is drawn broken, this tall.
pub(crate) const BREAK_HEIGHT: f64 = 4.0;
/// Lowest a crowded tower pushes the break height before scaling every card down.
pub(crate) const MIN_BREAK_HEIGHT: f64 = 1.0;
/// Tallest a tower stands, so it and its lid fit under the floor above.
pub const TOWER_CAP: f32 = 16.0;
/// Median tower height after calibration.
const NOMINAL_HEIGHT: f64 = 8.0;
/// Guard regions hold no memory; each counts as one page so it reads as present.
pub(crate) const GUARD_BYTES: u64 = 4096;
/// Bisection steps for the searches below; each halves a bracket far wider than needed.
const SEARCH_STEPS: u32 = 40;

/// Memory worth singling out on its card, drawn with a pattern in a contrasting ink
/// (SPEC §3.1). A region carries at most one, by this order of precedence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mark {
    /// Nothing unusual.
    #[default]
    None,
    /// Both writable and executable: JIT code, or a security smell.
    WriteExec,
    /// A mapping of a real file deleted since it was mapped (not a `memfd` or shared memory,
    /// which the kernel also names deleted).
    Deleted,
    /// Shared memory another process can see.
    Shared,
    /// A guard reservation of at least a gigabyte: an address-space cage.
    Cage,
}

impl Mark {
    /// Every mark that draws, in precedence order.
    pub const ALL: [Self; 4] = [Self::WriteExec, Self::Deleted, Self::Shared, Self::Cage];

    /// The mark of a region with these permissions and this classification.
    #[must_use]
    pub fn of(perms: Perms, class: Class) -> Self {
        if perms.write() && perms.exec() {
            Self::WriteExec
        } else if class.unlinked_file {
            Self::Deleted
        } else if class.role == Role::Shared {
            Self::Shared
        } else if class.reservation {
            Self::Cage
        } else {
            Self::None
        }
    }

    /// Short label for legends and the details panel.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::WriteExec => "write + exec",
            Self::Deleted => "deleted file",
            Self::Shared => "shared",
            Self::Cage => "address cage",
        }
    }
}

/// One role's share of a card, with its mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stripe {
    /// What the memory is for.
    pub role: Role,
    /// What singles it out, if anything.
    pub mark: Mark,
    /// Bytes it stands for (guards count as one page).
    pub bytes: u64,
}

/// One card: a mapped object, a lone region, or several merged cards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// Start address of its first region; for a merged card, the start of the address range
    /// it stands for.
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

    /// Adds memory on top, widening the last stripe when the role and mark repeat.
    fn push(&mut self, stripe: Stripe) {
        match self.stripes.last_mut() {
            Some(last) if (last.role, last.mark) == (stripe.role, stripe.mark) => {
                last.bytes += stripe.bytes;
            }
            _ => self.stripes.push(stripe),
        }
    }

    /// One card standing for several, starting at `start`: one stripe per role inside them,
    /// in role order, so the same members always draw alike (SPEC §7, ADR-300).
    pub(crate) fn gathered<'a>(start: u64, members: impl IntoIterator<Item = &'a Card>) -> Self {
        let mut card = Self {
            start,
            stripes: Vec::new(),
        };
        for &stripe in members.into_iter().flat_map(|c| &c.stripes) {
            match card
                .stripes
                .iter_mut()
                .find(|s| (s.role, s.mark) == (stripe.role, stripe.mark))
            {
                Some(same) => same.bytes += stripe.bytes,
                None => card.stripes.push(stripe),
            }
        }
        card.stripes.sort_by_key(|s| (s.role.index(), s.mark));
        card
    }
}

/// Cards for a map sorted by address: consecutive regions of one file (same device, inode
/// and path) form one card; every other region is its own. The path matters as well: every
/// `anon_inode:` mapping shares one inode, and so do the buffers of one GPU device node.
/// Empty regions hold nothing and draw nothing, so they are skipped. A tower's layout merges
/// them down to [`MAX_CARDS`].
pub fn cards<'a>(regions: &[Region], path: impl Fn(PathId) -> &'a str) -> Vec<Card> {
    let mut cards: Vec<Card> = Vec::new();
    let mut object = None;
    for r in regions.iter().filter(|r| !r.is_empty()) {
        let class = classify(r.perms, path(r.path), r.len());
        let role = class.role;
        let bytes = if role == Role::Guard {
            GUARD_BYTES
        } else {
            r.len()
        };
        let stripe = Stripe {
            role,
            mark: Mark::of(r.perms, class),
            bytes,
        };
        let key = (r.inode != 0).then_some((r.dev, r.inode, r.path));
        match cards.last_mut() {
            Some(card) if key.is_some() && key == object => card.push(stripe),
            _ => cards.push(Card::new(r.start, stripe)),
        }
        object = key;
    }
    cards
}

/// Merges consecutive cards into at most `cap`, evenly by count, each group into one
/// [`Card::gathered`] starting at its first card.
pub(crate) fn merge(cards: Vec<Card>, cap: usize) -> Vec<Card> {
    let n = cards.len();
    if n <= cap {
        return cards;
    }
    let mut merged = Vec::with_capacity(cap);
    let mut first = 0;
    while first < n {
        let group = first * cap / n;
        let end = (first..n).find(|&i| i * cap / n != group).unwrap_or(n);
        merged.push(Card::gathered(cards[first].start, &cards[first..end]));
        first = end;
    }
    merged
}

/// Card volume under the reference size.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn volume(bytes: u64, reference: f64) -> f64 {
    (bytes as f64 / reference).powf(GAMMA)
}

/// Height of a card of volume `v` at width multiplier `m`.
pub(crate) fn height_at(v: f64, m: f64) -> f64 {
    (CARD_HEIGHT * v / (m * m)).max(MIN_CARD_HEIGHT)
}

/// The width multiplier a card of volume `v` takes growing evenly, within the bounds.
pub(crate) fn even(v: f64) -> f64 {
    v.cbrt().clamp(MIN_WIDTH, MAX_WIDTH)
}

/// Bisects from `fails` toward `holds` for the value nearest `fails` where `ok` holds;
/// `ok` must hold at `holds` and change only once between them.
pub(crate) fn search(fails: f64, holds: f64, ok: impl Fn(f64) -> bool) -> f64 {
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

/// A tower's height before a layout fits it (`slots::FIT_HEIGHT`). Fitting only shortens
/// towers taller than that, which is above the nominal height, so this compares to the
/// nominal height exactly as the fitted height does, for a fraction of the work.
fn uncapped_height(cards: &[Card], reference: f64) -> f64 {
    cards
        .iter()
        .map(|c| {
            let v = volume(c.bytes(), reference);
            height_at(v, even(v)).min(BREAK_HEIGHT)
        })
        .sum()
}

/// The reference size that stands the median tower at the nominal height (SPEC §7), or
/// `None` when no tower has cards. Each tower counts as its layout would merge it; towers
/// without cards do not count. When the median tower cannot stand that tall at any
/// reference (too few cards), the median card size is the reference: a typical card then
/// has volume 1.
#[must_use]
pub fn calibrate(towers: &[&[Card]]) -> Option<f64> {
    let merged: Vec<Vec<Card>> = towers
        .iter()
        .filter(|c| !c.is_empty())
        .map(|c| merge(c.to_vec(), MAX_CARDS))
        .collect();
    let towers: Vec<&[Card]> = merged.iter().map(Vec::as_slice).collect();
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
        let cards = merge(cards(&map, path), MAX_CARDS);
        assert_eq!(cards.len(), MAX_CARDS);
        assert!(cards.iter().all(|c| c.stripes.len() == 2));
        assert_eq!(cards.iter().map(Card::bytes).sum::<u64>(), 200 * 0x1000);
    }

    fn card(bytes: u64) -> Card {
        Card::new(
            0,
            Stripe {
                role: Role::Writable,
                mark: crate::cards::Mark::None,
                bytes,
            },
        )
    }

    /// Cards laid out afresh, as their tower's first layout does.
    fn stack(cards: &[Card], reference: f64) -> crate::slots::Stack {
        crate::slots::Layout::new(cards.to_vec(), reference).1.stack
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

    #[test]
    fn should_mark_by_precedence_write_exec_deleted_shared_cage() {
        let paths = ["/lib/libx.so.1 (deleted)", "/dev/shm/buf"];
        let path = |id: PathId| id.0.checked_sub(1).map_or("", |i| paths[i as usize]);
        let mark = |perms: u8, len: u64, p: u32| {
            let r = region(0x1000, len, perms, 0, p);
            Mark::of(r.perms, classify(r.perms, path(r.path), r.len()))
        };
        assert_eq!(mark(R | W | X, MIB, 1), Mark::WriteExec, "over deleted");
        assert_eq!(mark(R | X, MIB, 1), Mark::Deleted);
        assert_eq!(mark(R | W | Perms::SHARED, MIB, 2), Mark::Shared);
        assert_eq!(
            mark(R | W | Perms::SHARED, MIB, 1),
            Mark::Deleted,
            "a shared mapping of a deleted file is marked deleted"
        );
        assert_eq!(mark(0, 4 << 30, 0), Mark::Cage);
        assert_eq!(mark(0, 4096, 0), Mark::None, "a small guard is not a cage");
        assert_eq!(mark(R | W, MIB, 0), Mark::None);
    }

    #[test]
    fn should_split_a_file_card_into_stripes_by_role_and_mark() {
        let paths = ["/lib/libx.so.1 (deleted)"];
        let path = |id: PathId| id.0.checked_sub(1).map_or("", |i| paths[i as usize]);
        // One file mapped as code and then as writable code: the same role twice, only the
        // second marked write + exec.
        let regions = [
            region(0x1000, MIB, R, 9, 1),
            region(0x1000 + MIB, MIB, R | X, 9, 1),
            region(0x1000 + 2 * MIB, MIB, R | W | X, 9, 1),
        ];
        let cards = cards(&regions, path);
        assert_eq!(cards.len(), 1, "one file, one card");
        let stripes: Vec<(Role, Mark)> =
            cards[0].stripes.iter().map(|s| (s.role, s.mark)).collect();
        assert_eq!(
            stripes,
            [
                (Role::ReadOnly, Mark::Deleted),
                (Role::Code, Mark::Deleted),
                (Role::Code, Mark::WriteExec)
            ]
        );
    }

    #[test]
    fn should_keep_marked_stripes_apart_when_cards_merge_at_the_cap() {
        let stripe = |role, mark, bytes| Stripe { role, mark, bytes };
        let card = |stripes| Card { start: 0, stripes };
        let members = [
            card(vec![stripe(Role::Code, Mark::WriteExec, 10)]),
            card(vec![
                stripe(Role::Code, Mark::None, 20),
                stripe(Role::ReadOnly, Mark::None, 5),
            ]),
            card(vec![stripe(Role::Code, Mark::WriteExec, 1)]),
        ];
        let merged = Card::gathered(0x1000, &members);
        assert_eq!(
            merged.stripes,
            [
                stripe(Role::Code, Mark::None, 20),
                stripe(Role::Code, Mark::WriteExec, 11),
                stripe(Role::ReadOnly, Mark::None, 5),
            ]
        );
    }
}

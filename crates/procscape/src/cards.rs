//! Memory cards (SPEC §7): a process's map as a stack of cards, one per mapped object,
//! striped by role and sized by the volume rule.
//!
//! A tower's slots are fixed at its layout and kept in a [`Layout`], so a card keeps its
//! spot while the map changes around it (ADR-300).
//!
//! Everything here is plain data, computed on the link thread; the tower system only turns
//! a finished [`Stack`] into card parts.

use procscape_protocol::{
    PathId, Region,
    classify::{Role, classify},
};

/// Most cards a tower shows; beyond it consecutive cards merge at the tower's layout.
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
    /// Start address of its first region; in a tower under the cap, the card's identity.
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
/// Empty regions hold nothing and draw nothing, so they are skipped. A [`Layout`] merges
/// them down to [`MAX_CARDS`].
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
    cards
}

/// Merges consecutive cards into at most `cap`, evenly by count. Each merged card keeps its
/// first card's start.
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

/// The width multiplier a card of volume `v` takes growing evenly, within the bounds.
fn even(v: f64) -> f64 {
    v.cbrt().clamp(MIN_WIDTH, MAX_WIDTH)
}

/// How a tower's cards fit under the volume rule: widened by a common factor, broken at a
/// height, then scaled. Fixed at the tower's layout, so a card's size depends only on its
/// own bytes until the tower is laid out again (ADR-300).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    widen: f64,
    brk: f64,
    scale: f64,
}

impl Fit {
    /// The fit for cards of these volumes. A card grows evenly (`m = v^⅓`) within the width
    /// bounds and breaks past [`BREAK_HEIGHT`]. A tower over [`TOWER_CAP`] first widens its
    /// cards, then lowers the break height, and only then scales every card down.
    fn of(volumes: &[f64]) -> Self {
        let cap = f64::from(TOWER_CAP);
        // Widen every card by a common factor, each within the bound, as little as fits.
        let total = |k: f64, brk: f64| -> f64 {
            volumes
                .iter()
                .map(|&v| height_at(v, (even(v) * k).min(MAX_WIDTH)).min(brk))
                .sum()
        };
        let widest = MAX_WIDTH / MIN_WIDTH;
        let widen = if total(1.0, BREAK_HEIGHT) <= cap {
            1.0
        } else if total(widest, BREAK_HEIGHT) > cap {
            widest
        } else {
            search(1.0, widest, |k| total(k, BREAK_HEIGHT) <= cap)
        };
        // Then break the largest cards lower.
        let brk = if total(widen, BREAK_HEIGHT) <= cap {
            BREAK_HEIGHT
        } else if total(widen, MIN_BREAK_HEIGHT) > cap {
            MIN_BREAK_HEIGHT
        } else {
            search(BREAK_HEIGHT, MIN_BREAK_HEIGHT, |b| total(widen, b) <= cap)
        };
        let full = total(widen, brk);
        let scale = if full > cap { cap / full } else { 1.0 };
        Self { widen, brk, scale }
    }

    /// The slot of a card of volume `v`, at the tower base.
    #[allow(clippy::cast_possible_truncation)]
    fn slot(self, v: f64) -> Slot {
        let m = (even(v) * self.widen).min(MAX_WIDTH);
        let h = height_at(v, m);
        Slot {
            bottom: 0.0,
            height: (h.min(self.brk) * self.scale) as f32,
            width: m as f32,
            broken: h > self.brk,
        }
    }
}

/// Stacks slots from the tower base in order.
#[allow(clippy::cast_possible_truncation)]
fn place(slots: impl Iterator<Item = Slot>, fit: Fit) -> Stack {
    let mut bottom = 0.0_f64;
    let slots = slots
        .map(|slot| {
            let placed = Slot {
                bottom: bottom as f32,
                ..slot
            };
            bottom += f64::from(slot.height);
            placed
        })
        .collect();
    Stack {
        slots,
        height: bottom as f32,
        clipped: fit.scale < 1.0,
    }
}

/// A tower's cards in their slots: `None` is an empty slot, whose card unmapped.
#[derive(Clone, Debug, PartialEq)]
pub struct Stacked {
    /// One entry per slot, bottom to top.
    pub cards: Vec<Option<Card>>,
    /// Where each slot sits.
    pub stack: Stack,
}

/// A tower's slots as laid out, kept between map changes so each card keeps its spot
/// (ADR-300, SPEC §7).
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// Where each slot's address range starts: slot `i` owns `starts[i]` up to
    /// `starts[i + 1]`, and the first slot also owns everything below.
    starts: Vec<u64>,
    /// The tower was over [`MAX_CARDS`] at its layout, so each slot gathers every card in
    /// its range; otherwise each slot holds the one card whose start it records.
    merged: bool,
    reference: f64,
    fit: Fit,
    /// Each slot as last drawn; an empty slot keeps its card's size.
    slots: Vec<Slot>,
}

impl Layout {
    /// Lays a tower's cards out afresh: merged down to [`MAX_CARDS`], one slot each, under
    /// the fit for those cards.
    #[must_use]
    pub fn new(cards: Vec<Card>, reference: f64) -> (Self, Stacked) {
        let merged = cards.len() > MAX_CARDS;
        let cards = merge(cards, MAX_CARDS);
        let volumes: Vec<f64> = cards.iter().map(|c| volume(c.bytes(), reference)).collect();
        let fit = Fit::of(&volumes);
        let stack = place(volumes.iter().map(|&v| fit.slot(v)), fit);
        let layout = Self {
            starts: cards.iter().map(|c| c.start).collect(),
            merged,
            reference,
            fit,
            slots: stack.slots.clone(),
        };
        let stacked = Stacked {
            cards: cards.into_iter().map(Some).collect(),
            stack,
        };
        (layout, stacked)
    }

    /// The tower's new cards in its kept slots, or `None` when they no longer fit and the
    /// tower must be laid out afresh: newcomers outnumber the empty slots between their
    /// surviving neighbours, or the tower would stand taller than [`TOWER_CAP`].
    pub fn restack(&mut self, cards: &[Card]) -> Option<Stacked> {
        let held = if self.merged {
            self.gather(cards)
        } else {
            self.match_starts(cards)?
        };
        let (fit, reference) = (self.fit, self.reference);
        let stack = place(
            held.iter().zip(&self.slots).map(|(card, last)| match card {
                Some(card) => fit.slot(volume(card.bytes(), reference)),
                None => *last,
            }),
            fit,
        );
        // The layout itself may stand at the cap, give or take rounding.
        if stack.height > TOWER_CAP + 1e-3 {
            return None;
        }
        self.slots.clone_from(&stack.slots);
        Some(Stacked { cards: held, stack })
    }

    /// Every card joins the slot whose address range holds its start.
    fn gather(&self, cards: &[Card]) -> Vec<Option<Card>> {
        let mut held: Vec<Option<Card>> = vec![None; self.starts.len()];
        for card in cards {
            let i = self
                .starts
                .partition_point(|&s| s <= card.start)
                .saturating_sub(1);
            if let Some(slot) = &mut held[i] {
                for &stripe in &card.stripes {
                    slot.absorb(stripe);
                }
            } else {
                held[i] = Some(card.clone());
            }
        }
        held
    }

    /// A card keeps the slot recording its start; a newcomer takes the lowest empty slot
    /// above the card before it, below the next card that kept its slot. `None` when a
    /// newcomer finds none.
    fn match_starts(&self, cards: &[Card]) -> Option<Vec<Option<Card>>> {
        let n = self.starts.len();
        let kept: Vec<Option<usize>> = cards
            .iter()
            .map(|c| self.starts.binary_search(&c.start).ok())
            .collect();
        // For each card, the slot of the next card that kept its slot.
        let mut bound = vec![n; kept.len()];
        let mut next = n;
        for (j, slot) in kept.iter().enumerate().rev() {
            bound[j] = next;
            if let Some(i) = slot {
                next = *i;
            }
        }
        let mut held: Vec<Option<Card>> = vec![None; n];
        let mut free = 0;
        for ((card, slot), bound) in cards.iter().zip(kept).zip(bound) {
            let i = match slot {
                Some(i) => i,
                None if free < bound => free,
                None => return None,
            };
            held[i] = Some(card.clone());
            free = i + 1;
        }
        Some(held)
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
        let (_, stacked) = Layout::new(cards(&map, path), 1.0);
        let cards: Vec<Card> = stacked.cards.into_iter().flatten().collect();
        assert_eq!(cards.len(), MAX_CARDS);
        assert!(cards.iter().all(|c| c.stripes.len() == 2));
        assert_eq!(cards.iter().map(Card::bytes).sum::<u64>(), 200 * 0x1000);
    }

    fn card(bytes: u64) -> Card {
        card_at(0, bytes)
    }

    /// Cards laid out afresh, as their tower's first layout does.
    fn stack(cards: &[Card], reference: f64) -> Stack {
        Layout::new(cards.to_vec(), reference).1.stack
    }

    fn card_at(start: u64, bytes: u64) -> Card {
        Card::new(
            start,
            Stripe {
                role: Role::Writable,
                bytes,
            },
        )
    }

    /// Each slot's card start, `None` for an empty slot.
    fn starts(stacked: &Stacked) -> Vec<Option<u64>> {
        stacked
            .cards
            .iter()
            .map(|c| c.as_ref().map(|c| c.start))
            .collect()
    }

    /// A slot's size, wherever it sits.
    fn size(slot: Slot) -> Slot {
        Slot {
            bottom: 0.0,
            ..slot
        }
    }

    fn bottoms(stacked: &Stacked) -> Vec<f32> {
        stacked.stack.slots.iter().map(|s| s.bottom).collect()
    }

    #[test]
    fn should_keep_slots_leaving_a_hole_of_its_height_when_a_card_unmaps() {
        let (mut layout, first) = Layout::new(
            vec![
                card_at(0x1000, MIB),
                card_at(0x5000, 4 * MIB),
                card_at(0x9000, MIB),
            ],
            MIB as f64,
        );
        let after = layout
            .restack(&[card_at(0x1000, MIB), card_at(0x9000, MIB)])
            .unwrap();
        assert_eq!(starts(&after), [Some(0x1000), None, Some(0x9000)]);
        assert_eq!(
            bottoms(&after),
            bottoms(&first),
            "nothing above the hole drops"
        );
        assert_eq!(size(after.stack.slots[1]), size(first.stack.slots[1]));
    }

    #[test]
    fn should_give_a_newcomer_the_empty_slots_between_its_neighbours_lowest_first() {
        let (mut layout, _) = Layout::new(
            vec![
                card_at(0x1000, MIB),
                card_at(0x3000, MIB),
                card_at(0x5000, MIB),
                card_at(0x9000, MIB),
            ],
            MIB as f64,
        );
        layout
            .restack(&[card_at(0x1000, MIB), card_at(0x9000, MIB)])
            .unwrap();
        let after = layout
            .restack(&[
                card_at(0x1000, MIB),
                card_at(0x4000, MIB),
                card_at(0x9000, MIB),
            ])
            .unwrap();
        assert_eq!(
            starts(&after),
            [Some(0x1000), Some(0x4000), None, Some(0x9000)]
        );
    }

    #[test]
    fn should_lay_out_afresh_when_newcomers_outnumber_the_empty_slots() {
        let (mut layout, _) =
            Layout::new(vec![card_at(0x1000, MIB), card_at(0x9000, MIB)], MIB as f64);
        let crowded = vec![
            card_at(0x1000, MIB),
            card_at(0x4000, MIB),
            card_at(0x9000, MIB),
        ];
        assert_eq!(layout.restack(&crowded), None);
        // Below the first card and above the last there is no empty slot either.
        let below = vec![
            card_at(0x0800, MIB),
            card_at(0x1000, MIB),
            card_at(0x9000, MIB),
        ];
        assert_eq!(layout.restack(&below), None);
    }

    #[test]
    fn should_size_slots_from_their_own_bytes_under_the_kept_fit() {
        let (mut layout, first) = Layout::new(
            vec![
                card_at(0x1000, MIB),
                card_at(0x5000, MIB),
                card_at(0x9000, MIB),
            ],
            MIB as f64,
        );
        let after = layout
            .restack(&[
                card_at(0x1000, 8 * MIB),
                card_at(0x5000, MIB),
                card_at(0x9000, MIB),
            ])
            .unwrap();
        assert!(after.stack.slots[0].height > first.stack.slots[0].height);
        for i in 1..3 {
            assert_eq!(size(after.stack.slots[i]), size(first.stack.slots[i]));
        }
    }

    #[test]
    fn should_keep_slots_widened_when_a_card_of_a_tower_at_the_cap_shrinks() {
        // 64 cards of 5 MiB stand at the cap only widened; one shrinking would let a fresh
        // fit widen the rest less.
        let tower = |first: u64| -> Vec<Card> {
            (0..MAX_CARDS as u64)
                .map(|i| card_at(i * 0x1000, if i == 0 { first } else { 5 * MIB }))
                .collect()
        };
        let (mut layout, first) = Layout::new(tower(5 * MIB), MIB as f64);
        let after = layout.restack(&tower(4096)).unwrap();
        assert_eq!(size(after.stack.slots[1]), size(first.stack.slots[1]));
        assert_eq!(size(after.stack.slots[63]), size(first.stack.slots[63]));
    }

    #[test]
    fn should_lay_out_afresh_a_tower_whose_slots_grow_past_the_cap() {
        // 64 cards of 5 MiB fill the cap exactly once widened.
        let tower = |first: u64| -> Vec<Card> {
            (0..MAX_CARDS as u64)
                .map(|i| card_at(i * 0x1000, if i == 0 { first } else { 5 * MIB }))
                .collect()
        };
        let (mut layout, _) = Layout::new(tower(5 * MIB), MIB as f64);
        assert!(
            layout.restack(&tower(5 * MIB)).is_some(),
            "unchanged still fits"
        );
        assert_eq!(layout.restack(&tower(64 * MIB)), None);
    }

    #[test]
    fn should_keep_merged_slots_by_address_range_through_churn() {
        // 200 one-page cards merge into 64 slots; then one card in the middle unmaps and
        // another maps elsewhere, which re-cuts every group under count-based merging.
        let tower = |skip: u64, extra: Option<u64>| -> Vec<Card> {
            let mut cards: Vec<Card> = (0..200u64)
                .filter(|&i| i != skip)
                .map(|i| card_at(0x10_0000 + i * 0x2000, 0x1000))
                .collect();
            if let Some(start) = extra {
                cards.push(card_at(start, 0x1000));
                cards.sort_unstable_by_key(|c| c.start);
            }
            cards
        };
        let (mut layout, first) = Layout::new(tower(u64::MAX, None), MIB as f64);
        let after = layout
            .restack(&tower(100, Some(0x10_0000 + 150 * 0x2000 + 0x1000)))
            .unwrap();
        let bytes = |s: &Stacked| -> Vec<u64> {
            s.cards
                .iter()
                .map(|c| c.as_ref().map_or(0, Card::bytes))
                .collect()
        };
        // Card 100 was in slot 100 · 64 / 200 = 32; the newcomer lands in card 150's range,
        // slot 48. Every other slot holds what it held.
        let mut expected = bytes(&first);
        expected[32] -= 0x1000;
        expected[48] += 0x1000;
        assert_eq!(bytes(&after), expected);
        // A card below the first range joins the first slot.
        let low = layout.restack(&tower(u64::MAX, Some(0x1000))).unwrap();
        assert_eq!(
            low.cards[0].as_ref().unwrap().bytes(),
            first.cards[0].as_ref().unwrap().bytes() + 0x1000
        );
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

//! Card slots (SPEC §7, ADR-300): where each card sits in its tower, fixed at the tower's
//! layout and kept while the map changes, so a card keeps its spot.
//!
//! A tower is laid out afresh when it first appears, on Rearrange, and when its cards no
//! longer fit its slots. Between layouts a [`Layout`] restacks each new map into the kept
//! slots.

use crate::cards::{
    BREAK_HEIGHT, Card, MAX_CARDS, MAX_WIDTH, MIN_BREAK_HEIGHT, MIN_WIDTH, TOWER_CAP, even,
    height_at, merge, search, volume,
};

/// Height a fresh layout fits its tower to. The room left under [`TOWER_CAP`] lets cards
/// grow before the tower must be laid out again.
const FIT_HEIGHT: f64 = 0.9 * TOWER_CAP as f64;
/// Slack on the cap check, for rounding.
const CAP_SLACK: f32 = 1e-3;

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

/// A tower's slots laid out under the volume rule.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    /// One per slot, bottom to top.
    pub slots: Vec<Slot>,
    /// Total height.
    pub height: f32,
    /// Card heights were scaled down to fit.
    pub clipped: bool,
}

/// How a tower's cards fit under the volume rule: widened by a common factor, broken at a
/// height, then scaled. Fixed at the tower's layout, so a card's size depends only on its
/// own bytes until the tower is laid out again.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    widen: f64,
    brk: f64,
    scale: f64,
}

impl Fit {
    /// The fit for cards of these volumes. A card grows evenly (`m = v^⅓`) within the width
    /// bounds and breaks past [`BREAK_HEIGHT`]. A tower over [`FIT_HEIGHT`] first widens its
    /// cards, then lowers the break height, and only then scales every card down.
    fn of(volumes: &[f64]) -> Self {
        // Widen every card by a common factor, each within the bound, as little as fits.
        let total = |k: f64, brk: f64| -> f64 {
            volumes
                .iter()
                .map(|&v| height_at(v, (even(v) * k).min(MAX_WIDTH)).min(brk))
                .sum()
        };
        let widest = MAX_WIDTH / MIN_WIDTH;
        let widen = if total(1.0, BREAK_HEIGHT) <= FIT_HEIGHT {
            1.0
        } else if total(widest, BREAK_HEIGHT) > FIT_HEIGHT {
            widest
        } else {
            search(1.0, widest, |k| total(k, BREAK_HEIGHT) <= FIT_HEIGHT)
        };
        // Then break the largest cards lower.
        let brk = if total(widen, BREAK_HEIGHT) <= FIT_HEIGHT {
            BREAK_HEIGHT
        } else if total(widen, MIN_BREAK_HEIGHT) > FIT_HEIGHT {
            MIN_BREAK_HEIGHT
        } else {
            search(BREAK_HEIGHT, MIN_BREAK_HEIGHT, |b| {
                total(widen, b) <= FIT_HEIGHT
            })
        };
        let full = total(widen, brk);
        let scale = if full > FIT_HEIGHT {
            FIT_HEIGHT / full
        } else {
            1.0
        };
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

/// A tower's slots as laid out, kept between map changes so each card keeps its spot.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// The tower was over [`MAX_CARDS`] at its layout: each slot owns an address range and
    /// gathers every card in it. Otherwise each slot holds one card.
    merged: bool,
    /// In a merged tower, where each slot's range starts: slot `i` owns `ranges[i]` up to
    /// `ranges[i + 1]`, and the first slot also owns everything below.
    ranges: Vec<u64>,
    /// In an unmerged tower, the start of the card each slot holds now; `None` when empty.
    held: Vec<Option<u64>>,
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
        let starts: Vec<u64> = cards.iter().map(|c| c.start).collect();
        let (ranges, held) = if merged {
            (starts, Vec::new())
        } else {
            (Vec::new(), starts.into_iter().map(Some).collect())
        };
        let layout = Self {
            merged,
            ranges,
            held,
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

    /// The tower's new cards, sorted by start, in its kept slots; `None` when they no
    /// longer fit and the tower must be laid out afresh: newcomers outnumber the empty
    /// slots between their surviving neighbours, or the tower would stand taller than
    /// [`TOWER_CAP`].
    pub fn restack(&mut self, cards: &[Card]) -> Option<Stacked> {
        debug_assert!(
            cards.windows(2).all(|w| w[0].start < w[1].start),
            "cards sorted by start"
        );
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
        if stack.height > TOWER_CAP + CAP_SLACK {
            return None;
        }
        self.slots.clone_from(&stack.slots);
        if !self.merged {
            self.held = held.iter().map(|c| c.as_ref().map(|c| c.start)).collect();
        }
        Some(Stacked { cards: held, stack })
    }

    /// Every card joins the slot whose address range holds its start. Each slot is built
    /// the way [`merge`] builds it, so the same members always draw alike.
    fn gather(&self, cards: &[Card]) -> Vec<Option<Card>> {
        let slot_of = |c: &Card| {
            self.ranges
                .partition_point(|&s| s <= c.start)
                .saturating_sub(1)
        };
        let mut held: Vec<Option<Card>> = vec![None; self.ranges.len()];
        for members in cards.chunk_by(|a, b| slot_of(a) == slot_of(b)) {
            let i = slot_of(&members[0]);
            held[i] = Some(Card::gathered(self.ranges[i], members));
        }
        held
    }

    /// A card keeps the slot holding its start; a newcomer takes the lowest empty slot
    /// above the card before it, below the next card that kept its slot. `None` when a
    /// newcomer finds none.
    fn match_starts(&self, cards: &[Card]) -> Option<Vec<Option<Card>>> {
        let n = self.held.len();
        // Occupied slots in address order, which is slot order.
        let occupied: Vec<(u64, usize)> = self
            .held
            .iter()
            .enumerate()
            .filter_map(|(i, start)| Some(((*start)?, i)))
            .collect();
        let kept: Vec<Option<usize>> = cards
            .iter()
            .map(|c| {
                occupied
                    .binary_search_by_key(&c.start, |&(start, _)| start)
                    .ok()
                    .map(|k| occupied[k].1)
            })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::Stripe;
    use procscape_protocol::classify::Role;

    const MIB: u64 = 1 << 20;

    fn card(bytes: u64) -> Card {
        card_at(0, bytes)
    }

    /// Cards laid out afresh, as their tower's first layout does.
    fn stack(cards: &[Card], reference: f64) -> Stack {
        Layout::new(cards.to_vec(), reference).1.stack
    }

    fn card_at(start: u64, bytes: u64) -> Card {
        Card {
            start,
            stripes: vec![Stripe {
                role: Role::Writable,
                mark: crate::cards::Mark::None,
                bytes,
            }],
        }
    }

    /// Each slot's card start, `None` for an empty slot.
    fn starts_of(stacked: &Stacked) -> Vec<Option<u64>> {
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
        assert_eq!(starts_of(&after), [Some(0x1000), None, Some(0x9000)]);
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
            starts_of(&after),
            [Some(0x1000), Some(0x4000), None, Some(0x9000)]
        );
    }

    #[test]
    fn should_keep_a_newcomers_slot_once_it_has_filled_one() {
        let (mut layout, _) = Layout::new(
            vec![
                card_at(0x1000, MIB),
                card_at(0x3000, MIB),
                card_at(0x5000, MIB),
                card_at(0x9000, MIB),
            ],
            MIB as f64,
        );
        let at = |layout: &mut Layout, starts: &[u64]| {
            let cards: Vec<Card> = starts.iter().map(|&s| card_at(s, MIB)).collect();
            layout.restack(&cards).as_ref().map(starts_of)
        };
        assert_eq!(
            at(&mut layout, &[0x1000, 0x6000, 0x9000]),
            Some(vec![Some(0x1000), Some(0x6000), None, Some(0x9000)])
        );
        // 0x6000 now holds slot 1: a card below it finds no empty slot there, and the
        // refusal leaves the layout as it was.
        let before = layout.clone();
        assert_eq!(at(&mut layout, &[0x1000, 0x2000, 0x6000, 0x9000]), None);
        assert_eq!(layout, before);
        // An unmap below leaves it in place, and a card above takes the slot above it.
        assert_eq!(
            at(&mut layout, &[0x6000, 0x9000]),
            Some(vec![None, Some(0x6000), None, Some(0x9000)])
        );
        assert_eq!(
            at(&mut layout, &[0x6000, 0x7000, 0x9000]),
            Some(vec![None, Some(0x6000), Some(0x7000), Some(0x9000)])
        );
    }

    #[test]
    fn should_keep_a_merged_slots_start_and_stripe_order_when_its_first_card_leaves() {
        // 200 cards alternating writable and read-only; slot 0 gathers cards 0 to 3.
        let tower = |from: u64| -> Vec<Card> {
            (from..200)
                .map(|i| Card {
                    start: 0x10_0000 + i * 0x1000,
                    stripes: vec![Stripe {
                        role: if i % 2 == 0 {
                            Role::Writable
                        } else {
                            Role::ReadOnly
                        },
                        mark: crate::cards::Mark::None,
                        bytes: 0x1000,
                    }],
                })
                .collect()
        };
        let (mut layout, first) = Layout::new(tower(0), MIB as f64);
        let after = layout.restack(&tower(1)).unwrap();
        let roles = |s: &Stacked| -> Vec<Role> {
            s.cards[0]
                .as_ref()
                .unwrap()
                .stripes
                .iter()
                .map(|s| s.role)
                .collect()
        };
        assert_eq!(roles(&first), [Role::Writable, Role::ReadOnly]);
        assert_eq!(roles(&after), roles(&first));
        assert_eq!(after.cards[0].as_ref().unwrap().start, 0x10_0000);
        assert_eq!(
            after.cards[1..],
            first.cards[1..],
            "untouched slots are identical"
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
        // Volume 2 at even growth: 2^⅓ wide, 0.25 · 2 / 2^⅔ tall.
        assert!(
            (after.stack.slots[0].height - 0.314_98).abs() < 1e-4,
            "{:?}",
            after.stack.slots[0]
        );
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
        // 64 cards of 5 MiB stand at 14.4 once widened, leaving room under the cap of 16.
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
        assert!(
            layout.restack(&tower(64 * MIB)).is_some(),
            "growth within the room left keeps the slots"
        );
        assert_eq!(layout.restack(&tower(1 << 40)), None);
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
    fn should_hold_a_crowded_tower_to_its_fit_height_and_mark_it_clipped() {
        let cards = vec![card(1 << 40); MAX_CARDS];
        let s = stack(&cards, 1.0);
        assert!((s.height - 14.4).abs() < 1e-3, "{}", s.height);
        assert!(s.clipped);
        let modest = vec![card(MIB); 8];
        let s = stack(&modest, MIB as f64);
        assert!(!s.clipped);
        assert!(s.slots.windows(2).all(|w| w[1].bottom > w[0].bottom));
    }

    #[test]
    fn should_widen_before_breaking_a_tower_over_the_cap() {
        // 64 cards of 5 MiB at even growth: 1.2 wide and 0.3 tall each, 19 in all, over the
        // 14.4 a fresh layout fits to.
        let cards = vec![card(5 * MIB); MAX_CARDS];
        let even = stack(&cards[..1], MIB as f64).slots[0];
        let s = stack(&cards, MIB as f64);
        assert!((s.height - 14.4).abs() < 1e-3, "{}", s.height);
        assert!(
            s.slots
                .iter()
                .all(|c| !c.broken && c.width > even.width + 0.05)
        );
        assert!(!s.clipped);
    }
}

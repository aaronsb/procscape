//! The boxes a tower is drawn with (SPEC §7): a box per stripe of each card, the
//! translucent join of a broken card, and the lid. Pure layout, in the tower's own
//! coordinates; [`crate::towers`] turns the boxes into entities.

use bevy::prelude::*;
use procscape_protocol::classify::Role;

use crate::{
    cards::Card,
    faceted::{self, HIDE_BOTTOM, HIDE_TOP},
    palette,
    towers::TowerSpec,
};

/// Nominal tower footprint (SPEC §5).
pub(crate) const FOOTPRINT: f32 = 2.2;
/// Lid overhang and height (SPEC §7); a clipped tower's lid stands twice as tall.
const LID_OVERHANG: f32 = 0.3;
const LID_HEIGHT: f32 = 0.35;
/// Largest gap between cards, and its largest share of a card's slot.
const CARD_GAP: f32 = 0.12;
const CARD_GAP_SHARE: f32 = 0.4;
/// The solid ends of a broken card, as a share of its drawn height each.
const BROKEN_END: f32 = 0.3;
/// A tower without a readable map: one solid card in its category color.
const SOLID_WIDTH: f32 = 0.8;
const SOLID_HEIGHT: f32 = 2.0;
/// Which shared material a box uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// An opaque stripe of a card, or a solid block.
    Solid,
    /// The translucent join of a broken card.
    Join,
    /// The lid.
    Lid,
}

/// One box of a tower, in the tower's own coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// Centre in the tower's coordinates, from its ground point.
    pub centre: Vec3,
    /// Size along each axis.
    pub size: Vec3,
    /// Color and edge flags (see [`faceted::tag_value`]).
    pub tag: u32,
    /// Which material it uses.
    pub finish: Finish,
}

impl Part {
    /// The transform that scales the shared unit box into this part.
    pub fn transform(&self) -> Transform {
        Transform::from_translation(self.centre).with_scale(self.size)
    }
}

/// sRGB bytes of a color.
fn rgb(color: Color) -> [u8; 3] {
    let [r, g, b, _] = color.to_srgba().to_u8_array();
    [r, g, b]
}

/// A tower's colors: its category, at its place in a family's brightness ramp (SPEC §7,
/// §8).
#[derive(Clone, Copy)]
struct Tone {
    category: [u8; 3],
    shade: f32,
}

impl Tone {
    fn of(spec: &TowerSpec) -> Self {
        Self {
            category: rgb(palette::CATEGORIES[spec.category]),
            shade: spec.shade,
        }
    }

    /// The category color, for a solid card and the lid.
    fn body(self) -> [u8; 3] {
        self.shaded(self.category)
    }

    /// A role's color blended halfway toward the category.
    fn stripe(self, role: Role) -> [u8; 3] {
        let role = role.rgb();
        self.shaded(std::array::from_fn(|i| {
            u8::try_from((u16::from(role[i]) + u16::from(self.category[i])).div_ceil(2))
                .unwrap_or(u8::MAX)
        }))
    }

    /// Leans a color toward black or white by the shade. Mixing toward white never clips a
    /// bright channel, so the brightest member keeps its hue.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn shaded(self, rgb: [u8; 3]) -> [u8; 3] {
        rgb.map(|c| {
            let c = f32::from(c);
            let lit = if self.shade < 0.0 {
                c * (1.0 + self.shade)
            } else {
                c + (255.0 - c) * self.shade
            };
            lit.round().clamp(0.0, 255.0) as u8
        })
    }
}

/// The boxes of one tower, bottom to top, into `out`.
pub fn parts(spec: &TowerSpec, out: &mut Vec<Part>) {
    out.clear();
    let tone = Tone::of(spec);
    let (top_width, height) = if spec.cards.is_empty() {
        let w = FOOTPRINT * SOLID_WIDTH;
        out.push(Part {
            centre: Vec3::Y * SOLID_HEIGHT * 0.5,
            size: Vec3::new(w, SOLID_HEIGHT, w),
            tag: faceted::tag_value(tone.body(), 0),
            finish: Finish::Solid,
        });
        (w, SOLID_HEIGHT)
    } else {
        let held = || {
            spec.cards
                .iter()
                .zip(&spec.stack.slots)
                .filter_map(|(card, slot)| Some((card.as_ref()?, slot)))
        };
        // An empty slot draws nothing and keeps the cards above it in place.
        for (card, slot) in held() {
            let width = FOOTPRINT * slot.width;
            let drawn = slot.height - CARD_GAP.min(slot.height * CARD_GAP_SHARE);
            card_parts(card, slot.bottom, drawn, width, slot.broken, tone, out);
        }
        let top = held()
            .next_back()
            .map_or(FOOTPRINT, |(_, s)| s.width * FOOTPRINT);
        (top, spec.stack.height)
    };
    let lid = top_width + LID_OVERHANG;
    let lid_height = if spec.stack.clipped {
        LID_HEIGHT * 2.0
    } else {
        LID_HEIGHT
    };
    out.push(Part {
        centre: Vec3::Y * (height + lid_height * 0.5),
        size: Vec3::new(lid, lid_height, lid),
        tag: faceted::tag_value(tone.body(), 0),
        finish: Finish::Lid,
    });
}

/// The boxes of one card drawn `drawn` tall from `bottom`: a box per stripe, sized by its
/// share of the card's bytes. A broken card shows its stripes in two solid ends joined by a
/// translucent section in the color of its largest stripe.
#[allow(clippy::cast_precision_loss)]
fn card_parts(
    card: &Card,
    bottom: f32,
    drawn: f32,
    width: f32,
    broken: bool,
    tone: Tone,
    out: &mut Vec<Part>,
) {
    let windows: &[(f32, f32)] = if broken {
        &[(0.0, BROKEN_END), (1.0 - BROKEN_END, 1.0)]
    } else {
        &[(0.0, 1.0)]
    };
    let total = card.bytes().max(1);
    let mut boxed = |lo: f32, hi: f32, rgb: [u8; 3], flags: u32, finish: Finish| {
        out.push(Part {
            centre: Vec3::Y * (bottom + drawn * (lo + hi) * 0.5),
            size: Vec3::new(width, drawn * (hi - lo), width),
            tag: faceted::tag_value(rgb, flags),
            finish,
        });
    };
    for &(lo, hi) in windows {
        // Boundaries come from whole byte counts, so the last stripe ends at exactly 1 and
        // keeps the card's top edge.
        let (mut below, mut start) = (0u64, 0.0_f32);
        for stripe in &card.stripes {
            below += stripe.bytes;
            let end = below as f32 / total as f32;
            let (a, b) = (start.max(lo), end.min(hi));
            if b > a {
                let mut flags = 0;
                if a > lo {
                    flags |= HIDE_BOTTOM;
                }
                if b < hi {
                    flags |= HIDE_TOP;
                }
                let flags = flags | palette::mark_pattern(stripe.mark).bits();
                boxed(a, b, tone.stripe(stripe.role), flags, Finish::Solid);
            }
            start = end;
        }
    }
    if broken && let Some(largest) = card.stripes.iter().max_by_key(|s| s.bytes) {
        boxed(
            BROKEN_END,
            1.0 - BROKEN_END,
            tone.stripe(largest.role),
            0,
            Finish::Join,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::{Mark, Stripe};
    use crate::slots::{Slot, Stack};
    use procscape_layout::Point;
    use procscape_layout::Spot;
    use procscape_protocol::ProcessId;

    fn spec(cards: Vec<Card>, slots: Vec<Slot>) -> TowerSpec {
        let height = slots.last().map_or(0.0, |s| s.bottom + s.height);
        TowerSpec {
            id: ProcessId {
                pid: 1,
                start_ticks: 1,
            },
            name: "demo".into(),
            category: 0,
            cards: cards.into_iter().map(Some).collect(),
            stack: Stack {
                slots,
                height,
                clipped: false,
            },
            at: Spot {
                at: Point::default(),
                floor: 0,
            },
            shade: 0.0,
        }
    }

    fn library() -> Card {
        Card {
            start: 0x1000,
            stripes: vec![
                Stripe {
                    role: Role::ReadOnly,
                    mark: crate::cards::Mark::None,
                    bytes: 100,
                },
                Stripe {
                    role: Role::Code,
                    mark: crate::cards::Mark::None,
                    bytes: 300,
                },
            ],
        }
    }

    fn slot(bottom: f32, height: f32, broken: bool) -> Slot {
        Slot {
            bottom,
            height,
            width: 1.0,
            broken,
        }
    }

    #[test]
    fn should_lean_every_color_of_a_tower_toward_black_or_white_by_its_shade() {
        let colors = |shade: f32| -> Vec<u32> {
            let mut tower = spec(vec![library()], vec![slot(0.0, 2.0, false)]);
            tower.shade = shade;
            let mut out = Vec::new();
            parts(&tower, &mut out);
            out.iter().map(|p| p.tag & 0xff_ffff).collect()
        };
        let (base, dim, bright) = (colors(0.0), colors(-0.5), colors(0.5));
        // The lid in the graphics category, #ff5fa8: halfway to black, and halfway to white.
        assert_eq!(base.last(), Some(&0xff_5f_a8));
        assert_eq!(dim.last(), Some(&0x80_30_54));
        assert_eq!(bright.last(), Some(&0xff_af_d4));
        assert!(
            base.iter().zip(&dim).all(|(b, d)| b != d),
            "the stripes dim too"
        );
    }

    #[test]
    fn should_draw_nothing_for_an_empty_slot_and_size_the_lid_to_the_top_card() {
        let wide = |bottom, width| Slot {
            width,
            ..slot(bottom, 1.0, false)
        };
        let mut tower = spec(
            vec![library(), library(), library()],
            vec![wide(0.0, 1.0), wide(1.0, 2.0), wide(2.0, 3.0)],
        );
        tower.cards[2] = None;
        let mut out = Vec::new();
        parts(&tower, &mut out);
        let cards: Vec<&Part> = out.iter().filter(|p| p.finish != Finish::Lid).collect();
        assert_eq!(cards.len(), 4, "two stripes for each of two cards");
        assert!(cards.iter().all(|p| p.centre.y < 2.0));
        let lid = out.last().unwrap();
        assert_eq!(lid.finish, Finish::Lid);
        assert!((lid.size.x - (2.0 * FOOTPRINT + LID_OVERHANG)).abs() < 1e-5);
        assert!(
            (lid.centre.y - (3.0 + LID_HEIGHT * 0.5)).abs() < 1e-5,
            "the lid stays on top"
        );
    }

    #[test]
    fn should_stripe_a_card_by_its_share_of_bytes_with_one_outline() {
        let mut out = Vec::new();
        parts(
            &spec(vec![library()], vec![slot(0.0, 2.0, false)]),
            &mut out,
        );
        let [low, high, lid] = out[..] else {
            panic!("{out:?}")
        };
        let drawn = 2.0 - CARD_GAP;
        assert!((low.size.y - drawn * 0.25).abs() < 1e-5);
        assert!((high.size.y - drawn * 0.75).abs() < 1e-5);
        assert_eq!(low.tag & (HIDE_BOTTOM | HIDE_TOP), HIDE_TOP);
        assert_eq!(high.tag & (HIDE_BOTTOM | HIDE_TOP), HIDE_BOTTOM);
        assert_eq!(lid.finish, Finish::Lid);
        assert!((lid.centre.y - (2.0 + LID_HEIGHT * 0.5)).abs() < 1e-5);
    }

    #[test]
    fn should_draw_a_broken_card_as_two_solid_ends_and_a_translucent_join() {
        let mut out = Vec::new();
        parts(&spec(vec![library()], vec![slot(0.0, 4.0, true)]), &mut out);
        let solids: Vec<&Part> = out.iter().filter(|p| p.finish == Finish::Solid).collect();
        let joins: Vec<&Part> = out.iter().filter(|p| p.finish == Finish::Join).collect();
        assert_eq!(joins.len(), 1);
        // The lower end holds the read-only stripe and the start of the code stripe; the
        // upper end holds only code.
        assert_eq!(solids.len(), 3);
        let drawn = 4.0 - CARD_GAP;
        let covered: f32 = solids.iter().map(|p| p.size.y).sum::<f32>() + joins[0].size.y;
        assert!((covered - drawn).abs() < 1e-4);
        assert_eq!(
            joins[0].tag & 0xff_ffff,
            faceted::tag_value(
                Tone {
                    category: rgb(palette::CATEGORIES[0]),
                    shade: 0.0,
                }
                .stripe(Role::Code),
                0
            )
        );
    }

    #[test]
    fn should_draw_a_tower_without_a_map_as_one_solid_block() {
        let mut out = Vec::new();
        parts(&spec(Vec::new(), Vec::new()), &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(
            out[0].tag,
            faceted::tag_value(rgb(palette::CATEGORIES[0]), 0)
        );
    }

    #[test]
    fn should_keep_the_outline_of_a_card_whose_shares_do_not_sum_exactly_in_f32() {
        // Read-only, code, guard: in f32, 4096/110592 + 102400/110592 + 4096/110592 < 1.
        let card = Card {
            start: 0,
            stripes: [
                (Role::ReadOnly, 4096),
                (Role::Code, 102_400),
                (Role::Guard, 4096),
            ]
            .map(|(role, bytes)| Stripe {
                role,
                mark: crate::cards::Mark::None,
                bytes,
            })
            .to_vec(),
        };
        for broken in [false, true] {
            let mut out = Vec::new();
            parts(
                &spec(vec![card.clone()], vec![slot(0.0, 4.0, broken)]),
                &mut out,
            );
            let top = out
                .iter()
                .filter(|p| p.finish == Finish::Solid)
                .max_by(|a, b| a.centre.y.total_cmp(&b.centre.y))
                .unwrap();
            assert_eq!(top.tag & HIDE_TOP, 0, "broken: {broken}");
        }
    }

    #[test]
    fn should_pattern_each_stripe_by_its_mark_and_leave_the_lid_plain() {
        let mut card = library();
        card.stripes[0].mark = Mark::Shared;
        let spec = spec(vec![card], vec![slot(0.0, 1.0, false)]);
        let mut out = Vec::new();
        parts(&spec, &mut out);
        let pattern_of = |tag: u32| tag & !(0xff_ffff | faceted::HIDE_BOTTOM | faceted::HIDE_TOP);
        let (lid, stripes) = out.split_last().unwrap();
        assert_eq!(
            stripes
                .iter()
                .map(|p| pattern_of(p.tag))
                .collect::<Vec<_>>(),
            [
                palette::mark_pattern(Mark::Shared).bits(),
                palette::mark_pattern(Mark::None).bits()
            ]
        );
        assert_eq!(pattern_of(lid.tag), 0, "the lid is plain");
    }
}

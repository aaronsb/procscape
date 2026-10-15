//! Labels (SPEC §8, §14): a process's name over its lid, `family ×N` over each hull, each
//! terminal's ports or count over its end-piece (ADR-303), and each stratum's name at the
//! corner of the strata frame (ADR-308).
//!
//! Labels are drawn in screen space with egui each frame. A process label fades out between
//! 90 and 140 units from the camera; a tower inside a hull shows its label only within 45,
//! since the hull's label names it. Hull labels reach farther, and stratum labels never fade,
//! though one the floor hides from above, or too wide for the view, is not drawn. A terminal
//! is labelled within 45 of the camera, and every terminal of the selected process at any
//! distance. The selected tower's label is always drawn in full and placed first, then its
//! terminals'. Otherwise process and hull labels are placed before terminal labels, and the
//! strata frame's after every other, so the frame never displaces a label; among each, nearer
//! labels win: a label that would overlap one already placed is skipped, and the same text is
//! drawn at most once per 120 pixels.
//!
//! Text is laid out without a color, so egui's layout cache keeps each galley across frames
//! while the fade changes; the color and fade are applied when painting.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

use bevy::{camera::CameraUpdateSystems, prelude::*, transform::TransformSystems};
use bevy_egui::{EguiContexts, EguiPostUpdateSet, EguiPrimaryContextPass, egui};

use crate::{
    camera::OrbitCamera,
    hulls::HullLabels,
    palette,
    scene::FloorBounds,
    select::Selected,
    strata::{self, HeldHorizon},
    terminals::TerminalLabels,
    towers::{Extent, Tower},
};

/// Process labels fade between these distances.
const TOWER_FADE: (f32, f32) = (90.0, 140.0);
/// Towers inside a hull show their own labels only this close.
const MEMBER_REACH: f32 = 45.0;
/// Hull labels fade between these distances.
const HULL_FADE: (f32, f32) = (250.0, 400.0);
/// Terminals are labelled this close.
const TERMINAL_REACH: f32 = 45.0;
/// The same text is drawn at most once within this many pixels.
const REPEAT_PX: f32 = 120.0;
/// Space kept clear around each label.
const MARGIN_PX: f32 = 2.0;
/// Anchors this far outside the view are still considered, since a label is wider than its
/// anchor; anything farther cannot reach the screen.
const CULL_PX: f32 = 200.0;
/// Height of a label's anchor over the lid.
const LIFT: f32 = 0.6;
const TOWER_FONT: f32 = 12.0;
const HULL_FONT: f32 = 14.0;
const TERMINAL_FONT: f32 = 11.0;
const STRATUM_FONT: f32 = 14.0;
/// Space a stratum's label keeps from every edge of the view.
const STRATUM_EDGE_PX: f32 = 12.0;

/// Draws the labels every frame.
pub struct LabelPlugin;

impl Plugin for LabelPlugin {
    fn build(&self, app: &mut App) {
        // Labels project the camera and towers as they will be drawn this frame, not as
        // they stood last frame, so they never trail an orbit or a glide.
        app.configure_sets(
            PostUpdate,
            EguiPostUpdateSet::EndPass
                .after(TransformSystems::Propagate)
                .after(CameraUpdateSystems),
        )
        .add_systems(EguiPrimaryContextPass, draw);
    }
}

/// Which labels are placed first, in order: the selected tower's, its terminals', every
/// other process and hull label, every other terminal's, then the strata frame's, so the
/// frame never displaces a label of the scene's objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    SelectedTower,
    SelectedTerminals,
    Landscape,
    Terminals,
    Frame,
}

/// When a label is placed: by its tier, then nearest first.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Depth {
    tier: Tier,
    distance: f32,
}

impl Depth {
    fn order(self, other: Self) -> std::cmp::Ordering {
        self.tier
            .cmp(&other.tier)
            .then(self.distance.total_cmp(&other.distance))
    }
}

/// A label placed on screen: its rect, its anchor (bottom centre), when it is placed, and a
/// hash of its text for the repeat rule.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slot {
    rect: Rect,
    at: Vec2,
    depth: Depth,
    text: u64,
}

impl Slot {
    fn new(at: Vec2, size: Vec2, depth: Depth, text: u64) -> Self {
        Self {
            rect: Rect::from_corners(
                at - Vec2::new(size.x * 0.5, size.y) - MARGIN_PX,
                at + Vec2::new(size.x * 0.5, 0.0) + MARGIN_PX,
            ),
            at,
            depth,
            text,
        }
    }
}

/// Which slots to draw, in [`Depth`] order: each one that overlaps no label already placed
/// and repeats no placed text within [`REPEAT_PX`]. `order` and `placed` are reused buffers.
fn place(slots: &[Slot], order: &mut Vec<usize>, placed: &mut Vec<usize>) {
    order.clear();
    order.extend(0..slots.len());
    order.sort_by(|&a, &b| slots[a].depth.order(slots[b].depth));
    placed.clear();
    for &i in order.iter() {
        let c = &slots[i];
        let clear = placed.iter().all(|&j| {
            let p = &slots[j];
            c.rect.intersect(p.rect).is_empty()
                && (c.text != p.text || c.at.distance(p.at) >= REPEAT_PX)
        });
        if clear {
            placed.push(i);
        }
    }
}

/// Opacity at `distance` for a fade between `near` and `far`.
fn fade(distance: f32, (near, far): (f32, f32)) -> f32 {
    ((far - distance) / (far - near)).clamp(0.0, 1.0)
}

/// A tower label's placement depth and opacity at `distance`, or `None` when it is not
/// drawn. The selected tower's label is drawn in full and placed before every other.
fn tower_label(distance: f32, selected: bool, hulled: bool) -> Option<(Depth, f32)> {
    if selected {
        let depth = Depth {
            tier: Tier::SelectedTower,
            distance,
        };
        return Some((depth, 1.0));
    }
    let alpha = fade(distance, TOWER_FADE);
    let depth = Depth {
        tier: Tier::Landscape,
        distance,
    };
    (alpha > 0.0 && (distance < MEMBER_REACH || !hulled)).then_some((depth, alpha))
}

/// A terminal label's placement depth at `distance`, or `None` when it is not drawn: the
/// selected process's are placed right after its tower's label, at any distance; others
/// within [`TERMINAL_REACH`], after every process and hull label.
fn terminal_label(distance: f32, selected: bool) -> Option<Depth> {
    if selected {
        return Some(Depth {
            tier: Tier::SelectedTerminals,
            distance,
        });
    }
    (distance < TERMINAL_REACH).then_some(Depth {
        tier: Tier::Terminals,
        distance,
    })
}

/// Where a stratum label's anchor, its bottom centre, may stand for a label of `size` to
/// read whole inside `viewport` with [`STRATUM_EDGE_PX`] to spare on every side; `None` when
/// the viewport is too small for it.
fn stratum_sight(viewport: Rect, size: Vec2) -> Option<Rect> {
    let min = viewport.min + Vec2::new(size.x * 0.5, size.y) + STRATUM_EDGE_PX;
    let max = viewport.max - Vec2::new(size.x * 0.5, 0.0) - STRATUM_EDGE_PX;
    min.cmple(max).all().then_some(Rect { min, max })
}

fn text_hash(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

fn color32(color: Color, alpha: f32) -> egui::Color32 {
    let [r, g, b, _] = color.to_srgba().to_u8_array();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    egui::Color32::from_rgba_unmultiplied(r, g, b, (alpha * 255.0) as u8)
}

/// A label that passed the distance and view checks this frame.
struct Item {
    galley: Arc<egui::Galley>,
    color: Color,
    alpha: f32,
}

/// Buffers reused from frame to frame.
#[derive(Default)]
struct Scratch {
    items: Vec<Item>,
    slots: Vec<Slot>,
    order: Vec<usize>,
    placed: Vec<usize>,
}

#[allow(clippy::too_many_arguments)]
fn draw(
    mut contexts: EguiContexts,
    cameras: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    towers: Query<(&Tower, &Extent, &Name, &GlobalTransform)>,
    hulls: Res<HullLabels>,
    terminals: Res<TerminalLabels>,
    selected: Res<Selected>,
    bounds: Res<FloorBounds>,
    horizon: Res<HeldHorizon>,
    frame_labels: Local<strata::Labels>,
    mut scratch: Local<Scratch>,
) -> Result {
    let Ok((camera, view)) = cameras.single() else {
        return Ok(());
    };
    let Some(viewport) = camera.logical_viewport_rect() else {
        return Ok(());
    };
    let reach = viewport.inflate(CULL_PX);
    let eye = view.translation();
    let ctx = contexts.ctx_mut()?;
    // egui's points are logical pixels divided by its zoom factor.
    let zoom = ctx.zoom_factor();
    let Scratch {
        items,
        slots,
        order,
        placed,
    } = &mut *scratch;
    items.clear();
    slots.clear();

    let layout = |text: &str, font: f32| {
        let galley = ctx.fonts_mut(|f| {
            f.layout_no_wrap(
                text.to_owned(),
                egui::FontId::proportional(font),
                egui::Color32::PLACEHOLDER,
            )
        });
        let size = Vec2::new(galley.size().x, galley.size().y) * zoom;
        (galley, size)
    };
    // `depth` orders placement.
    let mut consider =
        |text: &str, anchor: Vec3, depth: Depth, color: Color, alpha: f32, font: f32| {
            let Ok(at) = camera.world_to_viewport(view, anchor) else {
                return;
            };
            if !reach.contains(at) {
                return;
            }
            let (galley, size) = layout(text, font);
            let slot = Slot::new(at, size, depth, text_hash(text));
            if slot.rect.intersect(viewport).is_empty() {
                return;
            }
            slots.push(slot);
            items.push(Item {
                galley,
                color,
                alpha,
            });
        };
    for (tower, size, name, at) in &towers {
        let anchor = at.translation() + Vec3::Y * (size.height + LIFT);
        let chosen = selected.0.is_some_and(|s| s.id == tower.id);
        let hulled = hulls.hulled.contains(&tower.id);
        if let Some((depth, alpha)) = tower_label(eye.distance(anchor), chosen, hulled) {
            consider(
                name.as_str(),
                anchor,
                depth,
                palette::CATEGORIES[tower.category],
                alpha,
                TOWER_FONT,
            );
        }
    }
    for (text, anchor, category) in &hulls.labels {
        let alpha = fade(eye.distance(*anchor), HULL_FADE);
        if alpha > 0.0 {
            let anchor = *anchor + Vec3::Y * LIFT;
            let depth = Depth {
                tier: Tier::Landscape,
                distance: eye.distance(anchor),
            };
            let color = palette::CATEGORIES[*category];
            consider(text, anchor, depth, color, alpha, HULL_FONT);
        }
    }

    for l in &terminals.0 {
        let chosen = selected.0.is_some_and(|s| s.id == l.id);
        if let Some(depth) = terminal_label(eye.distance(l.anchor), chosen) {
            let color = palette::CATEGORIES[l.category];
            consider(&l.text, l.anchor, depth, color, 1.0, TERMINAL_FONT);
        }
    }
    let project = |p: Vec3| camera.world_to_viewport(view, p).ok();
    let sight = |text: &str| stratum_sight(viewport, layout(text, STRATUM_FONT).1);
    for (text, anchor) in frame_labels.placed(&bounds, horizon.0, eye, project, sight) {
        let anchor = anchor + Vec3::Y * LIFT;
        let depth = Depth {
            tier: Tier::Frame,
            distance: eye.distance(anchor),
        };
        consider(text, anchor, depth, palette::STEEL, 1.0, STRATUM_FONT);
    }

    place(slots, order, placed);
    paint(
        &ctx.layer_painter(egui::LayerId::background()),
        zoom,
        placed.iter().map(|&i| (&slots[i], &items[i])),
    );
    Ok(())
}

/// Paints placed labels, each with its anchor at its bottom centre.
fn paint<'a>(
    painter: &egui::Painter,
    zoom: f32,
    labels: impl Iterator<Item = (&'a Slot, &'a Item)>,
) {
    for (slot, item) in labels {
        let size = item.galley.size();
        let top_left = egui::pos2(slot.at.x / zoom - size.x * 0.5, slot.at.y / zoom - size.y);
        // A soft shadow keeps light text readable over light towers.
        painter.galley_with_override_text_color(
            top_left + egui::vec2(1.0, 1.0),
            item.galley.clone(),
            color32(palette::BACKGROUND, item.alpha * 0.8),
        );
        painter.galley(
            top_left,
            item.galley.clone(),
            color32(item.color, item.alpha),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(text: &str, x: f32, distance: f32) -> Slot {
        tiered(text, x, Tier::Landscape, distance)
    }

    fn tiered(text: &str, x: f32, tier: Tier, distance: f32) -> Slot {
        Slot::new(
            Vec2::new(x, 100.0),
            Vec2::new(40.0, 14.0),
            Depth { tier, distance },
            text_hash(text),
        )
    }

    fn placed(slots: &[Slot]) -> Vec<usize> {
        let (mut order, mut placed) = (Vec::new(), Vec::new());
        place(slots, &mut order, &mut placed);
        placed
    }

    #[test]
    fn should_keep_the_nearer_of_two_overlapping_labels() {
        assert_eq!(
            placed(&[slot("far", 10.0, 80.0), slot("near", 30.0, 20.0)]),
            [1]
        );
    }

    #[test]
    fn should_draw_a_tower_label_a_nearer_stratum_label_overlaps() {
        let text = "machine · cores, memory, device nodes · not yet drawn";
        let stratum = tiered(text, 20.0, Tier::Frame, 5.0);
        let tower = slot("zsh", 30.0, 80.0);
        let terminal = tiered(":443", 400.0, Tier::Terminals, 90.0);
        assert_eq!(
            placed(&[stratum, tower, terminal]),
            [1, 2],
            "the frame gives way"
        );
        let clear = tiered(text, 700.0, Tier::Frame, 5.0);
        assert_eq!(
            placed(&[clear, tower, terminal]),
            [1, 2, 0],
            "and is drawn last"
        );
    }

    #[test]
    fn should_stand_a_stratum_label_whole_inside_the_view_or_not_at_all() {
        let view = Rect::new(0.0, 0.0, 1600.0, 900.0);
        let label = Vec2::new(400.0, 17.0);
        let edge = STRATUM_EDGE_PX;
        assert_eq!(
            stratum_sight(view, label),
            Some(Rect::new(
                200.0 + edge,
                17.0 + edge,
                1400.0 - edge,
                900.0 - edge
            ))
        );
        // At twice the zoom the label is twice the size, and stands further in.
        assert_eq!(
            stratum_sight(view, label * 2.0),
            Some(Rect::new(
                400.0 + edge,
                34.0 + edge,
                1200.0 - edge,
                900.0 - edge
            ))
        );
        // A view narrower than the label, or too short for it, has no room for it.
        assert_eq!(
            stratum_sight(Rect::new(0.0, 0.0, 410.0, 900.0), label),
            None
        );
        assert_eq!(
            stratum_sight(Rect::new(0.0, 0.0, 1600.0, 30.0), label),
            None
        );
    }

    #[test]
    fn should_draw_the_same_text_once_per_repeat_distance() {
        let s = [
            slot("kworker", 0.0, 10.0),
            slot("kworker", 60.0, 11.0),
            slot("kworker", 200.0, 12.0),
            slot("zsh", 60.0 + 50.0, 13.0),
        ];
        assert_eq!(placed(&s), [0, 2, 3]);
    }

    #[test]
    fn should_fade_between_its_distances() {
        assert!((fade(80.0, TOWER_FADE) - 1.0).abs() < 1e-6);
        assert!((fade(115.0, TOWER_FADE) - 0.5).abs() < 1e-6);
        assert!(fade(150.0, TOWER_FADE).abs() < 1e-6);
    }

    #[test]
    fn should_label_terminals_within_reach_after_others_and_the_selected_ones_anywhere() {
        assert_eq!(
            terminal_label(44.0, false),
            Some(Depth {
                tier: Tier::Terminals,
                distance: 44.0
            })
        );
        assert_eq!(terminal_label(46.0, false), None);
        assert_eq!(
            terminal_label(500.0, true),
            Some(Depth {
                tier: Tier::SelectedTerminals,
                distance: 500.0
            }),
            "the selected process's, anywhere"
        );
    }

    #[test]
    fn should_draw_the_selected_label_in_full_first_at_any_distance() {
        assert_eq!(
            tower_label(1_000.0, true, true),
            Some((
                Depth {
                    tier: Tier::SelectedTower,
                    distance: 1_000.0
                },
                1.0
            ))
        );
        assert_eq!(tower_label(1_000.0, false, false), None);
        assert_eq!(tower_label(60.0, false, true), None, "a hull names it");
        assert_eq!(
            tower_label(60.0, false, false),
            Some((
                Depth {
                    tier: Tier::Landscape,
                    distance: 60.0
                },
                1.0
            ))
        );
    }

    #[test]
    fn should_place_by_tier_before_distance() {
        // Four overlapping labels: the far selected tower's wins, then its terminal's, then
        // the landscape's, then another terminal's, however near.
        let s = [
            tiered("terminal", 0.0, Tier::Terminals, 1.0),
            tiered("process", 2.0, Tier::Landscape, 30.0),
            tiered("selected terminal", 4.0, Tier::SelectedTerminals, 900.0),
            tiered("selected", 6.0, Tier::SelectedTower, 1_000.0),
        ];
        let (mut order, mut placed) = (Vec::new(), Vec::new());
        place(&s, &mut order, &mut placed);
        assert_eq!(order, [3, 2, 1, 0]);
        assert_eq!(placed, [3], "they overlap, so only the first stands");
    }
}

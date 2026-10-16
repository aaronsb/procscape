//! Labels (SPEC §8, §14): a process's name over its lid, `family ×N` over each hull, each
//! terminal's ports or count over its end-piece (ADR-303), each beam's `off host ×N` over its
//! collar (ADR-304 decision 10), each disk's and filesystem's name on the storage stratum
//! and the selected process's file counts there (ADR-305 §10), each piece of firmware's over
//! its tablet on bedrock (ADR-305 §11), each endpoint's protocol, address and port over it in
//! the sky (ADR-305 §4), and each stratum's name at the corner of the strata frame (ADR-308).
//!
//! Labels are drawn in screen space with egui each frame. A process label fades out between 90
//! and 140 units from the camera; a tower inside a hull shows its label only within 45, since
//! the hull's label names it. Hull labels reach farther, and stratum labels never fade, though
//! one the floor hides from above, or too wide for the view, is not drawn. A terminal or a
//! collar is labelled within 45 of the camera, and every terminal and the collar of the
//! selected process at any distance; an endpoint within 45, in steel, and the selected one at
//! any distance. A piece of firmware is labelled as a tower is, fading between 90 and 140, the
//! selected piece at any distance, and never where the floor hides it from above. The selected
//! tower's label is always drawn in full and placed first, then its terminals' and its
//! collar's. Otherwise process and hull labels are placed before terminal and collar labels,
//! and the strata frame's after every other, so the frame never displaces a label; among each,
//! nearer labels win: a label that would overlap one already placed is skipped, and the same
//! text is drawn at most once per 120 pixels. The inspector's panel is placed before every
//! label and no label is drawn over it, the selected tower's included (ADR-309).
//!
//! Text is laid out without a color, so egui's layout cache keeps each galley across frames
//! while the fade changes; the color and fade are applied when painting.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

use bevy::{camera::CameraUpdateSystems, prelude::*, transform::TransformSystems};
use bevy_egui::{EguiContexts, EguiPostUpdateSet, EguiPrimaryContextPass, egui};
use procscape_protocol::ProcessId;

use crate::{
    beams::{DrawnBeam, DrawnBeams},
    camera::OrbitCamera,
    firmware::{DrawnFirmware, DrawnPiece, SelectedFirmware},
    hulls::HullLabels,
    inspector::{InspectorPass, Reserved},
    palette,
    scene::FloorBounds,
    select::{Selected, SelectedSky, SkyPick},
    sky::{DrawnSky, SkyScale},
    storage::StorageLabels,
    strata::{self, HeldHorizon},
    terminals::{DrawnTerminal, DrawnTerminals},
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
/// Height of a terminal label's anchor over its end-piece.
const TERMINAL_LIFT: f32 = 0.3;
/// Storage objects' labels fade between these distances.
const STORAGE_FADE: (f32, f32) = (120.0, 200.0);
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
        app.init_resource::<DrawnSky>()
            .init_resource::<SelectedSky>()
            .configure_sets(
                PostUpdate,
                EguiPostUpdateSet::EndPass
                    .after(TransformSystems::Propagate)
                    .after(CameraUpdateSystems),
            )
            .add_systems(EguiPrimaryContextPass, draw.after(InspectorPass));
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

/// Which slots to draw, in [`Depth`] order: each one clear of the `reserved` rectangles, which
/// the inspector's panels hold, that overlaps no label already placed and repeats no placed
/// text within [`REPEAT_PX`]. `order` and `placed` are reused buffers.
fn place(slots: &[Slot], reserved: &[Rect], order: &mut Vec<usize>, placed: &mut Vec<usize>) {
    order.clear();
    order.extend(0..slots.len());
    order.sort_by(|&a, &b| slots[a].depth.order(slots[b].depth));
    placed.clear();
    for &i in order.iter() {
        let c = &slots[i];
        if reserved.iter().any(|r| !c.rect.intersect(*r).is_empty()) {
            continue;
        }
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

/// A piece of firmware's label's placement depth and opacity at `distance`, or `None` when
/// it is not drawn: the selected piece's in full right after the selected tower's, others
/// fading as a tower's do among the process and hull labels.
fn firmware_label(distance: f32, selected: bool) -> Option<(Depth, f32)> {
    if selected {
        let depth = Depth {
            tier: Tier::SelectedTerminals,
            distance,
        };
        return Some((depth, 1.0));
    }
    tower_label(distance, false, false)
}

/// Every piece of firmware's label seen from `eye`: its text, its anchor over the piece's top,
/// its placement depth and its opacity. A piece the floor hides from above has none.
fn firmware_labels<'a>(
    pieces: &'a [DrawnPiece],
    selected: SelectedFirmware,
    eye: Vec3,
    bounds: &FloorBounds,
) -> impl Iterator<Item = (&'a str, Vec3, Depth, f32)> {
    let (centre, half) = bounds.floor();
    pieces.iter().filter_map(move |piece| {
        let anchor = piece.top() + Vec3::Y * TERMINAL_LIFT;
        if strata::hidden_by_floor(eye, anchor, centre, half) {
            return None;
        }
        let chosen = selected.0 == Some(piece.piece);
        let (depth, alpha) = firmware_label(eye.distance(anchor), chosen)?;
        Some((piece.text.as_str(), anchor, depth, alpha))
    })
}

/// A terminal's or a collar's label: its anchor, `top` lifted by [`TERMINAL_LIFT`], and its
/// placement depth seen from `eye`, or `None` when it is not drawn: the selected process's are
/// placed right after its tower's label, at any distance; others within [`TERMINAL_REACH`],
/// after every process and hull label.
fn terminal_label(top: Vec3, eye: Vec3, selected: bool) -> Option<(Vec3, Depth)> {
    let anchor = top + Vec3::Y * TERMINAL_LIFT;
    let distance = eye.distance(anchor);
    let tier = if selected {
        Tier::SelectedTerminals
    } else if distance < TERMINAL_REACH {
        Tier::Terminals
    } else {
        return None;
    };
    Some((anchor, Depth { tier, distance }))
}

/// Every terminal's and collar's label, labelled alike: its process, the top of its
/// end-piece or collar, its text and its category.
fn parts<'a>(
    terminals: &'a [DrawnTerminal],
    beams: &'a [DrawnBeam],
) -> impl Iterator<Item = (ProcessId, Vec3, &'a str, usize)> {
    let terminals = terminals
        .iter()
        .map(|t| (t.id, t.top(), &*t.text, t.category));
    terminals.chain(beams.iter().map(|b| (b.id, b.top(), &*b.text, b.category)))
}

/// The storage stratum's labels seen from `eye`: the selected process's file counts, placed
/// with its terminals' labels at any distance, and each disk's and filesystem's name,
/// fading with distance among the landscape's labels.
fn storage_labels(
    storage: &StorageLabels,
    eye: Vec3,
) -> impl Iterator<Item = (&str, Vec3, Depth, Color, f32)> {
    let counts = storage.counts.iter().map(move |(text, anchor, category)| {
        let depth = Depth {
            tier: Tier::SelectedTerminals,
            distance: eye.distance(*anchor),
        };
        (
            text.as_str(),
            *anchor,
            depth,
            palette::CATEGORIES[*category],
            1.0,
        )
    });
    let objects = storage.objects.iter().filter_map(move |(text, anchor)| {
        let anchor = *anchor + Vec3::Y * TERMINAL_LIFT;
        let distance = eye.distance(anchor);
        let alpha = fade(distance, STORAGE_FADE);
        let depth = Depth {
            tier: Tier::Landscape,
            distance,
        };
        (alpha > 0.0).then_some((text.as_str(), anchor, depth, palette::CATEGORIES[1], alpha))
    });
    counts.chain(objects)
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

#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // one pass per label family
fn draw(
    mut contexts: EguiContexts,
    cameras: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    towers: Query<(&Tower, &Extent, &Name, &GlobalTransform)>,
    hulls: Res<HullLabels>,
    terminals: Res<DrawnTerminals>,
    beams: Res<DrawnBeams>,
    (sky, picked): (Res<DrawnSky>, Res<SelectedSky>),
    selected: Res<Selected>,
    (firmware, chosen_firmware): (Res<DrawnFirmware>, Res<SelectedFirmware>),
    reserved: Res<Reserved>,
    bounds: Res<FloorBounds>,
    (horizon, scale): (Res<HeldHorizon>, Res<SkyScale>),
    storage: Res<StorageLabels>,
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
            let color = palette::CATEGORIES[tower.category];
            consider(name.as_str(), anchor, depth, color, alpha, TOWER_FONT);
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
    for (id, top, text, category) in parts(&terminals.0, &beams.0) {
        let chosen = selected.0.is_some_and(|s| s.id == id);
        if let Some((anchor, depth)) = terminal_label(top, eye, chosen) {
            let color = palette::CATEGORIES[category];
            consider(text, anchor, depth, color, 1.0, TERMINAL_FONT);
        }
    }
    for (text, anchor, depth, color, alpha) in storage_labels(&storage, eye) {
        consider(text, anchor, depth, color, alpha, TERMINAL_FONT);
    }
    for e in &sky.endpoints {
        let chosen = picked.0 == Some(SkyPick::Endpoint(e.id));
        if let Some((anchor, depth)) = terminal_label(e.top(), eye, chosen) {
            consider(&e.text, anchor, depth, palette::STEEL, 1.0, TERMINAL_FONT);
        }
    }
    for (text, anchor, depth, alpha) in firmware_labels(&firmware.0, *chosen_firmware, eye, &bounds)
    {
        consider(text, anchor, depth, palette::STEEL, alpha, TERMINAL_FONT);
    }
    let project = |p: Vec3| camera.world_to_viewport(view, p).ok();
    let sight = |text: &str| stratum_sight(viewport, layout(text, STRATUM_FONT).1);
    for (text, anchor) in frame_labels.placed(
        &bounds,
        (horizon.0, scale.deck(horizon.0)),
        eye,
        project,
        sight,
    ) {
        let anchor = anchor + Vec3::Y * LIFT;
        let depth = Depth {
            tier: Tier::Frame,
            distance: eye.distance(anchor),
        };
        consider(text, anchor, depth, palette::STEEL, 1.0, STRATUM_FONT);
    }

    place(slots, &reserved.0, order, placed);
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
mod tests;

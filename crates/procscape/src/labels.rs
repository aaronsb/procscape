//! Labels (SPEC §8, §14): a process's name over its lid, and `family ×N` over each hull.
//!
//! Labels are drawn in screen space with egui each frame. A process label fades out between
//! 90 and 140 units from the camera; a family member's label shows only within 45, since its
//! hull carries the family's label. Hull labels reach farther. Nearer labels win: a label that
//! would overlap one already placed is skipped, and the same text is drawn at most once per
//! 120 pixels.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};

use crate::{camera::OrbitCamera, hulls::HullLabels, palette, towers::Tower};

/// Process labels fade between these distances.
const TOWER_FADE: (f32, f32) = (90.0, 140.0);
/// Family members show their own labels only this close.
const MEMBER_REACH: f32 = 45.0;
/// Hull labels fade between these distances.
const HULL_FADE: (f32, f32) = (250.0, 400.0);
/// The same text is drawn at most once within this many pixels.
const REPEAT_PX: f32 = 120.0;
/// Space kept clear around each label.
const MARGIN_PX: f32 = 2.0;
/// Height of a label's anchor over the lid.
const LIFT: f32 = 0.6;
const TOWER_FONT: f32 = 12.0;
const HULL_FONT: f32 = 14.0;

/// Draws the labels every frame.
pub struct LabelPlugin;

impl Plugin for LabelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(EguiPrimaryContextPass, draw);
    }
}

/// A label that may be drawn: its text, where its bottom centre falls on screen, its size
/// in pixels, and its distance from the camera.
#[derive(Clone, Debug, PartialEq)]
struct Candidate {
    text: String,
    at: Vec2,
    size: Vec2,
    depth: f32,
}

impl Candidate {
    fn rect(&self) -> Rect {
        Rect::from_corners(
            self.at - Vec2::new(self.size.x * 0.5, self.size.y) - MARGIN_PX,
            self.at + Vec2::new(self.size.x * 0.5, 0.0) + MARGIN_PX,
        )
    }
}

/// Which candidates to draw, nearest first: each one that overlaps no label already placed
/// and repeats no placed text within [`REPEAT_PX`].
fn place(candidates: &[Candidate]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    order.sort_by(|&a, &b| candidates[a].depth.total_cmp(&candidates[b].depth));
    let mut placed: Vec<usize> = Vec::new();
    for i in order {
        let c = &candidates[i];
        let clear = placed.iter().all(|&j| {
            let p = &candidates[j];
            c.rect().intersect(p.rect()).is_empty()
                && (c.text != p.text || c.at.distance(p.at) >= REPEAT_PX)
        });
        if clear {
            placed.push(i);
        }
    }
    placed
}

/// Opacity at `distance` for a fade between `near` and `far`.
fn fade(distance: f32, (near, far): (f32, f32)) -> f32 {
    ((far - distance) / (far - near)).clamp(0.0, 1.0)
}

fn color32(color: Color, alpha: f32) -> egui::Color32 {
    let [r, g, b, _] = color.to_srgba().to_u8_array();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    egui::Color32::from_rgba_unmultiplied(r, g, b, (alpha * 255.0) as u8)
}

/// One label to lay out: text, world anchor, category, opacity and font size.
struct Wanted {
    text: String,
    anchor: Vec3,
    category: usize,
    alpha: f32,
    font: f32,
}

fn draw(
    mut contexts: EguiContexts,
    cameras: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    towers: Query<(&Tower, &Name, &GlobalTransform)>,
    hulls: Res<HullLabels>,
) -> Result {
    let Ok((camera, view)) = cameras.single() else {
        return Ok(());
    };
    let eye = view.translation();
    let mut wanted = Vec::new();
    for (tower, name, at) in &towers {
        let anchor = at.translation() + Vec3::Y * (tower.height + LIFT);
        let distance = eye.distance(anchor);
        let member = hulls.members.contains(&tower.id);
        let alpha = fade(distance, TOWER_FADE);
        if alpha > 0.0 && (!member || distance < MEMBER_REACH) {
            wanted.push(Wanted {
                text: name.as_str().to_owned(),
                anchor,
                category: tower.category,
                alpha,
                font: TOWER_FONT,
            });
        }
    }
    for (text, anchor, category) in &hulls.labels {
        let alpha = fade(eye.distance(*anchor), HULL_FADE);
        if alpha > 0.0 {
            wanted.push(Wanted {
                text: text.clone(),
                anchor: *anchor + Vec3::Y * LIFT,
                category: *category,
                alpha,
                font: HULL_FONT,
            });
        }
    }

    let ctx = contexts.ctx_mut()?;
    let mut candidates = Vec::with_capacity(wanted.len());
    let mut galleys = Vec::with_capacity(wanted.len());
    for w in &wanted {
        let Ok(at) = camera.world_to_viewport(view, w.anchor) else {
            continue;
        };
        let galley = ctx.fonts_mut(|f| {
            f.layout_no_wrap(
                w.text.clone(),
                egui::FontId::proportional(w.font),
                color32(palette::CATEGORIES[w.category], w.alpha),
            )
        });
        candidates.push(Candidate {
            text: w.text.clone(),
            at,
            size: Vec2::new(galley.size().x, galley.size().y),
            depth: eye.distance(w.anchor),
        });
        galleys.push((galley, w.alpha));
    }
    let painter = ctx.layer_painter(egui::LayerId::background());
    for i in place(&candidates) {
        let c = &candidates[i];
        let (galley, alpha) = &galleys[i];
        let top_left = egui::pos2(c.at.x - c.size.x * 0.5, c.at.y - c.size.y);
        // A soft shadow keeps light text readable over light towers.
        painter.galley_with_override_text_color(
            top_left + egui::vec2(1.0, 1.0),
            galley.clone(),
            color32(palette::BACKGROUND, alpha * 0.8),
        );
        painter.galley(top_left, galley.clone(), egui::Color32::WHITE);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(text: &str, x: f32, depth: f32) -> Candidate {
        Candidate {
            text: text.into(),
            at: Vec2::new(x, 100.0),
            size: Vec2::new(40.0, 14.0),
            depth,
        }
    }

    #[test]
    fn should_keep_the_nearer_of_two_overlapping_labels() {
        let placed = place(&[candidate("far", 10.0, 80.0), candidate("near", 30.0, 20.0)]);
        assert_eq!(placed, [1]);
    }

    #[test]
    fn should_draw_the_same_text_once_per_repeat_distance() {
        let c = [
            candidate("kworker", 0.0, 10.0),
            candidate("kworker", 60.0, 11.0),
            candidate("kworker", 200.0, 12.0),
            candidate("zsh", 60.0 + 50.0, 13.0),
        ];
        assert_eq!(place(&c), [0, 2, 3]);
    }

    #[test]
    fn should_fade_between_its_distances() {
        assert!((fade(80.0, TOWER_FADE) - 1.0).abs() < 1e-6);
        assert!((fade(115.0, TOWER_FADE) - 0.5).abs() < 1e-6);
        assert!(fade(150.0, TOWER_FADE).abs() < 1e-6);
    }
}

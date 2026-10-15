//! Where an inspector's panel stands on screen and how its hairline runs (ADR-309), in
//! logical pixels with y down, as pure geometry.
//!
//! A floating panel stands [`GAP_PX`] beside its object's outline on screen, on the side
//! with the most room for it, and keeps that side while the side still passes the test that
//! chose it, so orbiting moves the panel with its object without flipping it from side to
//! side. It stays
//! [`EDGE_PX`] inside the window and off its object, or where the object fills the view, off
//! its anchor. A docked panel stands at the window's top right. An
//! anchor off the window, or behind the camera, is replaced by the point on the window's edge
//! toward it, where the hairline ends in an arrowhead.

use bevy::math::{Rect, Vec2};

/// How far a floating panel stands from its anchor.
pub const GAP_PX: f32 = 40.0;
/// Space a panel keeps from every edge of the window.
pub const EDGE_PX: f32 = 12.0;
/// Space a panel keeps clear around its own anchor.
pub const CLEAR_PX: f32 = 8.0;
/// The hairline's short tail out of the anchor, before it turns toward the panel.
pub const TAIL_PX: f32 = 10.0;

/// A side of its anchor a floating panel stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// To the right, its header level with the anchor.
    Right,
    /// To the left, its header level with the anchor.
    Left,
    /// Below, centred under the anchor.
    Below,
    /// Above, centred over the anchor.
    Above,
}

impl Side {
    const ALL: [Self; 4] = [Self::Right, Self::Left, Self::Below, Self::Above];
}

/// Where an anchor stands on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sight {
    /// In the window, here.
    In(Vec2),
    /// Out of the window or behind the camera: the point on the window's edge toward it, and
    /// the direction it lies in.
    Out { at: Vec2, toward: Vec2 },
}

impl Sight {
    /// Where the panel stands beside and its hairline ends.
    #[must_use]
    pub fn point(self) -> Vec2 {
        match self {
            Self::In(at) | Self::Out { at, .. } => at,
        }
    }

    /// The same sight with its point scaled, as from logical pixels to egui's points.
    #[must_use]
    pub fn scaled(self, k: f32) -> Self {
        match self {
            Self::In(at) => Self::In(at * k),
            Self::Out { at, toward } => Self::Out { at: at * k, toward },
        }
    }
}

/// Where an anchor stands in `view`: `projected`, its point on screen when it lies in front of
/// the camera; `direction`, the screen direction it lies in, used when it does not.
#[must_use]
pub fn sight(projected: Option<Vec2>, direction: Vec2, view: Rect) -> Sight {
    if let Some(at) = projected.filter(|p| view.contains(*p)) {
        return Sight::In(at);
    }
    let centre = view.center();
    let toward = projected
        .map_or(direction, |p| p - centre)
        .try_normalize()
        .unwrap_or(Vec2::Y);
    let half = view.half_size() - EDGE_PX;
    let reach = |h: f32, d: f32| {
        if d.abs() > f32::EPSILON {
            h / d.abs()
        } else {
            f32::INFINITY
        }
    };
    let t = reach(half.x, toward.x).min(reach(half.y, toward.y));
    Sight::Out {
        at: centre + toward * t,
        toward,
    }
}

/// What a floating panel stands beside: the point its hairline ends on, and the object's
/// outline on screen around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Where the hairline ends.
    pub anchor: Vec2,
    /// The object's outline on screen: the bounds of its box as projected.
    pub object: Rect,
}

/// A panel of `size` on side `on` of `spot`, [`GAP_PX`] off the object's outline: beside it,
/// its header `land` below its top and level with the anchor; above or below it, centred on
/// the anchor.
#[must_use]
pub fn beside(spot: Spot, size: Vec2, on: Side, land: f32) -> Rect {
    let (a, o) = (spot.anchor, spot.object);
    let min = match on {
        Side::Right => Vec2::new(o.max.x + GAP_PX, a.y - land),
        Side::Left => Vec2::new(o.min.x - GAP_PX - size.x, a.y - land),
        Side::Below => Vec2::new(a.x - size.x * 0.5, o.max.y + GAP_PX),
        Side::Above => Vec2::new(a.x - size.x * 0.5, o.min.y - GAP_PX - size.y),
    };
    Rect::from_corners(min, min + size)
}

/// `rect` moved the least way to lie inside `inner`; one larger than `inner` keeps its top
/// left corner in it.
#[must_use]
pub fn inside(rect: Rect, inner: Rect) -> Rect {
    let size = rect.size();
    let min = rect.min.min(inner.max - size).max(inner.min);
    Rect::from_corners(min, min + size)
}

/// How much room side `on` of the object leaves in `inner` past what a panel of `size` needs.
fn room(object: Rect, size: Vec2, inner: Rect, on: Side) -> f32 {
    match on {
        Side::Right => inner.max.x - object.max.x - GAP_PX - size.x,
        Side::Left => object.min.x - inner.min.x - GAP_PX - size.x,
        Side::Below => inner.max.y - object.max.y - GAP_PX - size.y,
        Side::Above => object.min.y - inner.min.y - GAP_PX - size.y,
    }
}

/// Where a floating panel of `size` stands for `spot` in `view`, and on which side. A side
/// must keep the panel off the object; where no side does, as when the object fills the
/// view, off the anchor; where none does even that, any side will do. Of the sides that
/// pass, one that also keeps off every panel already placed, `others`, is preferred. `held`,
/// the side it stood on last, is kept while it passes those same tests, so a close object
/// nudged a few pixels does not swing the panel across it; otherwise the side with the most
/// room that passes is taken. Always inside the window.
#[must_use]
pub fn place(
    spot: Spot,
    size: Vec2,
    view: Rect,
    land: f32,
    held: Option<Side>,
    others: &[Rect],
) -> (Rect, Side) {
    let inner = view.inflate(-EDGE_PX);
    let at = |side: Side| inside(beside(spot, size, side, land), inner);
    let clear = |rect: Rect, of: Rect| rect.intersect(of.inflate(CLEAR_PX)).is_empty();
    let anchor = Rect::from_center_size(spot.anchor, Vec2::ZERO);
    // What a side must keep off: the object if any side can, else the anchor if any can.
    let keep = [spot.object, anchor]
        .into_iter()
        .find(|&keep| Side::ALL.into_iter().any(|side| clear(at(side), keep)));
    let passes = |side: Side| keep.is_none_or(|keep| clear(at(side), keep));
    let apart = |side: Side| passes(side) && others.iter().all(|&o| clear(at(side), o));
    let mut sides = Side::ALL;
    let space = |side: &Side| room(spot.object, size, inner, *side);
    sides.sort_by(|a, b| space(b).total_cmp(&space(a)));
    let held_passes = |test: &dyn Fn(Side) -> bool| held.filter(|&side| test(side));
    let chosen = held_passes(&apart)
        .or_else(|| sides.into_iter().find(|&side| apart(side)))
        .or_else(|| held_passes(&passes))
        .or_else(|| sides.into_iter().find(|&side| passes(side)))
        .unwrap_or(sides[0]);
    (at(chosen), chosen)
}

/// Where docked panels of `sizes` stand in `view`, in one column at its top right in their
/// order, as the details panel stood before it floated, [`EDGE_PX`] apart; and the most height
/// each may take, its contents scrolling past it. Every panel but the last takes at most an
/// even share of the window, and the last whatever is left below those above it, so the
/// column never runs past the window's bottom.
#[must_use]
pub fn dock_column(sizes: &[Vec2], view: Rect) -> Vec<(Rect, f32)> {
    #[allow(clippy::cast_precision_loss)]
    let n = sizes.len() as f32;
    let share = (view.height() - (n + 1.0) * EDGE_PX) / n.max(1.0);
    let mut top = view.min.y + EDGE_PX;
    let mut column = Vec::with_capacity(sizes.len());
    for (i, &size) in sizes.iter().enumerate() {
        let left = view.max.y - EDGE_PX - top;
        let tallest = if i + 1 < sizes.len() {
            left.min(share)
        } else {
            left
        };
        let min = Vec2::new(view.max.x - EDGE_PX - size.x, top);
        let rect = Rect::from_corners(min, min + Vec2::new(size.x, size.y.min(tallest)));
        column.push((rect, tallest));
        top = rect.max.y + EDGE_PX;
    }
    column
}

/// Where the hairline meets `rect`. When the anchor lies beside it, on its side toward the
/// anchor and level with it, but no higher than its header line, `land` below its top, and no
/// higher from its bottom; otherwise on its top or bottom edge, over or under the anchor.
#[must_use]
pub fn landing(rect: Rect, anchor: Vec2, land: f32) -> Vec2 {
    let header = rect.min.y + land;
    let level = anchor.y.min(rect.max.y - land).max(header.min(rect.max.y));
    if anchor.x < rect.min.x {
        Vec2::new(rect.min.x, level)
    } else if anchor.x > rect.max.x {
        Vec2::new(rect.max.x, level)
    } else if anchor.y < rect.min.y {
        Vec2::new(anchor.x, rect.min.y)
    } else {
        Vec2::new(anchor.x, rect.max.y)
    }
}

/// The hairline from `anchor` to `landing`, #40's leader: a short level tail out of the
/// anchor, a run at 45°, or at 60° where 45° would overshoot, then a level landing into the
/// panel. Too steep for 60°, or with no room for the tail, it runs straight.
#[must_use]
pub fn leader(anchor: Vec2, landing: Vec2) -> [Vec2; 4] {
    let d = landing - anchor;
    let (across, rise) = (d.x.abs(), d.y.abs());
    let run = if rise <= across - TAIL_PX {
        rise
    } else {
        rise * 30_f32.to_radians().tan()
    };
    if run + TAIL_PX > across {
        return [anchor, anchor, landing, landing];
    }
    let sx = d.x.signum();
    let bend = anchor + Vec2::new(sx * TAIL_PX, 0.0);
    [anchor, bend, bend + Vec2::new(sx * run, d.y), landing]
}

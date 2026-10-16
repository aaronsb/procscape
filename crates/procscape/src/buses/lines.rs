//! The buses' centrelines as drawn, for picking a bus and for its inspector (ADR-309).
//!
//! Each routing pass leaves one [`BusLine`] per routed relation: the relation's key, its
//! corners as routed with how many buses each segment carries, and its centreline as swept,
//! corners rounded, with the band's half width at each point. A click picks the bus whose
//! centreline passes nearest the pointer's ray, within the band's half width and a few pixels
//! ([`hit`]); the panel's anchor is the point on that centreline the click was nearest.
//!
//! Buses of one group sharing a stretch as a trunk (ADR-301 decision 5) share one centreline
//! there, so the buses a trunk carries at a point are found from the geometry: every bus of
//! the group whose corners run through that point the same way, in plan, since one bus of a
//! trunk may hop a crossing that another runs under ([`carried`]).

use bevy::prelude::*;

use crate::{
    routes::{BusKey, Group, Relation, Routing},
    sweep,
};

/// How many pixels beside a band a click may land and still pick it, so a far bus a pixel
/// wide can be picked.
pub const PICK_PX: f32 = 5.0;
/// How near another bus's corners must pass a point for it to run in the same trunk there.
const SHARED: f32 = 0.01;
/// How far above or below a point another bus of its trunk may run there: a hop over a
/// crossing, which one bus of a trunk may take where another does not. Floors stand far
/// further apart.
const HOP: f32 = 1.0;

/// One routed bus, as picking and its panel read it.
#[derive(Clone, Debug, PartialEq)]
pub struct BusLine {
    /// The relation it draws.
    pub key: BusKey,
    /// Its strand's index in the routing pass that drew it.
    pub strand: usize,
    /// Whether the relation was inferred rather than confirmed (ADR-200's candidate).
    pub candidate: bool,
    /// Its kind and the category that colours it.
    pub group: Group,
    /// Its corners as routed, sharp.
    pub corners: Vec<Vec3>,
    /// How many buses each segment of `corners` carries: one, or a trunk's count.
    pub counts: Vec<u32>,
    /// The radius each corner is rounded with, or zero for the default.
    pub radii: Vec<f32>,
    /// Its centreline as swept, corners rounded.
    pub drawn: Vec<Vec3>,
    /// Half the band's width at each point of `drawn`.
    pub half_widths: Vec<f32>,
}

/// Every routed bus, rebuilt with each routing pass.
#[derive(Resource, Default, Debug, PartialEq)]
pub struct BusLines(pub Vec<BusLine>);

impl BusLines {
    /// The bus drawing the relation `key`, by its index.
    #[must_use]
    pub fn find(&self, key: BusKey) -> Option<usize> {
        self.0.iter().position(|l| l.key == key)
    }
}

/// The lines of `routing`'s strands, each keyed by the relation in `relations` it draws.
#[must_use]
pub fn build(routing: &Routing, relations: &[Relation]) -> Vec<BusLine> {
    routing
        .strands
        .iter()
        .enumerate()
        .filter_map(|(i, strand)| {
            let relation = relations.get(strand.relation)?;
            let samples = sweep::samples(&strand.points, &strand.counts, &strand.radii);
            Some(BusLine {
                key: BusKey::of(relation),
                strand: i,
                candidate: strand.candidate,
                group: strand.group,
                corners: strand.points.clone(),
                counts: strand.counts.clone(),
                radii: strand.radii.clone(),
                drawn: samples.iter().map(|s| s.at).collect(),
                half_widths: samples.iter().map(|s| s.width * 0.5).collect(),
            })
        })
        .collect()
}

/// The closest approach of `ray` to the segment `p0..p1`: the point on the segment, and how
/// far along the ray, never behind its origin.
fn approach(ray: Ray3d, p0: Vec3, p1: Vec3) -> (Vec3, f32) {
    // The ray is `origin + depth · dir` and the segment `p0 + along · seg`, `along` in 0..1.
    let (dir, seg, from) = (*ray.direction, p1 - p0, ray.origin - p0);
    let (cos, len2) = (dir.dot(seg), seg.dot(seg));
    let (dir_from, seg_from) = (dir.dot(from), seg.dot(from));
    let skew = len2 - cos * cos;
    let mut along = if skew > 1e-9 {
        ((seg_from - dir_from * cos) / skew).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let depth = (along * cos - dir_from).max(0.0);
    if len2 > 1e-12 {
        along = ((seg_from + depth * cos) / len2).clamp(0.0, 1.0);
    }
    (p0 + seg * along, depth)
}

/// A bus a click picked: which, the point on its centreline the click was nearest, how far
/// that point lies along the click's ray, and whether the ray met the band itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Its index in the lines.
    pub line: usize,
    /// The point on its centreline as drawn.
    pub at: Vec3,
    /// How far along the ray.
    pub depth: f32,
    /// Whether the ray passed within the band's half width of its centreline, rather than
    /// only within the few pixels' reach beside it.
    pub on_band: bool,
}

/// A polyline picking can test: its points as drawn and its half width in the world at each,
/// zero for a line drawn at a width in pixels.
pub trait Polyline {
    /// Its points as drawn.
    fn points(&self) -> &[Vec3];
    /// Its half width in the world at point `k`.
    fn half_width(&self, k: usize) -> f32;
}

impl Polyline for BusLine {
    fn points(&self) -> &[Vec3] {
        &self.drawn
    }

    fn half_width(&self, k: usize) -> f32 {
        self.half_widths[k]
    }
}

/// A line drawn at a width in pixels, such as a beam (PR #108's record): picked within the pixels'
/// reach alone.
impl Polyline for &[Vec3] {
    fn points(&self) -> &[Vec3] {
        self
    }

    fn half_width(&self, _: usize) -> f32 {
        0.0
    }
}

/// The bus `ray` picks, in two tiers. A ray that passes within a band's half width of its
/// centreline meets the band, and of the bands it meets the nearest wins, so a bus hopping
/// over another is picked over the one under it, and of buses sharing a trunk the first.
/// Only when it meets no band does a near miss count: within [`PICK_PX`] pixels beside a
/// band, `per_px` being how far a pixel reaches at unit distance from the camera, the band
/// the ray passes most squarely over wins, the nearer on a tie.
#[must_use]
pub fn hit<L: Polyline>(ray: Ray3d, per_px: f32, lines: &[L]) -> Option<Hit> {
    let mut met: Option<Hit> = None;
    let mut near: Option<(f32, Hit)> = None;
    for (i, line) in lines.iter().enumerate() {
        for (k, w) in line.points().windows(2).enumerate() {
            let (at, depth) = approach(ray, w[0], w[1]);
            if depth <= 0.0 {
                continue;
            }
            let half = line.half_width(k).max(line.half_width(k + 1));
            let off = at.distance(ray.get_point(depth));
            if off <= half {
                if met.is_none_or(|m| depth < m.depth - 1e-4) {
                    met = Some(Hit {
                        line: i,
                        at,
                        depth,
                        on_band: true,
                    });
                }
                continue;
            }
            let miss = off / (half + PICK_PX * per_px * depth);
            if miss > 1.0 {
                continue;
            }
            let better = near.is_none_or(|(m, h)| {
                miss < m - 1e-4 || ((miss - m).abs() <= 1e-4 && depth < h.depth)
            });
            if better {
                near = Some((
                    miss,
                    Hit {
                        line: i,
                        at,
                        depth,
                        on_band: false,
                    },
                ));
            }
        }
    }
    met.or(near.map(|(_, h)| h))
}

/// The point of the polyline `points` nearest `p`, and the index of the segment it lies on.
fn nearest_on(points: &[Vec3], p: Vec3) -> Option<(Vec3, usize)> {
    points
        .windows(2)
        .enumerate()
        .map(|(k, w)| {
            let u = w[1] - w[0];
            let s = if u.length_squared() > 1e-12 {
                ((p - w[0]).dot(u) / u.length_squared()).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (w[0] + u * s, k)
        })
        .min_by(|a, b| a.0.distance_squared(p).total_cmp(&b.0.distance_squared(p)))
}

/// The point of `line`'s centreline as drawn nearest `p`: where its panel's hairline ends.
#[must_use]
pub fn nearest(line: &BusLine, p: Vec3) -> Vec3 {
    nearest_on(&line.drawn, p).map_or(p, |(at, _)| at)
}

/// The point halfway along `line`'s centreline as drawn.
#[must_use]
pub fn middle(line: &BusLine) -> Vec3 {
    let length: f32 = line.drawn.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = length * 0.5;
    for w in line.drawn.windows(2) {
        let d = w[0].distance(w[1]);
        if d >= left && d > 0.0 {
            return w[0].lerp(w[1], left / d);
        }
        left -= d;
    }
    line.drawn.last().copied().unwrap_or_default()
}

/// The buses running along the segment of bus `i` nearest `at`, `i` among them, in the order
/// of `lines`. A segment its routing counts as carrying one bus carries only `i`; one that
/// carries more is matched from the geometry, and what is listed is what was matched, so a
/// count and its list never disagree.
#[must_use]
pub fn carried(lines: &[BusLine], i: usize, at: Vec3) -> Vec<usize> {
    let line = &lines[i];
    let Some((on, k)) = nearest_on(&line.corners, at) else {
        return vec![i];
    };
    if line.counts.get(k).copied().unwrap_or(1) <= 1 {
        return vec![i];
    }
    let along = line.corners[k + 1] - line.corners[k];
    lines
        .iter()
        .enumerate()
        .filter(|&(j, other)| {
            j == i || (other.group == line.group && runs_through(other, on, along))
        })
        .map(|(j, _)| j)
        .collect()
}

/// Whether `other`'s corners run through `on` the way `along` runs. A trunk's buses share
/// their plan there but may hop a crossing at different heights, so a run on the floor is
/// matched by its plan, its height within [`HOP`]; a climb is matched exactly.
fn runs_through(other: &BusLine, on: Vec3, along: Vec3) -> bool {
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
    let Some(dir) = flat(along).try_normalize() else {
        return nearest_on(&other.corners, on).is_some_and(|(q, _)| q.distance(on) < SHARED);
    };
    other.corners.windows(2).any(|w| {
        let u = flat(w[1] - w[0]);
        if u.length_squared() < 1e-12 || u.normalize().cross(dir).length() > 1e-3 {
            return false;
        }
        let s = (flat(on - w[0]).dot(u) / u.length_squared()).clamp(0.0, 1.0);
        let q = w[0].lerp(w[1], s);
        flat(q - on).length() < SHARED && (q.y - on.y).abs() < HOP
    })
}

#[cfg(test)]
mod tests;

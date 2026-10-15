//! Turns (ADR-301): radii for buses turning on the floor, nested where they turn together.

use bevy::math::Vec3;

use super::{BAND_WIDTH, EPS, Strand};

/// Centreline radius of a turn on the floor for the innermost bus of a junction.
pub const TURN_RADIUS: f32 = 0.5;
/// The tightest a junction's innermost turn gets when its legs are short: half a band's
/// width, so a single band's inner edge comes to a point at the tightest and never folds.
pub(super) const MIN_TURN: f32 = BAND_WIDTH * 0.5;
/// How far apart, across each leg, two buses turning together may lie: side by side, or
/// beside a trunk.
pub(super) const BESIDE: f32 = 1.0;

/// One turn on the floor: which strand and point, and the corner itself.
#[derive(Clone, Copy, Debug)]
pub(super) struct Turn {
    pub(super) strand: usize,
    pub(super) point: usize,
    pub(super) at: Vec3,
    pub(super) from: Vec3,
    pub(super) to: Vec3,
}

/// Gives every bus turning on the floor a radius that grows with its distance from the
/// junction's inside, so buses turning together bend one inside the next, about one centre
/// when they lie as far apart on both legs; or, where the legs are too short for that, one
/// radius they all share.
pub(super) fn nest(strands: &mut [Strand]) {
    let mut turns = Vec::new();
    for (s, strand) in strands.iter_mut().enumerate() {
        strand.radii = vec![0.0; strand.points.len()];
        for i in 1..strand.points.len().saturating_sub(1) {
            let p = &strand.points;
            let (from, to) = ((p[i] - p[i - 1]).normalize(), (p[i + 1] - p[i]).normalize());
            let flat = from.y.abs() < 1e-4 && to.y.abs() < 1e-4;
            if flat && from.dot(to).abs() < 1e-3 {
                turns.push(Turn {
                    strand: s,
                    point: i,
                    at: p[i],
                    from,
                    to,
                });
            }
        }
    }
    // Two turns are neighbours when they turn the same way side by side: each leg of one
    // lies beside the same leg of the other. A junction is a chain of neighbours.
    let beside = |a: &Turn, b: &Turn| {
        a.from.distance(b.from) < 1e-3
            && a.to.distance(b.to) < 1e-3
            && (a.at.y - b.at.y).abs() < EPS
            && (a.at.dot(a.to) - b.at.dot(b.to)).abs() < BESIDE
            && (a.at.dot(a.from) - b.at.dot(b.from)).abs() < BESIDE
    };
    let mut done = vec![false; turns.len()];
    for i in 0..turns.len() {
        if done[i] {
            continue;
        }
        let mut members = vec![i];
        done[i] = true;
        let mut k = 0;
        while k < members.len() {
            let t = turns[members[k]];
            for (j, other) in turns.iter().enumerate() {
                if !done[j] && beside(&t, other) {
                    done[j] = true;
                    members.push(j);
                }
            }
            k += 1;
        }
        // The bend's centre lies toward `to` from the incoming legs and against `from`
        // from the outgoing ones: the inside is the largest offset along `to` and the
        // smallest along `from`.
        let inside_in = members
            .iter()
            .map(|&j| turns[j].at.dot(turns[j].to))
            .fold(f32::MIN, f32::max);
        let inside_out = members
            .iter()
            .map(|&j| turns[j].at.dot(turns[j].from))
            .fold(f32::MAX, f32::min);
        // The smaller offset: a centre that moves along one leg keeps each arc at least
        // that far outside the one within; the larger would swing the arc early, into its
        // neighbour's straight leg.
        let offset = |t: &Turn| {
            (inside_in - t.at.dot(t.to))
                .min(t.at.dot(t.from) - inside_out)
                .max(0.0)
        };
        // A bend may take a leg less what the corner at its far end needs, at most the
        // default for a turn. Every member keeps its offset from the one within, so the
        // junction's base radius shrinks until the tightest fits.
        let room = |t: &Turn| {
            let p = &strands[t.strand].points;
            let far = |k: usize| {
                if k == 0 || k + 1 == p.len() {
                    0.0
                } else {
                    TURN_RADIUS
                }
            };
            (p[t.point].distance(p[t.point - 1]) - far(t.point - 1))
                .min(p[t.point].distance(p[t.point + 1]) - far(t.point + 1))
        };
        let base = members
            .iter()
            .map(|&j| room(&turns[j]) - offset(&turns[j]))
            .fold(TURN_RADIUS, f32::min);
        // Where nested radii cannot all fit, one radius for every member: buses side by side
        // turning alike then bend as offset copies of one arc, never closer than they run.
        let shared = members
            .iter()
            .map(|&j| room(&turns[j]))
            .fold(TURN_RADIUS, f32::min)
            .max(MIN_TURN);
        for &j in &members {
            let t = turns[j];
            strands[t.strand].radii[t.point] = if base >= MIN_TURN {
                base + offset(&t)
            } else {
                shared
            };
        }
    }
}

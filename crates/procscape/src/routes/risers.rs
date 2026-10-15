//! Risers (ADR-301 §10, #72): a bus changing floor climbs straight up, through every floor
//! between, so nothing on those floors may pass where it climbs. Each riser slides along the
//! run it climbs from until its footprint is clear of every other band's.

use std::collections::HashMap;

use bevy::math::Vec3;

use procscape_layout::FLOOR_HEIGHT;

use super::{BAND_HEIGHT, EPS, RISER_RUN, Strand, height_of, width_of};

/// How far two footprints may reach into each other and still count as apart: bands side
/// by side at their pitch only touch.
const TOUCH: f32 = -1e-3;

/// How far apart, along the run, the spots a riser tries are.
const STEP: f32 = 0.1;
/// How far a riser slides at most, either way: half a cell, so it stays near its column.
const MAX_SLIDE: f32 = 4.8;
/// Spatial index cell size.
const CELL: f32 = 2.0;
/// The radius of a climb's flatwise bends (ADR-301 §8), which reach out along the run.
const CLIMB_BEND: f32 = 0.2;

/// A box in the plan, and the heights it spans.
#[derive(Clone, Copy, Debug)]
struct Footprint {
    x: (f32, f32),
    z: (f32, f32),
    y: (f32, f32),
}

impl Footprint {
    /// Whether `self` and `o` overlap, `gap` apart counting as touching.
    fn meets(&self, o: &Self, gap: f32) -> bool {
        let over = |a: (f32, f32), b: (f32, f32), g: f32| a.0 < b.1 + g && b.0 < a.1 + g;
        over(self.x, o.x, gap) && over(self.z, o.z, gap) && over(self.y, o.y, 0.0)
    }
}

/// The footprint of segment `seg` of `strand`: a band along x or z, sloped or level, or a
/// climb, whose width lies along z.
fn footprint(strand: &Strand, seg: usize) -> Footprint {
    let count = strand.counts.get(seg).copied().unwrap_or(1);
    footprint_of(strand.points[seg], strand.points[seg + 1], count)
}

/// The footprint of a band of `count` buses from `from` to `to`.
fn footprint_of(from: Vec3, to: Vec3, count: u32) -> Footprint {
    let (half_width, half_height) = (width_of(count) * 0.5, height_of(count) * 0.5);
    let span = |u: f32, v: f32| (u.min(v), u.max(v));
    let (mut x, mut z) = (span(from.x, to.x), span(from.z, to.z));
    if (from.z - to.z).abs() < EPS {
        // Along x, or a climb: its width lies along z.
        z = (z.0 - half_width, z.1 + half_width);
        if (from.x - to.x).abs() < EPS {
            x = (x.0 - half_height, x.1 + half_height);
        }
    } else {
        x = (x.0 - half_width, x.1 + half_width);
    }
    Footprint {
        x,
        z,
        y: (
            from.y.min(to.y) - half_height,
            from.y.max(to.y) + half_height,
        ),
    }
}

/// Every strand's segments, by the index cells their footprints cover.
struct Index(HashMap<(i32, i32), Vec<(usize, usize)>>);

impl Index {
    fn cells(f: &Footprint) -> impl Iterator<Item = (i32, i32)> {
        #[allow(clippy::cast_possible_truncation)]
        let c = |v: f32| (v / CELL).floor() as i32;
        let (x0, x1, z0, z1) = (c(f.x.0), c(f.x.1), c(f.z.0), c(f.z.1));
        (x0..=x1).flat_map(move |i| (z0..=z1).map(move |j| (i, j)))
    }

    fn insert(&mut self, strand: usize, k: usize, f: &Footprint) {
        for cell in Self::cells(f) {
            let at = self.0.entry(cell).or_default();
            if !at.contains(&(strand, k)) {
                at.push((strand, k));
            }
        }
    }

    /// The segments that may meet `f`.
    fn near(&self, f: &Footprint) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Self::cells(f)
            .filter_map(|c| self.0.get(&c))
            .flatten()
            .copied()
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// A climb: a strand, the index of the point it climbs from, and where.
#[derive(Clone, Copy, Debug)]
struct Climb {
    strand: usize,
    k: usize,
}

/// Each strand's climbs between floors: a vertical segment from `k` to `k + 1` with level
/// runs along x on both sides.
fn climbs(strands: &[Strand]) -> Vec<Climb> {
    let mut out = Vec::new();
    for (s, strand) in strands.iter().enumerate() {
        let p = &strand.points;
        for k in 1..p.len().saturating_sub(2) {
            let vertical = (p[k].x - p[k + 1].x).abs() < EPS && (p[k].z - p[k + 1].z).abs() < EPS;
            let along_x = |a: Vec3, b: Vec3| (a.z - b.z).abs() < EPS && (a.y - b.y).abs() < EPS;
            // A port's drop climbs less than a floor and ends in the stub, not a run.
            if vertical
                && (p[k + 1].y - p[k].y).abs() > FLOOR_HEIGHT * 0.5
                && along_x(p[k - 1], p[k])
                && along_x(p[k + 1], p[k + 2])
                && (p[k - 1].x - p[k].x).abs() > EPS
                && (p[k + 2].x - p[k + 1].x).abs() > EPS
            {
                out.push(Climb { strand: s, k });
            }
        }
    }
    out
}

/// The footprint a climb takes with its riser at `x`: the climb itself, its bends reaching
/// along the run either side, between the floors it joins.
fn riser_at(strand: &Strand, climb: Climb, x: f32) -> Footprint {
    let (from, to) = (strand.points[climb.k], strand.points[climb.k + 1]);
    let count = strand.counts.get(climb.k).copied().unwrap_or(1);
    let (half_width, reach) = (width_of(count) * 0.5, height_of(count) * 0.5 + CLIMB_BEND);
    Footprint {
        x: (x - reach, x + reach),
        z: (from.z - half_width, from.z + half_width),
        y: (
            from.y.min(to.y) - BAND_HEIGHT,
            from.y.max(to.y) + BAND_HEIGHT,
        ),
    }
}

/// Whether segment `seg` of strand `other` runs in a trunk with the climb's runs: its group,
/// along x on the same centreline at the height of one of them. A bus leaves its trunk
/// where it climbs, and the trunk runs on beside it.
fn trunk_mate(strands: &[Strand], climb: Climb, other: usize, seg: usize) -> bool {
    let (p, q) = (&strands[climb.strand].points, &strands[other].points);
    let (from, to) = (q[seg], q[seg + 1]);
    strands[other].group == strands[climb.strand].group
        && (from.z - to.z).abs() < EPS
        && (from.y - to.y).abs() < EPS
        && (from.z - p[climb.k].z).abs() < EPS
        && [p[climb.k].y, p[climb.k + 1].y]
            .iter()
            .any(|y| (from.y - y).abs() < EPS)
}

/// Whether a climb is clear with its riser at `x`: the riser of every other strand's band,
/// trunk mates aside, and the runs either side of every other riser.
fn clear(strands: &[Strand], index: &Index, mates: &[usize], climb: Climb, x: f32) -> bool {
    let riser = riser_at(&strands[climb.strand], climb, x);
    let riser_clear = index.near(&riser).into_iter().all(|(other, seg)| {
        mates.contains(&other)
            || seg + 1 >= strands[other].points.len()
            || trunk_mate(strands, climb, other, seg)
            || !footprint(&strands[other], seg).meets(&riser, TOUCH)
    });
    // The runs into and out of the riser, as they would lie.
    let strand = &strands[climb.strand];
    let points = &strand.points;
    let count = |seg: usize| strand.counts.get(seg).copied().unwrap_or(1);
    let (foot, head) = (
        Vec3::new(x, points[climb.k].y, points[climb.k].z),
        Vec3::new(x, points[climb.k + 1].y, points[climb.k + 1].z),
    );
    let runs = [
        footprint_of(points[climb.k - 1], foot, count(climb.k - 1)),
        footprint_of(head, points[climb.k + 2], count(climb.k + 1)),
    ];
    let runs_clear = runs.into_iter().all(|run| {
        index.near(&run).into_iter().all(|(other, seg)| {
            let p = &strands[other].points;
            let climbs = seg + 1 < p.len()
                && (p[seg].x - p[seg + 1].x).abs() < EPS
                && (p[seg].z - p[seg + 1].z).abs() < EPS
                && (p[seg].y - p[seg + 1].y).abs() > FLOOR_HEIGHT * 0.5;
            mates.contains(&other) || !climbs || !footprint(&strands[other], seg).meets(&run, TOUCH)
        })
    });
    riser_clear && runs_clear
}

/// Slides every riser that meets another band along the run it climbs from, the nearest
/// clear spot first, keeping [`RISER_RUN`] from the corners at the run's ends. Buses of one
/// group climbing on one centreline (a trunk) move together. Returns how many risers found
/// no clear spot and stayed.
pub(super) fn clear_risers(strands: &mut [Strand]) -> usize {
    let mut index = Index(HashMap::new());
    for (s, strand) in strands.iter().enumerate() {
        for k in 0..strand.points.len().saturating_sub(1) {
            index.insert(s, k, &footprint(strand, k));
        }
    }
    let all = climbs(strands);
    // Climbs on one centreline of one group: a trunk's, moved as one.
    let mut units: Vec<Vec<Climb>> = Vec::new();
    for c in all {
        let p = strands[c.strand].points[c.k];
        let q = strands[c.strand].points[c.k + 1];
        let same = |o: &Climb| {
            let (op, oq) = (
                strands[o.strand].points[o.k],
                strands[o.strand].points[o.k + 1],
            );
            strands[o.strand].group == strands[c.strand].group
                && op.distance(p) < EPS
                && oq.distance(q) < EPS
        };
        match units.iter_mut().find(|u| same(&u[0])) {
            Some(u) => u.push(c),
            None => units.push(vec![c]),
        }
    }
    let mut stuck = 0;
    for unit in units {
        let head = unit[0];
        let mates: Vec<usize> = unit.iter().map(|c| c.strand).collect();
        let p = &strands[head.strand].points;
        // The runs either side reach back to their corners, past where trunks split them.
        let on_run = |a: Vec3, b: Vec3| (a.z - b.z).abs() < EPS && (a.y - b.y).abs() < EPS;
        let mut first = head.k - 1;
        while first > 0 && on_run(p[first - 1], p[first]) {
            first -= 1;
        }
        let mut last = head.k + 2;
        while last + 1 < p.len() && on_run(p[last], p[last + 1]) {
            last += 1;
        }
        let (before, at, after) = (p[first].x, p[head.k].x, p[last].x);
        let (lo, hi) = (
            before.min(after) + RISER_RUN * 0.5,
            before.max(after) - RISER_RUN * 0.5,
        );
        let fits = |x: f32| unit.iter().all(|c| clear(strands, &index, &mates, *c, x));
        if fits(at) {
            continue;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = ((hi - lo).clamp(0.0, MAX_SLIDE) / STEP).ceil() as usize;
        let found = (1..=steps)
            .flat_map(|i| {
                #[allow(clippy::cast_precision_loss)]
                let d = i as f32 * STEP;
                [at - d, at + d]
            })
            .filter(|x| (lo..=hi).contains(x))
            .find(|&x| fits(x));
        let Some(x) = found else {
            stuck += 1;
            continue;
        };
        for c in &unit {
            let strand = &mut strands[c.strand];
            strand.points[c.k].x = x;
            strand.points[c.k + 1].x = x;
            for k in c.k - 1..=c.k + 1 {
                let f = footprint(strand, k);
                index.insert(c.strand, k, &f);
            }
        }
    }
    stuck
}

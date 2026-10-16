//! Hops (ADR-301): runs along z rise over the runs along x they cross.

use bevy::math::Vec3;
use std::collections::HashMap;

use super::{CLEAR, EPS, GAP, RAMP, Strand, TURN_RADIUS, height_of, simplify, width_of};

/// A maximal straight horizontal run of a strand on a floor's plane, along x or z.
#[derive(Clone, Copy, Debug)]
pub(super) struct Run {
    pub(super) strand: usize,
    /// The run's first and last point indices.
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) along_x: bool,
    pub(super) y: f32,
    /// The fixed coordinate.
    pub(super) at: f32,
    pub(super) lo: f32,
    pub(super) hi: f32,
    /// Its widest band, and its thickest.
    pub(super) width: f32,
    pub(super) height: f32,
}

/// Every maximal straight horizontal run along x or z of every strand.
pub(super) fn runs(strands: &[Strand]) -> Vec<Run> {
    let mut out = Vec::new();
    for (s, strand) in strands.iter().enumerate() {
        let pts = &strand.points;
        let axis = |k: usize| {
            let (a, b) = (pts[k], pts[k + 1]);
            if (a.y - b.y).abs() > EPS {
                None
            } else if (a.z - b.z).abs() < EPS && (a.x - b.x).abs() > EPS {
                Some(true)
            } else if (a.x - b.x).abs() < EPS && (a.z - b.z).abs() > EPS {
                Some(false)
            } else {
                None
            }
        };
        let mut seg = 0;
        while seg + 1 < pts.len() {
            let Some(along_x) = axis(seg) else {
                seg += 1;
                continue;
            };
            let from = seg;
            while seg + 1 < pts.len() && axis(seg) == Some(along_x) {
                seg += 1;
            }
            let (a, b) = (pts[from], pts[seg]);
            let (at, u, v) = if along_x {
                (a.z, a.x, b.x)
            } else {
                (a.x, a.z, b.z)
            };
            let pieces = &strand.counts[from..seg];
            let width = pieces.iter().map(|&n| width_of(n)).fold(0.0, f32::max);
            let height = pieces.iter().map(|&n| height_of(n)).fold(0.0, f32::max);
            out.push(Run {
                strand: s,
                from,
                to: seg,
                along_x,
                y: a.y,
                at,
                lo: u.min(v),
                hi: u.max(v),
                width,
                height,
            });
        }
    }
    out
}

/// A raised span of a run: from `lo` to `hi` along it, `rise` above it, with a slope of
/// `ramp` either side.
#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    pub(super) lo: f32,
    pub(super) hi: f32,
    pub(super) rise: f32,
    pub(super) ramp: f32,
}

/// The shortest slope a hop may take where a crossing sits near the end of its run.
pub(super) const MIN_RAMP: f32 = 0.08;

/// A hump's height above its run at distance `t` along it.
pub(super) fn profile(spans: &[Span], t: f32) -> f32 {
    spans
        .iter()
        .map(|s| {
            if t < s.lo - s.ramp || t > s.hi + s.ramp {
                0.0
            } else if t < s.lo {
                s.rise * (t - (s.lo - s.ramp)) / s.ramp
            } else if t > s.hi {
                s.rise * ((s.hi + s.ramp) - t) / s.ramp
            } else {
                s.rise
            }
        })
        .fold(0.0, f32::max)
}

/// How far the bend at the end of `run` swings along z beyond the run's line, toward
/// which side, when that end turns within reach of `x`: `(reach, side)`.
pub(super) fn swing(strand: &Strand, run: &Run, x: f32, reach: f32) -> Option<(f32, f32)> {
    let p = &strand.points;
    [(run.to, run.to + 1), (run.from, run.from.wrapping_sub(1))]
        .into_iter()
        .filter(|&(_, next)| next < p.len())
        .find_map(|(end, next)| {
            let radius = strand.radii.get(end).copied().filter(|&r| r > 0.0);
            let radius = radius.unwrap_or(TURN_RADIUS);
            let turn = p[next] - p[end];
            let flat = turn.y.abs() < EPS && turn.z.abs() > EPS;
            (flat && (p[end].x - x).abs() < radius + reach).then(|| (radius, turn.z.signum()))
        })
}

/// A hop's span, the strand of the run it crosses, and the crossing's distance along that
/// strand.
type Crossed = (Span, usize, f32);

/// Every crossing a hump would raise: pairs of (run along z, run along x) of different
/// strands, on one plane, each reaching clear across the other.
pub(super) fn crossings(runs: &[Run]) -> Vec<(&Run, &Run)> {
    let mut along_x: Vec<&Run> = runs.iter().filter(|r| r.along_x).collect();
    along_x.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut out = Vec::new();
    for z in runs.iter().filter(|r| !r.along_x) {
        let start = along_x.partition_point(|x| x.y < z.y - EPS);
        for &x in along_x[start..].iter().take_while(|x| x.y < z.y + EPS) {
            if x.strand != z.strand
                && x.lo < z.at - z.width * 0.5 - EPS
                && x.hi > z.at + z.width * 0.5 + EPS
                && z.lo < x.at - x.width * 0.5 - EPS
                && z.hi > x.at + x.width * 0.5 + EPS
            {
                out.push((z, x));
            }
        }
    }
    out
}

/// Raises each run along z over every run along x it crosses on the same plane, with a
/// sloped hop either side, high enough to clear both bands; hops close together merge. A
/// crossed run that turns nearby swings its bend outside its line, and the hop covers it;
/// a crossed run already raised there, by a hop of its own climbing through its turn, is
/// cleared by that much more. Where `lattice` holds for a hop's floor, its slopes keep to
/// 45°, one of the #73 grades. Returns how many crossings it raised.
pub(super) fn hump(strands: &mut [Strand], lattice: impl Fn(u32) -> bool) -> usize {
    let runs = runs(strands);
    // Each z run's spans, with the run each crosses: its strand, and the crossing's
    // distance along that strand.
    let mut raised: HashMap<(usize, usize), Vec<Crossed>> = HashMap::new();
    for (z, x) in crossings(&runs) {
        let half = x.width * 0.5 + GAP;
        let (mut lo, mut hi) = (x.at - half, x.at + half);
        let reach = (x.width + z.width) * 0.5;
        if let Some((radius, side)) = swing(&strands[x.strand], x, z.at, reach) {
            if side > 0.0 {
                hi += radius;
            } else {
                lo -= radius;
            }
        }
        let xp = &strands[x.strand].points;
        let x_along = arc_length(xp, x.from) + (z.at - xp[x.from].x).abs();
        raised.entry((z.strand, z.from)).or_default().push((
            Span {
                lo,
                hi,
                rise: (x.height + z.height) * 0.5 + CLEAR,
                ramp: RAMP,
            },
            x.strand,
            x_along,
        ));
    }
    let by_start: HashMap<(usize, usize), Run> = runs
        .iter()
        .filter(|r| !r.along_x)
        .map(|r| ((r.strand, r.from), *r))
        .collect();
    // Each strand's raised spans, as distances along the whole strand, so a hop near a
    // corner may begin before it and climb through the turn.
    let mut per_strand: HashMap<usize, Vec<(Crossed, bool)>> = HashMap::new();
    for ((s, from), spans) in raised {
        let run = by_start[&(s, from)];
        let on_lattice = lattice(super::floor_of(run.y));
        let p = &strands[s].points;
        let start = arc_length(p, from);
        let dir = (p[run.to].z - p[from].z).signum();
        let along = |z: f32| start + (z - p[from].z) * dir;
        for (sp, crossed, at) in spans {
            let (a, b) = (along(sp.lo), along(sp.hi));
            per_strand.entry(s).or_default().push((
                (
                    Span {
                        lo: a.min(b),
                        hi: a.max(b),
                        ..sp
                    },
                    crossed,
                    at,
                ),
                on_lattice,
            ));
        }
    }
    // How high a strand's own hops may lift it at a distance along it, at most: a hop near a
    // turn climbs through it, so the run after the turn can be raised where another crosses.
    let lifted = |s: usize, t: f32| {
        per_strand.get(&s).map_or(0.0, |spans| {
            spans
                .iter()
                .filter(|((sp, _, _), _)| t >= sp.lo - RAMP && t <= sp.hi + RAMP)
                .map(|((sp, _, _), _)| sp.rise)
                .fold(0.0, f32::max)
        })
    };
    let per_strand: HashMap<usize, Vec<Span>> = per_strand
        .iter()
        .map(|(&s, spans)| {
            let spans = spans
                .iter()
                .map(|&((sp, crossed, at), on_lattice)| {
                    let rise = sp.rise + lifted(crossed, at);
                    Span {
                        rise,
                        ramp: if on_lattice { rise } else { sp.ramp },
                        ..sp
                    }
                })
                .collect();
            (s, spans)
        })
        .collect();
    let crossings = per_strand.values().map(Vec::len).sum();
    for (s, spans) in per_strand {
        raise(&mut strands[s], spans);
    }
    crossings
}

/// Distance along `points` to point `k`.
pub(super) fn arc_length(points: &[Vec3], k: usize) -> f32 {
    points[..=k].windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Raises `strand` over `spans` (distances along it): each hop's slopes stay on the level
/// stretch of floor it lies in, merging with hops close by, and points go in wherever its
/// height changes.
pub(super) fn raise(strand: &mut Strand, mut spans: Vec<Span>) {
    let p = &strand.points;
    let s_at: Vec<f32> = (0..p.len()).map(|k| arc_length(p, k)).collect();
    let level = |k: usize| (p[k].y - p[k + 1].y).abs() < EPS;
    // The level stretch around each span: from the last climb before it to the first after.
    for sp in &mut spans {
        let mid = (sp.lo + sp.hi) * 0.5;
        let seg = (0..p.len() - 1)
            .find(|&k| s_at[k] <= mid && mid <= s_at[k + 1])
            .unwrap_or(0);
        let (mut first, mut last) = (seg, seg);
        while first > 0 && level(first - 1) && (p[first - 1].y - p[seg].y).abs() < EPS {
            first -= 1;
        }
        while last + 2 < p.len() && level(last + 1) && (p[last + 2].y - p[seg].y).abs() < EPS {
            last += 1;
        }
        let (floor_lo, floor_hi) = (s_at[first], s_at[last + 1]);
        sp.lo = sp.lo.max(floor_lo + MIN_RAMP);
        sp.hi = sp.hi.min(floor_hi - MIN_RAMP);
        sp.ramp = sp
            .ramp
            .min(sp.lo - floor_lo)
            .min(floor_hi - sp.hi)
            .max(MIN_RAMP);
    }
    // A hop centred on a climb (a port's drop, a riser) has no level run to rise from.
    spans.retain(|sp| {
        let mid = (sp.lo + sp.hi) * 0.5;
        (0..p.len() - 1)
            .find(|&k| s_at[k] <= mid && mid <= s_at[k + 1])
            .is_some_and(level)
    });
    spans.retain(|sp| sp.hi > sp.lo);
    spans.sort_by(|a, b| a.lo.total_cmp(&b.lo));
    let mut merged: Vec<Span> = Vec::new();
    for sp in spans {
        match merged.last_mut() {
            Some(last) if sp.lo <= last.hi + 2.0 * RAMP => {
                last.hi = last.hi.max(sp.hi);
                last.rise = last.rise.max(sp.rise);
                last.ramp = last.ramp.min(sp.ramp);
            }
            _ => merged.push(sp),
        }
    }
    let mut knots: Vec<f32> = merged
        .iter()
        .flat_map(|sp| [sp.lo - sp.ramp, sp.lo, sp.hi, sp.hi + sp.ramp])
        .collect();
    knots.sort_by(f32::total_cmp);
    let mut points = vec![p[0]];
    let mut counts = Vec::new();
    for k in 0..p.len() - 1 {
        let (a, b) = (s_at[k], s_at[k + 1]);
        for &t in knots.iter().filter(|&&t| t > a + EPS && t < b - EPS) {
            points.push(p[k].lerp(p[k + 1], (t - a) / (b - a)) + Vec3::Y * profile(&merged, t));
            counts.push(strand.counts[k]);
        }
        points.push(p[k + 1] + Vec3::Y * profile(&merged, b));
        counts.push(strand.counts[k]);
    }
    points[0].y += profile(&merged, 0.0);
    (strand.points, strand.counts) = simplify(points, Some(counts));
}

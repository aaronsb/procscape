//! Flight levels (#76, ADR-314 §2): a spacing array of cruise heights above a busy floor's
//! tray plane. Every route cruises at one level on every busy floor it runs on, and routes
//! whose paths there would cross or overlap are given different levels, so no crossing
//! there needs a hump. A quiet floor's runs stay on its tray plane.
//! Assigning levels colours the routes' conflict graph, much as lanes colour a tray's
//! stretches in one dimension. A trunk, and buses of one group running side by side along a
//! desire path, share a level. A route changes height only at its ports, where it leaves
//! its port's height for its level on a ramp at the #73 grades.

use std::collections::{BTreeSet, HashMap};

use bevy::math::Vec3;
use procscape_layout::FLOOR_HEIGHT;

use super::{
    EPS, LIFT, PITCH, Strand, TURN_RADIUS,
    hops::{Run, runs},
};

/// Height between neighbouring levels: five band thicknesses, so a band reads as its own
/// layer from the side with clear air between, and a trunk (twice as thick) still has 0.3
/// clear above the one below. Eight levels then fit under a typical port, about 4 up.
pub const LEVEL_PITCH: f32 = 0.5;
/// The most levels a floor uses, so the stack stays under a typical port. A set of routes
/// with no free level below it takes the level it conflicts with least and is counted; where
/// it still crosses a bus on that level, it humps.
pub const MAX_LEVELS: u32 = 8;
/// The grades a ramp may take, in degrees, gentlest first (#73's lattice 0/30/45/60/90;
/// 0 is a level run and 90 a vertical remainder).
pub const GRADES: [f32; 3] = [30.0, 45.0, 60.0];
/// How far apart two bands must stay, across, to count as apart: bands side by side at a
/// lane's pitch only touch.
const TOUCH: f32 = 0.01;
/// Clearance a ramp keeps from the nearest band it would pass, along its run.
const RAMP_CLEAR: f32 = 0.2;

/// Each strand's level, how many levels a floor needed at most, and how many sets of routes
/// found no free level under [`MAX_LEVELS`].
pub(super) struct Assigned {
    pub(super) of: Vec<u32>,
    pub(super) used: u32,
    pub(super) over: usize,
}

/// The floor whose tray plane `y` lies on, if it lies on one.
fn tray_floor(y: f32) -> Option<u32> {
    let f = (y - LIFT) / FLOOR_HEIGHT;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    ((f - f.round()).abs() * FLOOR_HEIGHT < EPS && f > -0.5).then(|| f.round() as u32)
}

/// Whether intervals `a` and `b` overlap by more than [`TOUCH`].
fn overlap(a: (f32, f32), b: (f32, f32)) -> bool {
    a.0 < b.1 - TOUCH && b.0 < a.1 - TOUCH
}

/// Disjoint sets of strands, each set with the sets it conflicts with.
struct Sets {
    parent: Vec<usize>,
    conflicts: Vec<Vec<usize>>,
}

impl Sets {
    fn find(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    fn conflict(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.conflicts[a].push(b);
            self.conflicts[b].push(a);
        }
    }

    /// Joins the sets of `a` and `b`: always when `must` (buses sharing one centreline,
    /// which cannot be told apart in height), otherwise unless they conflict.
    fn join(&mut self, a: usize, b: usize, must: bool) {
        let (a, b) = (self.find(a), self.find(b));
        if a == b {
            return;
        }
        let conflicting = self.conflicts[a].iter().any(|&c| self.find_ro(c) == b);
        if conflicting && !must {
            return;
        }
        self.parent[b] = a;
        let moved = std::mem::take(&mut self.conflicts[b]);
        self.conflicts[a].extend(moved);
    }

    /// `find` without path compression, for a shared borrow.
    fn find_ro(&self, mut i: usize) -> usize {
        while self.parent[i] != i {
            i = self.parent[i];
        }
        i
    }
}

/// The floor runs of `strands` that may meet: pairs of runs, on one floor's tray plane, of
/// different strands, whose bands cross or lie over one another; and pairs of one group
/// that run along one centreline (a trunk) or side by side at a lane's pitch (a desire
/// path), which share a level when they can.
type Mates = Vec<(usize, usize, f32, bool)>;

fn pairs(strands: &[Strand], busy: &BTreeSet<u32>) -> (Vec<(usize, usize)>, Mates) {
    let floor_runs: Vec<(Run, u32)> = runs(strands)
        .into_iter()
        .filter_map(|r| tray_floor(r.y).filter(|f| busy.contains(f)).map(|f| (r, f)))
        .collect();
    let mut by: HashMap<(u32, bool), Vec<usize>> = HashMap::new();
    for (k, (r, f)) in floor_runs.iter().enumerate() {
        by.entry((*f, r.along_x)).or_default().push(k);
    }
    for list in by.values_mut() {
        list.sort_by(|&a, &b| floor_runs[a].0.at.total_cmp(&floor_runs[b].0.at));
    }
    let widest = floor_runs.iter().map(|(r, _)| r.width).fold(0.0, f32::max);
    // Runs in `list` whose fixed coordinate lies within `lo` to `hi`.
    let within = |list: &[usize], lo: f32, hi: f32| {
        let start = list.partition_point(|&k| floor_runs[k].0.at < lo);
        let end = list.partition_point(|&k| floor_runs[k].0.at <= hi);
        start..end
    };
    let (mut conflicts, mut mates) = (Vec::new(), Vec::new());
    for (k, (a, f)) in floor_runs.iter().enumerate() {
        let (ga, wa) = (strands[a.strand].group, a.width * 0.5);
        let along = (a.lo - wa, a.hi + wa);
        // Perpendicular runs whose line falls within this run's extent: crossings.
        if a.along_x
            && let Some(cross) = by.get(&(*f, false))
        {
            for &j in &cross[within(cross, along.0 - widest, along.1 + widest)] {
                let b = &floor_runs[j].0;
                let wb = b.width * 0.5;
                if b.strand != a.strand
                    && overlap(along, (b.at - wb, b.at + wb))
                    && overlap((b.lo - wb, b.hi + wb), (a.at - wa, a.at + wa))
                {
                    conflicts.push((a.strand, b.strand));
                }
            }
        }
        // Parallel runs beside it: overlapping bands, trunk mates, or lane neighbours.
        let same = &by[&(*f, a.along_x)];
        for &j in &same[within(same, a.at - widest - PITCH, a.at + widest + PITCH)] {
            let b = &floor_runs[j].0;
            if j <= k || b.strand == a.strand {
                continue;
            }
            let wb = b.width * 0.5;
            let shared = a.hi.min(b.hi) - a.lo.max(b.lo);
            if shared <= TOUCH {
                continue;
            }
            let gap = (a.at - b.at).abs();
            let one_group = strands[b.strand].group == ga;
            if one_group && gap <= PITCH + EPS {
                mates.push((a.strand, b.strand, shared, gap < EPS));
            } else if overlap((a.at - wa, a.at + wa), (b.at - wb, b.at + wb)) {
                conflicts.push((a.strand, b.strand));
            }
        }
    }
    (conflicts, mates)
}

/// Gives every strand a level from its runs on the `busy` floors: trunk mates and
/// side-by-side buses of one group share one where nothing forbids it, and conflicting sets
/// take different levels, longest first, each the lowest free. A strand with no run on a
/// busy floor meets nothing there and takes level 0.
pub(super) fn assign(strands: &[Strand], busy: &BTreeSet<u32>) -> Assigned {
    let n = strands.len();
    let (conflicts, mut mates) = pairs(strands, busy);
    let mut sets = Sets {
        parent: (0..n).collect(),
        conflicts: vec![Vec::new(); n],
    };
    for &(a, b) in &conflicts {
        sets.conflict(a, b);
    }
    // Trunk mates first, whatever they meet elsewhere; then neighbours, longest shared first.
    mates.sort_by(|a, b| b.3.cmp(&a.3).then(b.2.total_cmp(&a.2)));
    for &(a, b, _, trunk) in &mates {
        sets.join(a, b, trunk);
    }
    let length = |s: &Strand| -> f32 { s.points.windows(2).map(|w| w[0].distance(w[1])).sum() };
    let mut weight: HashMap<usize, f32> = HashMap::new();
    for (i, s) in strands.iter().enumerate() {
        *weight.entry(sets.find(i)).or_default() += length(s);
    }
    // DSATUR: colour next the set whose conflicts already hold the most distinct levels,
    // the one with most conflicts, then the longest first.
    let roots: Vec<usize> = {
        let mut r: Vec<usize> = weight.keys().copied().collect();
        r.sort_unstable();
        r
    };
    let near: HashMap<usize, Vec<usize>> = roots
        .iter()
        .map(|&r| {
            let mut c: Vec<usize> = sets.conflicts[r].iter().map(|&x| sets.find_ro(x)).collect();
            c.sort_unstable();
            c.dedup();
            (r, c)
        })
        .collect();
    let mut level_of: HashMap<usize, u32> = HashMap::new();
    let mut over = 0;
    while level_of.len() < roots.len() {
        let saturation = |r: usize| {
            let mut seen: Vec<u32> = near[&r]
                .iter()
                .filter_map(|c| level_of.get(c).copied())
                .collect();
            seen.sort_unstable();
            seen.dedup();
            seen.len()
        };
        let root = roots
            .iter()
            .copied()
            .filter(|r| !level_of.contains_key(r))
            .max_by(|&a, &b| {
                saturation(a)
                    .cmp(&saturation(b))
                    .then(near[&a].len().cmp(&near[&b].len()))
                    .then(weight[&a].total_cmp(&weight[&b]))
                    .then(b.cmp(&a))
            })
            .expect("an uncoloured set remains");
        let mut taken = vec![0usize; MAX_LEVELS as usize];
        for c in &near[&root] {
            if let Some(&l) = level_of.get(c) {
                taken[l as usize] += 1;
            }
        }
        let level = taken.iter().position(|&t| t == 0).unwrap_or_else(|| {
            over += 1;
            taken
                .iter()
                .enumerate()
                .min_by_key(|(_, t)| **t)
                .map_or(0, |(l, _)| l)
        });
        level_of.insert(root, u32::try_from(level).unwrap_or(0));
    }
    let of: Vec<u32> = (0..n).map(|i| level_of[&sets.find(i)]).collect();
    let used = of.iter().copied().max().map_or(0, |m| m + 1);
    Assigned { of, used, over }
}

/// Raises every point of `strand` that lies on a busy floor's tray plane to its level; a
/// drop from a port at that very height vanishes.
pub(super) fn lift(strand: &mut Strand, level: u32, busy: &BTreeSet<u32>) {
    #[allow(clippy::cast_precision_loss)]
    let rise = level as f32 * LEVEL_PITCH;
    for p in &mut strand.points {
        if tray_floor(p.y).is_some_and(|f| busy.contains(&f)) {
            p.y += rise;
        }
    }
    let points = std::mem::take(&mut strand.points);
    let counts = std::mem::take(&mut strand.counts);
    (strand.points, strand.counts) = super::simplify(points, Some(counts));
    strand.level = level;
}

/// Depth cells across the whole scene, each with the strands that have a band reaching
/// into it. A ramp changes a band's height and never its depth, so the cells stay true
/// while ramps go in.
struct ByDepth(HashMap<i32, Vec<usize>>);

impl ByDepth {
    /// Cell depth, about the width of the widest trunk.
    const CELL: f32 = 1.5;

    fn cell(z: f32) -> i32 {
        #[allow(clippy::cast_possible_truncation)]
        let c = (z / Self::CELL).floor() as i32;
        c
    }

    fn new(strands: &[Strand]) -> Self {
        let reach = super::width_of(u32::MAX) * 0.5;
        let mut cells: HashMap<i32, Vec<usize>> = HashMap::new();
        for (s, strand) in strands.iter().enumerate() {
            for w in strand.points.windows(2) {
                let (lo, hi) = (w[0].z.min(w[1].z) - reach, w[0].z.max(w[1].z) + reach);
                for c in Self::cell(lo)..=Self::cell(hi) {
                    let at = cells.entry(c).or_default();
                    if at.last() != Some(&s) {
                        at.push(s);
                    }
                }
            }
        }
        Self(cells)
    }

    /// The strands with a band near depth `z`, give or take `half`.
    fn around(&self, z: f32, half: f32) -> Vec<usize> {
        let mut out: Vec<usize> = (Self::cell(z - half)..=Self::cell(z + half))
            .filter_map(|c| self.0.get(&c))
            .flatten()
            .copied()
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// How far along the run from `from` towards `to` (horizontal, along x) the first band of
/// another strand crosses it, by its near edge, among bands between the run's height and
/// `top`; the whole run if none.
fn first_crossing(
    strands: &[Strand],
    near: &ByDepth,
    own: usize,
    from: Vec3,
    to: Vec3,
    half: f32,
    top: f32,
) -> f32 {
    let dir = (to.x - from.x).signum();
    let run = from.x.min(to.x)..=from.x.max(to.x);
    let mut nearest = (to.x - from.x).abs();
    for s in near.around(from.z, half) {
        let strand = &strands[s];
        if s == own {
            continue;
        }
        let mate = strand.group == strands[own].group;
        for (k, w) in strand.points.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            // A trunk mate's run and ramp along this very line are this run's own.
            if mate && (a.z - from.z).abs() < EPS && (b.z - from.z).abs() < EPS {
                continue;
            }
            // Anything below the port and above the floor that reaches across this run.
            let (zlo, zhi) = (a.z.min(b.z), a.z.max(b.z));
            let wb = super::width_of(strand.counts.get(k).copied().unwrap_or(1)) * 0.5;
            let across = zlo - wb < from.z + half && zhi + wb > from.z - half;
            let (xlo, xhi) = (a.x.min(b.x) - wb, a.x.max(b.x) + wb);
            let low = a.y.min(b.y) < from.y.max(top) + LEVEL_PITCH
                && a.y.max(b.y) > from.y.min(top) - LEVEL_PITCH;
            if !across || !low || xhi < *run.start() - half || xlo > *run.end() + half {
                continue;
            }
            let near_edge = if dir > 0.0 { xlo } else { xhi };
            let d = (near_edge - from.x) * dir - half;
            if d >= -EPS {
                nearest = nearest.min(d.max(0.0));
            } else {
                // It reaches back over the run's start: no room at all.
                nearest = 0.0;
            }
        }
    }
    nearest
}

/// Replaces the climb out of the first port of strand `s` (a vertical drop to its level,
/// then a run along x) on a `busy` floor with a ramp at the gentlest grade on the lattice
/// that fits the part of the run nothing crosses, centred on it; a remainder the steepest
/// grade cannot take stays vertical at the face. A quiet floor's drop stays vertical, as
/// ADR-301 draws it.
fn ramp_start(strands: &mut [Strand], near: &ByDepth, s: usize, busy: &BTreeSet<u32>) {
    let p = &strands[s].points;
    if p.len() < 5 || !busy.contains(&super::floor_of(p[2].y)) {
        return;
    }
    let (top, foot, corner) = (p[1], p[2], p[3]);
    let vertical = (top.x - foot.x).abs() < EPS && (top.z - foot.z).abs() < EPS;
    let run_x = (corner.z - foot.z).abs() < EPS
        && (corner.y - foot.y).abs() < EPS
        && (corner.x - foot.x).abs() > EPS;
    let drop = top.y - foot.y;
    if !vertical || !run_x || drop.abs() < EPS {
        return;
    }
    let half = super::width_of(strands[s].counts.get(2).copied().unwrap_or(1)) * 0.5;
    let crossing = first_crossing(strands, near, s, foot, corner, half, top.y);
    // Leave the far corner its turn, and the nearest crossing its clearance.
    let free = (crossing - RAMP_CLEAR)
        .min((corner.x - foot.x).abs() - TURN_RADIUS - half)
        .max(0.0);
    if free < 0.05 {
        return;
    }
    let dir = Vec3::new((corner.x - foot.x).signum(), 0.0, 0.0);
    let fit = GRADES
        .iter()
        .find(|g| drop.abs() / g.to_radians().tan() <= free);
    let (grade, run) = match fit {
        Some(g) => (*g, drop.abs() / g.to_radians().tan()),
        None => (GRADES[GRADES.len() - 1], free),
    };
    let climb = run * grade.to_radians().tan() * drop.signum();
    let start = (free - run) * 0.5;
    let at = |d: f32, y: f32| Vec3::new(foot.x, y, foot.z) + dir * d;
    // Vertical remainder at the face, then level at that height, the ramp, and level on.
    let mut points = vec![p[0], top];
    let mut counts = vec![strands[s].counts[0]];
    let remainder_top = foot.y + climb;
    if (top.y - remainder_top).abs() > EPS {
        points.push(Vec3::new(top.x, remainder_top, top.z));
        counts.push(strands[s].counts[1]);
    }
    let run_count = strands[s].counts[2];
    if start > EPS {
        points.push(at(start, remainder_top));
        counts.push(run_count);
    }
    points.push(at(start + run, foot.y));
    counts.push(run_count);
    counts.push(run_count);
    let strand = &mut strands[s];
    points.extend_from_slice(&strand.points[3..]);
    counts.extend_from_slice(&strand.counts[3..]);
    // The counts: one per segment.
    counts.truncate(points.len() - 1);
    strand.points = points;
    strand.counts = counts;
}

/// Gives every strand's port climbs on the `busy` floors the #73 ramps, from either end
/// alike: the far end is the near end of the strand reversed.
pub(super) fn ramp_ports(strands: &mut [Strand], busy: &BTreeSet<u32>) {
    let near = ByDepth::new(strands);
    for s in 0..strands.len() {
        ramp_start(strands, &near, s, busy);
        let strand = &mut strands[s];
        strand.points.reverse();
        strand.counts.reverse();
        ramp_start(strands, &near, s, busy);
        let strand = &mut strands[s];
        strand.points.reverse();
        strand.counts.reverse();
        strand.radii = Vec::new();
    }
}

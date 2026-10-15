//! Bus routing (SPEC §9, ADR-301): every relation as a flat band that plugs into the side of
//! each endpoint's stack, bends down to the floor, and runs in trays along the gaps, humping
//! over the bands it crosses.
//!
//! Pure geometry: endpoints and relations in, one polyline per relation out, with its
//! corners still sharp; [`crate::sweep`] rounds them and builds the mesh.
//!
//! Buses of one kind and category that share a port or a stretch of tray run together. Below
//! the trunk threshold they lie side by side, each its own band; at or above it they share
//! one centreline as a trunk, a single band whose segments carry how many buses they hold,
//! so the shader can rule it into lanes. A bus leaves a trunk where its way parts, and the
//! trunk narrows behind it.

use std::collections::HashMap;

use bevy::math::Vec3;
use procscape_layout::{CELL, FLOOR_HEIGHT};
use procscape_protocol::ProcessId;

/// What connects two processes; also the order of bands across a tray.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A unix socket pair.
    Unix,
    /// A pipe or FIFO.
    Pipe,
    /// A network socket pair on this host.
    Inet,
    /// A shared resource (shared memory, a shared file).
    Shared,
}

/// A connection between two processes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relation {
    /// One end.
    pub a: ProcessId,
    /// The other end.
    pub b: ProcessId,
    /// What connects them.
    pub kind: Kind,
}

/// Where a tower stands, as routing needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Endpoint {
    /// Centre of the tower's base; its height is ignored, the floor gives it.
    pub at: Vec3,
    /// Floor index.
    pub floor: u32,
    /// Half the width of the tower's selection box: its faces' distance from the centre.
    pub half: f32,
    /// Top of the selection box above the floor.
    pub top: f32,
    /// Category index, coloring the buses that leave it.
    pub category: usize,
}

/// A band's group: bands of one group sharing a stretch run together.
pub type Group = (Kind, usize);

/// One relation's bus: its centreline from one port to the other, corners sharp, and how
/// many buses each segment carries (one, or a trunk's count).
#[derive(Clone, Debug, PartialEq)]
pub struct Strand {
    /// The centreline's corners, from the lower identity's port to the other's.
    pub points: Vec<Vec3>,
    /// The buses each segment carries: `counts[i]` for the segment from point `i`.
    pub counts: Vec<u32>,
    /// The radius to round each point's corner with, or zero for the default: buses
    /// turning together get nested radii so their bends never cut into one another.
    pub radii: Vec<f32>,
    /// Its kind and category.
    pub group: Group,
}

/// A tray's edge rail: a straight box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rail {
    /// Centre.
    pub centre: Vec3,
    /// Size along x, y, z.
    pub size: Vec3,
}

/// Everything to draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Routing {
    /// One per routed relation.
    pub strands: Vec<Strand>,
    /// Each tray's two edges.
    pub rails: Vec<Rail>,
}

/// Band thickness.
pub const BAND_HEIGHT: f32 = 0.1;
/// A trunk's thickness: twice a band's, so a bundle reads as many buses at a glance.
pub const TRUNK_HEIGHT: f32 = 0.2;
/// A single bus's width.
pub const BAND_WIDTH: f32 = 0.3;
/// Space between buses side by side.
const SLOT_GAP: f32 = 0.04;
/// Distance between side-by-side buses' centrelines.
const PITCH: f32 = BAND_WIDTH + SLOT_GAP;
/// Space between lanes, and the clearance a hump keeps.
const GAP: f32 = 0.1;
/// Height of a band's centre above its floor: its underside sits 0.1 up.
pub const LIFT: f32 = 0.15;
/// Clearance a hump keeps over what it crosses.
const CLEAR: f32 = 0.15;
/// The horizontal run of a hump's slope.
const RAMP: f32 = 0.3;
/// How far a port's stub reaches out of the face before the band bends down.
const STUB: f32 = 0.4;
/// The run across a riser takes before it climbs, so its bends stay flatwise.
const RISER_RUN: f32 = 0.8;
/// Rail size across and up.
const RAIL: f32 = 0.05;
/// Tolerance for coordinates that should coincide.
const EPS: f32 = 1e-3;
/// The default trunk threshold: groups this large share one band.
pub const TRUNK_AT: usize = 8;

/// A trunk of `n` buses: wider than one, never taller, and far narrower than `n` side by
/// side (ADR-301 §2).
#[must_use]
pub fn trunk_width(n: u32) -> f32 {
    let n = f32::from(u16::try_from(n.max(1)).unwrap_or(u16::MAX));
    (BAND_WIDTH * (1.0 + 0.5 * n.log2())).min(1.2)
}

/// The width of `n` buses lying side by side.
fn side_by_side(n: usize) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let n = n.max(1) as f32;
    n * PITCH - SLOT_GAP
}

/// A tray: a line on a floor, along x (fixed z) or along z (fixed x).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Line {
    floor: u32,
    along_x: bool,
    /// The fixed coordinate in hundredths, so equal gap lines meet.
    at: i64,
}

impl Line {
    fn new(floor: u32, along_x: bool, at: f32) -> Self {
        #[allow(clippy::cast_possible_truncation)]
        let at = (at * 100.0).round() as i64;
        Self { floor, along_x, at }
    }

    #[allow(clippy::cast_precision_loss)]
    fn coord(self) -> f32 {
        self.at as f32 / 100.0
    }
}

/// One route's use of a tray: from `lo` to `hi` along it.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    route: usize,
    group: Group,
    lo: f32,
    hi: f32,
    /// Where the route comes into the tray, and which way along it travels (+1 or -1).
    entry: f32,
    travel: f32,
    /// Whether it comes in from the tray's high side (larger x or z across it).
    from_high: bool,
}

impl Stretch {
    /// From `entry` to `exit` along a tray, coming in from its high side or not.
    fn new(route: usize, group: Group, entry: f32, exit: f32, from_high: bool) -> Self {
        Self {
            route,
            group,
            lo: entry.min(exit),
            hi: entry.max(exit),
            entry,
            travel: if exit + EPS < entry { -1.0 } else { 1.0 },
            from_high,
        }
    }
}

fn overlaps(a: &Stretch, b: &Stretch) -> bool {
    a.lo <= b.hi + EPS && b.lo <= a.hi + EPS
}

/// The most of `stretches` over any one point.
fn peak(stretches: &[Stretch]) -> usize {
    stretches
        .iter()
        .map(|s| stretches.iter().filter(|o| overlaps(o, s)).count())
        .max()
        .unwrap_or(0)
}

/// Each stretch's slot in its lane, by interval colouring, and the slots used. Slots are
/// handed out from the side most routes come in from, farthest entry along the travel
/// first: a route coming in from that side then crosses no lane already running past its
/// entry, and routes that turn in together nest.
fn slots(lane: &[Stretch]) -> (Vec<(usize, usize)>, usize) {
    let mut order: Vec<Stretch> = lane.to_vec();
    order.sort_by(|a, b| {
        (b.entry * b.travel)
            .total_cmp(&(a.entry * a.travel))
            .then(a.route.cmp(&b.route))
    });
    let mut taken: Vec<Vec<Stretch>> = Vec::new();
    let mut out = Vec::with_capacity(lane.len());
    for s in &order {
        let slot = taken
            .iter()
            .position(|t| !t.iter().any(|o| overlaps(o, s)))
            .unwrap_or_else(|| {
                taken.push(Vec::new());
                taken.len() - 1
            });
        taken[slot].push(*s);
        out.push((s.route, slot));
    }
    let n = taken.len().max(1);
    let high = lane.iter().filter(|s| s.from_high).count() * 2 > lane.len();
    if high {
        for (_, slot) in &mut out {
            *slot = n - 1 - *slot;
        }
    }
    (out, n)
}

/// Where each route runs across one tray: its offset from the tray's line.
struct Lanes {
    offset_of: HashMap<usize, f32>,
    /// The tray's width across all its lanes.
    span: f32,
}

/// Assigns lanes by interval colouring in group order: a stretch joins a lane holding its
/// group on an overlapping stretch, else the first lane free over its whole stretch, and
/// never a lane where another group overlaps it. A lane
/// whose busiest point reaches `trunk_at` is one trunk; any other lays its buses side by
/// side in slots.
fn assign(stretches: &mut [Stretch], trunk_at: usize) -> Lanes {
    stretches.sort_by(|a, b| a.group.cmp(&b.group).then(a.lo.total_cmp(&b.lo)));
    let mut lanes: Vec<Vec<Stretch>> = Vec::new();
    for s in stretches.iter() {
        let clear =
            |lane: &Vec<Stretch>| !lane.iter().any(|o| o.group != s.group && overlaps(o, s));
        let joined = lanes
            .iter()
            .position(|lane| {
                clear(lane) && lane.iter().any(|o| o.group == s.group && overlaps(o, s))
            })
            .or_else(|| {
                lanes
                    .iter()
                    .position(|lane| !lane.iter().any(|o| overlaps(o, s)))
            });
        match joined {
            Some(i) => lanes[i].push(*s),
            None => lanes.push(vec![*s]),
        }
    }
    // Each lane: its members' offsets from the lane's near edge, and its width.
    let laid: Vec<(Vec<(usize, f32)>, f32)> = lanes
        .iter()
        .map(|lane| {
            let busiest = peak(lane);
            if busiest >= trunk_at {
                let w = trunk_width(u32::try_from(busiest).unwrap_or(u32::MAX));
                (lane.iter().map(|s| (s.route, w * 0.5)).collect(), w)
            } else {
                let (members, n) = slots(lane);
                #[allow(clippy::cast_precision_loss)]
                let at = |slot: usize| BAND_WIDTH * 0.5 + slot as f32 * PITCH;
                (
                    members.into_iter().map(|(r, slot)| (r, at(slot))).collect(),
                    side_by_side(n),
                )
            }
        })
        .collect();
    let widths: Vec<f32> = laid.iter().map(|(_, w)| *w).collect();
    let span = span(&widths);
    let mut at = -span * 0.5;
    let mut offset_of = HashMap::new();
    for (members, w) in &laid {
        for &(route, o) in members {
            offset_of.insert(route, at + o);
        }
        at += w + GAP;
    }
    Lanes { offset_of, span }
}

/// The width bands of `widths` take side by side, with gaps between them.
fn span(widths: &[f32]) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let gaps = widths.len().saturating_sub(1) as f32;
    widths.iter().sum::<f32>() + GAP * gaps
}

/// One end of a route: its tower, and the side it plugs into: +1 for the +x face.
#[derive(Clone, Copy, Debug)]
struct End {
    tower: ProcessId,
    side: f32,
}

/// One route: its two ends and its group.
#[derive(Clone, Copy, Debug)]
struct Route {
    a: End,
    b: End,
    group: Group,
}

/// The routes plugging into one tower face with one group: each as (route, end, heading),
/// heading being how far along z its other end lies.
#[derive(Default)]
struct Bundle {
    members: Vec<(usize, usize, f32)>,
}

impl Bundle {
    #[allow(clippy::cast_precision_loss)]
    fn mean_heading(&self) -> f32 {
        let sum: f32 = self.members.iter().map(|m| m.2).sum();
        sum / self.members.len().max(1) as f32
    }
}

/// One routing pass: the oriented routes, their ports, and every tray's lanes.
struct Plan<'a> {
    towers: &'a HashMap<ProcessId, Endpoint>,
    routes: Vec<Route>,
    /// Each (route, end)'s port: its z on the face, and its height above the floor.
    ports: HashMap<(usize, usize), (f32, f32)>,
    lanes: HashMap<Line, Lanes>,
    /// Each gap line as the tray it joins: parallel trays that would run into each other
    /// are laid out as one.
    snapped: HashMap<Line, Line>,
}

/// Most rounds of merging colliding trays before routing gives up and lays them out as
/// they are.
const MERGE_ROUNDS: usize = 8;

/// Parallel trays, on one floor and axis, that would run into each other: their stretches
/// overlap along them and their widths reach across the space between them. Returns pairs
/// of (kept, merged) lines.
fn colliding(
    trays: &HashMap<Line, Vec<Stretch>>,
    lanes: &HashMap<Line, Lanes>,
) -> Vec<(Line, Line)> {
    let mut by_axis: HashMap<(u32, bool), Vec<Line>> = HashMap::new();
    for line in trays.keys() {
        by_axis
            .entry((line.floor, line.along_x))
            .or_default()
            .push(*line);
    }
    let extent = |line: &Line| {
        trays[line]
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), s| {
                (lo.min(s.lo), hi.max(s.hi))
            })
    };
    let mut out = Vec::new();
    for mut group in by_axis.into_values() {
        group.sort_by_key(|l| l.at);
        for w in group.windows(2) {
            let (a, b) = (w[0], w[1]);
            let room = b.coord() - a.coord();
            let need = (lanes[&a].span + lanes[&b].span) * 0.5 + GAP;
            let ((alo, ahi), (blo, bhi)) = (extent(&a), extent(&b));
            if need > room && alo <= bhi && blo <= ahi {
                out.push((a, b));
            }
        }
    }
    out
}

impl<'a> Plan<'a> {
    /// Orients each relation from its lower identity, which leaves by its +x face, places
    /// the ports, and assigns every tray's lanes.
    fn new(
        towers: &'a HashMap<ProcessId, Endpoint>,
        relations: &[Relation],
        trunk_at: usize,
    ) -> Self {
        let routes: Vec<Route> = relations
            .iter()
            .filter(|r| r.a != r.b && towers.contains_key(&r.a) && towers.contains_key(&r.b))
            .map(|r| {
                let (a, b) = if r.a < r.b { (r.a, r.b) } else { (r.b, r.a) };
                Route {
                    a: End {
                        tower: a,
                        side: 1.0,
                    },
                    b: End {
                        tower: b,
                        side: -1.0,
                    },
                    group: (r.kind, towers[&a].category),
                }
            })
            .collect();
        let mut plan = Self {
            towers,
            ports: place_ports(towers, &routes, trunk_at),
            routes,
            lanes: HashMap::new(),
            snapped: HashMap::new(),
        };
        for _ in 0..MERGE_ROUNDS {
            let trays = plan.trays();
            plan.lanes = trays
                .iter()
                .map(|(line, stretches)| (*line, assign(&mut stretches.clone(), trunk_at)))
                .collect();
            let merges = colliding(&trays, &plan.lanes);
            if merges.is_empty() {
                break;
            }
            for (kept, merged) in merges {
                let head = plan.snapped.get(&kept).copied().unwrap_or(kept);
                for target in plan.snapped.values_mut().filter(|t| **t == merged) {
                    *target = head;
                }
                plan.snapped.insert(merged, head);
            }
        }
        plan
    }

    /// Every route's stretches, by the tray they run in.
    fn trays(&self) -> HashMap<Line, Vec<Stretch>> {
        let mut trays: HashMap<Line, Vec<Stretch>> = HashMap::new();
        for (i, r) in self.routes.iter().enumerate() {
            let [col_a, row, col_b] = self.lines(r);
            let (za, zb) = (self.ports[&(i, 0)].0, self.ports[&(i, 1)].0);
            let (xa, xb, rz) = (col_a.coord(), col_b.coord(), row.coord());
            // Into the first column from the port, beside the face on its low side; into the
            // row from that column; into the second column from the row.
            for (line, entry, exit, from_high) in [
                (col_a, za, rz, false),
                (row, xa, xb, rz < za),
                (col_b, rz, zb, xb < xa),
            ] {
                trays
                    .entry(line)
                    .or_default()
                    .push(Stretch::new(i, r.group, entry, exit, from_high));
            }
        }
        trays
    }

    /// The column tray beside end `e`'s face.
    fn column(&self, e: &End) -> f32 {
        self.towers[&e.tower].at.x + e.side * CELL.x * 0.5
    }

    /// A route's trays: the column beside its first end, the row it crosses along, and the
    /// column beside its second end. The row lies on the lower floor, in the gap on the
    /// second end's side of the first.
    fn lines(&self, r: &Route) -> [Line; 3] {
        self.raw_lines(r)
            .map(|line| self.snapped.get(&line).copied().unwrap_or(line))
    }

    /// A route's trays as its towers place them, before colliding trays are merged.
    fn raw_lines(&self, r: &Route) -> [Line; 3] {
        let (ta, tb) = (&self.towers[&r.a.tower], &self.towers[&r.b.tower]);
        let down = if tb.at.z + EPS < ta.at.z { -1.0 } else { 1.0 };
        [
            Line::new(ta.floor, false, self.column(&r.a)),
            Line::new(ta.floor.min(tb.floor), true, ta.at.z + down * CELL.y * 0.5),
            Line::new(tb.floor, false, self.column(&r.b)),
        ]
    }

    /// Where route `i` runs in `line`: its fixed coordinate.
    fn at(&self, line: Line, i: usize) -> f32 {
        line.coord() + self.lanes[&line].offset_of[&i]
    }

    /// Route `i`'s centreline: out of its first port, down, along its three trays (with a
    /// riser where it changes floor) and up into its second port.
    fn strand(&self, i: usize) -> Strand {
        let r = &self.routes[i];
        let (ta, tb) = (&self.towers[&r.a.tower], &self.towers[&r.b.tower]);
        let [col_a, row, col_b] = self.lines(r);
        let (xa, rz, xb) = (self.at(col_a, i), self.at(row, i), self.at(col_b, i));
        let ((za, ha), (zb, hb)) = (self.ports[&(i, 0)], self.ports[&(i, 1)]);
        let (ya, yb) = (floor_y(ta.floor) + LIFT, floor_y(tb.floor) + LIFT);
        let yr = floor_y(row.floor) + LIFT;
        let (face_a, face_b) = (ta.at.x + ta.half, tb.at.x - tb.half);
        let (top_a, top_b) = (ya - LIFT + ha, yb - LIFT + hb);
        let travel = if xb + EPS < xa { -1.0 } else { 1.0 };

        let mut points = vec![
            Vec3::new(face_a, top_a, za),
            Vec3::new(face_a + STUB, top_a, za),
            Vec3::new(face_a + STUB, ya, za),
            Vec3::new(xa, ya, za),
            Vec3::new(xa, ya, rz),
        ];
        if ta.floor > tb.floor {
            let x = xa + travel * RISER_RUN;
            points.extend([Vec3::new(x, ya, rz), Vec3::new(x, yr, rz)]);
        }
        if tb.floor > ta.floor {
            let x = xb - travel * RISER_RUN;
            points.extend([Vec3::new(x, yr, rz), Vec3::new(x, yb, rz)]);
        }
        points.extend([
            Vec3::new(xb, yb, rz),
            Vec3::new(xb, yb, zb),
            Vec3::new(face_b - STUB, yb, zb),
            Vec3::new(face_b - STUB, top_b, zb),
            Vec3::new(face_b, top_b, zb),
        ]);
        let points = simplify(points, None).0;
        Strand {
            counts: vec![1; points.len().saturating_sub(1)],
            radii: Vec::new(),
            points,
            group: r.group,
        }
    }

    /// Each tray's two edge rails, along the stretch its routes cover.
    fn rails(&self, strands: &[Strand]) -> Vec<Rail> {
        let mut extents: HashMap<Line, (f32, f32)> = HashMap::new();
        for (i, r) in self.routes.iter().enumerate() {
            for line in self.lines(r) {
                let fixed = self.at(line, i);
                let y = floor_y(line.floor) + LIFT;
                let on = |v: Vec3| {
                    let across = if line.along_x { v.z } else { v.x };
                    (v.y - y).abs() < EPS && (across - fixed).abs() < EPS
                };
                for w in strands[i].points.windows(2) {
                    if on(w[0]) && on(w[1]) {
                        let (a, b) = if line.along_x {
                            (w[0].x, w[1].x)
                        } else {
                            (w[0].z, w[1].z)
                        };
                        let e = extents.entry(line).or_insert((f32::MAX, f32::MIN));
                        *e = (e.0.min(a.min(b)), e.1.max(a.max(b)));
                    }
                }
            }
        }
        let mut rails = Vec::new();
        for (line, (lo, hi)) in extents {
            let half = self.lanes[&line].span * 0.5 + GAP;
            let y = floor_y(line.floor) + RAIL * 0.5;
            let len = hi - lo + BAND_WIDTH;
            let mid = (lo + hi) * 0.5;
            for edge in [-half, half] {
                let at = line.coord() + edge;
                rails.push(if line.along_x {
                    Rail {
                        centre: Vec3::new(mid, y, at),
                        size: Vec3::new(len, RAIL, RAIL),
                    }
                } else {
                    Rail {
                        centre: Vec3::new(at, y, mid),
                        size: Vec3::new(RAIL, RAIL, len),
                    }
                });
            }
        }
        rails
    }
}

/// Drops repeated points, and the middle of three in a line where both its segments carry
/// the same count; returns the points and, when given, their segments' counts.
fn simplify(points: Vec<Vec3>, counts: Option<Vec<u32>>) -> (Vec<Vec3>, Vec<u32>) {
    let counts = counts.unwrap_or_else(|| vec![1; points.len().saturating_sub(1)]);
    let mut out: Vec<Vec3> = Vec::with_capacity(points.len());
    let mut out_counts: Vec<u32> = Vec::with_capacity(counts.len());
    for (i, p) in points.into_iter().enumerate() {
        // The count of the segment arriving at `p`.
        let arriving = if i == 0 { 0 } else { counts[i - 1] };
        if out.last().is_some_and(|q| q.distance(p) < EPS) {
            continue;
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let straight = (b - a).normalize().dot((p - b).normalize()) > 1.0 - 1e-5;
            if straight && out_counts.last() == Some(&arriving) {
                out.pop();
                out_counts.pop();
            }
        }
        if !out.is_empty() {
            out_counts.push(arriving);
        }
        out.push(p);
    }
    (out, out_counts)
}

fn floor_y(floor: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let f = floor as f32;
    f * FLOOR_HEIGHT
}

/// Places ports: per tower face, at mid-height, from the middle out, one bundle per group
/// ordered by the direction its routes head so bands leave without crossing. A bundle below
/// `trunk_at` lays its buses side by side; a larger one shares one port as a trunk.
fn place_ports(
    towers: &HashMap<ProcessId, Endpoint>,
    routes: &[Route],
    trunk_at: usize,
) -> HashMap<(usize, usize), (f32, f32)> {
    let mut faces: HashMap<(ProcessId, bool), HashMap<Group, Bundle>> = HashMap::new();
    for (i, r) in routes.iter().enumerate() {
        for (end, e, other) in [(0, &r.a, &r.b), (1, &r.b, &r.a)] {
            let heading = towers[&other.tower].at.z - towers[&e.tower].at.z;
            faces
                .entry((e.tower, e.side > 0.0))
                .or_default()
                .entry(r.group)
                .or_default()
                .members
                .push((i, end, heading));
        }
    }
    let mut ports = HashMap::new();
    for ((tower, _), groups) in faces {
        let t = &towers[&tower];
        let mut bundles: Vec<(Group, Bundle)> = groups.into_iter().collect();
        bundles.sort_by(|a, b| {
            a.1.mean_heading()
                .total_cmp(&b.1.mean_heading())
                .then(a.0.cmp(&b.0))
        });
        let trunked = |b: &Bundle| b.members.len() >= trunk_at;
        let widths: Vec<f32> = bundles
            .iter()
            .map(|(_, b)| {
                if trunked(b) {
                    trunk_width(u32::try_from(b.members.len()).unwrap_or(u32::MAX))
                } else {
                    side_by_side(b.members.len())
                }
            })
            .collect();
        let mut near = t.at.z - span(&widths) * 0.5;
        for ((_, bundle), w) in bundles.iter_mut().zip(&widths) {
            bundle.members.sort_by(|a, b| a.2.total_cmp(&b.2));
            let whole = trunked(bundle);
            for (k, &(route, end, _)) in bundle.members.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let z = if whole {
                    near + w * 0.5
                } else {
                    near + BAND_WIDTH * 0.5 + k as f32 * PITCH
                };
                ports.insert((route, end), (z, t.top * 0.5));
            }
            near += w + GAP;
        }
    }
    ports
}

/// Splits every segment where buses of its group join or leave the same centreline, and
/// gives each piece the count of buses running along it.
fn count_shared(strands: &mut [Strand]) {
    // Collinear segments, keyed by group, direction and line; each as (strand, segment,
    // from, to) in distance along the direction.
    type Key = (Group, [i32; 3], [i32; 3]);
    let quantize = |v: Vec3, scale: f32| {
        #[allow(clippy::cast_possible_truncation)]
        let q = |c: f32| (c * scale).round() as i32;
        [q(v.x), q(v.y), q(v.z)]
    };
    let mut lines: HashMap<Key, Vec<(usize, usize, f32, f32)>> = HashMap::new();
    for (s, strand) in strands.iter().enumerate() {
        for (k, w) in strand.points.windows(2).enumerate() {
            let mut d = (w[1] - w[0]).normalize();
            let first = [d.x, d.y, d.z].into_iter().find(|c| c.abs() > 1e-4);
            if first.is_some_and(|c| c < 0.0) {
                d = -d;
            }
            let foot = w[0] - d * w[0].dot(d);
            let (a, b) = (w[0].dot(d), w[1].dot(d));
            lines
                .entry((strand.group, quantize(d, 1000.0), quantize(foot, 1000.0)))
                .or_default()
                .push((s, k, a, b));
        }
    }
    // strand -> segment -> the cut points inside it, with the count after each.
    let mut cuts: HashMap<(usize, usize), Vec<(f32, u32)>> = HashMap::new();
    let mut first: HashMap<(usize, usize), u32> = HashMap::new();
    for members in lines.values().filter(|m| m.len() > 1) {
        let mut ends: Vec<f32> = members.iter().flat_map(|m| [m.2, m.3]).collect();
        ends.sort_by(f32::total_cmp);
        ends.dedup_by(|a, b| (*a - *b).abs() < EPS);
        let count_at = |t: f32| {
            let n = members
                .iter()
                .filter(|m| m.2.min(m.3) - EPS <= t && t <= m.2.max(m.3) + EPS)
                .count();
            u32::try_from(n).unwrap_or(u32::MAX)
        };
        for &(s, k, a, b) in members {
            let forward = b >= a;
            let mut inside: Vec<f32> = ends
                .iter()
                .copied()
                .filter(|&t| t > a.min(b) + EPS && t < a.max(b) - EPS)
                .collect();
            if !forward {
                inside.reverse();
            }
            let step = if forward { EPS * 10.0 } else { -EPS * 10.0 };
            first.insert((s, k), count_at(a + step));
            cuts.insert(
                (s, k),
                inside
                    .into_iter()
                    .map(|t| (t, count_at(t + step)))
                    .collect(),
            );
        }
    }
    for (s, strand) in strands.iter_mut().enumerate() {
        let mut points = vec![strand.points[0]];
        let mut counts = Vec::new();
        for (k, w) in strand.points.windows(2).enumerate() {
            let d = (w[1] - w[0]).normalize();
            let sign = if [d.x, d.y, d.z].into_iter().find(|c| c.abs() > 1e-4) < Some(0.0) {
                -1.0
            } else {
                1.0
            };
            counts.push(first.get(&(s, k)).copied().unwrap_or(1));
            for &(t, n) in cuts.get(&(s, k)).map_or(&[][..], Vec::as_slice) {
                // `t` is along the canonical direction, which is `d` or its reverse.
                let along = t * sign - w[0].dot(d);
                points.push(w[0] + d * along);
                counts.push(n);
            }
            points.push(w[1]);
        }
        (strand.points, strand.counts) = simplify(points, Some(counts));
    }
}

/// A maximal straight horizontal run of a strand on a floor's plane, along x or z.
#[derive(Clone, Copy, Debug)]
struct Run {
    strand: usize,
    /// The run's first and last point indices.
    from: usize,
    to: usize,
    along_x: bool,
    y: f32,
    /// The fixed coordinate.
    at: f32,
    lo: f32,
    hi: f32,
    /// Its widest band, and its thickest.
    width: f32,
    height: f32,
}

/// The band width of a segment carrying `count` buses.
#[must_use]
pub fn width_of(count: u32) -> f32 {
    if count > 1 {
        trunk_width(count)
    } else {
        BAND_WIDTH
    }
}

/// The band thickness of a segment carrying `count` buses.
#[must_use]
pub fn height_of(count: u32) -> f32 {
    if count > 1 { TRUNK_HEIGHT } else { BAND_HEIGHT }
}

/// Every maximal straight horizontal run along x or z of every strand.
fn runs(strands: &[Strand]) -> Vec<Run> {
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
struct Span {
    lo: f32,
    hi: f32,
    rise: f32,
    ramp: f32,
}

/// The shortest slope a hop may take where a crossing sits near the end of its run.
const MIN_RAMP: f32 = 0.08;

/// A hump's height above its run at distance `t` along it.
fn profile(spans: &[Span], t: f32) -> f32 {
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
fn swing(strand: &Strand, run: &Run, x: f32, reach: f32) -> Option<(f32, f32)> {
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

/// Raises each run along z over every run along x it crosses on the same plane, with a
/// sloped hop either side, high enough to clear both bands; hops close together merge. A
/// crossed run that turns nearby swings its bend outside its line, and the hop covers it.
fn hump(strands: &mut [Strand]) {
    let runs = runs(strands);
    let mut raised: HashMap<(usize, usize), Vec<Span>> = HashMap::new();
    for z in runs.iter().filter(|r| !r.along_x) {
        for x in runs.iter().filter(|r| r.along_x) {
            if x.strand != z.strand
                && (x.y - z.y).abs() < EPS
                && x.lo < z.at - z.width * 0.5 - EPS
                && x.hi > z.at + z.width * 0.5 + EPS
                && z.lo < x.at - x.width * 0.5 - EPS
                && z.hi > x.at + x.width * 0.5 + EPS
            {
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
                raised.entry((z.strand, z.from)).or_default().push(Span {
                    lo,
                    hi,
                    rise: (x.height + z.height) * 0.5 + CLEAR,
                    ramp: RAMP,
                });
            }
        }
    }
    let by_start: HashMap<(usize, usize), Run> = runs
        .iter()
        .filter(|r| !r.along_x)
        .map(|r| ((r.strand, r.from), *r))
        .collect();
    // Each strand's raised spans, as distances along the whole strand, so a hop near a
    // corner may begin before it and climb through the turn.
    let mut per_strand: HashMap<usize, Vec<Span>> = HashMap::new();
    for ((s, from), spans) in raised {
        let run = by_start[&(s, from)];
        let p = &strands[s].points;
        let start = arc_length(p, from);
        let dir = (p[run.to].z - p[from].z).signum();
        let along = |z: f32| start + (z - p[from].z) * dir;
        for sp in spans {
            let (a, b) = (along(sp.lo), along(sp.hi));
            per_strand.entry(s).or_default().push(Span {
                lo: a.min(b),
                hi: a.max(b),
                ..sp
            });
        }
    }
    for (s, spans) in per_strand {
        raise(&mut strands[s], spans);
    }
}

/// Distance along `points` to point `k`.
fn arc_length(points: &[Vec3], k: usize) -> f32 {
    points[..=k].windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Raises `strand` over `spans` (distances along it): each hop's slopes stay on the level
/// stretch of floor it lies in, merging with hops close by, and points go in wherever its
/// height changes.
fn raise(strand: &mut Strand, mut spans: Vec<Span>) {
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
        sp.ramp = RAMP
            .min(sp.lo - floor_lo)
            .min(floor_hi - sp.hi)
            .max(MIN_RAMP);
    }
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

/// Centreline radius of a turn on the floor for the innermost bus of a junction.
pub const TURN_RADIUS: f32 = 0.5;
/// The tightest a junction's innermost turn gets when its legs are short.
const MIN_TURN: f32 = 0.05;
/// How far apart, across each leg, two buses turning together may lie: side by side, or
/// beside a trunk.
const BESIDE: f32 = 1.0;

/// One turn on the floor: which strand and point, and the corner itself.
#[derive(Clone, Copy, Debug)]
struct Turn {
    strand: usize,
    point: usize,
    at: Vec3,
    from: Vec3,
    to: Vec3,
}

/// Gives every bus turning on the floor a radius that grows with its distance from the
/// junction's inside, so buses turning together bend one inside the next, about one centre
/// when they lie as far apart on both legs; or, where the legs are too short for that, one
/// radius they all share.
fn nest(strands: &mut [Strand]) {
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

/// Routes every relation whose two endpoints are known; groups of `trunk_at` or more
/// sharing a port or a stretch of tray run as trunks.
#[must_use]
pub fn route(
    towers: &HashMap<ProcessId, Endpoint>,
    relations: &[Relation],
    trunk_at: usize,
) -> Routing {
    let plan = Plan::new(towers, relations, trunk_at.max(2));
    let mut strands: Vec<Strand> = (0..plan.routes.len()).map(|i| plan.strand(i)).collect();
    let rails = plan.rails(&strands);
    count_shared(&mut strands);
    // Radii first, so hops know how far a nearby bend swings; again after, as hops add
    // points (but no corners on the floor).
    nest(&mut strands);
    hump(&mut strands);
    nest(&mut strands);
    Routing { strands, rails }
}

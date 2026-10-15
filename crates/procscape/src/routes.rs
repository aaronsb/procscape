//! Bus routing (SPEC §9, ADR-301): every relation as a flat band that plugs into the side of
//! each endpoint's stack, bends down to the floor, and runs in trays along the gaps, humping
//! over the bands it crosses.
//!
//! Pure geometry: endpoints and relations in, one polyline per relation out, with its
//! corners still sharp; [`crate::sweep`] rounds them and builds the mesh. Members of a
//! bundle take adjacent slots in their lane, so a bundle reads as one band ruled into lanes.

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

/// A band's group: bands of one group sharing a stretch run side by side as a bundle.
pub type Group = (Kind, usize);

/// One relation's bus: its centreline from one port to the other, corners sharp.
#[derive(Clone, Debug, PartialEq)]
pub struct Strand {
    /// The centreline's corners, from the lower identity's port to the other's.
    pub points: Vec<Vec3>,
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
/// A band's width.
pub const BAND_WIDTH: f32 = 0.3;
/// Space between bundle members side by side: the lane line between them.
const SLOT_GAP: f32 = 0.04;
/// Distance between bundle members' centrelines.
const PITCH: f32 = BAND_WIDTH + SLOT_GAP;
/// Space between lanes, and the clearance a hump keeps.
const GAP: f32 = 0.1;
/// Height of a band's centre above its floor: its underside sits 0.1 up.
pub const LIFT: f32 = 0.15;
/// How far a hump raises a band: one band and 0.2 clear.
const HUMP: f32 = 0.3;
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
}

fn overlaps(a: &Stretch, b: &Stretch) -> bool {
    a.lo <= b.hi + EPS && b.lo <= a.hi + EPS
}

/// Where each route runs across one tray: its offset from the tray's line.
struct Lanes {
    offset_of: HashMap<usize, f32>,
    /// The tray's width across all its lanes.
    span: f32,
}

/// Assigns lanes by interval colouring in group order: a stretch joins a lane holding its
/// group on an overlapping stretch, else the first lane free over its whole stretch. Within
/// a lane, members take slots the same way, side by side.
fn assign(stretches: &mut [Stretch]) -> Lanes {
    stretches.sort_by(|a, b| a.group.cmp(&b.group).then(a.lo.total_cmp(&b.lo)));
    let mut lanes: Vec<Vec<Stretch>> = Vec::new();
    for s in stretches.iter() {
        let joined = lanes
            .iter()
            .position(|lane| lane.iter().any(|o| o.group == s.group && overlaps(o, s)))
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
    let slotted: Vec<(Vec<(usize, usize)>, usize)> = lanes.iter().map(|l| slots(l)).collect();
    #[allow(clippy::cast_precision_loss)]
    let widths: Vec<f32> = slotted
        .iter()
        .map(|(_, n)| *n as f32 * PITCH - SLOT_GAP)
        .collect();
    let span = span(&widths);
    let mut at = -span * 0.5;
    let mut offset_of = HashMap::new();
    for ((members, _), w) in slotted.iter().zip(&widths) {
        for &(route, slot) in members {
            #[allow(clippy::cast_precision_loss)]
            let o = at + BAND_WIDTH * 0.5 + slot as f32 * PITCH;
            offset_of.insert(route, o);
        }
        at += w + GAP;
    }
    Lanes { offset_of, span }
}

/// Each stretch's slot within its lane, by interval colouring, and the slots used.
fn slots(lane: &[Stretch]) -> (Vec<(usize, usize)>, usize) {
    let mut taken: Vec<Vec<Stretch>> = Vec::new();
    let mut out = Vec::with_capacity(lane.len());
    for s in lane {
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
    (out, taken.len().max(1))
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
}

impl<'a> Plan<'a> {
    /// Orients each relation from its lower identity, which leaves by its +x face, places
    /// the ports, and assigns every tray's lanes.
    fn new(towers: &'a HashMap<ProcessId, Endpoint>, relations: &[Relation]) -> Self {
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
            ports: place_ports(towers, &routes),
            routes,
            lanes: HashMap::new(),
        };
        let mut trays: HashMap<Line, Vec<Stretch>> = HashMap::new();
        for (i, r) in plan.routes.iter().enumerate() {
            let [col_a, row, col_b] = plan.lines(r);
            let (za, zb) = (plan.ports[&(i, 0)].0, plan.ports[&(i, 1)].0);
            let (xa, xb) = (col_a.coord(), col_b.coord());
            for (line, p, q) in [
                (col_a, za, row.coord()),
                (row, xa, xb),
                (col_b, row.coord(), zb),
            ] {
                trays.entry(line).or_default().push(Stretch {
                    route: i,
                    group: r.group,
                    lo: p.min(q),
                    hi: p.max(q),
                });
            }
        }
        plan.lanes = trays
            .iter_mut()
            .map(|(line, stretches)| (*line, assign(stretches)))
            .collect();
        plan
    }

    /// The column tray beside end `e`'s face.
    fn column(&self, e: &End) -> f32 {
        self.towers[&e.tower].at.x + e.side * CELL.x * 0.5
    }

    /// A route's trays: the column beside its first end, the row it crosses along, and the
    /// column beside its second end. The row lies on the lower floor, in the gap on the
    /// second end's side of the first.
    fn lines(&self, r: &Route) -> [Line; 3] {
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
        Strand {
            points: simplify(points),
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

/// Drops repeated points and the middle of three in a line.
fn simplify(points: Vec<Vec3>) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::with_capacity(points.len());
    for p in points {
        if out.last().is_some_and(|q| q.distance(p) < EPS) {
            continue;
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            if (b - a).normalize().dot((p - b).normalize()) > 1.0 - 1e-5 {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

fn floor_y(floor: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let f = floor as f32;
    f * FLOOR_HEIGHT
}

/// Places ports: per tower face, at mid-height, side by side across the face from the
/// middle out, bundles of one group together and ordered by the direction their routes
/// head, so bands leave without crossing their neighbours.
fn place_ports(
    towers: &HashMap<ProcessId, Endpoint>,
    routes: &[Route],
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
        #[allow(clippy::cast_precision_loss)]
        let widths: Vec<f32> = bundles
            .iter()
            .map(|(_, b)| b.members.len() as f32 * PITCH - SLOT_GAP)
            .collect();
        let mut z = t.at.z - span(&widths) * 0.5 + BAND_WIDTH * 0.5;
        for ((_, bundle), w) in bundles.iter_mut().zip(&widths) {
            bundle.members.sort_by(|a, b| a.2.total_cmp(&b.2));
            let start = z;
            for (k, &(route, end, _)) in bundle.members.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                ports.insert((route, end), (start + k as f32 * PITCH, t.top * 0.5));
            }
            z = start + w + GAP;
        }
    }
    ports
}

/// A straight piece of a strand on a floor's plane, along x or z.
#[derive(Clone, Copy, Debug)]
struct Flat {
    strand: usize,
    /// Index of the segment's first point in its strand.
    segment: usize,
    along_x: bool,
    y: f32,
    /// The fixed coordinate.
    at: f32,
    lo: f32,
    hi: f32,
}

/// Every straight horizontal piece of every strand.
fn flats(strands: &[Strand]) -> Vec<Flat> {
    let mut out = Vec::new();
    for (s, strand) in strands.iter().enumerate() {
        for (segment, w) in strand.points.windows(2).enumerate() {
            let (p, q) = (w[0], w[1]);
            if (p.y - q.y).abs() > EPS {
                continue;
            }
            let along_x = (p.z - q.z).abs() < EPS;
            let along_z = (p.x - q.x).abs() < EPS;
            if along_x == along_z {
                continue;
            }
            let (at, a, b) = if along_x {
                (p.z, p.x, q.x)
            } else {
                (p.x, p.z, q.z)
            };
            out.push(Flat {
                strand: s,
                segment,
                along_x,
                y: p.y,
                at,
                lo: a.min(b),
                hi: a.max(b),
            });
        }
    }
    out
}

/// Where each run along z crosses a run along x on its plane: strand, segment, and the
/// crossing runs' z.
fn crossings(strands: &[Strand]) -> HashMap<usize, Vec<(usize, Vec<f32>)>> {
    let flats = flats(strands);
    let half = BAND_WIDTH * 0.5;
    let mut found: HashMap<(usize, usize), Vec<f32>> = HashMap::new();
    for z in flats.iter().filter(|f| !f.along_x) {
        for x in flats.iter().filter(|f| f.along_x) {
            if x.strand != z.strand
                && (x.y - z.y).abs() < EPS
                && x.lo < z.at - half - EPS
                && x.hi > z.at + half + EPS
                && z.lo < x.at - half - EPS
                && z.hi > x.at + half + EPS
            {
                found.entry((z.strand, z.segment)).or_default().push(x.at);
            }
        }
    }
    let mut by_strand: HashMap<usize, Vec<(usize, Vec<f32>)>> = HashMap::new();
    for ((s, segment), at) in found {
        by_strand.entry(s).or_default().push((segment, at));
    }
    by_strand
}

/// The hop over crossings at `at` on the run from `p` to `q`: up a slope before each,
/// across above, and down after; hops close together merge into one.
fn hops(p: Vec3, q: Vec3, at: &[f32]) -> Vec<Vec3> {
    let half = BAND_WIDTH * 0.5;
    let dir = (q.z - p.z).signum();
    let mut spans: Vec<(f32, f32)> = at
        .iter()
        .map(|c| (c - half - GAP, c + half + GAP))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f32, f32)> = Vec::new();
    for sp in spans {
        match merged.last_mut() {
            Some(last) if sp.0 <= last.1 + 2.0 * RAMP => last.1 = last.1.max(sp.1),
            _ => merged.push(sp),
        }
    }
    if dir < 0.0 {
        merged.reverse();
    }
    let (lo, hi) = (p.z.min(q.z), p.z.max(q.z));
    let mut out = Vec::new();
    for (a, b) in merged {
        let (enter, leave) = if dir > 0.0 { (a, b) } else { (b, a) };
        for (z, up) in [
            ((enter - dir * RAMP).clamp(lo, hi), 0.0),
            (enter, HUMP),
            (leave, HUMP),
            ((leave + dir * RAMP).clamp(lo, hi), 0.0),
        ] {
            out.push(Vec3::new(p.x, p.y + up, z));
        }
    }
    out
}

/// Raises each run along z over every run along x it crosses on the same plane.
fn hump(strands: &mut [Strand]) {
    for (s, mut segments) in crossings(strands) {
        // Later segments first, so earlier indices stay valid as points go in.
        segments.sort_by_key(|s| std::cmp::Reverse(s.0));
        let points = &mut strands[s].points;
        for (segment, at) in segments {
            let hop = hops(points[segment], points[segment + 1], &at);
            let at = segment + 1;
            points.splice(at..at, hop);
        }
        *points = simplify(std::mem::take(points));
    }
}

/// Routes every relation whose two endpoints are known.
#[must_use]
pub fn route(towers: &HashMap<ProcessId, Endpoint>, relations: &[Relation]) -> Routing {
    let plan = Plan::new(towers, relations);
    let mut strands: Vec<Strand> = (0..plan.routes.len()).map(|i| plan.strand(i)).collect();
    let rails = plan.rails(&strands);
    hump(&mut strands);
    Routing { strands, rails }
}

//! Bus routing (SPEC §9, ADR-301): every relation as a flat band that plugs into the side of
//! each endpoint's stack, bends down to the floor, and runs in trays along the gaps, humping
//! over the bands it crosses.
//!
//! Pure geometry: endpoints and relations in, boxes out. Corners are square here; the swept
//! mesh with curved bends replaces the boxes later.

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
    /// Centre of the tower's base, on its floor.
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

/// What a box is part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// A bus, colored by category, patterned by kind.
    Bus {
        /// Category index.
        category: usize,
        /// Relation kind.
        kind: Kind,
    },
    /// A tray's edge rail.
    Rail,
}

/// One box of the drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// Centre.
    pub centre: Vec3,
    /// Size along x, y, z.
    pub size: Vec3,
    /// What it draws.
    pub part: Part,
}

/// Band thickness.
pub const BAND_HEIGHT: f32 = 0.1;
/// A single band's width.
pub const BAND_WIDTH: f32 = 0.3;
/// Space between bands side by side, and the clearance a hump keeps.
const GAP: f32 = 0.1;
/// Height of a band's centre above its floor: its underside sits 0.1 up.
const LIFT: f32 = 0.15;
/// How far a hump raises a band: one band and 0.2 clear.
const HUMP: f32 = 0.3;
/// How far a port's stub reaches out of the face before the band bends down.
const STUB: f32 = 0.4;
/// Rail size across and up.
const RAIL: f32 = 0.05;
/// Tolerance for coordinates that should coincide.
const EPS: f32 = 1e-3;

/// A bundle of `n` bands: wider, never taller (ADR-301 §2).
#[must_use]
pub fn bundle_width(n: usize) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let n = n.max(1) as f32;
    (BAND_WIDTH * (1.0 + 0.5 * n.log2())).min(1.2)
}

/// A band's group: bands of one group sharing a stretch merge into a bundle.
type Group = (Kind, usize);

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

/// The lanes of one tray: each stretch's lane, and each lane's offset from the tray's line.
struct Lanes {
    lane_of: HashMap<usize, usize>,
    offsets: Vec<f32>,
    widths: Vec<f32>,
}

/// Assigns lanes by interval colouring in group order: a stretch joins a lane holding its
/// group on an overlapping stretch, else the first lane free over its whole stretch.
fn assign(stretches: &mut [Stretch]) -> Lanes {
    stretches.sort_by(|a, b| a.group.cmp(&b.group).then(a.lo.total_cmp(&b.lo)));
    let overlaps = |a: &Stretch, b: &Stretch| a.lo <= b.hi + EPS && b.lo <= a.hi + EPS;
    let mut lanes: Vec<Vec<Stretch>> = Vec::new();
    let mut lane_of = HashMap::new();
    for s in stretches.iter() {
        let joined = lanes
            .iter()
            .position(|lane| lane.iter().any(|o| o.group == s.group && overlaps(o, s)))
            .or_else(|| {
                lanes
                    .iter()
                    .position(|lane| !lane.iter().any(|o| overlaps(o, s)))
            });
        let i = joined.unwrap_or_else(|| {
            lanes.push(Vec::new());
            lanes.len() - 1
        });
        lanes[i].push(*s);
        lane_of.insert(s.route, i);
    }
    let widths: Vec<f32> = lanes.iter().map(|l| bundle_width(peak(l))).collect();
    let mut at = -span(&widths) * 0.5;
    let offsets = widths
        .iter()
        .map(|w| {
            let centre = at + w * 0.5;
            at += w + GAP;
            centre
        })
        .collect();
    Lanes {
        lane_of,
        offsets,
        widths,
    }
}

/// The width bands of `widths` take side by side, with gaps between them.
fn span(widths: &[f32]) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let gaps = widths.len().saturating_sub(1) as f32;
    widths.iter().sum::<f32>() + GAP * gaps
}

impl Lanes {
    /// The tray's width across all its lanes.
    fn span(&self) -> f32 {
        span(&self.widths)
    }
}

/// The most stretches of one lane over any point.
fn peak(lane: &[Stretch]) -> usize {
    pieces(lane).iter().map(|p| p.2).max().unwrap_or(1)
}

/// A lane's stretches cut where their count changes: `(lo, hi, count)`.
fn pieces(lane: &[Stretch]) -> Vec<(f32, f32, usize)> {
    let mut cuts: Vec<f32> = lane.iter().flat_map(|s| [s.lo, s.hi]).collect();
    cuts.sort_by(f32::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < EPS);
    cuts.windows(2)
        .filter_map(|w| {
            let mid = (w[0] + w[1]) * 0.5;
            let n = lane.iter().filter(|s| s.lo <= mid && mid <= s.hi).count();
            (n > 0).then_some((w[0], w[1], n))
        })
        .collect()
}

/// One end of a route: its tower, the side it plugs into, and its port.
#[derive(Clone, Copy, Debug)]
struct End {
    tower: ProcessId,
    /// +1 for the +x face, -1 for the -x face.
    side: f32,
}

/// A port: where a bundle of a tower's routes plugs into one face.
#[derive(Clone, Copy, Debug)]
struct Port {
    z: f32,
    height: f32,
    n: usize,
}

/// A horizontal run that may need humps: along x or along z at height `y` on `floor`.
#[derive(Clone, Copy, Debug)]
struct Run {
    floor: u32,
    along_x: bool,
    /// The fixed coordinate.
    at: f32,
    lo: f32,
    hi: f32,
    y: f32,
    width: f32,
    part: Part,
}

/// One route: its two ends and its group.
#[derive(Clone, Copy, Debug)]
struct Route {
    a: End,
    b: End,
    group: Group,
}

/// The routes plugging into one tower face with one group: each as (route, end), and the
/// sum of how far their other ends lie along z.
#[derive(Default)]
struct Bundle {
    members: Vec<(usize, usize)>,
    heading: f32,
}

impl Bundle {
    #[allow(clippy::cast_precision_loss)]
    fn mean_heading(&self) -> f32 {
        self.heading / self.members.len().max(1) as f32
    }
}

/// One routing pass: the oriented routes, their ports, and every tray's lanes.
struct Plan<'a> {
    towers: &'a HashMap<ProcessId, Endpoint>,
    routes: Vec<Route>,
    ports: HashMap<(usize, usize), Port>,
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
            let (za, zb) = (plan.ports[&(i, 0)].z, plan.ports[&(i, 1)].z);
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

    /// Where route `i`'s lane in `line` runs: its fixed coordinate.
    fn lane_at(&self, line: Line, i: usize) -> f32 {
        let l = &self.lanes[&line];
        line.coord() + l.offsets[l.lane_of[&i]]
    }

    /// Where each route actually runs in each tray, by lane: between the lanes it turns
    /// into, each end reaching across the lane it meets so square corners close.
    fn drawn(&self) -> HashMap<(Line, usize), Vec<Stretch>> {
        let mut drawn: HashMap<(Line, usize), Vec<Stretch>> = HashMap::new();
        for (i, r) in self.routes.iter().enumerate() {
            let lines = self.lines(r);
            let [xa, row_z, xb] = lines.map(|line| self.lane_at(line, i));
            let (za, zb) = (self.ports[&(i, 0)].z, self.ports[&(i, 1)].z);
            for (line, p, q) in [
                (lines[0], za, row_z),
                (lines[1], xa, xb),
                (lines[2], row_z, zb),
            ] {
                let lane = self.lanes[&line].lane_of[&i];
                let half = self.lanes[&line].widths[lane] * 0.5;
                drawn.entry((line, lane)).or_default().push(Stretch {
                    route: i,
                    group: r.group,
                    lo: p.min(q) - half,
                    hi: p.max(q) + half,
                });
            }
        }
        drawn
    }

    /// The tray lanes, each piece as wide as the bands it carries, and each tray's rails.
    fn tray_runs(&self, runs: &mut Vec<Run>) {
        let mut extents: HashMap<Line, (f32, f32)> = HashMap::new();
        for ((line, lane), members) in &self.drawn() {
            let part = Part::Bus {
                category: members[0].group.1,
                kind: members[0].group.0,
            };
            for (lo, hi, n) in pieces(members) {
                let e = extents.entry(*line).or_insert((f32::MAX, f32::MIN));
                *e = (e.0.min(lo), e.1.max(hi));
                runs.push(Run {
                    floor: line.floor,
                    along_x: line.along_x,
                    at: line.coord() + self.lanes[line].offsets[*lane],
                    lo,
                    hi,
                    y: floor_y(line.floor) + LIFT,
                    width: bundle_width(n),
                    part,
                });
            }
        }
        for (line, (lo, hi)) in extents {
            let half = self.lanes[&line].span() * 0.5 + GAP;
            for edge in [-half, half] {
                runs.push(Run {
                    floor: line.floor,
                    along_x: line.along_x,
                    at: line.coord() + edge,
                    lo,
                    hi,
                    y: floor_y(line.floor) + RAIL * 0.5,
                    width: RAIL,
                    part: Part::Rail,
                });
            }
        }
    }

    /// Each port's stub, drop and floor run out to its column lane, once per port.
    fn port_runs(&self, boxes: &mut Vec<Piece>, runs: &mut Vec<Run>) {
        let mut done = std::collections::HashSet::new();
        for (i, r) in self.routes.iter().enumerate() {
            let part = Part::Bus {
                category: r.group.1,
                kind: r.group.0,
            };
            let [col_a, _, col_b] = self.lines(r);
            for (end, e, column) in [(0, &r.a, col_a), (1, &r.b, col_b)] {
                let p = self.ports[&(i, end)];
                if !done.insert((e.tower, e.side.to_bits(), p.z.to_bits())) {
                    continue;
                }
                let t = &self.towers[&e.tower];
                let base = floor_y(t.floor);
                let face = t.at.x + e.side * t.half;
                let out = face + e.side * STUB;
                let w = bundle_width(p.n);
                let top = base + p.height;
                boxes.push(boxed(
                    Vec3::new((face + out) * 0.5, top, p.z),
                    Vec3::new(STUB, BAND_HEIGHT, w),
                    part,
                ));
                boxes.push(boxed(
                    Vec3::new(out, (top + base + LIFT) * 0.5, p.z),
                    Vec3::new(BAND_HEIGHT, top - base - LIFT + BAND_HEIGHT, w),
                    part,
                ));
                let lane_x = self.lane_at(column, i);
                let reach = w * 0.5;
                runs.push(Run {
                    floor: t.floor,
                    along_x: true,
                    at: p.z,
                    lo: out.min(lane_x) - if e.side < 0.0 { reach } else { 0.0 },
                    hi: out.max(lane_x) + if e.side > 0.0 { reach } else { 0.0 },
                    y: base + LIFT,
                    width: w,
                    part,
                });
            }
        }
    }

    /// A riser for each route between floors, at the corner nearest its upper end.
    fn risers(&self, boxes: &mut Vec<Piece>) {
        for (i, r) in self.routes.iter().enumerate() {
            let (fa, fb) = (self.towers[&r.a.tower].floor, self.towers[&r.b.tower].floor);
            if fa == fb {
                continue;
            }
            let [col_a, row, col_b] = self.lines(r);
            let column = if fb > fa { col_b } else { col_a };
            let (x, z) = (self.lane_at(column, i), self.lane_at(row, i));
            let (y0, y1) = (floor_y(fa.min(fb)), floor_y(fa.max(fb)));
            boxes.push(boxed(
                Vec3::new(x, (y0 + y1) * 0.5 + LIFT, z),
                Vec3::new(BAND_WIDTH, y1 - y0 + BAND_HEIGHT, BAND_WIDTH),
                Part::Bus {
                    category: r.group.1,
                    kind: r.group.0,
                },
            ));
        }
    }
}

/// Routes every relation whose two endpoints are known, and returns the boxes to draw.
#[must_use]
pub fn route(towers: &HashMap<ProcessId, Endpoint>, relations: &[Relation]) -> Vec<Piece> {
    let plan = Plan::new(towers, relations);
    let (mut boxes, mut runs) = (Vec::new(), Vec::new());
    plan.tray_runs(&mut runs);
    plan.port_runs(&mut boxes, &mut runs);
    plan.risers(&mut boxes);
    boxes.extend(hump(&runs));
    boxes
}

fn floor_y(floor: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let f = floor as f32;
    f * FLOOR_HEIGHT
}

fn boxed(centre: Vec3, size: Vec3, part: Part) -> Piece {
    Piece { centre, size, part }
}

/// Places ports: per tower face, one port per group, side by side across the face at
/// mid-height, spreading out from the middle as more are needed. Ports are ordered by the
/// direction their routes head, so bands leave without crossing their neighbours.
fn place_ports(
    towers: &HashMap<ProcessId, Endpoint>,
    routes: &[Route],
) -> HashMap<(usize, usize), Port> {
    let mut faces: HashMap<(ProcessId, bool), HashMap<Group, Bundle>> = HashMap::new();
    for (i, r) in routes.iter().enumerate() {
        for (end, e, other) in [(0, &r.a, &r.b), (1, &r.b, &r.a)] {
            let bundle = faces
                .entry((e.tower, e.side > 0.0))
                .or_default()
                .entry(r.group)
                .or_default();
            bundle.members.push((i, end));
            bundle.heading += towers[&other.tower].at.z - towers[&e.tower].at.z;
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
        let widths: Vec<f32> = bundles
            .iter()
            .map(|(_, b)| bundle_width(b.members.len()))
            .collect();
        let mut z = t.at.z - span(&widths) * 0.5;
        for ((_, bundle), w) in bundles.iter().zip(&widths) {
            let port = Port {
                z: z + w * 0.5,
                height: t.top * 0.5,
                n: bundle.members.len(),
            };
            z += w + GAP;
            for &key in &bundle.members {
                ports.insert(key, port);
            }
        }
    }
    ports
}

/// Turns runs into boxes, raising each run along z over every run along x it crosses.
fn hump(runs: &[Run]) -> Vec<Piece> {
    let mut out = Vec::new();
    for r in runs {
        let mut humps: Vec<(f32, f32)> = Vec::new();
        if !r.along_x && matches!(r.part, Part::Bus { .. }) {
            for c in runs.iter().filter(|c| {
                c.along_x
                    && c.floor == r.floor
                    && matches!(c.part, Part::Bus { .. })
                    && c.lo < r.at - r.width * 0.5 - EPS
                    && c.hi > r.at + r.width * 0.5 + EPS
                    && r.lo < c.at - c.width * 0.5 - EPS
                    && r.hi > c.at + c.width * 0.5 + EPS
            }) {
                humps.push((c.at - c.width * 0.5 - GAP, c.at + c.width * 0.5 + GAP));
            }
        }
        humps.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f32, f32)> = Vec::new();
        for h in humps {
            match merged.last_mut() {
                Some(last) if h.0 <= last.1 + HUMP => last.1 = last.1.max(h.1),
                _ => merged.push(h),
            }
        }
        let mut at = r.lo;
        for (lo, hi) in merged.iter().map(|&(lo, hi)| (lo.max(r.lo), hi.min(r.hi))) {
            out.push(run_box(r, at, lo, r.y));
            out.push(run_box(r, lo, hi, r.y + HUMP));
            for edge in [lo, hi] {
                let centre = along(r, edge, r.y + HUMP * 0.5);
                out.push(boxed(
                    centre,
                    if r.along_x {
                        Vec3::new(BAND_HEIGHT, HUMP + BAND_HEIGHT, r.width)
                    } else {
                        Vec3::new(r.width, HUMP + BAND_HEIGHT, BAND_HEIGHT)
                    },
                    r.part,
                ));
            }
            at = hi;
        }
        out.push(run_box(r, at, r.hi, r.y));
    }
    out.retain(|p| p.size.min_element() > EPS);
    out
}

/// The point `t` along run `r` at height `y`.
fn along(r: &Run, t: f32, y: f32) -> Vec3 {
    if r.along_x {
        Vec3::new(t, y, r.at)
    } else {
        Vec3::new(r.at, y, t)
    }
}

/// The box of run `r` from `lo` to `hi` at height `y`.
fn run_box(r: &Run, lo: f32, hi: f32, y: f32) -> Piece {
    let len = (hi - lo).max(0.0);
    let height = if matches!(r.part, Part::Rail) {
        RAIL
    } else {
        BAND_HEIGHT
    };
    boxed(
        along(r, (lo + hi) * 0.5, y),
        if r.along_x {
            Vec3::new(len, height, r.width)
        } else {
            Vec3::new(r.width, height, len)
        },
        r.part,
    )
}

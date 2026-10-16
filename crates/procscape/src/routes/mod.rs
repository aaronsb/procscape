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

use std::collections::{BTreeSet, HashMap};

use bevy::math::Vec3;
use procscape_layout::{CELL, FLOOR_HEIGHT};
use procscape_protocol::ProcessId;

mod bundle;
mod busy;
mod hops;
mod lanes;
mod levels;
#[cfg(test)]
pub use levels::GRADES;
pub use levels::{LEVEL_PITCH, MAX_LEVELS};
mod ports;
mod trunks;
mod turns;

pub use busy::Traffic;
use hops::hump;
use lanes::{Lanes, Line, MERGE_ROUNDS, Stretch, assign, colliding, span};
use ports::place_ports;
use trunks::count_shared;
pub use turns::TURN_RADIUS;
use turns::nest;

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

impl Kind {
    /// Every kind, in tray order.
    pub const ALL: [Self; 4] = [Self::Unix, Self::Pipe, Self::Inet, Self::Shared];

    /// The kind's name in the legend.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Unix => "unix socket",
            Self::Pipe => "pipe",
            Self::Inet => "network socket",
            Self::Shared => "shared resource",
        }
    }
}

/// A connection between two processes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relation {
    /// One end; for a pipe, the writer.
    pub a: ProcessId,
    /// The other end; for a pipe, the reader.
    pub b: ProcessId,
    /// What connects them.
    pub kind: Kind,
    /// Whether every object behind it was inferred rather than confirmed (ADR-200): drawn
    /// without direction marks, and named inferred in the details panel.
    pub candidate: bool,
}

/// A relation's key (ADR-200 decision 5): its two ends, `a` a pipe's writer, and its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BusKey {
    /// One end; for a pipe, the writer.
    pub a: ProcessId,
    /// The other end; for a pipe, the reader.
    pub b: ProcessId,
    /// What connects them.
    pub kind: Kind,
}

impl BusKey {
    /// The key of `relation`.
    #[must_use]
    pub fn of(relation: &Relation) -> Self {
        Self {
            a: relation.a,
            b: relation.b,
            kind: relation.kind,
        }
    }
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
    /// Whether the relation's `a` is the other end, so a pipe's data runs against the
    /// points' order.
    pub reversed: bool,
    /// Whether the relation was inferred rather than confirmed.
    pub candidate: bool,
    /// Its kind and category.
    pub group: Group,
    /// Which relation it draws: its index in the relations given to [`route`].
    pub relation: usize,
    /// Its cruise level above the floor's tray plane, 0 on the plane; always 0 with levels
    /// off.
    pub level: u32,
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
    /// How many routes took a path over the tray graph rather than the fixed shape: a
    /// desire path, or a way round a tower's box.
    pub bundled: usize,
    /// How many times a band humps over another: crossings on a floor's plane.
    pub crossings: usize,
    /// How many levels the busiest floor needed; 0 with levels off.
    pub levels: u32,
    /// How many sets of routes (a trunk counts once) found no free level under the cap and
    /// share one with routes they meet, humping where they cross.
    pub over_levels: usize,
    /// With `levels auto`, each floor's crossings as humps would draw them, and whether it
    /// took levels; empty otherwise.
    pub floors: Vec<Traffic>,
}

impl Routing {
    /// The floors whose buses took flight levels with `levels auto`, for the next pass's
    /// hysteresis.
    #[must_use]
    pub fn busy(&self) -> BTreeSet<u32> {
        self.floors
            .iter()
            .filter(|t| t.busy)
            .map(|t| t.floor)
            .collect()
    }
}

/// Where buses cross (ADR-314 §2): humping on the tray plane, or passing at flight levels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Levels {
    /// Every floor quiet: buses run on the tray plane and hump where they cross.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket forces a mode
    Off,
    /// Levels only on busy floors, where crossings are dense or humps would washboard;
    /// quiet floors hump.
    #[default]
    Auto,
    /// Every floor busy: buses cruise at flight levels, and hump only past the cap.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket forces a mode
    On,
}

#[cfg_attr(not(feature = "dev"), allow(dead_code))] // the dev socket names the modes
impl Levels {
    /// Every mode, off to on.
    pub const ALL: [Self; 3] = [Self::Off, Self::Auto, Self::On];

    /// Its name at the dev socket.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Auto => "auto",
            Self::On => "on",
        }
    }
}

/// Whether long buses route over the tray graph along desire paths by default
/// (see the `bundle` module); `bundling off` at the dev socket compares the fixed shape.
pub const BUNDLING: bool = true;
/// Where buses cross by default: flight levels on busy floors only, humps elsewhere;
/// `levels off` and `levels on` at the dev socket force every floor one way.
pub const LEVELS: Levels = Levels::Auto;

/// How a routing pass lays buses out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// Groups this large sharing a port or a stretch of tray run as one trunk.
    pub trunk_at: usize,
    /// Whether long buses take desire paths over the tray graph.
    pub bundling: bool,
    /// Which floors' buses cruise at flight levels instead of humping where they cross.
    pub levels: Levels,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            trunk_at: TRUNK_AT,
            bundling: BUNDLING,
            levels: LEVELS,
        }
    }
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

/// One end of a route: its tower, and the side it plugs into: +1 for the +x face.
#[derive(Clone, Copy, Debug)]
struct End {
    tower: ProcessId,
    side: f32,
}

/// One route: its two ends, its group, whether the relation runs from `b` to `a`, whether it
/// was inferred, and the relation's index.
#[derive(Clone, Copy, Debug)]
struct Route {
    a: End,
    b: End,
    group: Group,
    reversed: bool,
    candidate: bool,
    relation: usize,
}

/// One routing pass: the oriented routes, their ports and trays, and every tray's lanes.
struct Plan<'a> {
    towers: &'a HashMap<ProcessId, Endpoint>,
    routes: Vec<Route>,
    /// Each route's trays as its towers place them, before colliding trays are merged:
    /// columns and rows alternating, a column first and last.
    paths: Vec<Vec<Line>>,
    /// How many routes took a desire path.
    bundled: usize,
    /// Each (route, end)'s port: its z on the face, and its height above the floor.
    ports: HashMap<(usize, usize), (f32, f32)>,
    lanes: HashMap<Line, Lanes>,
    /// Each gap line as the tray it joins: parallel trays that would run into each other
    /// are laid out as one.
    snapped: HashMap<Line, Line>,
}

impl<'a> Plan<'a> {
    /// Orients each relation from its lower identity, which leaves by its +x face, places
    /// the ports, and picks each route's trays (desire paths for long ones when `bundling`);
    /// [`Plan::settle`] then assigns every tray's lanes.
    fn new(
        towers: &'a HashMap<ProcessId, Endpoint>,
        relations: &[Relation],
        trunk_at: usize,
        bundling: bool,
    ) -> Self {
        let routes: Vec<Route> = relations
            .iter()
            .enumerate()
            .filter(|(_, r)| r.a != r.b && towers.contains_key(&r.a) && towers.contains_key(&r.b))
            .map(|(relation, r)| {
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
                    reversed: a != r.a,
                    candidate: r.candidate,
                    relation,
                }
            })
            .collect();
        let ports = place_ports(towers, &routes, trunk_at);
        let fixed: Vec<Vec<Line>> = routes
            .iter()
            .map(|r| fixed_lines(towers, r).to_vec())
            .collect();
        let mut paths = fixed;
        let bundled = bundle::desire_paths(towers, &routes, &ports, &mut paths, bundling);
        Self {
            towers,
            ports,
            routes,
            paths,
            bundled,
            lanes: HashMap::new(),
            snapped: HashMap::new(),
        }
    }

    /// Lays out every tray's lanes from the routes' own trays, merging trays that would run
    /// into each other in up to `rounds` rounds, except on a `busy` floor, where their buses
    /// take different levels instead, and where the merged tray would come within a tower's
    /// grown box.
    fn settle(&mut self, trunk_at: usize, rounds: usize, busy: &BTreeSet<u32>) {
        self.snapped.clear();
        for _ in 0..rounds {
            self.lay_out(trunk_at);
            let trays = self.trays();
            let mut merges = colliding(&trays, &self.lanes);
            merges.retain(|(a, _)| !busy.contains(&a.floor));
            if self.merge(&merges, &trays) == 0 {
                return;
            }
        }
        // Out of rounds: lay out the last merge's trays as they stand.
        self.lay_out(trunk_at);
    }

    /// Every route's centreline on its floors' tray planes, with each segment's count, and
    /// the trays' rails.
    fn laid(&self) -> (Vec<Strand>, Vec<Rail>) {
        let mut strands: Vec<Strand> = (0..self.routes.len()).map(|i| self.strand(i)).collect();
        let rails = self.rails(&strands);
        count_shared(&mut strands);
        (strands, rails)
    }

    /// Assigns every tray's lanes from the routes' current trays.
    /// A row a route climbs from shares its lanes with the rows on the same gap line on
    /// every floor (a riser shaft): the riser climbs through those floors and lands on the
    /// top one at its row's offset, so rows it passes or lands beside must lie in other
    /// lanes. Rows on gap lines no route climbs from keep their own floor's lanes.
    fn lay_out(&mut self, trunk_at: usize) {
        let trays = self.trays();
        let mut shafts: HashMap<i64, Vec<Line>> = HashMap::new();
        for (line, stretches) in &trays {
            if line.along_x && stretches.iter().any(|s| s.floors.0 != s.floors.1) {
                shafts.entry(line.at).or_default();
            }
        }
        for line in trays.keys() {
            if line.along_x
                && let Some(members) = shafts.get_mut(&line.at)
            {
                members.push(*line);
            }
        }
        // Floor by floor, so a shaft's stretches gather in one order whatever the maps'.
        for members in shafts.values_mut() {
            members.sort_by_key(|l| l.floor);
        }
        let mut lanes: HashMap<Line, Lanes> = HashMap::new();
        for (line, stretches) in &trays {
            if !(line.along_x && shafts.contains_key(&line.at)) {
                lanes.insert(*line, assign(&mut stretches.clone(), trunk_at));
            }
        }
        for members in shafts.values() {
            let mut all: Vec<Stretch> = members.iter().flat_map(|l| trays[l].clone()).collect();
            let shared = assign(&mut all, trunk_at);
            for line in members {
                lanes.insert(*line, shared.clone());
            }
        }
        self.lanes = lanes;
    }

    /// How far a riser beside column `line` stands off the column's line: clear of the
    /// widest tray on that gap line across `floors`, and a riser's run beyond.
    fn riser_offset(&self, line: Line, floors: (u32, u32)) -> f32 {
        let widest = (floors.0..=floors.1)
            .filter_map(|floor| {
                self.lanes.get(&Line {
                    floor,
                    along_x: false,
                    at: line.at,
                })
            })
            .map(|l| l.span)
            .fold(0.0, f32::max);
        widest * 0.5 + RISER_RUN
    }

    /// Joins each chain of colliding trays into one tray at the chain's mean line, so a
    /// merged tray stays near the middle of the gaps it took over. A chain whose mean line
    /// would pass within a tower's grown box, along the stretch its trays cover, stays as it
    /// is (ADR-314 §2, §4). Returns how many chains it joined.
    fn merge(&mut self, pairs: &[(Line, Line)], trays: &HashMap<Line, Vec<Stretch>>) -> usize {
        let mut group: HashMap<Line, usize> = HashMap::new();
        let mut members: Vec<Vec<Line>> = Vec::new();
        for &(a, b) in pairs {
            match (group.get(&a).copied(), group.get(&b).copied()) {
                (Some(i), Some(j)) if i != j => {
                    let moved = std::mem::take(&mut members[j]);
                    for line in &moved {
                        group.insert(*line, i);
                    }
                    members[i].extend(moved);
                }
                (Some(i), None) => {
                    group.insert(b, i);
                    members[i].push(b);
                }
                (None, Some(j)) => {
                    group.insert(a, j);
                    members[j].push(a);
                }
                (None, None) => {
                    group.insert(a, members.len());
                    group.insert(b, members.len());
                    members.push(vec![a, b]);
                }
                _ => {}
            }
        }
        let mut joined = 0;
        for chain in members.iter().filter(|c| !c.is_empty()) {
            #[allow(clippy::cast_precision_loss)]
            let mean = chain.iter().map(|l| l.coord()).sum::<f32>() / chain.len() as f32;
            let head = Line::new(chain[0].floor, chain[0].along_x, mean);
            let (lo, hi) = chain
                .iter()
                .flat_map(|l| &trays[l])
                .fold((f32::MAX, f32::MIN), |(lo, hi), s| {
                    (lo.min(s.lo), hi.max(s.hi))
                });
            if self.boxed(head, lo, hi) {
                continue;
            }
            for target in self.snapped.values_mut().filter(|t| chain.contains(t)) {
                *target = head;
            }
            for line in chain {
                self.snapped.insert(*line, head);
            }
            joined += 1;
        }
        joined
    }

    /// Whether `line`, from `lo` to `hi` along it, passes within a tower's box grown by
    /// [`bundle::BOX_CLEAR`] on its floor: the test the tray graph closes edges by.
    fn boxed(&self, line: Line, lo: f32, hi: f32) -> bool {
        let at = line.coord();
        self.towers.values().any(|t| {
            let h = t.half + bundle::BOX_CLEAR;
            let (across, along) = if line.along_x {
                (t.at.z, t.at.x)
            } else {
                (t.at.x, t.at.z)
            };
            t.floor == line.floor && (at - across).abs() < h && lo < along + h && hi > along - h
        })
    }

    /// Every route's stretches, by the tray they run in.
    fn trays(&self) -> HashMap<Line, Vec<Stretch>> {
        let mut trays: HashMap<Line, Vec<Stretch>> = HashMap::new();
        for (i, r) in self.routes.iter().enumerate() {
            let (za, zb) = (self.ports[&(i, 0)].0, self.ports[&(i, 1)].0);
            let lines = self.lines(i);
            for (leg, (line, entry, exit, from_high)) in (0..).zip(legs(&lines, za, zb)) {
                // A row a riser climbs from or lands on runs on every floor the riser passes.
                let k = usize::from(leg);
                let floors = if line.along_x {
                    let near = [k.wrapping_sub(1), k, k + 1];
                    let floors = near.iter().filter_map(|&n| lines.get(n)).map(|l| l.floor);
                    (
                        floors.clone().min().unwrap_or(line.floor),
                        floors.max().unwrap_or(line.floor),
                    )
                } else {
                    (line.floor, line.floor)
                };
                trays.entry(line).or_default().push(Stretch::new(
                    (i, leg),
                    r.group,
                    (entry, exit),
                    from_high,
                    floors,
                ));
            }
        }
        trays
    }

    /// Route `i`'s trays, colliding trays merged.
    fn lines(&self, i: usize) -> Vec<Line> {
        self.paths[i]
            .iter()
            .map(|line| self.snapped.get(line).copied().unwrap_or(*line))
            .collect()
    }

    /// Where route `i` runs in `line`: its fixed coordinate.
    fn at(&self, line: Line, i: usize, leg: u8) -> f32 {
        line.coord() + self.lanes[&line].offset_of[&(i, leg)]
    }

    /// Route `i`'s centreline: out of its first port, down, along its trays (with a riser
    /// where it changes floor) and up into its second port.
    fn strand(&self, i: usize) -> Strand {
        let r = &self.routes[i];
        let (ta, tb) = (&self.towers[&r.a.tower], &self.towers[&r.b.tower]);
        let lines = self.lines(i);
        let at: Vec<f32> = (0..)
            .zip(&lines)
            .map(|(leg, line)| self.at(*line, i, leg))
            .collect();
        let n = lines.len();
        let (xa, xb) = (at[0], at[n - 1]);
        let ((za, ha), (zb, hb)) = (self.ports[&(i, 0)], self.ports[&(i, 1)]);
        let (ya, yb) = (floor_y(ta.floor) + LIFT, floor_y(tb.floor) + LIFT);
        let (face_a, face_b) = (ta.at.x + ta.half, tb.at.x - tb.half);
        let (top_a, top_b) = (ya - LIFT + ha, yb - LIFT + hb);
        let mut points = vec![
            Vec3::new(face_a, top_a, za),
            Vec3::new(face_a + STUB, top_a, za),
            Vec3::new(face_a + STUB, ya, za),
            Vec3::new(xa, ya, za),
        ];
        // Both columns in one tray at one place: the route runs straight along it from port
        // to port, never out to the row and back.
        let through = n == 3 && ta.floor == tb.floor && (xa - xb).abs() < EPS;
        let plane = |line: Line| floor_y(line.floor) + LIFT;
        // Which way a row runs between the columns either side of it.
        let travel = |from: f32, to: f32| if to + EPS < from { -1.0 } else { 1.0 };
        for k in (1..n).filter(|_| !through) {
            let (prev, next) = (lines[k - 1], lines[k]);
            // A corner wherever a column meets a row. Where the two lie on different floors,
            // a riser climbs between them on the row's line, a riser's run from the column.
            if next.along_x {
                let corner = Vec3::new(at[k - 1], plane(prev), at[k]);
                points.push(corner);
                if prev.floor != next.floor {
                    let floors = (prev.floor.min(next.floor), prev.floor.max(next.floor));
                    let riser = prev.coord()
                        + travel(at[k - 1], at[k + 1]) * self.riser_offset(prev, floors);
                    points.extend([
                        Vec3::new(riser, plane(prev), at[k]),
                        Vec3::new(riser, plane(next), at[k]),
                    ]);
                }
            } else {
                if prev.floor != next.floor {
                    let floors = (prev.floor.min(next.floor), prev.floor.max(next.floor));
                    let riser =
                        next.coord() - travel(at[k - 2], at[k]) * self.riser_offset(next, floors);
                    points.extend([
                        Vec3::new(riser, plane(prev), at[k - 1]),
                        Vec3::new(riser, plane(next), at[k - 1]),
                    ]);
                }
                points.push(Vec3::new(at[k], plane(next), at[k - 1]));
            }
        }
        points.extend([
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
            reversed: r.reversed,
            candidate: r.candidate,
            relation: r.relation,
            level: 0,
        }
    }

    /// Each tray's two edge rails, along the stretch its routes cover.
    fn rails(&self, strands: &[Strand]) -> Vec<Rail> {
        let mut extents: HashMap<Line, (f32, f32)> = HashMap::new();
        for (i, strand) in strands.iter().enumerate() {
            for (leg, line) in (0..).zip(self.lines(i)) {
                let fixed = self.at(line, i, leg);
                let y = floor_y(line.floor) + LIFT;
                let on = |v: Vec3| {
                    let across = if line.along_x { v.z } else { v.x };
                    (v.y - y).abs() < EPS && (across - fixed).abs() < EPS
                };
                for w in strand.points.windows(2) {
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

/// A route's tray lines as (line, entry, exit, from high side): where it comes into each
/// along the line and where it leaves, and whether it comes in from the line's high side.
/// The first column is entered from its port beside the face on its low side; each later
/// tray from the one before.
fn legs(lines: &[Line], za: f32, zb: f32) -> Vec<(Line, f32, f32, bool)> {
    let n = lines.len();
    let entry = |k: usize| if k == 0 { za } else { lines[k - 1].coord() };
    (0..n)
        .map(|k| {
            let exit = if k + 1 == n { zb } else { lines[k + 1].coord() };
            let from_high = k > 0 && entry(k - 1) > lines[k].coord();
            (lines[k], entry(k), exit, from_high)
        })
        .collect()
}

/// A route's fixed trays: the column beside its first end, the row it crosses along, and the
/// column beside its second end. The row lies on the lower floor, in the gap on the second
/// end's side of the first.
fn fixed_lines(towers: &HashMap<ProcessId, Endpoint>, r: &Route) -> [Line; 3] {
    let (ta, tb) = (&towers[&r.a.tower], &towers[&r.b.tower]);
    let column = |e: &End| towers[&e.tower].at.x + e.side * CELL.x * 0.5;
    let down = if tb.at.z + EPS < ta.at.z { -1.0 } else { 1.0 };
    [
        Line::new(ta.floor, false, column(&r.a)),
        Line::new(ta.floor.min(tb.floor), true, ta.at.z + down * CELL.y * 0.5),
        Line::new(tb.floor, false, column(&r.b)),
    ]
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

/// The floor a height lies on: its tray plane, the levels above it, and up to the next.
fn floor_of(y: f32) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let f = (y / FLOOR_HEIGHT).floor().max(0.0) as u32;
    f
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

/// Routes every relation whose two endpoints are known, as `style` says, with no floor
/// busy before: see [`route_after`].
#[cfg(test)]
#[must_use]
pub fn route(
    towers: &HashMap<ProcessId, Endpoint>,
    relations: &[Relation],
    style: Style,
) -> Routing {
    route_after(towers, relations, style, &BTreeSet::new())
}

/// Routes every relation whose two endpoints are known, as `style` says: groups of
/// `trunk_at` or more sharing a port or a stretch of tray run as trunks; with `bundling`,
/// long buses take desire paths over the tray graph, and otherwise every bus takes the fixed
/// shape. Buses on a busy floor cruise at flight levels, and elsewhere they run on the tray
/// plane and hump where they cross: `levels` makes every floor busy (`On`), none (`Off`), or
/// those whose crossings are dense (`Auto`), where `was_busy` holds the floors the last pass
/// found busy, so a floor between the thresholds keeps its mode (ADR-314 §2).
#[must_use]
pub fn route_after(
    towers: &HashMap<ProcessId, Endpoint>,
    relations: &[Relation],
    style: Style,
    was_busy: &BTreeSet<u32>,
) -> Routing {
    let trunk_at = style.trunk_at.max(2);
    let mut plan = Plan::new(towers, relations, trunk_at, style.bundling);
    let quiet = BTreeSet::new();
    // Parallel trays that would run into each other merge on a quiet floor's tray plane; on
    // a busy floor their buses conflict and take different levels instead, and stay on their
    // own gap lines, where no tower stands.
    let (busy, floors, (mut strands, rails)) = match style.levels {
        Levels::Off => {
            plan.settle(trunk_at, MERGE_ROUNDS, &quiet);
            (quiet, Vec::new(), plan.laid())
        }
        Levels::On => {
            let all: BTreeSet<u32> = towers.values().map(|t| t.floor).collect();
            plan.settle(trunk_at, MERGE_ROUNDS, &all);
            (all, Vec::new(), plan.laid())
        }
        Levels::Auto => {
            // Every floor laid quiet first, to count the crossings humps would draw there.
            plan.settle(trunk_at, MERGE_ROUNDS, &quiet);
            let laid = plan.laid();
            let floors = busy::measure(&laid.0, &laid.1, was_busy);
            let busy: BTreeSet<u32> = floors.iter().filter(|t| t.busy).map(|t| t.floor).collect();
            let laid = if busy.is_empty() {
                laid
            } else {
                plan.settle(trunk_at, MERGE_ROUNDS, &busy);
                plan.laid()
            };
            (busy, floors, laid)
        }
    };
    let levels = (!busy.is_empty()).then(|| levels::assign(&strands, &busy));
    if let Some(levels) = &levels {
        for (strand, &level) in strands.iter_mut().zip(&levels.of) {
            levels::lift(strand, level, &busy);
        }
        levels::ramp_ports(&mut strands, &busy);
    }
    // Radii first, so hops know how far a nearby bend swings; again after, as hops add
    // points (but no corners on the floor). On a busy floor only buses on one level still
    // cross (trunk mates that part and cross, or sets past the cap), so only they hump, on
    // the lattice.
    nest(&mut strands);
    let crossings = hump(&mut strands, |floor| busy.contains(&floor));
    nest(&mut strands);
    Routing {
        strands,
        rails,
        bundled: plan.bundled,
        crossings,
        levels: levels.as_ref().map_or(0, |l| l.used),
        over_levels: levels.as_ref().map_or(0, |l| l.over),
        floors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(pid: u32) -> ProcessId {
        ProcessId {
            pid,
            start_ticks: u64::from(pid),
        }
    }

    fn tower(x: f32, z: f32) -> Endpoint {
        Endpoint {
            at: Vec3::new(x, 0.0, z),
            floor: 0,
            half: 1.4,
            top: 8.3,
            category: 0,
        }
    }

    fn unix(a: u32, b: u32) -> Relation {
        Relation {
            a: id(a),
            b: id(b),
            kind: Kind::Unix,
            candidate: false,
        }
    }

    /// The plan of `relations` with trays merged in up to `rounds` rounds, every floor quiet.
    fn planned<'a>(
        towers: &'a HashMap<ProcessId, Endpoint>,
        relations: &[Relation],
        rounds: usize,
        bundling: bool,
    ) -> Plan<'a> {
        let mut plan = Plan::new(towers, relations, TRUNK_AT, bundling);
        plan.settle(TRUNK_AT, rounds, &BTreeSet::new());
        plan
    }

    /// Every point finite, and no segment doubling straight back on the one before.
    fn sound(routing: &Routing) {
        for s in &routing.strands {
            assert!(s.points.iter().all(|p| p.is_finite()), "{:?}", s.points);
            for w in s.points.windows(3) {
                let (a, b) = ((w[1] - w[0]).normalize(), (w[2] - w[1]).normalize());
                assert!(a.dot(b) > -0.5, "doubles back: {:?}", s.points);
            }
            let samples = crate::sweep::samples(&s.points, &s.counts, &s.radii);
            assert!(samples.iter().all(|x| x.at.is_finite()), "{:?}", s.points);
        }
    }

    #[test]
    fn should_trace_a_relation_and_its_reverse_alike() {
        let towers = HashMap::from([(id(1), tower(0.0, 0.0)), (id(2), tower(28.8, 39.0))]);
        let there = route(
            &towers,
            &[unix(1, 2)],
            Style {
                trunk_at: TRUNK_AT,
                bundling: BUNDLING,
                ..Style::default()
            },
        );
        let back = route(
            &towers,
            &[unix(2, 1)],
            Style {
                trunk_at: TRUNK_AT,
                bundling: BUNDLING,
                ..Style::default()
            },
        );
        let mut turned = back.strands.clone();
        turned[0].reversed = false;
        assert_eq!(
            there.strands, turned,
            "only the way the relation runs differs"
        );
        assert_eq!(
            (there.strands[0].reversed, back.strands[0].reversed),
            (false, true)
        );
        sound(&there);
    }

    #[test]
    fn should_keep_two_legs_in_one_tray_apart_when_neighbours_share_a_column() {
        // Neighbouring cells: the first tower's +x column is the second's -x column.
        let towers = HashMap::from([(id(1), tower(0.0, 0.0)), (id(2), tower(9.6, 0.0))]);
        for trunk_at in [2, TRUNK_AT] {
            sound(&route(
                &towers,
                &[unix(1, 2)],
                Style {
                    trunk_at,
                    bundling: BUNDLING,
                    ..Style::default()
                },
            ));
            sound(&route(
                &towers,
                &[unix(1, 2), unix(1, 2), unix(1, 2), unix(1, 2)],
                Style {
                    trunk_at,
                    bundling: BUNDLING,
                    ..Style::default()
                },
            ));
        }
    }

    #[test]
    fn should_lay_out_trays_after_merging_runs_out_of_rounds() {
        // Rows 0.6 apart, each busy enough to reach its neighbours: with one round, merging
        // runs out while trays still collide.
        let mut towers = HashMap::new();
        let mut relations = Vec::new();
        #[allow(clippy::cast_precision_loss)]
        for k in 0..12u32 {
            let z = k as f32 * 0.6;
            towers.insert(id(k + 1), tower(0.0, z));
            for j in 0..3u32 {
                let far = 100 + k * 3 + j;
                towers.insert(id(far), tower(28.8 + 9.6 * j as f32, z + 39.0));
                relations.push(unix(k + 1, far));
            }
        }
        let plan = planned(&towers, &relations, 1, false);
        let strands: Vec<Strand> = (0..plan.routes.len()).map(|i| plan.strand(i)).collect();
        assert_eq!(strands.len(), relations.len());
        let routing = route(
            &towers,
            &relations,
            Style {
                trunk_at: TRUNK_AT,
                bundling: BUNDLING,
                ..Style::default()
            },
        );
        sound(&routing);
    }

    #[test]
    fn should_not_merge_trays_onto_a_tower() {
        let towers = HashMap::from([
            (id(1), tower(0.0, 0.0)),
            (id(2), tower(28.8, 39.0)),
            (id(3), tower(0.0, 20.0)),
        ]);
        let mut plan = planned(&towers, &[unix(1, 2)], 0, false);
        // Two rows either side of tower 3, whose mean line runs through its box.
        let (a, b) = (Line::new(0, true, 17.0), Line::new(0, true, 23.0));
        let over = |lo, hi| {
            let s = Stretch::new((0, 1), (Kind::Unix, 0), (lo, hi), false, (0, 0));
            HashMap::from([(a, vec![s]), (b, vec![s])])
        };
        assert_eq!(plan.merge(&[(a, b)], &over(-5.0, 5.0)), 0);
        assert!(plan.snapped.is_empty(), "the rows stay on their own lines");
        // Where the rows run clear of the tower, they merge at their mean line.
        assert_eq!(plan.merge(&[(a, b)], &over(10.0, 20.0)), 1);
        assert_eq!(plan.snapped[&a], Line::new(0, true, 20.0));
    }

    #[test]
    fn should_merge_colliding_trays_near_the_middle_of_the_gaps_they_take_over() {
        // Twelve rows 0.6 apart from z = 6.5 to 13.1, each busy enough to reach the next.
        let mut towers = HashMap::new();
        let mut relations = Vec::new();
        #[allow(clippy::cast_precision_loss)]
        for k in 0..12u32 {
            let z = k as f32 * 0.6;
            towers.insert(id(k + 1), tower(0.0, z));
            for j in 0..3u32 {
                let far = 100 + k * 3 + j;
                towers.insert(id(far), tower(28.8 + 9.6 * j as f32, z + 39.0));
                relations.push(unix(k + 1, far));
            }
        }
        let plan = planned(&towers, &relations, MERGE_ROUNDS, false);
        let rows: Vec<f32> = (0..plan.routes.len())
            .map(|i| plan.lines(i)[1].coord())
            .collect();
        assert!(
            rows.iter().all(|&z| z > 7.5 && z < 12.1),
            "merged rows stay off the outermost gap lines: {rows:?}"
        );
    }

    /// Two clusters far apart: `n` towers stacked in a column at x 0 and `n` more twelve
    /// cells across and eight deep, each of the first joined to one of the second.
    fn clusters(n: u32) -> (HashMap<ProcessId, Endpoint>, Vec<Relation>) {
        let mut towers = HashMap::new();
        let mut relations = Vec::new();
        #[allow(clippy::cast_precision_loss)]
        for k in 0..n {
            towers.insert(id(k + 1), tower(0.0, k as f32 * CELL.y));
            towers.insert(
                id(k + 101),
                tower(12.0 * CELL.x + k as f32 * CELL.x, 8.0 * CELL.y),
            );
            relations.push(unix(k + 1, k + 101));
        }
        (towers, relations)
    }

    /// How much tray the plan's routes share: along each tray, the length at least two of
    /// them run over.
    fn shared_length(plan: &Plan) -> f32 {
        let mut trays: HashMap<Line, Vec<(f32, f32)>> = HashMap::new();
        for i in 0..plan.routes.len() {
            let (za, zb) = (plan.ports[&(i, 0)].0, plan.ports[&(i, 1)].0);
            for (line, entry, exit, _) in legs(&plan.lines(i), za, zb) {
                trays
                    .entry(line)
                    .or_default()
                    .push((entry.min(exit), entry.max(exit)));
            }
        }
        trays
            .values()
            .map(|spans| {
                let mut cuts: Vec<f32> = spans.iter().flat_map(|s| [s.0, s.1]).collect();
                cuts.sort_by(f32::total_cmp);
                cuts.windows(2)
                    .filter(|w| {
                        let mid = (w[0] + w[1]) * 0.5;
                        spans.iter().filter(|s| s.0 <= mid && mid <= s.1).count() >= 2
                    })
                    .map(|w| w[1] - w[0])
                    .sum::<f32>()
            })
            .sum()
    }

    #[test]
    fn should_run_long_parallel_buses_along_one_shared_stretch() {
        let (towers, relations) = clusters(5);
        let fixed = planned(&towers, &relations, MERGE_ROUNDS, false);
        let bundled = planned(&towers, &relations, MERGE_ROUNDS, true);
        assert_eq!(bundled.bundled, relations.len(), "every bus is long enough");
        let (before, after) = (shared_length(&fixed), shared_length(&bundled));
        assert!(
            after > before + 4.0 * CELL.x,
            "desire paths share more tray: {before} before, {after} after"
        );
        sound(&route(
            &towers,
            &relations,
            Style {
                trunk_at: TRUNK_AT,
                bundling: true,
                ..Style::default()
            },
        ));
    }

    #[test]
    fn should_leave_a_short_hop_in_the_fixed_shape() {
        let towers = HashMap::from([(id(1), tower(0.0, 0.0)), (id(2), tower(19.2, 13.0))]);
        let relations = [unix(1, 2)];
        let bundled = route(
            &towers,
            &relations,
            Style {
                trunk_at: TRUNK_AT,
                bundling: true,
                ..Style::default()
            },
        );
        assert_eq!(bundled.bundled, 0);
        assert_eq!(
            bundled.strands,
            route(
                &towers,
                &relations,
                Style {
                    trunk_at: TRUNK_AT,
                    bundling: false,
                    ..Style::default()
                }
            )
            .strands
        );
    }

    #[test]
    fn should_keep_every_desire_path_within_the_detour_cap() {
        let (towers, mut relations) = clusters(6);
        // Traffic the other way too, so routes are drawn to stretches off their way.
        relations.extend((0..6).map(|k| unix(k + 101, 6 - k)));
        let plan = planned(&towers, &relations, MERGE_ROUNDS, true);
        assert!(plan.bundled > 0);
        for i in 0..plan.routes.len() {
            let (za, zb) = (plan.ports[&(i, 0)].0, plan.ports[&(i, 1)].0);
            let path = &plan.paths[i];
            let manhattan =
                (path[0].coord() - path[path.len() - 1].coord()).abs() + (za - zb).abs();
            let length: f32 = legs(path, za, zb)
                .iter()
                .map(|(_, entry, exit, _)| (exit - entry).abs())
                .sum();
            assert!(
                length <= bundle::DETOUR_CAP * manhattan + 0.01,
                "route {i}: {length} against {manhattan}"
            );
        }
    }
}

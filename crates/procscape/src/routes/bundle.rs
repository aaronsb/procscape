//! Desire paths (prototype for #48, after Pupyrev, Nachmanson, Bereg & Holroyd, "Edge
//! routing with ordered bundles", 2011): long buses route over a graph of their floor's
//! trays instead of the fixed column, row, column shape, where a stretch of tray that
//! already carries buses costs less, most of all buses of the bus's own group. Routed
//! longest first, the first long bus of a group lays a desire path and the later ones join
//! it where that costs no visible detour; the shared stretches then go through the usual
//! lanes and trunks, so a desire path reads as one trunk narrowing as buses peel off.
//!
//! Every tower's selection box is an obstacle (#93): an edge whose band would reach into a
//! box is closed, and a route whose fixed shape runs through one is sent round it over the
//! same graph, bundling or not; a route between floors steps round on the floor where its
//! leg is blocked. Short hops keep the fixed shape, and so does any route whose search finds
//! nothing within its cap.

use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap},
};

use procscape_layout::CELL;
use procscape_protocol::ProcessId;

use super::{EPS, Endpoint, Group, Route, lanes::Line, legs};

/// Only a route at least this long, port column to port column along the floor, joins the
/// tray graph: about four cells across or three deep. Shorter hops keep the fixed shape,
/// whose two turns sit beside their own towers.
pub(super) const MIN_BUNDLED_LENGTH: f32 = 40.0;
/// The longest a bundled route may run, as a multiple of its Manhattan distance: it joins
/// shared stretches only while its detour stays too small to read as one.
pub(super) const DETOUR_CAP: f32 = 1.3;
/// What a turn costs, in floor units: about half a cell's width, so a route takes two extra
/// turns to join a desire path only where it shares at least a cell and a half of it.
pub(super) const TURN_COST: f32 = 4.0;
/// The cost of a unit of tray already carrying a bus of the same group.
pub(super) const SAME_GROUP: f32 = 0.4;
/// The cost of a unit of tray already carrying buses of other groups only: a little less
/// than bare floor, since it adds no new tray, but not so much that trays fill up with
/// lanes of every kind.
pub(super) const OTHER_GROUP: f32 = 0.85;

/// What crossing a bus costs, in floor units, for each bus a route passes straight across
/// at a node: a hump, so a desire path that cuts through busy trays pays for its humps.
pub(super) const CROSS_COST: f32 = 2.0;

/// How far outside a tower's selection box a tray's line must stay for its edge to stay
/// open: a trunk's half-width and a lane or two either side. Wider trays still reach in;
/// 0.6 left more routes in boxes, and a larger clearance closes the ways out of ports.
pub(super) const BOX_CLEAR: f32 = 1.0;
/// The longest a route sent round a tower's box may run, as a multiple of its Manhattan
/// distance, plus [`DETOUR_SLACK`]: clearing the box outranks the detour cap.
const BLOCKED_DETOUR_CAP: f32 = 3.0;
/// Room a route sent round a box always has, however short it is: two cells' depth.
const DETOUR_SLACK: f32 = 26.0;

/// No predecessor.
const NONE: u32 = u32::MAX;

/// One floor's tray graph: every column and row gap line beside a tower on it, crossing at
/// nodes, with the stretches between neighbouring nodes as edges.
struct Grid {
    floor: u32,
    /// Column lines (fixed x) in hundredths, ascending, and their coordinates.
    xs_at: Vec<i64>,
    xs: Vec<f32>,
    /// Row lines (fixed z) in hundredths, ascending, and their coordinates.
    zs_at: Vec<i64>,
    zs: Vec<f32>,
    /// Edges crossing a tower's footprint, which no bundled route takes.
    blocked: Vec<bool>,
    /// Buses on each edge, and per group.
    total: Vec<u32>,
    groups: HashMap<(usize, Group), u32>,
}

impl Grid {
    /// The graph of `floor`'s trays, an edge closed wherever a band in its tray would reach
    /// into a tower's box, its line passing within [`BOX_CLEAR`] of it.
    fn new(floor: u32, towers: &[&Endpoint]) -> Self {
        let mut xs_at: Vec<i64> = towers
            .iter()
            .flat_map(|t| [-1.0, 1.0].map(|s| Line::new(floor, false, t.at.x + s * CELL.x * 0.5)))
            .map(|l| l.at)
            .collect();
        let mut zs_at: Vec<i64> = towers
            .iter()
            .flat_map(|t| [-1.0, 1.0].map(|s| Line::new(floor, true, t.at.z + s * CELL.y * 0.5)))
            .map(|l| l.at)
            .collect();
        for v in [&mut xs_at, &mut zs_at] {
            v.sort_unstable();
            v.dedup();
        }
        let coord = |&at: &i64| {
            Line {
                floor,
                along_x: false,
                at,
            }
            .coord()
        };
        let xs: Vec<f32> = xs_at.iter().map(coord).collect();
        let zs: Vec<f32> = zs_at.iter().map(coord).collect();
        let mut grid = Self {
            floor,
            blocked: Vec::new(),
            total: Vec::new(),
            groups: HashMap::new(),
            xs_at,
            xs,
            zs_at,
            zs,
        };
        let n = grid.segments();
        grid.blocked = vec![false; n];
        grid.total = vec![0; n];
        for t in towers {
            let h = t.half + BOX_CLEAR;
            for i in range(&grid.xs, t.at.x - h, t.at.x + h) {
                for j in spanning(&grid.zs, t.at.z - h, t.at.z + h) {
                    let s = grid.col_seg(i, j);
                    grid.blocked[s] = true;
                }
            }
            for j in range(&grid.zs, t.at.z - h, t.at.z + h) {
                for i in spanning(&grid.xs, t.at.x - h, t.at.x + h) {
                    let s = grid.row_seg(j, i);
                    grid.blocked[s] = true;
                }
            }
        }
        grid
    }

    fn nx(&self) -> usize {
        self.xs.len()
    }

    fn nz(&self) -> usize {
        self.zs.len()
    }

    fn segments(&self) -> usize {
        self.nx() * self.nz().saturating_sub(1) + self.nz() * self.nx().saturating_sub(1)
    }

    /// The edge along column `i` from row `j` to row `j + 1`.
    fn col_seg(&self, i: usize, j: usize) -> usize {
        i * (self.nz() - 1) + j
    }

    /// The edge along row `j` from column `i` to column `i + 1`.
    fn row_seg(&self, j: usize, i: usize) -> usize {
        self.nx() * self.nz().saturating_sub(1) + j * (self.nx() - 1) + i
    }

    /// How many buses run straight through node `(i, j)` along a row (`along_x`) or a
    /// column: the fewer of the edges either side carry.
    fn through(&self, i: usize, j: usize, along_x: bool) -> u32 {
        let (before, after) = if along_x {
            (
                (i > 0).then(|| self.row_seg(j, i - 1)),
                (i + 1 < self.nx()).then(|| self.row_seg(j, i)),
            )
        } else {
            (
                (j > 0).then(|| self.col_seg(i, j - 1)),
                (j + 1 < self.nz()).then(|| self.col_seg(i, j)),
            )
        };
        match (before, after) {
            (Some(a), Some(b)) => self.total[a].min(self.total[b]),
            _ => 0,
        }
    }

    /// Whether `line` from `lo` to `hi` runs along an edge closed by a tower's box.
    fn blocked_along(&self, line: Line, lo: f32, hi: f32) -> bool {
        self.edges(line, lo, hi)
            .into_iter()
            .any(|seg| self.blocked[seg])
    }

    /// What a unit along edge `seg` costs a bus of `group`.
    fn factor(&self, seg: usize, group: Group) -> f32 {
        if self.total[seg] == 0 {
            1.0
        } else if self.groups.contains_key(&(seg, group)) {
            SAME_GROUP
        } else {
            OTHER_GROUP
        }
    }

    /// The edges `line` covers from `lo` to `hi` along it.
    fn edges(&self, line: Line, lo: f32, hi: f32) -> Vec<usize> {
        if line.along_x {
            let Ok(j) = self.zs_at.binary_search(&line.at) else {
                return Vec::new();
            };
            (0..self.nx().saturating_sub(1))
                .filter(|&i| self.xs[i] < hi - EPS && self.xs[i + 1] > lo + EPS)
                .map(|i| self.row_seg(j, i))
                .collect()
        } else {
            let Ok(i) = self.xs_at.binary_search(&line.at) else {
                return Vec::new();
            };
            (0..self.nz().saturating_sub(1))
                .filter(|&j| self.zs[j] < hi - EPS && self.zs[j + 1] > lo + EPS)
                .map(|j| self.col_seg(i, j))
                .collect()
        }
    }

    /// Records a bus of `group` along `line` from `lo` to `hi`.
    fn mark(&mut self, line: Line, lo: f32, hi: f32, group: Group) {
        for seg in self.edges(line, lo, hi) {
            self.total[seg] += 1;
            *self.groups.entry((seg, group)).or_default() += 1;
        }
    }

    /// The nodes either side of `anchor` along its line: each as (node, distance, the edge
    /// between).
    fn bracket(&self, anchor: Anchor) -> Vec<((usize, usize), f32, Option<usize>)> {
        match anchor {
            Anchor::Column(i, z) => around(&self.zs, z)
                .into_iter()
                .map(|(j, d, gap)| ((i, j), d, gap.map(|g| self.col_seg(i, g))))
                .collect(),
            Anchor::Row(j, x) => around(&self.xs, x)
                .into_iter()
                .map(|(i, d, gap)| ((i, j), d, gap.map(|g| self.row_seg(j, g))))
                .collect(),
        }
    }

    /// The tray line an anchor lies on.
    fn line_of(&self, anchor: Anchor) -> Line {
        match anchor {
            Anchor::Column(i, _) => Line {
                floor: self.floor,
                along_x: false,
                at: self.xs_at[i],
            },
            Anchor::Row(j, _) => Line {
                floor: self.floor,
                along_x: true,
                at: self.zs_at[j],
            },
        }
    }

    /// Where an anchor lies on the floor: (x, z).
    fn point(&self, anchor: Anchor) -> (f32, f32) {
        match anchor {
            Anchor::Column(i, z) => (self.xs[i], z),
            Anchor::Row(j, x) => (x, self.zs[j]),
        }
    }
}

/// The stops of `sorted` either side of `at`: each as (stop, distance, the gap between
/// them and `at` if it lies between two stops).
fn around(sorted: &[f32], at: f32) -> Vec<(usize, f32, Option<usize>)> {
    let above = sorted.partition_point(|&r| r < at);
    let mut out = Vec::new();
    if above > 0 {
        let gap = (above < sorted.len()).then_some(above - 1);
        out.push((above - 1, at - sorted[above - 1], gap));
    }
    if above < sorted.len() {
        let gap = (above > 0).then_some(above - 1);
        out.push((above, sorted[above] - at, gap));
    }
    out
}

/// The gaps between neighbours of `sorted` that overlap `lo` to `hi`: gap `i` runs from
/// `sorted[i]` to `sorted[i + 1]`.
fn spanning(sorted: &[f32], lo: f32, hi: f32) -> std::ops::Range<usize> {
    let first = sorted.partition_point(|&v| v <= lo).saturating_sub(1);
    let last = sorted
        .partition_point(|&v| v < hi)
        .min(sorted.len().saturating_sub(1));
    first..last.max(first)
}

/// The indices of `sorted` strictly between `lo` and `hi`.
fn range(sorted: &[f32], lo: f32, hi: f32) -> std::ops::Range<usize> {
    sorted.partition_point(|&v| v <= lo)..sorted.partition_point(|&v| v < hi)
}

/// A search label: cost so far, and the state.
#[derive(Clone, Copy, PartialEq)]
struct Label(f32, u32);

impl Eq for Label {}

impl Ord for Label {
    fn cmp(&self, other: &Self) -> Ordering {
        other.0.total_cmp(&self.0).then(other.1.cmp(&self.1))
    }
}

impl PartialOrd for Label {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Reusable search buffers for one grid: a state is a node and the axis it was reached
/// along (0 along a column, 1 along a row); the last state is the goal.
struct Search {
    stamp: Vec<u32>,
    generation: u32,
    cost: Vec<f32>,
    len: Vec<f32>,
    prev: Vec<u32>,
    heap: BinaryHeap<Label>,
}

impl Search {
    fn new(states: usize) -> Self {
        Self {
            stamp: vec![0; states],
            generation: 0,
            cost: vec![0.0; states],
            len: vec![0.0; states],
            prev: vec![NONE; states],
            heap: BinaryHeap::new(),
        }
    }

    fn reset(&mut self) {
        self.generation += 1;
        self.heap.clear();
    }

    fn cost(&self, s: usize) -> f32 {
        if self.stamp[s] == self.generation {
            self.cost[s]
        } else {
            f32::INFINITY
        }
    }

    /// Records reaching `s` at `cost` over `len` from `prev`, queued by `cost` plus `ahead`,
    /// a lower bound on what remains.
    fn relax(&mut self, s: usize, cost: f32, len: f32, prev: u32, ahead: f32) {
        if cost < self.cost(s) {
            self.stamp[s] = self.generation;
            self.cost[s] = cost;
            self.len[s] = len;
            self.prev[s] = prev;
            #[allow(clippy::cast_possible_truncation)]
            self.heap.push(Label(cost + ahead, s as u32));
        }
    }
}

/// One bundled route's search: from column `ia` at `za` to column `ib` at `zb`.
/// Where a search starts or ends: on a column at a depth, or on a row at a breadth.
#[derive(Clone, Copy, Debug)]
enum Anchor {
    Column(usize, f32),
    Row(usize, f32),
}

impl Anchor {
    /// The axis a route runs along at the anchor: 0 along a column, 1 along a row.
    fn axis(self) -> usize {
        match self {
            Anchor::Column(..) => 0,
            Anchor::Row(..) => 1,
        }
    }
}

struct Query {
    /// The cap on its length, as a multiple of its Manhattan distance and a slack.
    cap: (f32, f32),
    /// Whether trays others already use cost it less (bundling), or every unit costs 1.
    share: bool,
    from: Anchor,
    to: Anchor,
    group: Group,
}

/// The cheapest way through `grid` for `q` within the detour cap, as the nodes it turns or
/// passes at, or `None`.
fn search(grid: &Grid, buf: &mut Search, query: &Query) -> Option<Vec<(usize, usize)>> {
    let (nx, nz) = (grid.nx(), grid.nz());
    let goal = nx * nz * 2;
    let state = |i: usize, j: usize, axis: usize| (i * nz + j) * 2 + axis;
    let ((xa, za), (xb, zb)) = (grid.point(query.from), grid.point(query.to));
    let cap = query.cap.0 * ((xa - xb).abs() + (za - zb).abs()) + query.cap.1 + EPS;
    let factor = |seg: usize| {
        if query.share {
            grid.factor(seg, query.group)
        } else {
            1.0
        }
    };
    let remaining = |i: usize, j: usize| (grid.xs[i] - xb).abs() + (grid.zs[j] - zb).abs();
    // No unit of tray costs less than one already carrying the route's group: a lower bound
    // that keeps the search (A*) heading for the goal.
    let ahead = |i: usize, j: usize| remaining(i, j) * SAME_GROUP;
    buf.reset();
    // A route's own way out of its port and into the far one is not the search's to
    // close: a neighbour within the clearance would otherwise leave it no way at all.
    let own = |seg: Option<usize>, d: f32| Some(seg.map_or(d, |seg| d * factor(seg)));
    for ((i, j), d, seg) in grid.bracket(query.from) {
        if let Some(c) = own(seg, d) {
            buf.relax(state(i, j, query.from.axis()), c, d, NONE, ahead(i, j));
        }
    }
    let ends = grid.bracket(query.to);
    while let Some(Label(queued, at)) = buf.heap.pop() {
        let at = at as usize;
        if at == goal {
            break;
        }
        let (node, axis) = (at / 2, at % 2);
        let (i, j) = (node / nz, node % nz);
        let cost = buf.cost(at);
        if queued > cost + ahead(i, j) + EPS {
            continue;
        }
        let len = buf.len[at];
        #[allow(clippy::cast_possible_truncation)]
        let from = at as u32;
        for &(node, d, seg) in &ends {
            if node == (i, j)
                && let Some(step) = own(seg, d)
            {
                let turn = if axis == query.to.axis() {
                    0.0
                } else {
                    TURN_COST
                };
                buf.relax(goal, cost + step + turn, len + d, from, 0.0);
            }
        }
        let mut moves: [Option<(usize, usize, usize, usize)>; 4] = [None; 4];
        if j + 1 < nz {
            moves[0] = Some((i, j + 1, 0, grid.col_seg(i, j)));
        }
        if j > 0 {
            moves[1] = Some((i, j - 1, 0, grid.col_seg(i, j - 1)));
        }
        if i + 1 < nx {
            moves[2] = Some((i + 1, j, 1, grid.row_seg(j, i)));
        }
        if i > 0 {
            moves[3] = Some((i - 1, j, 1, grid.row_seg(j, i - 1)));
        }
        for (ni, nj, naxis, seg) in moves.into_iter().flatten() {
            if grid.blocked[seg] {
                continue;
            }
            let d = (grid.xs[ni] - grid.xs[i]).abs() + (grid.zs[nj] - grid.zs[j]).abs();
            let next_len = len + d;
            if next_len + remaining(ni, nj) > cap {
                continue;
            }
            // Straight on through the node crosses whatever runs across it there.
            let turn = if naxis == axis {
                #[allow(clippy::cast_precision_loss)]
                let crossed = grid.through(i, j, axis == 0) as f32;
                crossed * CROSS_COST
            } else {
                TURN_COST
            };
            let next = cost + d * factor(seg) + turn;
            buf.relax(state(ni, nj, naxis), next, next_len, from, ahead(ni, nj));
        }
    }
    if buf.cost(goal).is_infinite() || buf.len[goal] > cap {
        return None;
    }
    let mut nodes = Vec::new();
    let mut at = buf.prev[goal];
    while at != NONE {
        let node = at as usize / 2;
        nodes.push((node / nz, node % nz));
        at = buf.prev[at as usize];
    }
    nodes.reverse();
    Some(nodes)
}

/// The tray lines a path through `nodes` runs along, from `q`'s first anchor's line to its
/// last's: columns and rows alternating.
fn lines_of(grid: &Grid, q: &Query, nodes: &[(usize, usize)]) -> Vec<Line> {
    let column = |i: usize| Line {
        floor: grid.floor,
        along_x: false,
        at: grid.xs_at[i],
    };
    let row = |j: usize| Line {
        floor: grid.floor,
        along_x: true,
        at: grid.zs_at[j],
    };
    let mut out = vec![grid.line_of(q.from)];
    for w in nodes.windows(2) {
        let ((i0, j0), (i1, j1)) = (w[0], w[1]);
        let next = if i0 == i1 && j0 != j1 {
            column(i0)
        } else if j0 == j1 && i0 != i1 {
            row(j0)
        } else {
            continue;
        };
        if out.last() != Some(&next) {
            out.push(next);
        }
    }
    let last = grid.line_of(q.to);
    if out.last() != Some(&last) {
        // Two lines along one axis in a row: join them where the path ends.
        if let (Some(prev), Some(&(i, j))) = (out.last(), nodes.last())
            && prev.along_x == last.along_x
        {
            out.push(if last.along_x { column(i) } else { row(j) });
        }
        out.push(last);
    }
    out
}

/// Routes over its floor's tray graph, longest first, every route on one floor whose fixed
/// `paths` entry runs through a tower's box, round the box, and with `bundling` every long
/// route too, along desire paths; replaces their `paths` entries and returns how many it
/// replaced. Every other route's trays count as carrying its bus, so long routes join them.
pub(super) fn desire_paths(
    towers: &HashMap<ProcessId, Endpoint>,
    routes: &[Route],
    ports: &HashMap<(usize, usize), (f32, f32)>,
    paths: &mut [Vec<Line>],
    bundling: bool,
) -> usize {
    let mut by_floor: HashMap<u32, Vec<&Endpoint>> = HashMap::new();
    for t in towers.values() {
        by_floor.entry(t.floor).or_default().push(t);
    }
    let mut grids: HashMap<u32, Grid> = by_floor
        .into_iter()
        .map(|(floor, ts)| (floor, Grid::new(floor, &ts)))
        .collect();
    let mut qualifying: Vec<(usize, f32, bool)> = Vec::new();
    // Legs of routes between floors that run through a box: (route, leg).
    let mut detours: Vec<(usize, usize)> = Vec::new();
    for (k, r) in routes.iter().enumerate() {
        let (ta, tb) = (&towers[&r.a.tower], &towers[&r.b.tower]);
        let (za, zb) = (ports[&(k, 0)].0, ports[&(k, 1)].0);
        let (ca, cb) = (paths[k][0], paths[k][paths[k].len() - 1]);
        let manhattan = (ca.coord() - cb.coord()).abs() + (za - zb).abs();
        let one_floor = ta.floor == tb.floor;
        let blocked = one_floor
            && legs(&paths[k], za, zb)
                .iter()
                .any(|(line, entry, exit, _)| {
                    grids[&line.floor].blocked_along(*line, entry.min(*exit), entry.max(*exit))
                });
        let long = bundling && one_floor && ca != cb && manhattan >= MIN_BUNDLED_LENGTH;
        if !one_floor {
            let uses = legs(&paths[k], za, zb);
            for (leg, (line, entry, exit, _)) in uses.iter().enumerate() {
                if grids[&line.floor].blocked_along(*line, entry.min(*exit), entry.max(*exit)) {
                    detours.push((k, leg));
                }
            }
        }
        if blocked || long {
            qualifying.push((k, manhattan, blocked));
        } else {
            for (line, entry, exit, _) in legs(&paths[k], za, zb) {
                if let Some(g) = grids.get_mut(&line.floor) {
                    g.mark(line, entry.min(exit), entry.max(exit), r.group);
                }
            }
        }
    }
    qualifying.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut searches: HashMap<u32, Search> = HashMap::new();
    let mut bundled = 0;
    for (k, _, blocked) in qualifying {
        let r = &routes[k];
        let (za, zb) = (ports[&(k, 0)].0, ports[&(k, 1)].0);
        let fixed = paths[k].clone();
        let floor = fixed[0].floor;
        let grid = grids.get_mut(&floor).expect("a tower's floor has a grid");
        let ends = (
            grid.xs_at.binary_search(&fixed[0].at),
            grid.xs_at.binary_search(&fixed[fixed.len() - 1].at),
        );
        let path = if let (Ok(ia), Ok(ib)) = ends {
            let q = Query {
                cap: if blocked {
                    (BLOCKED_DETOUR_CAP, DETOUR_SLACK)
                } else {
                    (DETOUR_CAP, 0.0)
                },
                share: bundling,
                from: Anchor::Column(ia, za),
                to: Anchor::Column(ib, zb),
                group: r.group,
            };
            let buf = searches
                .entry(floor)
                .or_insert_with(|| Search::new(grid.nx() * grid.nz() * 2 + 1));
            search(grid, buf, &q).map(|nodes| lines_of(grid, &q, &nodes))
        } else {
            None
        };
        if let Some(path) = &path {
            paths[k].clone_from(path);
            bundled += 1;
        }
        for (line, entry, exit, _) in legs(&paths[k], za, zb) {
            grid.mark(line, entry.min(exit), entry.max(exit), r.group);
        }
    }
    bundled
        + step_round(
            &mut grids,
            &mut searches,
            routes,
            ports,
            paths,
            &detours,
            bundling,
        )
}

/// Sends each blocked leg of a route between floors round the box on that leg's floor,
/// leaving and rejoining its line; returns how many it sent round.
fn step_round(
    grids: &mut HashMap<u32, Grid>,
    searches: &mut HashMap<u32, Search>,
    routes: &[Route],
    ports: &HashMap<(usize, usize), (f32, f32)>,
    paths: &mut [Vec<Line>],
    detours: &[(usize, usize)],
    bundling: bool,
) -> usize {
    let mut detours = detours.to_vec();
    let mut sent = 0;
    // Later legs are spliced from the back first, so earlier legs keep their places.
    detours.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    for (k, leg) in detours {
        let r = &routes[k];
        let (za, zb) = (ports[&(k, 0)].0, ports[&(k, 1)].0);
        let (line, entry, exit, _) = legs(&paths[k], za, zb)[leg];
        let Some(grid) = grids.get_mut(&line.floor) else {
            continue;
        };
        let anchor = |along: f32| {
            if line.along_x {
                grid.zs_at
                    .binary_search(&line.at)
                    .ok()
                    .map(|j| Anchor::Row(j, along))
            } else {
                grid.xs_at
                    .binary_search(&line.at)
                    .ok()
                    .map(|i| Anchor::Column(i, along))
            }
        };
        let (Some(from), Some(to)) = (anchor(entry), anchor(exit)) else {
            continue;
        };
        let q = Query {
            cap: (BLOCKED_DETOUR_CAP, DETOUR_SLACK),
            share: bundling,
            from,
            to,
            group: r.group,
        };
        let buf = searches
            .entry(line.floor)
            .or_insert_with(|| Search::new(grid.nx() * grid.nz() * 2 + 1));
        if let Some(nodes) = search(grid, buf, &q) {
            let around = lines_of(grid, &q, &nodes);
            for (l, e, x, _) in legs(&around, entry, exit) {
                grid.mark(l, e.min(x), e.max(x), r.group);
            }
            paths[k].splice(leg..=leg, around);
            sent += 1;
        }
    }
    sent
}

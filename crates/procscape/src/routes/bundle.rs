//! Desire paths (prototype for #48, after Pupyrev, Nachmanson, Bereg & Holroyd, "Edge
//! routing with ordered bundles", 2011): long buses route over a graph of their floor's
//! trays instead of the fixed column, row, column shape, where a stretch of tray that
//! already carries buses costs less, most of all buses of the bus's own group. Routed
//! longest first, the first long bus of a group lays a desire path and the later ones join
//! it where that costs no visible detour; the shared stretches then go through the usual
//! lanes and trunks, so a desire path reads as one trunk narrowing as buses peel off.
//!
//! Short hops keep the fixed shape, and so does any route whose search finds nothing within
//! the detour cap.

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
            let h = t.half;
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

    /// The rows either side of `z` on a column: each as (row, distance, the edge between).
    fn bracket(&self, i: usize, z: f32) -> Vec<(usize, f32, Option<usize>)> {
        let above = self.zs.partition_point(|&r| r < z);
        let mut out = Vec::new();
        if above > 0 {
            let seg = (above < self.nz()).then(|| self.col_seg(i, above - 1));
            out.push((above - 1, z - self.zs[above - 1], seg));
        }
        if above < self.nz() {
            let seg = (above > 0).then(|| self.col_seg(i, above - 1));
            out.push((above, self.zs[above] - z, seg));
        }
        out
    }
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
struct Query {
    ia: usize,
    ib: usize,
    za: f32,
    zb: f32,
    group: Group,
}

/// The cheapest way through `grid` for `q` within the detour cap, as the nodes it turns or
/// passes at, or `None`.
fn search(grid: &Grid, buf: &mut Search, query: &Query) -> Option<Vec<(usize, usize)>> {
    let (nx, nz) = (grid.nx(), grid.nz());
    let goal = nx * nz * 2;
    let state = |i: usize, j: usize, axis: usize| (i * nz + j) * 2 + axis;
    let (xa, xb) = (grid.xs[query.ia], grid.xs[query.ib]);
    let cap = DETOUR_CAP * ((xa - xb).abs() + (query.za - query.zb).abs()) + EPS;
    let remaining = |i: usize, j: usize| (grid.xs[i] - xb).abs() + (grid.zs[j] - query.zb).abs();
    // No unit of tray costs less than one already carrying the route's group: a lower bound
    // that keeps the search (A*) heading for the goal.
    let ahead = |i: usize, j: usize| remaining(i, j) * SAME_GROUP;
    let cost_of = |seg: Option<usize>, d: f32| match seg {
        Some(seg) if grid.blocked[seg] => None,
        Some(seg) => Some(d * grid.factor(seg, query.group)),
        None => Some(d),
    };
    buf.reset();
    for (j, d, seg) in grid.bracket(query.ia, query.za) {
        if let Some(c) = cost_of(seg, d) {
            buf.relax(state(query.ia, j, 0), c, d, NONE, ahead(query.ia, j));
        }
    }
    let ends = grid.bracket(query.ib, query.zb);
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
        if i == query.ib {
            for &(row, d, seg) in &ends {
                if row == j
                    && let Some(step) = cost_of(seg, d)
                {
                    let turn = if axis == 1 { TURN_COST } else { 0.0 };
                    buf.relax(goal, cost + step + turn, len + d, from, 0.0);
                }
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
            let next = cost + d * grid.factor(seg, query.group) + turn;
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

/// The tray lines a path through `nodes` runs along, from column `ia` to column `ib`:
/// columns and rows alternating, a column first and last.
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
    let mut out = vec![column(q.ia)];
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
    if out.last() != Some(&column(q.ib)) {
        if out.last().is_some_and(|l| !l.along_x) {
            // Two columns in a row: join them with the row they meet at, of no length.
            if let Some(&(_, j)) = nodes.last() {
                out.push(row(j));
            }
        }
        out.push(column(q.ib));
    }
    out
}

/// Routes every qualifying route over its floor's tray graph, longest first, replacing its
/// fixed `paths` entry; returns how many it bundled. Every other route's trays count as
/// carrying its bus, so long routes join them too.
pub(super) fn desire_paths(
    towers: &HashMap<ProcessId, Endpoint>,
    routes: &[Route],
    ports: &HashMap<(usize, usize), (f32, f32)>,
    paths: &mut [Vec<Line>],
) -> usize {
    let mut by_floor: HashMap<u32, Vec<&Endpoint>> = HashMap::new();
    for t in towers.values() {
        by_floor.entry(t.floor).or_default().push(t);
    }
    let mut grids: HashMap<u32, Grid> = by_floor
        .into_iter()
        .map(|(floor, ts)| (floor, Grid::new(floor, &ts)))
        .collect();
    let mut qualifying: Vec<(usize, f32)> = Vec::new();
    for (k, r) in routes.iter().enumerate() {
        let (ta, tb) = (&towers[&r.a.tower], &towers[&r.b.tower]);
        let (za, zb) = (ports[&(k, 0)].0, ports[&(k, 1)].0);
        let (ca, cb) = (paths[k][0], paths[k][paths[k].len() - 1]);
        let manhattan = (ca.coord() - cb.coord()).abs() + (za - zb).abs();
        if ta.floor == tb.floor && ca != cb && manhattan >= MIN_BUNDLED_LENGTH {
            qualifying.push((k, manhattan));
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
    for (k, _) in qualifying {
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
                ia,
                ib,
                za,
                zb,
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
}

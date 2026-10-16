//! Trays and lanes (ADR-301): each route's stretches along the gap lines, their lanes by
//! interval colouring in group order, slots within a lane in nesting order, and parallel
//! trays merged where they would run into each other.

use std::collections::HashMap;

/// A route and which of its trays: 0, 1 or 2 for its first column, row and second column.
pub(super) type Leg = (usize, u8);

use super::{BAND_WIDTH, EPS, GAP, Group, PITCH, side_by_side, trunk_width};

/// A tray: a line on a floor, along x (fixed z) or along z (fixed x).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Line {
    pub(super) floor: u32,
    pub(super) along_x: bool,
    /// The fixed coordinate in hundredths, so equal gap lines meet.
    pub(super) at: i64,
}

impl Line {
    pub(super) fn new(floor: u32, along_x: bool, at: f32) -> Self {
        #[allow(clippy::cast_possible_truncation)]
        let at = (at * 100.0).round() as i64;
        Self { floor, along_x, at }
    }

    #[allow(clippy::cast_precision_loss)]
    pub(super) fn coord(self) -> f32 {
        self.at as f32 / 100.0
    }
}

/// One route's use of a tray: from `lo` to `hi` along it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Stretch {
    pub(super) route: usize,
    /// Which of the route's three trays this is: its first column, its row, its second
    /// column. Two of them can share one tray, and each keeps its own lane.
    pub(super) leg: u8,
    pub(super) group: Group,
    pub(super) lo: f32,
    pub(super) hi: f32,
    /// Where the route comes into the tray, and which way along it travels (+1 or -1).
    pub(super) entry: f32,
    pub(super) travel: f32,
    /// Whether it comes in from the tray's high side (larger x or z across it).
    pub(super) from_high: bool,
    /// The floors it runs on, lowest and highest: one floor, or for a row whose route
    /// climbs, every floor its riser passes and the one it lands on.
    pub(super) floors: (u32, u32),
}

impl Stretch {
    /// From `entry` to `exit` along a tray, coming in from its high side or not, on
    /// `floors`.
    pub(super) fn new(
        (route, leg): Leg,
        group: Group,
        (entry, exit): (f32, f32),
        from_high: bool,
        floors: (u32, u32),
    ) -> Self {
        Self {
            route,
            leg,
            group,
            lo: entry.min(exit),
            hi: entry.max(exit),
            entry,
            travel: if exit + EPS < entry { -1.0 } else { 1.0 },
            from_high,
            floors,
        }
    }
}

/// Whether two stretches would lie over one another: along the tray, on a floor they share.
pub(super) fn overlaps(a: &Stretch, b: &Stretch) -> bool {
    a.lo <= b.hi + EPS && b.lo <= a.hi + EPS && a.floors.0 <= b.floors.1 && b.floors.0 <= a.floors.1
}

/// The most routes of `stretches` over any one point: two legs of one route count once.
pub(super) fn peak(stretches: &[Stretch]) -> usize {
    stretches
        .iter()
        .map(|s| {
            let mut routes: Vec<usize> = stretches
                .iter()
                .filter(|o| overlaps(o, s))
                .map(|o| o.route)
                .collect();
            routes.sort_unstable();
            routes.dedup();
            routes.len()
        })
        .max()
        .unwrap_or(0)
}

/// Each stretch's slot in its lane, by interval colouring, and the slots used. Slots are
/// handed out from the side most routes come in from, farthest entry along the travel
/// first: a route coming in from that side then crosses no lane already running past its
/// entry, and routes that turn in together nest.
pub(super) fn slots(lane: &[Stretch]) -> (Vec<(Leg, usize)>, usize) {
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
        out.push(((s.route, s.leg), slot));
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
#[derive(Clone)]
pub(super) struct Lanes {
    pub(super) offset_of: HashMap<Leg, f32>,
    /// The tray's width across all its lanes.
    pub(super) span: f32,
}

/// Assigns lanes by interval colouring in group order: a stretch joins a lane holding its
/// group on an overlapping stretch, else the first lane free over its whole stretch, and
/// never a lane where another group overlaps it. A lane
/// whose busiest point reaches `trunk_at` is one trunk; any other lays its buses side by
/// side in slots. Stretches are taken in a total order (group, start, route, leg), so the
/// lanes never depend on the order they were gathered in.
pub(super) fn assign(stretches: &mut [Stretch], trunk_at: usize) -> Lanes {
    stretches.sort_by(|a, b| {
        a.group
            .cmp(&b.group)
            .then(a.lo.total_cmp(&b.lo))
            .then(a.route.cmp(&b.route))
            .then(a.leg.cmp(&b.leg))
    });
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
    let laid: Vec<(Vec<(Leg, f32)>, f32)> = lanes
        .iter()
        .map(|lane| {
            let busiest = peak(lane);
            if busiest >= trunk_at {
                let w = trunk_width(u32::try_from(busiest).unwrap_or(u32::MAX));
                (
                    lane.iter().map(|s| ((s.route, s.leg), w * 0.5)).collect(),
                    w,
                )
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
        for &(leg, o) in members {
            offset_of.insert(leg, at + o);
        }
        at += w + GAP;
    }
    Lanes { offset_of, span }
}

/// The width bands of `widths` take side by side, with gaps between them.
pub(super) fn span(widths: &[f32]) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let gaps = widths.len().saturating_sub(1) as f32;
    widths.iter().sum::<f32>() + GAP * gaps
}

/// Most rounds of merging colliding trays before routing gives up and lays them out as
/// they are.
pub(super) const MERGE_ROUNDS: usize = 8;

/// Parallel trays, on one floor and axis, that would run into each other: their stretches
/// overlap along them and their widths reach across the space between them. Returns pairs
/// of (kept, merged) lines.
pub(super) fn colliding(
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

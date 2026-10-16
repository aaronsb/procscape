//! Where every endpoint sits in the sky: the clouds and their rules (ADR-304 decision 5).
//!
//! A cloud holds one cloud key, a remote port (a client's: the local port it reached), and
//! remote ports in Linux's default ephemeral range share one. It is a polyomino of whole
//! grid squares, 4.8 on a side on the floor grid's own lines, each square one address block
//! (a /24 for IPv4, a /48 for IPv6) among its endpoints. A square is ruled at 1.2, leaving
//! nine interior vertices, and its endpoints take them; a block with more than nine
//! endpoints takes a second square.
//!
//! The shape follows the active networks and nothing else, and changes slowly:
//! - a square is added in the update whose endpoints first show its block, at the first free
//!   cell next to the cloud, searched from the cloud's oldest square outward in the fixed
//!   order +x, +z, −x, −z, keeping a cell clear of every other cloud where it can;
//! - a square leaves only once its block has had no endpoint for [`IDLE_SECONDS`], and a
//!   square whose leaving would split its cloud stays as an empty outline until
//!   [`Book::rearrange`];
//! - an endpoint keeps its vertex while it lives and for [`HOLD_SECONDS`] after;
//! - a cloud's first square takes the free cell nearest the middle of the ground's
//!   footprint, ring by ring outward and row by row within a ring, with one empty cell
//!   between it and every other cloud, so the sky centres on the ground (ADR-304 decision 4).
//!
//! Clouds never move until [`Book::rearrange`], which lays them out again in key order, each
//! square's endpoints in address order. The same sequence of updates always builds the same
//! shape: new endpoints are seated in key order.

use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    fmt,
    net::IpAddr,
};

use bevy::math::{IVec2, Vec2, Vec3};
use procscape_protocol::EndpointKey;

use crate::terminals::LINGER_SECONDS;

/// The floor grid's cell, which a cloud square's side is a whole multiple of, so clouds stay
/// on the floor grid's lines.
pub const GRID_CELL: f32 = 4.8;
/// A cloud square's side, in grid cells: ADR-304 decision 5's one cell.
pub const SQUARE_CELLS: u32 = 1;
/// Endpoints one square seats: its interior vertices, the square ruled at a quarter of its
/// side whatever its size.
pub const SEATS: usize = 9;
/// How long a square's block must have had no endpoint before the square may leave.
pub const IDLE_SECONDS: f64 = 60.0;
/// How long an endpoint keeps its vertex after it leaves the table: ADR-303's hold.
pub const HOLD_SECONDS: f64 = LINGER_SECONDS;
/// Linux's default ephemeral port range (`ip_local_port_range`), as ADR-303 names it.
pub const EPHEMERAL: std::ops::RangeInclusive<u16> = 32_768..=60_999;
/// How far from the footprint's middle a new cloud's first square is searched for, in cells.
const SEARCH_RINGS: i32 = 512;

/// What one cloud holds: a port, or every port in the ephemeral range.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum CloudKey {
    /// One port.
    Port(u16),
    /// Every port in [`EPHEMERAL`].
    Ephemeral,
}

impl CloudKey {
    /// The cloud an endpoint belongs to: its service port, or the local port a client reached.
    #[must_use]
    pub fn of(key: &EndpointKey) -> Self {
        if EPHEMERAL.contains(&key.port) {
            Self::Ephemeral
        } else {
            Self::Port(key.port)
        }
    }
}

impl fmt::Display for CloudKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Port(p) => write!(f, "port {p}"),
            Self::Ephemeral => write!(f, "ports {}–{}", EPHEMERAL.start(), EPHEMERAL.end()),
        }
    }
}

/// An address block: a /24 for IPv4, a /48 for IPv6.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Block {
    /// The first three octets.
    V4([u8; 3]),
    /// The first three 16-bit groups.
    V6([u16; 3]),
}

impl Block {
    /// The block `addr` lies in.
    #[must_use]
    pub fn of(addr: IpAddr) -> Self {
        match addr {
            IpAddr::V4(a) => {
                let [x, y, z, _] = a.octets();
                Self::V4([x, y, z])
            }
            IpAddr::V6(a) => {
                let s = a.segments();
                Self::V6([s[0], s[1], s[2]])
            }
        }
    }
}

impl fmt::Display for Block {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::V4([a, b, c]) => write!(f, "{a}.{b}.{c}.0/24"),
            Self::V6([a, b, c]) => write!(f, "{a:x}:{b:x}:{c:x}::/48"),
        }
    }
}

/// One grid square of a cloud.
#[derive(Clone, Debug, PartialEq)]
pub struct Square {
    /// Its cell on the deck: x from `cell.x · SQUARE`, z from `cell.y · SQUARE`.
    pub cell: IVec2,
    /// The block its endpoints lie in.
    pub block: Block,
    /// Each interior vertex's endpoint, row by row from its −x, −z corner.
    pub seats: [Option<u32>; SEATS],
    /// Since when no endpoint has sat in it.
    idle_since: Option<f64>,
}

impl Square {
    /// Whether no endpoint sits in it: it is drawn as an outline only.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.seats.iter().all(Option::is_none)
    }

    fn new(cell: IVec2, block: Block) -> Self {
        Self {
            cell,
            block,
            seats: [None; SEATS],
            idle_since: None,
        }
    }
}

/// One cloud.
#[derive(Clone, Debug, PartialEq)]
pub struct Cloud {
    /// What it holds.
    pub key: CloudKey,
    /// Its squares, oldest first.
    pub squares: Vec<Square>,
}

/// Where one endpoint sits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    /// Its cloud.
    pub cloud: CloudKey,
    /// Its square's cell.
    pub cell: IVec2,
    /// Its vertex in the square, `0..SEATS`.
    pub slot: usize,
    /// What it is.
    pub key: EndpointKey,
    /// When it was first seated, for its inspector's first seen.
    pub since: f64,
    /// When it left the table, while it holds its vertex.
    pub gone: Option<f64>,
}

/// Every cloud and every endpoint's seat.
#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    clouds: BTreeMap<CloudKey, Cloud>,
    taken: HashMap<IVec2, CloudKey>,
    seats: BTreeMap<u32, Seat>,
    /// The middle of the ground's footprint.
    middle: Vec2,
    /// A square's side.
    square: f32,
}

impl Default for Book {
    fn default() -> Self {
        Self {
            clouds: BTreeMap::new(),
            taken: HashMap::new(),
            seats: BTreeMap::new(),
            middle: Vec2::ZERO,
            square: square_side(SQUARE_CELLS),
        }
    }
}

/// A square's side for `cells` grid cells, at least one.
#[must_use]
pub fn square_side(cells: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)] // a handful of cells
    let cells = cells.max(1) as f32;
    GRID_CELL * cells
}

/// The four neighbours of a cell, in the fixed order growth searches them.
const SIDES: [IVec2; 4] = [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y];

/// The cell, of squares `square` on a side, under a point of the floor plane.
#[must_use]
pub fn cell_at(p: Vec2, square: f32) -> IVec2 {
    #[allow(clippy::cast_possible_truncation)]
    let floor = |v: f32| (v / square).floor() as i32;
    IVec2::new(floor(p.x), floor(p.y))
}

/// Where vertex `slot` of the square at `cell`, `square` on a side, stands on the deck at
/// height `deck`: the square is ruled at a quarter of its side.
#[must_use]
pub fn vertex(cell: IVec2, slot: usize, deck: f32, square: f32) -> Vec3 {
    #[allow(clippy::cast_precision_loss)]
    let (a, b) = ((slot % 3 + 1) as f32, (slot / 3 + 1) as f32);
    #[allow(clippy::cast_precision_loss)]
    let corner = Vec2::new(cell.x as f32, cell.y as f32) * square;
    let rule = square / 4.0;
    Vec3::new(corner.x + rule * a, deck, corner.y + rule * b)
}

/// Whether `cells` stay joined edge to edge.
fn joined(cells: &[IVec2]) -> bool {
    let Some(&first) = cells.first() else {
        return true;
    };
    let all: HashSet<IVec2> = cells.iter().copied().collect();
    let mut seen = HashSet::from([first]);
    let mut queue = VecDeque::from([first]);
    while let Some(c) = queue.pop_front() {
        for side in SIDES {
            let n = c + side;
            if all.contains(&n) && seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    seen.len() == all.len()
}

/// The order endpoints are seated in: by cloud, then block, then address, then role and the
/// rest of the key, then id.
fn seating_order(id: u32, key: &EndpointKey) -> (CloudKey, Block, IpAddr, EndpointKey, u32) {
    (CloudKey::of(key), Block::of(key.addr), key.addr, *key, id)
}

impl Book {
    /// Every cloud, in key order.
    pub fn clouds(&self) -> impl Iterator<Item = &Cloud> {
        self.clouds.values()
    }

    /// The cloud holding `key`.
    #[cfg(test)]
    #[must_use]
    pub fn cloud(&self, key: CloudKey) -> Option<&Cloud> {
        self.clouds.get(&key)
    }

    /// Every endpoint's seat, live or holding, by id.
    pub fn seats(&self) -> impl Iterator<Item = (u32, &Seat)> {
        self.seats.iter().map(|(id, s)| (*id, s))
    }

    /// Where endpoint `id` sits.
    #[cfg(test)]
    #[must_use]
    pub fn seat(&self, id: u32) -> Option<&Seat> {
        self.seats.get(&id)
    }

    /// A square's side.
    #[must_use]
    pub fn square(&self) -> f32 {
        self.square
    }

    /// Sets the ground's footprint, from its lowest and highest tower centres, whose middle
    /// new clouds' first squares are searched around; standing clouds stay where they are.
    pub fn set_area(&mut self, lo: Vec2, hi: Vec2) {
        self.middle = (lo + hi) * 0.5;
    }

    /// Sets a square's side to `cells` grid cells and lays the clouds out again at that size,
    /// as Rearrange does; whether the size changed.
    pub fn set_square(&mut self, cells: u32, live: &BTreeMap<u32, EndpointKey>, now: f64) -> bool {
        let side = square_side(cells);
        if side.to_bits() == self.square.to_bits() {
            return false;
        }
        self.square = side;
        self.rearrange(live, now);
        true
    }

    /// Takes the endpoint table as it stands at `now`: seats the endpoints new to it, starts
    /// the hold of those gone from it, frees the vertices whose hold ran out, and removes the
    /// squares idle past [`IDLE_SECONDS`] that leave their cloud whole. Whether anything
    /// drawn changed.
    pub fn update(&mut self, live: &BTreeMap<u32, EndpointKey>, now: f64) -> bool {
        let mut changed = false;
        let mut freed = Vec::new();
        for (id, seat) in &mut self.seats {
            match live.get(id) {
                Some(key) if *key == seat.key => {
                    changed |= seat.gone.take().is_some();
                }
                // An id now naming another endpoint frees its old seat at once.
                Some(_) => freed.push(*id),
                None => {
                    let gone = *seat.gone.get_or_insert(now);
                    if now - gone >= HOLD_SECONDS {
                        freed.push(*id);
                    }
                }
            }
        }
        for id in freed {
            changed = true;
            self.unseat(id);
        }
        let mut new: Vec<(u32, &EndpointKey)> = live
            .iter()
            .filter(|(id, _)| !self.seats.contains_key(id))
            .map(|(id, key)| (*id, key))
            .collect();
        new.sort_unstable_by_key(|(id, key)| seating_order(*id, key));
        for (id, key) in new {
            changed = true;
            self.seat_new(id, *key, now);
        }
        changed | self.retire_idle(now)
    }

    /// Lays every cloud out again in key order over the footprint, each square's endpoints
    /// in address order, dropping empty squares and endpoints whose hold has begun.
    pub fn rearrange(&mut self, live: &BTreeMap<u32, EndpointKey>, now: f64) {
        let since: HashMap<u32, f64> = self.seats.iter().map(|(id, s)| (*id, s.since)).collect();
        let (middle, square) = (self.middle, self.square);
        *self = Self {
            middle,
            square,
            ..Self::default()
        };
        self.update(live, now);
        for (id, seat) in &mut self.seats {
            if let Some(&t) = since.get(id) {
                seat.since = t;
            }
        }
    }

    fn unseat(&mut self, id: u32) {
        let Some(seat) = self.seats.remove(&id) else {
            return;
        };
        if let Some(square) = self
            .clouds
            .get_mut(&seat.cloud)
            .and_then(|c| c.squares.iter_mut().find(|s| s.cell == seat.cell))
        {
            square.seats[seat.slot] = None;
        }
    }

    fn seat_new(&mut self, id: u32, key: EndpointKey, now: f64) {
        let (ck, block) = (CloudKey::of(&key), Block::of(key.addr));
        if !self.clouds.contains_key(&ck) {
            let cell = self.first_cell();
            self.clouds.insert(
                ck,
                Cloud {
                    key: ck,
                    squares: vec![Square::new(cell, block)],
                },
            );
            self.taken.insert(cell, ck);
        }
        let open = self.clouds[&ck]
            .squares
            .iter()
            .position(|s| s.block == block && s.seats.iter().any(Option::is_none));
        let index = if let Some(i) = open {
            i
        } else {
            let cell = self.grow(ck);
            self.taken.insert(cell, ck);
            let squares = &mut self.clouds.get_mut(&ck).expect("cloud made above").squares;
            squares.push(Square::new(cell, block));
            squares.len() - 1
        };
        let square = &mut self.clouds.get_mut(&ck).expect("cloud made above").squares[index];
        let slot = square
            .seats
            .iter()
            .position(Option::is_none)
            .expect("a square with a free seat");
        square.seats[slot] = Some(id);
        square.idle_since = None;
        self.seats.insert(
            id,
            Seat {
                cloud: ck,
                cell: square.cell,
                slot,
                key,
                since: now,
                gone: None,
            },
        );
    }

    /// Whether `cell` and every cell around it are free of clouds other than `own`.
    fn clear_around(&self, cell: IVec2, own: Option<CloudKey>) -> bool {
        (-1..=1).all(|dz| {
            (-1..=1).all(|dx| {
                self.taken
                    .get(&(cell + IVec2::new(dx, dz)))
                    .is_none_or(|k| Some(*k) == own)
            })
        })
    }

    /// The free cell nearest the footprint's middle, ring by ring outward and row by row
    /// within a ring, with one empty cell between it and every cloud.
    fn first_cell(&self) -> IVec2 {
        let c = cell_at(self.middle, self.square);
        for ring in 0..SEARCH_RINGS {
            for z in c.y - ring..=c.y + ring {
                for x in c.x - ring..=c.x + ring {
                    let cell = IVec2::new(x, z);
                    let edge = (x - c.x).abs() == ring || (z - c.y).abs() == ring;
                    if edge && self.clear_around(cell, None) {
                        return cell;
                    }
                }
            }
        }
        // Past every ring: beyond the farthest cloud.
        let far = self.taken.keys().map(|k| k.x).max().unwrap_or(c.x);
        IVec2::new(far + 2, c.y)
    }

    /// The cell a cloud grows into: the first free cell beside it, from its oldest square
    /// outward in +x, +z, −x, −z, keeping clear of other clouds where any such cell is free.
    fn grow(&self, ck: CloudKey) -> IVec2 {
        let squares = &self.clouds[&ck].squares;
        let beside = || {
            squares
                .iter()
                .flat_map(|s| SIDES.map(|side| s.cell + side))
                .filter(|c| !self.taken.contains_key(c))
        };
        beside()
            .find(|&c| self.clear_around(c, Some(ck)))
            .or_else(|| beside().next())
            .unwrap_or_else(|| {
                // Hemmed in on every side: the cloud's cells have no free neighbour, which
                // the deck's size makes impossible in practice.
                let far = self.taken.keys().map(|c| c.x).max().unwrap_or(0);
                IVec2::new(far + 2, squares[0].cell.y)
            })
    }

    /// Notes when each square went empty and removes those idle past [`IDLE_SECONDS`] whose
    /// leaving keeps their cloud whole, newest first; a cloud with no square left goes.
    fn retire_idle(&mut self, now: f64) -> bool {
        let mut changed = false;
        let mut emptied = Vec::new();
        for cloud in self.clouds.values_mut() {
            for square in &mut cloud.squares {
                if square.is_empty() {
                    square.idle_since.get_or_insert(now);
                } else {
                    square.idle_since = None;
                }
            }
            let mut i = cloud.squares.len();
            while i > 0 {
                i -= 1;
                let idle = cloud.squares[i]
                    .idle_since
                    .is_some_and(|t| now - t >= IDLE_SECONDS);
                if !idle {
                    continue;
                }
                let rest: Vec<IVec2> = cloud
                    .squares
                    .iter()
                    .enumerate()
                    .filter(|&(j, _)| j != i)
                    .map(|(_, s)| s.cell)
                    .collect();
                if joined(&rest) {
                    let gone = cloud.squares.remove(i);
                    self.taken.remove(&gone.cell);
                    changed = true;
                }
            }
            if cloud.squares.is_empty() {
                emptied.push(cloud.key);
            }
        }
        for key in emptied {
            self.clouds.remove(&key);
        }
        changed
    }
}

#[cfg(test)]
mod tests;

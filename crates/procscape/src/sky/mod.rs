//! The sky (ADR-304 decisions 5 and 7, ADR-305 §4): what processes' connections off the host
//! reach, as the collector's endpoint table names them (ADR-202), seated at the vertices of
//! still clouds of floor-grid squares on the sky deck.
//!
//! A **service endpoint** (a remote protocol, address and port that processes here connected
//! to) is a faceted ball 0.6 across; a **client endpoint** (a remote address connected to a
//! port served here) a square cup, mouth up. Both are steel, since an endpoint has no
//! category, and grow with their connections by ADR-303's doubling rule. Each is labelled
//! with what the kernel printed and nothing more (`tcp 203.0.113.7:443`,
//! `client 198.51.100.20 -> tcp/22`), within 45 of the camera.
//!
//! The clouds and their rules are the [`book`]'s; [`draw`] draws them. A cloud is laid flat
//! on the deck at the held horizon's sky height, its filled squares at ADR-306's hull fill
//! and its outline in steel; a square whose block has no endpoint is drawn as an outline
//! only. Clouds are laid out again only at a full layout (the first snapshot and Rearrange).
//!
//! Each process's beam fans out from its collar to the endpoints it reaches ([`crate::beams`]).

use std::collections::{BTreeMap, HashMap};

use bevy::prelude::*;
use procscape_layout::Horizon;
use procscape_protocol::{Bridge, Endpoint, EndpointKey, ProcessId, Role};

use crate::{
    scene::FloorBounds,
    strata::{HeldHorizon, hold_horizon},
    terminals::{SocketEnds, scale},
    towers::{FeedApplied, FullLayout},
};

pub mod book;
mod draw;

pub use book::{Block, CloudKey};
use book::{Book, vertex};

/// A service endpoint's ball across, at one connection.
pub const BALL: f32 = 0.6;
/// A client endpoint's cup across, at one connection.
pub const CUP: f32 = 0.6;
/// How often idle squares and held vertices are looked at, in seconds, between table changes.
const CLOCK_SECONDS: f64 = 0.5;
/// How far the sky deck stands above the horizon: ADR-304 decision 3's 36, a stratum pitch.
pub const DECK_ABOVE_HORIZON: f32 = 36.0;

/// The sky's scale: how far its deck stands above the horizon, and a cloud square's side in
/// grid cells. One place for both, which the dev socket can set to compare sizes.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct SkyScale {
    /// The deck's height above the horizon.
    pub above_horizon: f32,
    /// A cloud square's side, in floor-grid cells.
    pub cells: u32,
}

impl SkyScale {
    /// The deck's height under the held horizon.
    #[must_use]
    pub fn deck(self, held: Horizon) -> f32 {
        held.height() + self.above_horizon
    }
}

impl Default for SkyScale {
    fn default() -> Self {
        Self {
            above_horizon: DECK_ABOVE_HORIZON,
            cells: book::SQUARE_CELLS,
        }
    }
}

/// The endpoint table and the bridges, as the collector last sent them (ADR-202).
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct SkyTable {
    /// Every endpoint, by id.
    pub endpoints: BTreeMap<u32, EndpointKey>,
    /// Every bridge on the host, by index.
    pub bridges: Vec<Bridge>,
}

impl SkyTable {
    /// The table from the collector's lists.
    #[must_use]
    pub fn new(endpoints: Vec<Endpoint>, bridges: Vec<Bridge>) -> Self {
        Self {
            endpoints: endpoints.into_iter().map(|e| (e.id, e.key)).collect(),
            bridges,
        }
    }

    /// Endpoint `id`'s label, while the table holds it.
    #[must_use]
    pub fn label(&self, id: u32) -> Option<String> {
        self.endpoints.get(&id).map(EndpointKey::label)
    }

    /// Bridge `index`'s name, while the host has it.
    #[must_use]
    pub fn bridge(&self, index: u32) -> Option<&Bridge> {
        self.bridges.iter().find(|b| b.index == index)
    }
}

/// Every cloud and every endpoint's seat.
#[derive(Resource, Default, Debug)]
pub struct Clouds(pub Book);

/// An endpoint as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnEndpoint {
    /// Its id in the table.
    pub id: u32,
    /// What it is.
    pub key: EndpointKey,
    /// Its cloud.
    pub cloud: CloudKey,
    /// The vertex it sits on, on the deck: where its fans end and its panel's hairline lands.
    pub vertex: Vec3,
    /// Its scale for its connections, 1 to 2.
    pub scale: f32,
    /// Connections to it, summed over its processes.
    pub connections: u32,
    /// The processes connected to it, with their connections, most first.
    pub holders: Vec<(ProcessId, u32)>,
    /// Its label.
    pub text: String,
    /// When it was first seated, in the viewer's clock.
    pub since: f64,
    /// It left the table and holds its vertex a while.
    pub gone: bool,
}

impl DrawnEndpoint {
    /// Its size across.
    #[must_use]
    pub fn across(&self) -> f32 {
        match self.key.role {
            Role::Service => BALL * self.scale,
            Role::Client => CUP * self.scale,
        }
    }

    /// Its box, standing on its vertex.
    #[must_use]
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let half = self.across() * 0.5;
        (
            self.vertex - Vec3::new(half, 0.0, half),
            self.vertex + Vec3::new(half, self.across(), half),
        )
    }

    /// The top of it, where its label stands.
    #[must_use]
    pub fn top(&self) -> Vec3 {
        self.vertex + Vec3::Y * self.across()
    }
}

/// A cloud square as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnSquare {
    /// Its cell.
    pub cell: IVec2,
    /// Its block.
    pub block: Block,
    /// Endpoints sitting in it.
    pub endpoints: usize,
}

/// A cloud as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnCloud {
    /// What it holds.
    pub key: CloudKey,
    /// Its squares, oldest first.
    pub squares: Vec<DrawnSquare>,
    /// Connections to its endpoints.
    pub connections: u32,
}

impl DrawnCloud {
    /// The centre of its oldest square on a deck at `deck` with squares `square` on a side,
    /// where its panel's hairline lands.
    #[must_use]
    pub fn anchor(&self, deck: f32, square: f32) -> Vec3 {
        let c = self.squares[0].cell.as_vec2() * square + Vec2::splat(square * 0.5);
        Vec3::new(c.x, deck, c.y)
    }

    /// Endpoints sitting in it.
    #[must_use]
    pub fn endpoints(&self) -> usize {
        self.squares.iter().map(|s| s.endpoints).sum()
    }
}

/// The sky as drawn: the deck's height, every cloud and every endpoint.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct DrawnSky {
    /// The deck's height.
    pub deck: f32,
    /// A cloud square's side.
    pub square: f32,
    /// Every cloud, in key order.
    pub clouds: Vec<DrawnCloud>,
    /// Every endpoint, by id.
    pub endpoints: Vec<DrawnEndpoint>,
    /// Each endpoint's index in `endpoints`, by id.
    index: HashMap<u32, usize>,
}

impl DrawnSky {
    /// Endpoint `id` as drawn.
    #[must_use]
    pub fn endpoint(&self, id: u32) -> Option<&DrawnEndpoint> {
        self.index.get(&id).map(|&i| &self.endpoints[i])
    }

    /// The cloud holding `key`.
    #[must_use]
    pub fn cloud(&self, key: CloudKey) -> Option<&DrawnCloud> {
        self.clouds.iter().find(|c| c.key == key)
    }
}

/// The systems that lay the sky; the beams' fans follow them.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SkyLaid;

/// Seats the endpoint table in its clouds and draws them.
pub struct SkyPlugin;

impl Plugin for SkyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SkyTable>()
            .init_resource::<SkyScale>()
            .init_resource::<Clouds>()
            .init_resource::<DrawnSky>()
            .init_resource::<SocketEnds>()
            .init_resource::<HeldHorizon>()
            .add_message::<FullLayout>()
            .add_systems(Startup, draw::setup)
            .add_systems(
                Update,
                ((track, lay).chain().in_set(SkyLaid), draw::follow)
                    .chain()
                    .after(FeedApplied)
                    .after(hold_horizon),
            );
    }
}

/// Keeps the book in step with the table and the clock: seats new endpoints, holds those
/// gone, retires idle squares, and lays every cloud out again at a full layout.
fn track(
    time: Res<Time>,
    table: Res<SkyTable>,
    scale: Res<SkyScale>,
    bounds: Res<FloorBounds>,
    mut layouts: MessageReader<FullLayout>,
    mut clouds: ResMut<Clouds>,
    mut last: Local<f64>,
) {
    let now = time.elapsed_secs_f64();
    let book = clouds.bypass_change_detection();
    if bounds.is_changed() {
        book.0.set_area(bounds.lo, bounds.hi);
    }
    if scale.is_changed() && book.0.set_square(scale.cells, &table.endpoints, now) {
        clouds.set_changed();
        *last = now;
        return;
    }
    if layouts.read().count() > 0 {
        book.0.rearrange(&table.endpoints, now);
        clouds.set_changed();
        *last = now;
        return;
    }
    if !table.is_changed() && now - *last < CLOCK_SECONDS {
        return;
    }
    *last = now;
    if book.0.update(&table.endpoints, now) {
        clouds.set_changed();
    }
}

/// Lays the sky out from the book, the processes' connections and the held horizon.
fn lay(
    clouds: Res<Clouds>,
    ends: Res<SocketEnds>,
    horizon: Res<HeldHorizon>,
    scale: Res<SkyScale>,
    mut drawn: ResMut<DrawnSky>,
) {
    if !clouds.is_changed() && !ends.is_changed() && !horizon.is_changed() && !scale.is_changed() {
        return;
    }
    let next = laid(&clouds.0, &ends.0, scale.deck(horizon.0));
    drawn.set_if_neq(next);
}

/// The sky as `book` seats it on a deck at `deck`, each endpoint counting the connections
/// `ends` give it.
#[must_use]
pub fn laid(
    book: &Book,
    ends: &HashMap<ProcessId, procscape_protocol::Ends>,
    deck: f32,
) -> DrawnSky {
    let mut holders: HashMap<u32, Vec<(ProcessId, u32)>> = HashMap::new();
    for (&id, e) in ends {
        for c in &e.endpoints {
            holders.entry(c.id).or_default().push((id, c.count));
        }
    }
    let mut endpoints = Vec::new();
    let mut index = HashMap::new();
    for (id, seat) in book.seats() {
        let mut who = holders.remove(&id).unwrap_or_default();
        who.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let connections: u32 = who.iter().map(|w| w.1).sum();
        index.insert(id, endpoints.len());
        endpoints.push(DrawnEndpoint {
            id,
            key: seat.key,
            cloud: seat.cloud,
            vertex: vertex(seat.cell, seat.slot, deck, book.square()),
            scale: scale(connections),
            connections,
            holders: who,
            text: seat.key.label(),
            since: seat.since,
            gone: seat.gone.is_some(),
        });
    }
    let clouds = book
        .clouds()
        .map(|cloud| {
            let squares: Vec<DrawnSquare> = cloud
                .squares
                .iter()
                .map(|s| DrawnSquare {
                    cell: s.cell,
                    block: s.block,
                    endpoints: s.seats.iter().flatten().count(),
                })
                .collect();
            let connections = cloud
                .squares
                .iter()
                .flat_map(|s| s.seats.iter().flatten())
                .filter_map(|id| index.get(id).map(|&i| endpoints[i].connections))
                .sum();
            DrawnCloud {
                key: cloud.key,
                squares,
                connections,
            }
        })
        .collect();
    DrawnSky {
        deck,
        square: book.square(),
        clouds,
        endpoints,
        index,
    }
}

#[cfg(test)]
mod tests;

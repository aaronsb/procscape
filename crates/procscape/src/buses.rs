//! Buses between towers (SPEC §9, ADR-301): routes every known relation, sweeps each into
//! one band with rounded bends, and draws the bands of each kind and category as one mesh of
//! the shared faceted material, with the trays' rails as thin boxes. A relation inferred
//! rather than confirmed (ADR-200's candidate) is drawn like any other but without direction
//! marks, since nothing confirmed which ends hold it. Each pass also leaves every bus's
//! centreline as drawn ([`lines`]), for picking a bus and for its inspector.

use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

use procscape_protocol::ProcessId;

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, MeshTag, PrimitiveTopology},
    prelude::*,
};

use crate::{
    faceted::{self, Arrows, Faceted, Pattern},
    palette,
    routes::{self, Endpoint, Group, Kind, Relation, Routing, Strand, TRUNK_AT},
    sweep::MeshData,
    towers::{FeedApplied, Tower},
};

pub mod lines;
use lines::BusLines;

/// Margin of a tower's selection box around its widest box; a bus ends on that box.
pub const BOX_MARGIN: f32 = 0.3;
/// How far a bus's color is drawn toward the floor, so buses stay quiet under the towers.
const MUTE: f32 = 0.45;

/// The relations to draw; the feed sets them.
#[derive(Resource, Default, PartialEq)]
pub struct Relations(pub Vec<Relation>);

/// The last routing pass, for what is placed around the buses afterwards (terminals).
#[derive(Resource, Default)]
pub struct Routed(pub Routing);

/// The last routing pass's size and time, for the dev socket's `state`.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct RouteStats {
    /// Relations given to the pass.
    pub relations: usize,
    /// Relations routed: both ends stand.
    pub routed: usize,
    /// How long the pass took, in milliseconds, sweeping and the lines for picking included.
    pub ms: f32,
    /// Passes run since the viewer started.
    pub passes: u64,
}

/// How buses are drawn: groups this large sharing a port or a stretch of tray collapse into
/// one ruled trunk, a level of detail for processes with more buses than the scene can show
/// one by one; and whether long buses gather along desire paths.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusStyle {
    /// The trunk threshold.
    pub trunk_at: usize,
    /// Whether long buses route along desire paths over the tray graph.
    pub bundling: bool,
}

impl Default for BusStyle {
    fn default() -> Self {
        Self {
            trunk_at: TRUNK_AT,
            bundling: routes::BUNDLING,
        }
    }
}

/// Every tower as routing sees it: where it stands, and its selection box.
pub fn endpoints<'a>(towers: impl Iterator<Item = &'a Tower>) -> HashMap<ProcessId, Endpoint> {
    towers
        .map(|t| {
            (
                t.id,
                Endpoint {
                    at: Vec3::new(t.at.at.x, 0.0, t.at.at.y),
                    floor: t.at.floor,
                    half: t.width * 0.5 + BOX_MARGIN,
                    top: t.height + BOX_MARGIN,
                    category: t.category,
                },
            )
        })
        .collect()
}

/// The system set that routes and draws the buses; what is placed around them runs after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct BusesRouted;

/// Marks an entity drawing buses or rails.
#[derive(Component)]
struct Bus;

/// Keeps the buses in step with the towers and relations.
pub struct BusPlugin;

impl Plugin for BusPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Relations>()
            .init_resource::<Routed>()
            .init_resource::<RouteStats>()
            .init_resource::<BusStyle>()
            .init_resource::<BusLines>()
            .add_systems(Update, follow.in_set(BusesRouted).after(FeedApplied));
    }
}

/// The color of a bus from a tower of `category`, as sRGB bytes.
pub fn color(category: usize) -> [u8; 3] {
    let c = palette::CATEGORIES[category % palette::CATEGORIES.len()];
    let [r, g, b, _] = c.mix(&palette::FLOOR, MUTE).to_srgba().to_u8_array();
    [r, g, b]
}

/// How far a bus's pattern ink is drawn from its color toward white, in linear light;
/// `faceted.wesl` holds the same value.
const TINT: f32 = 0.35;

/// The ink a bus of sRGB color `rgb` draws its pattern in, as sRGB bytes.
#[must_use]
pub fn ink([r, g, b]: [u8; 3]) -> [u8; 3] {
    let base = LinearRgba::from(Color::srgb_u8(r, g, b));
    let [r, g, b, _] = Color::from(base.mix(&LinearRgba::WHITE, TINT))
        .to_srgba()
        .to_u8_array();
    [r, g, b]
}

/// The direction marks a single bus of `kind` carries: a pipe's run from writer to reader,
/// a socket's both ways, and a shared resource has none.
#[must_use]
pub fn arrows(kind: Kind) -> Arrows {
    match kind {
        Kind::Pipe => Arrows::OneWay,
        Kind::Unix | Kind::Inet => Arrows::TwoWay,
        Kind::Shared => Arrows::None,
    }
}

/// The pattern a bus of `kind` is drawn with, along the band in a lighter tone of its color
/// (see [`ink`]).
#[must_use]
pub fn pattern(kind: Kind) -> Pattern {
    match kind {
        Kind::Unix => Pattern::Solid,
        Kind::Pipe => Pattern::Diagonal,
        Kind::Inet => Pattern::Dots,
        Kind::Shared => Pattern::Crosshatch,
    }
}

/// Appends `strand`'s band to `data`. A one-way relation's is swept from its `a` end, so its
/// distance along rises the way the data runs; any other's from the route's start.
pub(crate) fn sweep_strand(data: &mut MeshData, strand: &Strand) {
    debug_assert_eq!(strand.counts.len() + 1, strand.points.len());
    if !strand.reversed || arrows(strand.group.0) != Arrows::OneWay {
        data.sweep(&strand.points, &strand.counts, &strand.radii);
        return;
    }
    let mut points = strand.points.clone();
    let mut counts = strand.counts.clone();
    let mut radii = strand.radii.clone();
    radii.resize(points.len(), 0.0);
    points.reverse();
    counts.reverse();
    radii.reverse();
    data.sweep(&points, &counts, &radii);
}

/// A band mesh from swept buffers.
pub fn mesh(data: MeshData) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, data.lanes)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, data.stretches)
    .with_inserted_indices(Indices::U32(data.indices))
}

/// Whether any of the `changed` towers is an end of one of `relations`: only then can a
/// tower's change move a route.
fn touches(relations: &[Relation], mut changed: impl Iterator<Item = ProcessId>) -> bool {
    let Some(first) = changed.next() else {
        return false;
    };
    let ends: HashSet<ProcessId> = relations.iter().flat_map(|r| [r.a, r.b]).collect();
    std::iter::once(first)
        .chain(changed)
        .any(|id| ends.contains(&id))
}

/// Reroutes everything when the relations, the style, or a tower at the end of a relation
/// change. Routing is a global pass over every relation (ADR-301 consequences, #48) that
/// takes about 170 ms at a live desktop's 1,400 relations, so a tower that no bus reaches,
/// such as a short-lived process starting, never triggers it; the meshes are simply rebuilt.
#[allow(clippy::too_many_arguments)]
fn follow(
    mut commands: Commands,
    faceted: Res<Faceted>,
    mut meshes: ResMut<Assets<Mesh>>,
    relations: Res<Relations>,
    style: Res<BusStyle>,
    towers: Query<&Tower>,
    changed: Query<&Tower, Changed<Tower>>,
    existing: Query<Entity, With<Bus>>,
    mut routed: ResMut<Routed>,
    mut lines: ResMut<BusLines>,
    mut stats: ResMut<RouteStats>,
) {
    if !relations.is_changed()
        && !style.is_changed()
        && !touches(&relations.0, changed.iter().map(|t| t.id))
    {
        return;
    }
    let started = Instant::now();
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let ends = endpoints(towers.iter());
    let routing = routes::route(&ends, &relations.0, style.trunk_at, style.bundling);
    let mut groups: HashMap<(Group, bool), MeshData> = HashMap::new();
    for strand in &routing.strands {
        sweep_strand(
            groups.entry((strand.group, strand.candidate)).or_default(),
            strand,
        );
    }
    for ((group, candidate), data) in groups {
        let marks = if candidate {
            Arrows::None
        } else {
            arrows(group.0)
        };
        commands.spawn((
            Bus,
            Mesh3d(meshes.add(mesh(data))),
            MeshMaterial3d(faceted.solid.clone()),
            MeshTag::new(faceted::tag_value(
                color(group.1),
                pattern(group.0).bits() | marks.bits(),
            )),
            Transform::IDENTITY,
        ));
    }
    let [r, g, b, _] = palette::GRID.to_srgba().to_u8_array();
    for rail in &routing.rails {
        commands.spawn((
            Bus,
            Mesh3d(faceted.cube.clone()),
            MeshMaterial3d(faceted.solid.clone()),
            MeshTag::new(faceted::tag_value([r, g, b], 0)),
            Transform::from_translation(rail.centre).with_scale(rail.size),
        ));
    }
    lines.0 = lines::build(&routing, &relations.0);
    *stats = RouteStats {
        relations: relations.0.len(),
        routed: routing.strands.len(),
        ms: started.elapsed().as_secs_f32() * 1000.0,
        passes: stats.passes + 1,
    };
    debug!(
        "routed {} of {} relations in {:.1} ms",
        stats.routed, stats.relations, stats.ms
    );
    routed.0 = routing;
}

#[cfg(test)]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
mod tests;

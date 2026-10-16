//! Buses between towers (SPEC §9, ADR-301): routes every known relation, sweeps each into
//! one band with rounded bends, and draws the bands of each kind and category as one mesh of
//! the shared faceted material, with the trays' rails as thin boxes. A relation inferred
//! rather than confirmed (ADR-200's candidate) is drawn like any other but without direction
//! marks, since nothing confirmed which ends hold it. Each pass also leaves every bus's
//! centreline as drawn ([`lines`]), for picking a bus and for its inspector.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    hash::{BuildHasher, Hash, Hasher, RandomState},
    time::Instant,
};

use procscape_protocol::ProcessId;

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, MeshTag, PrimitiveTopology},
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task, block_on, futures_lite::future},
};

use crate::{
    faceted::{self, Arrows, Faceted, Pattern},
    palette,
    routes::{self, Endpoint, Group, Kind, Relation, Routing, Strand},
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
    /// How far the last pass's routes trailed the change they answer, in milliseconds: from
    /// the first change after the pass before it began to this pass landing, its wait behind
    /// a pass in flight included (ADR-314 §5's latency).
    pub latency_ms: f32,
    /// Whether a pass is running or waiting to begin (ADR-313 §5).
    pub pending: bool,
    /// Passes run since the viewer started.
    pub passes: u64,
    /// Passes not run because nothing routing reads had changed since the last one.
    pub skipped: u64,
    /// The longest the main thread has spent on routing in one frame since the dev socket's
    /// last `state`, in milliseconds: snapshotting a pass's inputs, polling it, or putting its
    /// meshes in place.
    pub frame_ms_max: f32,
}

/// What a routing pass hands back: the routing, each group's swept band, the lines for
/// picking, and how long it took.
struct Finished {
    routing: Routing,
    bands: Vec<((Group, bool), MeshData)>,
    lines: Vec<lines::BusLine>,
    relations: usize,
    ms: f32,
}

/// The routing pass in flight, at most one: routing runs off the main thread, the frame
/// drawing the last pass that landed until the next one does. Changes while a pass runs
/// are gathered into the next.
#[derive(Resource, Default)]
pub struct RoutingJob {
    task: Option<Task<Finished>>,
    /// When something routing reads first changed since the last pass began.
    dirty: Option<Instant>,
    /// The first change the pass in flight answers.
    asked: Option<Instant>,
    /// The last pass's inputs, hashed, so a pass over the same inputs is skipped.
    last: Option<u64>,
    /// This run's key for that hash (ADR-313 §5): other users control what it reads of
    /// their processes, and a per-run key leaves them no collision to aim for.
    keys: RandomState,
    /// Route on the main thread instead, the frame waiting for the pass: for tests, and
    /// for comparing frame times (`background off` at the dev socket).
    pub inline: bool,
}

impl RoutingJob {
    /// Whether a pass is running or waiting to begin.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.task.is_some() || self.dirty.is_some()
    }
}

/// A hash, keyed by `keys`, of everything a routing pass reads: the style, each tower's
/// place and box, each relation's ends and kind, and the floors the drawn routing found busy.
fn inputs_hash(
    keys: &RandomState,
    ends: &HashMap<ProcessId, Endpoint>,
    relations: &[Relation],
    style: routes::Style,
    was_busy: &BTreeSet<u32>,
) -> u64 {
    let mut h = keys.build_hasher();
    (style.trunk_at, style.bundling, style.levels, was_busy).hash(&mut h);
    let mut ids: Vec<&ProcessId> = ends.keys().collect();
    ids.sort();
    for id in ids {
        let e = &ends[id];
        id.hash(&mut h);
        [e.at.x, e.at.z, e.half, e.top]
            .map(f32::to_bits)
            .hash(&mut h);
        (e.floor, e.category).hash(&mut h);
    }
    for r in relations {
        (r.a, r.b, r.kind, r.candidate).hash(&mut h);
    }
    h.finish()
}

/// One routing pass, off the main thread: route, sweep every band, and build the lines.
/// `was_busy` holds the floors the drawn routing found busy, for `levels auto`'s hysteresis.
fn pass(
    ends: &HashMap<ProcessId, Endpoint>,
    relations: &[Relation],
    style: routes::Style,
    was_busy: &BTreeSet<u32>,
) -> Finished {
    let started = Instant::now();
    let routing = routes::route_after(ends, relations, style, was_busy);
    let mut groups: HashMap<(Group, bool), MeshData> = HashMap::new();
    for strand in &routing.strands {
        sweep_strand(
            groups.entry((strand.group, strand.candidate)).or_default(),
            strand,
        );
    }
    let lines = lines::build(&routing, relations);
    Finished {
        routing,
        bands: groups.into_iter().collect(),
        lines,
        relations: relations.len(),
        ms: started.elapsed().as_secs_f32() * 1000.0,
    }
}

/// How buses are drawn: the trunk threshold, a level of detail for processes with more
/// buses than the scene can show one by one; whether long buses gather along desire paths;
/// and whether buses cruise at flight levels.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BusStyle(pub routes::Style);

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
            .init_resource::<RoutingJob>()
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
/// change. Routing is a global pass over every relation (ADR-301 consequences, #48, #91), so
/// it runs on the async compute pool: this system snapshots what the pass reads, skips it
/// when nothing it reads has changed, and puts the meshes in place when it lands. A tower
/// that no bus reaches, such as a short-lived process starting, never triggers a pass.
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
    mut job: ResMut<RoutingJob>,
    (mut routed, mut lines, mut stats): (ResMut<Routed>, ResMut<BusLines>, ResMut<RouteStats>),
) {
    let started = Instant::now();
    if relations.is_changed()
        || style.is_changed()
        || touches(&relations.0, changed.iter().map(|t| t.id))
    {
        job.dirty = job.dirty.or(Some(started));
    }
    if job.task.is_none()
        && let Some(since) = job.dirty.take()
    {
        let ends = endpoints(towers.iter());
        let was_busy = routed.0.busy();
        let hash = inputs_hash(&job.keys, &ends, &relations.0, style.0, &was_busy);
        if job.last == Some(hash) {
            stats.skipped += 1;
        } else {
            job.last = Some(hash);
            job.asked = Some(since);
            let (rels, style) = (relations.0.clone(), style.0);
            job.task = Some(
                AsyncComputeTaskPool::get()
                    .spawn(async move { pass(&ends, &rels, style, &was_busy) }),
            );
        }
    }
    let inline = job.inline;
    let done = job.task.as_mut().and_then(|task| {
        if inline {
            Some(block_on(task))
        } else {
            block_on(future::poll_once(task))
        }
    });
    let Some(done) = done else {
        stats.pending = job.busy();
        stats.frame_ms_max = stats
            .frame_ms_max
            .max(started.elapsed().as_secs_f32() * 1000.0);
        return;
    };
    job.task = None;
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    for ((group, candidate), data) in done.bands {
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
    for rail in &done.routing.rails {
        commands.spawn((
            Bus,
            Mesh3d(faceted.cube.clone()),
            MeshMaterial3d(faceted.solid.clone()),
            MeshTag::new(faceted::tag_value([r, g, b], 0)),
            Transform::from_translation(rail.centre).with_scale(rail.size),
        ));
    }
    lines.0 = done.lines;
    *stats = RouteStats {
        relations: done.relations,
        routed: done.routing.strands.len(),
        ms: done.ms,
        latency_ms: job
            .asked
            .take()
            .map_or(done.ms, |asked| asked.elapsed().as_secs_f32() * 1000.0),
        pending: job.busy(),
        passes: stats.passes + 1,
        skipped: stats.skipped,
        frame_ms_max: stats
            .frame_ms_max
            .max(started.elapsed().as_secs_f32() * 1000.0),
    };
    debug!(
        "routed {} of {} relations in {:.1} ms",
        stats.routed, stats.relations, stats.ms
    );
    routed.0 = done.routing;
}

#[cfg(test)]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
mod tests;

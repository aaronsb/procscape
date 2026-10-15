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

pub mod highlight;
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
/// one by one.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusStyle {
    /// The trunk threshold.
    pub trunk_at: usize,
}

impl Default for BusStyle {
    fn default() -> Self {
        Self { trunk_at: TRUNK_AT }
    }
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
            .add_plugins(highlight::HighlightPlugin)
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
    let ends: HashMap<_, _> = towers
        .iter()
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
        .collect();
    let routing = routes::route(&ends, &relations.0, style.trunk_at);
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
mod tests {
    use super::*;
    use crate::{
        demo, sweep,
        towers::{
            FeedEvent,
            tests::{Frames, pid, spot, tower_of},
        },
    };

    use procscape_layout::Placement;

    #[test]
    fn should_run_a_pipes_distance_along_from_writer_to_reader() {
        let id = |pid| procscape_protocol::ProcessId {
            pid,
            start_ticks: u64::from(pid),
        };
        let end = |x: f32| Endpoint {
            at: Vec3::new(x, 0.0, 0.0),
            floor: 0,
            half: 1.4,
            top: 8.3,
            category: 0,
        };
        let towers = HashMap::from([(id(1), end(0.0)), (id(2), end(14.4))]);
        // The far end of the band, where its distance along is greatest.
        let far_end = |a, b| {
            let pipe = Relation {
                a: id(a),
                b: id(b),
                kind: Kind::Pipe,
                candidate: false,
            };
            let routing = routes::route(&towers, &[pipe], TRUNK_AT);
            let mut data = MeshData::default();
            sweep_strand(&mut data, &routing.strands[0]);
            let (i, _) = data
                .lanes
                .iter()
                .enumerate()
                .max_by(|x, y| x.1[1].total_cmp(&y.1[1]))
                .unwrap();
            Vec3::from_array(data.positions[i]).x
        };
        assert!(
            far_end(1, 2) > 7.2,
            "1 writes, so the distance rises toward 2"
        );
        assert!(far_end(2, 1) < 7.2, "2 writes, so it rises toward 1");
    }

    #[test]
    fn should_sweep_a_reversed_strand_into_the_same_band() {
        let (ends, relations) = demo_scene();
        for trunk_at in [routes::TRUNK_AT, 3] {
            let routing = routes::route(&ends, &relations, trunk_at);
            for strand in &routing.strands {
                // As a pipe, so every strand takes the reversal path.
                let strand = &Strand {
                    group: (Kind::Pipe, strand.group.1),
                    ..strand.clone()
                };
                let (mut there, mut back) = (MeshData::default(), MeshData::default());
                sweep_strand(
                    &mut there,
                    &Strand {
                        reversed: false,
                        ..strand.clone()
                    },
                );
                sweep_strand(
                    &mut back,
                    &Strand {
                        reversed: true,
                        ..strand.clone()
                    },
                );
                // Each wide-face corner of one sweep lies on one of the other's, with the same
                // lanes; bands far out on the floor agree to f32's precision there.
                let wide = |m: &MeshData| -> Vec<(Vec3, f32)> {
                    m.positions
                        .iter()
                        .zip(&m.lanes)
                        .filter(|(_, l)| l[0] > 0.5)
                        .map(|(p, l)| (Vec3::from_array(*p), l[0]))
                        .collect()
                };
                let (a, b) = (wide(&there), wide(&back));
                let covered = |from: &[(Vec3, f32)], to: &[(Vec3, f32)]| {
                    from.iter().all(|(p, l)| {
                        to.iter()
                            .any(|(q, m)| p.distance(*q) < 2e-3 && (l - m).abs() < 0.5)
                    })
                };
                assert!(covered(&a, &b) && covered(&b, &a), "{:?}", strand.points);
            }
        }
    }

    #[test]
    fn should_reroute_only_for_a_tower_a_bus_reaches() {
        let id = |pid| procscape_protocol::ProcessId {
            pid,
            start_ticks: u64::from(pid),
        };
        let relations = [Relation {
            a: id(1),
            b: id(2),
            kind: Kind::Unix,
            candidate: false,
        }];
        assert!(touches(&relations, [id(7), id(2)].into_iter()));
        assert!(
            !touches(&relations, [id(7), id(8)].into_iter()),
            "no bus reaches them"
        );
        assert!(!touches(&relations, std::iter::empty()));
        assert!(!touches(&[], [id(1)].into_iter()));
    }

    /// Three towers in a row, the first two joined by a unix socket, after their first frame;
    /// and how many routing passes have run.
    fn joined() -> (Frames, u64) {
        let mut frames = Frames::scene();
        frames.run(vec![
            FeedEvent::Upsert(
                [0.0, 14.4, 28.8]
                    .into_iter()
                    .zip(1..)
                    .map(|(x, n)| tower_of(pid(n), 2, spot(x)))
                    .collect(),
            ),
            FeedEvent::Relations(vec![Relation {
                a: pid(1),
                b: pid(2),
                kind: Kind::Unix,
                candidate: false,
            }]),
        ]);
        let passes = passes(&frames);
        (frames, passes)
    }

    fn passes(frames: &Frames) -> u64 {
        frames.app.world().resource::<RouteStats>().passes
    }

    #[test]
    fn should_route_once_more_when_a_tower_at_the_end_of_a_bus_moves() {
        let (mut frames, before) = joined();
        assert_eq!(before, 1, "the first frame routes the bus");
        frames.run(vec![FeedEvent::Upsert(vec![tower_of(
            pid(2),
            2,
            spot(20.0),
        )])]);
        assert_eq!(passes(&frames), 2);
        frames.run(Vec::new());
        assert_eq!(passes(&frames), 2, "and only once");
    }

    #[test]
    fn should_not_route_when_a_tower_no_bus_reaches_moves() {
        let (mut frames, before) = joined();
        frames.run(vec![FeedEvent::Upsert(vec![tower_of(
            pid(3),
            2,
            spot(40.0),
        )])]);
        assert_eq!(passes(&frames), before);
    }

    #[test]
    fn should_mark_direction_only_where_a_kind_has_one() {
        assert_eq!(arrows(Kind::Pipe), Arrows::OneWay);
        assert_eq!(arrows(Kind::Unix), Arrows::TwoWay);
        assert_eq!(arrows(Kind::Inet), Arrows::TwoWay);
        assert_eq!(arrows(Kind::Shared), Arrows::None);
    }

    #[test]
    fn should_tint_pattern_ink_as_the_shader_does() {
        let shader = include_str!("faceted.wesl");
        let line = format!("const BUS_TINT: f32 = {TINT};");
        assert!(shader.contains(&line), "faceted.wesl lacks {line:?}");
    }

    /// The demo's scene as routing sees it, every tower a nominal size.
    fn demo_scene() -> (
        HashMap<procscape_protocol::ProcessId, Endpoint>,
        Vec<Relation>,
    ) {
        let nodes = demo::machine();
        let placement = Placement::full(&nodes);
        let ends = nodes
            .iter()
            .filter_map(|n| {
                let spot = placement.spot(n.id)?;
                Some((
                    n.id,
                    Endpoint {
                        at: Vec3::new(spot.at.x, 0.0, spot.at.y),
                        floor: spot.floor,
                        half: 1.1 + BOX_MARGIN,
                        top: 8.0 + BOX_MARGIN,
                        category: n.category,
                    },
                ))
            })
            .collect();
        (ends, demo::relations(&nodes))
    }

    /// A cross-section of a swept band: where, its axes, how wide and thick, and whose.
    #[derive(Clone, Copy)]
    struct Probe {
        at: Vec3,
        along: Vec3,
        across: Vec3,
        up: Vec3,
        width: f32,
        height: f32,
        lanes: u32,
        strand: usize,
        group: Group,
    }

    /// Spacing of probes along a band.
    const STEP: f32 = 0.05;

    /// Every swept band, cut into cross-sections every few centimetres.
    fn probes(routing: &routes::Routing) -> Vec<Probe> {
        let mut out = Vec::new();
        for (i, strand) in routing.strands.iter().enumerate() {
            let samples = sweep::samples(&strand.points, &strand.counts, &strand.radii);
            let frames = sweep::frames(&samples);
            for (w, f) in samples.windows(2).zip(frames.windows(2)) {
                let (a, b) = (w[0], w[1]);
                // Two corners meeting on a short segment share a sample; nothing lies between.
                if a.at.distance(b.at) < 1e-4 {
                    continue;
                }
                let steps = (a.at.distance(b.at) / STEP).ceil().max(1.0) as u32;
                for k in 0..steps {
                    let t = k as f32 / steps as f32;
                    out.push(Probe {
                        at: a.at.lerp(b.at, t),
                        along: (b.at - a.at).normalize(),
                        across: f[0].0.lerp(f[1].0, t).normalize(),
                        up: f[0].1.lerp(f[1].1, t).normalize(),
                        width: a.width + (b.width - a.width) * t,
                        height: a.height + (b.height - a.height) * t,
                        lanes: a.lanes.max(b.lanes),
                        strand: i,
                        group: strand.group,
                    });
                }
            }
        }
        out
    }

    /// Pairs of cross-sections from different buses that overlap: a point across one lies
    /// inside the other's band, measured along that band's own axes. Buses that share a
    /// trunk anywhere run inside one another there and part where one branches off, so
    /// trunk mates are not compared.
    fn collisions(probes: &[Probe]) -> Vec<(Probe, Probe)> {
        let cell = |v: Vec3| ((v.x / 1.5).floor() as i32, (v.z / 1.5).floor() as i32);
        let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, p) in probes.iter().enumerate() {
            grid.entry(cell(p.at)).or_default().push(i);
        }
        // A point of `p`'s cross-section, `a` across it and `u` through it, inside `q`.
        let inside = |p: &Probe, a: f32, u: f32, q: &Probe| {
            let d = p.at + p.across * a + p.up * u - q.at;
            d.dot(q.across).abs() < q.width * 0.5 - 1e-3
                && d.dot(q.along).abs() < STEP * 0.5
                && d.dot(q.up).abs() < q.height * 0.5 - 1e-3
        };
        let mut mates = std::collections::HashSet::new();
        for p in probes.iter().filter(|p| p.lanes > 1) {
            for &j in grid.get(&cell(p.at)).map_or(&[][..], Vec::as_slice) {
                let q = probes[j];
                if q.strand != p.strand && q.group == p.group && q.at.distance(p.at) < STEP {
                    mates.insert((p.strand.min(q.strand), p.strand.max(q.strand)));
                }
            }
        }
        let mut hits = Vec::new();
        for p in probes {
            let (cx, cz) = cell(p.at);
            for dx in -1..=1 {
                for dz in -1..=1 {
                    for &j in grid.get(&(cx + dx, cz + dz)).map_or(&[][..], Vec::as_slice) {
                        let q = probes[j];
                        if q.strand == p.strand
                            || mates.contains(&(p.strand.min(q.strand), p.strand.max(q.strand)))
                        {
                            continue;
                        }
                        let hit = (0..5).any(|k| {
                            let a = (k as f32 / 4.0 - 0.5) * (p.width - 2e-3);
                            [-0.5, 0.0, 0.5]
                                .into_iter()
                                .any(|u| inside(p, a, u * (p.height - 2e-3), &q))
                        });
                        if hit {
                            hits.push((*p, q));
                        }
                    }
                }
            }
        }
        hits
    }

    #[test]
    fn should_never_set_a_turn_tighter_than_half_a_band_in_the_demo_scene() {
        let (ends, relations) = demo_scene();
        for trunk_at in [routes::TRUNK_AT, 3] {
            let routing = routes::route(&ends, &relations, trunk_at);
            let tightest = routing
                .strands
                .iter()
                .flat_map(|s| s.radii.iter().copied())
                .filter(|&r| r > 0.0)
                .fold(f32::MAX, f32::min);
            assert!(
                tightest >= routes::BAND_WIDTH * 0.5 - 1e-5,
                "trunks at {trunk_at}: {tightest}"
            );
        }
    }

    #[test]
    fn should_never_fold_a_band_back_on_itself_in_the_demo_scene() {
        let (ends, relations) = demo_scene();
        for trunk_at in [routes::TRUNK_AT, 3, 2] {
            let routing = routes::route(&ends, &relations, trunk_at);
            for (i, strand) in routing.strands.iter().enumerate() {
                let folded = sweep::fold_steps(&strand.points, &strand.counts, &strand.radii);
                assert!(
                    folded.is_empty(),
                    "trunks at {trunk_at}, strand {i}: {folded:?}"
                );
            }
        }
    }

    #[test]
    fn should_keep_every_bus_clear_of_every_other_in_the_demo_scene() {
        let (ends, relations) = demo_scene();
        // With trunks off, a port's floor run can lie along another bus's lane (#46).
        for trunk_at in [routes::TRUNK_AT, 3, 2] {
            let routing = routes::route(&ends, &relations, trunk_at);
            assert_eq!(
                routing.strands.len(),
                relations.len(),
                "every demo relation is routed"
            );
            let hits = collisions(&probes(&routing));
            let shown: Vec<String> = hits
                .iter()
                .take(5)
                .map(|(p, q)| {
                    format!(
                        "strands {} and {} at {:?} / {:?}",
                        p.strand, q.strand, p.at, q.at
                    )
                })
                .collect();
            assert!(
                hits.is_empty(),
                "trunk_at {trunk_at}: {} overlaps, e.g. {shown:#?}",
                hits.len()
            );
        }
    }

    /// Two towers wide enough that the column tray beside each lies between a port's drop
    /// and its face, joined by a bus of each kind that draws a different pattern. A band
    /// whose lane lies nearer the face than the drop leaves its port, drops, and runs back
    /// under the stub along the floor, as where a merged tray lands beside a live tower.
    fn doubling_back() -> (
        HashMap<procscape_protocol::ProcessId, Endpoint>,
        Vec<Relation>,
    ) {
        let id = |pid| procscape_protocol::ProcessId {
            pid,
            start_ticks: u64::from(pid),
        };
        let end = |x: f32, z: f32| Endpoint {
            at: Vec3::new(x, 0.0, z),
            floor: 0,
            half: 4.6,
            top: 8.3,
            category: 0,
        };
        let towers = HashMap::from([(id(1), end(0.0, 0.0)), (id(2), end(28.8, 39.0))]);
        let relations = [Kind::Unix, Kind::Pipe, Kind::Shared]
            .into_iter()
            .map(|kind| Relation {
                a: id(1),
                b: id(2),
                kind,
                candidate: false,
            })
            .collect();
        (towers, relations)
    }

    /// Whether the band heads one way along the floor into a climb and the other way out of
    /// it.
    fn doubles_back(points: &[Vec3]) -> bool {
        points.windows(4).any(|w| {
            let (before, climb, after) = (w[1] - w[0], w[2] - w[1], w[3] - w[2]);
            climb.x.abs() + climb.z.abs() < 1e-3
                && climb.y.abs() > 1e-3
                && before.y.abs() < 1e-3
                && after.y.abs() < 1e-3
                && before.dot(after) < 0.0
        })
    }

    #[test]
    fn should_keep_every_band_face_up_where_it_doubles_back_at_a_port() {
        let (towers, relations) = doubling_back();
        let routing = routes::route(&towers, &relations, TRUNK_AT);
        let doubled: Vec<Group> = routing
            .strands
            .iter()
            .filter(|s| doubles_back(&s.points))
            .map(|s| s.group)
            .collect();
        assert!(
            !doubled.is_empty(),
            "the fixture no longer doubles a band back at a port, so it tests nothing"
        );
        for strand in &routing.strands {
            let mut data = MeshData::default();
            sweep_strand(&mut data, strand);
            let inward = sweep::backwards(&data);
            assert!(
                inward.is_empty(),
                "{:?} turns {} triangles inward: {:?}",
                strand.group,
                inward.len(),
                strand.points
            );
        }
    }
}

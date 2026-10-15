//! Tests of [`super`]: the bus meshes, and routing's soundness over the demo's scene.

use super::*;
use crate::{
    demo, sweep,
    towers::{
        FeedEvent,
        tests::{Frames, pid, spot, tower_of},
    },
};

use procscape_layout::Placement;
use procscape_protocol::ProcessId;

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
    let shader = include_str!("../faceted.wesl");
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

/// Endpoints for routing tests: towers of nominal size at `(x, z)` on their floors.
fn towers_at(spots: &[(u32, f32, f32, u32)]) -> HashMap<ProcessId, Endpoint> {
    spots
        .iter()
        .map(|&(p, x, z, floor)| {
            (
                pid(p),
                Endpoint {
                    at: Vec3::new(x, 0.0, z),
                    floor,
                    half: 1.4,
                    top: 8.3,
                    category: 0,
                },
            )
        })
        .collect()
}

fn unix(a: u32, b: u32) -> Relation {
    Relation {
        a: pid(a),
        b: pid(b),
        kind: Kind::Unix,
        candidate: false,
    }
}

#[test]
fn should_keep_a_riser_clear_of_a_run_on_the_floor_it_climbs_to() {
    // 1 on the ground climbs to 2 a floor up, beside 2's column at x 24 (#72). On that
    // floor, 3's bus runs along 4's column at x 23.2, right where the riser comes up.
    let towers = towers_at(&[
        (1, 0.0, 0.0, 0),
        (2, 28.8, 39.0, 1),
        (3, 0.0, -20.0, 1),
        (4, 28.0, 30.0, 1),
    ]);
    let routing = routes::route(&towers, &[unix(1, 2), unix(3, 4)], TRUNK_AT);
    let hits = collisions(&probes(&routing));
    assert!(
        hits.is_empty(),
        "{} overlaps, first at {:?}",
        hits.len(),
        hits.first().map(|(p, q)| (p.at, q.at))
    );
}

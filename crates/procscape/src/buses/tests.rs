//! Tests of [`super`]: the bus meshes, and routing's soundness over the demo's scene.

use super::*;
use crate::{
    demo,
    routes::Levels,
    sweep,
    towers::{
        FeedEvent,
        tests::{Frames, pid, spot, tower_of},
    },
};

use std::time::Instant;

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
        let routing = routes::route(&towers, &[pipe], routes::Style::default());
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
        let routing = routes::route(
            &ends,
            &relations,
            routes::Style {
                trunk_at,
                ..routes::Style::default()
            },
        );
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

/// Three towers in a row, the first two joined by a unix socket, after their first frame;
/// and how many routing passes have run.
fn joined() -> (Frames, u64) {
    let mut frames = Frames::scene();
    inline(&mut frames);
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

/// Routes on the main thread, each frame waiting for its pass, so a test counts passes
/// frame by frame.
fn inline(frames: &mut Frames) {
    frames.app.world_mut().resource_mut::<RoutingJob>().inline = true;
}

#[test]
fn should_keep_the_last_routing_until_a_background_pass_lands() {
    let mut frames = Frames::scene();
    frames.run(vec![
        FeedEvent::Upsert(
            [0.0, 14.4]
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
    let started = Instant::now();
    while passes(&frames) == 0 && started.elapsed().as_secs() < 10 {
        assert_eq!(
            frames.app.world().resource::<Routed>().0.strands.len(),
            0,
            "nothing is drawn before the first pass lands"
        );
        frames.run(Vec::new());
    }
    assert_eq!(passes(&frames), 1, "the pass lands within ten seconds");
    assert_eq!(frames.app.world().resource::<Routed>().0.strands.len(), 1);
    assert!(!frames.app.world().resource::<RoutingJob>().busy());
    // The routes trailed the change by at least the pass's own time, and nothing is pending.
    let stats = *frames.app.world().resource::<RouteStats>();
    assert!(stats.latency_ms >= stats.ms, "{stats:?}");
    assert!(!stats.pending);
}

#[test]
fn should_skip_a_pass_when_nothing_it_reads_has_changed() {
    let (mut frames, before) = joined();
    let style = frames.app.world().resource::<BusStyle>().0;
    frames.app.world_mut().resource_mut::<BusStyle>().0 = style;
    frames.run(Vec::new());
    let stats = *frames.app.world().resource::<RouteStats>();
    assert_eq!((stats.passes, stats.skipped), (before, 1));
}

#[test]
fn should_key_the_inputs_hash_per_run() {
    let (ends, relations) = demo_scene();
    let style = routes::Style::default();
    let none = BTreeSet::new();
    let (one, other) = (RandomState::new(), RandomState::new());
    let hash = |keys| inputs_hash(keys, &ends, &relations, style, &none);
    assert_eq!(hash(&one), hash(&one), "one key hashes one scene alike");
    assert_ne!(
        hash(&one),
        hash(&other),
        "another run's key hashes it otherwise"
    );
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
fn should_route_again_when_a_tower_no_bus_reaches_moves() {
    // Its box is an obstacle to every other tower's buses (ADR-314 §4).
    let (mut frames, before) = joined();
    frames.run(vec![FeedEvent::Upsert(vec![tower_of(
        pid(3),
        2,
        spot(40.0),
    )])]);
    assert_eq!(passes(&frames), before + 1);
}

#[test]
fn should_route_again_when_a_tower_no_bus_reaches_goes() {
    let (mut frames, before) = joined();
    frames.run(vec![FeedEvent::Remove(vec![pid(3)])]);
    frames.run(Vec::new());
    assert_eq!(passes(&frames), before + 1);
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

/// Every trunk threshold of `trunk_at`, with and without desire paths, and with flight
/// levels off, on busy floors only, and on every floor.
fn sweeps(trunk_at: &[usize]) -> Vec<routes::Style> {
    let mut out = Vec::new();
    for &trunk_at in trunk_at {
        for bundling in [false, true] {
            for levels in Levels::ALL {
                out.push(routes::Style {
                    trunk_at,
                    bundling,
                    levels,
                });
            }
        }
    }
    out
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
    for style in sweeps(&[routes::TRUNK_AT, 3]) {
        let routing = routes::route(&ends, &relations, style);
        let tightest = routing
            .strands
            .iter()
            .flat_map(|s| s.radii.iter().copied())
            .filter(|&r| r > 0.0)
            .fold(f32::MAX, f32::min);
        assert!(
            tightest >= routes::BAND_WIDTH * 0.5 - 1e-5,
            "{style:?}: {tightest}"
        );
    }
}

#[test]
fn should_never_fold_a_band_back_on_itself_in_the_demo_scene() {
    let (ends, relations) = demo_scene();
    for style in sweeps(&[routes::TRUNK_AT, 3, 2]) {
        let routing = routes::route(&ends, &relations, style);
        for (i, strand) in routing.strands.iter().enumerate() {
            let folded = sweep::fold_steps(&strand.points, &strand.counts, &strand.radii);
            assert!(folded.is_empty(), "{style:?}, strand {i}: {folded:?}");
        }
    }
}

#[test]
fn should_keep_every_bus_clear_of_every_other_in_the_demo_scene() {
    let (ends, relations) = demo_scene();
    // With trunks off, a port's floor run can lie along another bus's lane (#46).
    for style in sweeps(&[routes::TRUNK_AT, 3, 2]) {
        let routing = routes::route(&ends, &relations, style);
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
            "{style:?}: {} overlaps, e.g. {shown:#?}",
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
    // The fixed shape on the tray plane: a desire path would take these buses another way,
    // and a level would lift the floor run the band doubles back along.
    let routing = routes::route(
        &towers,
        &relations,
        routes::Style {
            bundling: false,
            levels: Levels::Off,
            ..routes::Style::default()
        },
    );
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

/// The demo's scene with `extra` more relations, each between a tower and another within a
/// few cells of it on any floor, picked by `seed`: denser than the demo, with more buses
/// climbing between floors (#48, #72).
fn dense_scene(
    extra: usize,
    seed: u64,
) -> (
    HashMap<procscape_protocol::ProcessId, Endpoint>,
    Vec<Relation>,
) {
    let (ends, mut relations) = demo_scene();
    let mut ids: Vec<ProcessId> = ends.keys().copied().collect();
    ids.sort();
    let mut state = seed.max(1);
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize
    };
    let mut added = 0;
    while added < extra {
        let a = ids[next() % ids.len()];
        let at = ends[&a].at;
        let near: Vec<ProcessId> = ids
            .iter()
            .copied()
            .filter(|b| {
                let d = ends[b].at - at;
                *b != a && d.x.abs() < 40.0 && d.z.abs() < 40.0
            })
            .collect();
        if near.is_empty() {
            continue;
        }
        relations.push(Relation {
            a,
            b: near[next() % near.len()],
            kind: Kind::ALL[next() % Kind::ALL.len()],
            candidate: false,
        });
        added += 1;
    }
    (ends, relations)
}

#[test]
fn should_route_one_scene_the_same_way_every_time() {
    // Each pass builds its own hash maps, each with its own random order, so routing one
    // scene several times in one process sees different orders: the routing must not.
    let (ends, relations) = dense_scene(200, 7);
    for style in sweeps(&[routes::TRUNK_AT, 3]) {
        let first = routes::route(&ends, &relations, style);
        for _ in 0..4 {
            assert!(
                first.strands == routes::route(&ends, &relations, style).strands,
                "{style:?}: one scene routed two ways"
            );
        }
    }
}

/// A scene `procscape dev routes <path>` wrote: every tower's endpoint and every relation.
fn captured_scene(
    path: &str,
) -> (
    HashMap<procscape_protocol::ProcessId, Endpoint>,
    Vec<Relation>,
) {
    let text = std::fs::read_to_string(path).expect("a routes capture");
    let mut ends = HashMap::new();
    let mut relations = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let id = |p: &str, t: &str| ProcessId {
            pid: p.parse().unwrap(),
            start_ticks: t.parse().unwrap(),
        };
        let num = |s: &str| s.parse::<f32>().unwrap();
        match words[..] {
            ["tower", p, t, x, z, floor, half, top, category] => {
                ends.insert(
                    id(p, t),
                    Endpoint {
                        at: Vec3::new(num(x), 0.0, num(z)),
                        floor: floor.parse().unwrap(),
                        half: num(half),
                        top: num(top),
                        category: category.parse().unwrap(),
                    },
                );
            }
            ["relation", ap, at, bp, bt, kind, candidate] => relations.push(Relation {
                a: id(ap, at),
                b: id(bp, bt),
                kind: Kind::ALL[kind.parse::<usize>().unwrap()],
                candidate: candidate == "1",
            }),
            _ => panic!("unreadable line {line:?}"),
        }
    }
    (ends, relations)
}

/// What a routing pass draws, for comparing desire paths with the fixed shape.
fn measure(
    ends: &HashMap<procscape_protocol::ProcessId, Endpoint>,
    relations: &[Relation],
    style: routes::Style,
) -> String {
    // The pass's time: the fastest of a few, after one to warm up.
    let mut fastest = f64::MAX;
    let mut routing = routes::route(ends, relations, style);
    for _ in 0..3 {
        let started = Instant::now();
        routing = routes::route(ends, relations, style);
        fastest = fastest.min(started.elapsed().as_secs_f64() * 1000.0);
    }
    let length: f32 = routing
        .strands
        .iter()
        .flat_map(|s| s.points.windows(2).map(|w| w[0].distance(w[1])))
        .sum();
    // Each tray has two rails, each as long as the tray.
    let trays = routing.rails.len() / 2;
    let ink: f32 = routing
        .rails
        .iter()
        .map(|r| r.size.x.max(r.size.z))
        .sum::<f32>()
        * 0.5;
    let hits = collisions(&probes(&routing));
    let mut pairs: Vec<(usize, usize, bool)> = hits
        .iter()
        .map(|(p, q)| {
            let climb = p.along.y.abs() > 0.7 || q.along.y.abs() > 0.7;
            (p.strand.min(q.strand), p.strand.max(q.strand), climb)
        })
        .collect();
    pairs.sort_unstable();
    pairs.dedup_by_key(|p| (p.0, p.1));
    let climbing = pairs.iter().filter(|p| p.2).count();
    let boxed = box_hits(&routing, ends, relations).len();
    // With levels auto, each floor's mode and crossings per unit of tray.
    let floors: Vec<String> = routing
        .floors
        .iter()
        .filter(|t| t.crossings > 0)
        .map(|t| {
            format!(
                "{}{} {:.2} peak {}{}",
                t.floor,
                if t.busy { " busy" } else { "" },
                t.density(),
                t.peak,
                if t.washboard() { " washboard" } else { "" }
            )
        })
        .collect();
    format!(
        "| {} | {} | {} | {} | {length:.0} | {trays} | {ink:.0} | {} | {} ({} over the cap) | {} ({climbing} at a riser) | {boxed} | {fastest:.1} | {} |",
        if style.bundling { "on" } else { "off" },
        style.levels.label(),
        routing.strands.len(),
        routing.bundled,
        routing.crossings,
        routing.levels,
        routing.over_levels,
        pairs.len(),
        floors.join(", "),
    )
}

/// Prints routing's measures with desire paths and without, over the demo, the demo with
/// 200 more relations nearby (#48's dense case), and a capture from a live viewer when
/// `PROCSCAPE_ROUTES` names one. Run in a release build:
/// `PROCSCAPE_ROUTES=/abs/routes.txt cargo test --release -p procscape -- --ignored
/// should_print_routing_measures --nocapture`.
#[test]
#[ignore = "prints measures; run by hand"]
fn should_print_routing_measures() {
    let mut scenes = vec![
        ("demo".to_owned(), demo_scene()),
        ("demo + 200 nearby (seed 7)".to_owned(), dense_scene(200, 7)),
    ];
    if let Ok(path) = std::env::var("PROCSCAPE_ROUTES") {
        scenes.push((format!("capture {path}"), captured_scene(&path)));
    }
    for (name, (ends, relations)) in scenes {
        eprintln!(
            "\n{name}: {} towers, {} relations",
            ends.len(),
            relations.len()
        );
        eprintln!(
            "| bundling | levels | strands | bundled | length | trays | tray length | humps | levels used | overlapping pairs | box hits | ms | floors with crossings (auto) |"
        );
        eprintln!("|---|---|---|---|---|---|---|---|---|---|---|---|---|");
        for bundling in [false, true] {
            for levels in Levels::ALL {
                let style = routes::Style {
                    bundling,
                    levels,
                    ..routes::Style::default()
                };
                eprintln!("{}", measure(&ends, &relations, style));
            }
        }
    }
}

/// The grades, in degrees, of every segment of `routing` that climbs while it runs along
/// the floor: neither level nor vertical.
fn grades(routing: &routes::Routing) -> Vec<f32> {
    routing
        .strands
        .iter()
        .flat_map(|s| s.points.windows(2))
        .filter_map(|w| {
            let d = w[1] - w[0];
            let run = d.x.hypot(d.z);
            (d.y.abs() > 1e-3 && run > 1e-3).then(|| d.y.abs().atan2(run).to_degrees())
        })
        .collect()
}

/// Pairs of strands whose level runs cross in plan, one along x and one along z, each with
/// whether they cross at one height.
fn plan_crossings(routing: &routes::Routing) -> Vec<(usize, usize, bool)> {
    // Every level run: strand, along x, fixed coordinate, extent, height.
    let mut runs = Vec::new();
    for (s, strand) in routing.strands.iter().enumerate() {
        for w in strand.points.windows(2) {
            let (a, b) = (w[0], w[1]);
            if (a.y - b.y).abs() > 1e-3 {
                continue;
            }
            if (a.z - b.z).abs() < 1e-3 && (a.x - b.x).abs() > 1e-3 {
                runs.push((s, true, a.z, a.x.min(b.x), a.x.max(b.x), a.y));
            } else if (a.x - b.x).abs() < 1e-3 && (a.z - b.z).abs() > 1e-3 {
                runs.push((s, false, a.x, a.z.min(b.z), a.z.max(b.z), a.y));
            }
        }
    }
    let half = routes::BAND_WIDTH * 0.5;
    let mut out = Vec::new();
    for x in runs.iter().filter(|r| r.1) {
        for z in runs.iter().filter(|r| !r.1) {
            let same_floor = (x.5 - z.5).abs() < 9.0;
            if x.0 != z.0
                && same_floor
                && x.3 < z.2 - half
                && x.4 > z.2 + half
                && z.3 < x.2 - half
                && z.4 > x.2 + half
            {
                out.push((x.0, z.0, (x.5 - z.5).abs() < 1e-3));
            }
        }
    }
    out
}

#[test]
fn should_put_buses_that_cross_on_different_levels_in_the_demo_scene() {
    let (ends, relations) = demo_scene();
    for bundling in [false, true] {
        let style = routes::Style {
            bundling,
            levels: Levels::On,
            ..routes::Style::default()
        };
        let routing = routes::route(&ends, &relations, style);
        let crossings = plan_crossings(&routing);
        assert!(
            crossings.iter().any(|c| !c.2),
            "the demo's buses cross in plan, so levels have something to keep apart"
        );
        // Only trunk mates that part and cross share a level where they cross.
        let level: Vec<_> = crossings
            .iter()
            .filter(|c| routing.strands[c.0].group != routing.strands[c.1].group)
            .filter(|c| c.2 || routing.strands[c.0].level == routing.strands[c.1].level)
            .collect();
        assert!(
            level.is_empty(),
            "bundling {bundling}: buses of different groups cross on one level: {level:?}"
        );
        assert!(routing.levels > 1 && routing.levels <= routes::MAX_LEVELS);
        assert_eq!(routing.over_levels, 0);
    }
}

#[test]
fn should_change_height_only_at_lattice_grades_with_levels() {
    let (ends, relations) = demo_scene();
    let on_lattice = |g: f32| routes::GRADES.iter().any(|l| (g - l).abs() < 0.5);
    let humped = grades(&routes::route(
        &ends,
        &relations,
        routes::Style {
            levels: Levels::Off,
            ..routes::Style::default()
        },
    ));
    assert!(
        humped.iter().any(|&g| !on_lattice(g)),
        "humps climb off the lattice, so the check can see a stray grade"
    );
    let levelled = grades(&routes::route(
        &ends,
        &relations,
        routes::Style {
            levels: Levels::On,
            ..routes::Style::default()
        },
    ));
    assert!(!levelled.is_empty(), "ports ramp to their levels");
    let stray: Vec<f32> = levelled.into_iter().filter(|&g| !on_lattice(g)).collect();
    assert!(stray.is_empty(), "grades off the lattice: {stray:?}");
}

#[test]
fn should_trace_every_relation_and_its_reverse_alike_with_levels() {
    let (ends, relations) = demo_scene();
    let reversed: Vec<Relation> = relations
        .iter()
        .map(|r| Relation {
            a: r.b,
            b: r.a,
            ..*r
        })
        .collect();
    for levels in [Levels::On, Levels::Auto] {
        let style = routes::Style {
            levels,
            ..routes::Style::default()
        };
        let there = routes::route(&ends, &relations, style);
        let back = routes::route(&ends, &reversed, style);
        assert_eq!(there.strands.len(), back.strands.len());
        for (a, b) in there.strands.iter().zip(&back.strands) {
            assert_eq!(a.points, b.points, "{levels:?}, relation {}", a.relation);
            assert_eq!((a.level, a.counts.clone()), (b.level, b.counts.clone()));
            assert_ne!(a.reversed, b.reversed);
        }
    }
}

#[test]
fn should_hump_every_crossing_where_no_floor_is_busy() {
    // ADR-314's observable: with desire paths, the demo and the dense demo have no busy
    // floor, so levels auto draws them exactly as levels off, humps and all. (Without desire
    // paths, the demo's ground floor washboards: a column humps three times within 4.8.)
    for (name, (ends, relations)) in [
        ("demo", demo_scene()),
        ("dense seed 7", dense_scene(200, 7)),
    ] {
        for trunk_at in [routes::TRUNK_AT, 3] {
            let style = |levels| routes::Style {
                trunk_at,
                levels,
                ..routes::Style::default()
            };
            let auto = routes::route(&ends, &relations, style(Levels::Auto));
            let off = routes::route(&ends, &relations, style(Levels::Off));
            assert!(auto.crossings > 0, "{name}: crossings to hump");
            assert!(
                auto.floors.iter().all(|t| !t.busy),
                "{name}: no floor is busy: {:?}",
                auto.floors
            );
            assert_eq!((auto.levels, auto.crossings), (0, off.crossings), "{name}");
            assert!(auto.strands == off.strands, "{name}: drawn as levels off");
        }
    }
}

/// Floor 0 crowded, a 6 by 6 grid of towers with 150 relations among them picked by a
/// fixed seed; floor 1 quiet, two towers and one relation.
fn busy_and_quiet() -> (HashMap<ProcessId, Endpoint>, Vec<Relation>) {
    let id = |pid| ProcessId {
        pid,
        start_ticks: u64::from(pid),
    };
    let end = |x: f32, z: f32, floor| Endpoint {
        at: Vec3::new(x, 0.0, z),
        floor,
        half: 1.4,
        top: 8.3,
        category: 0,
    };
    let mut ends = HashMap::new();
    for i in 0..6u32 {
        for j in 0..6u32 {
            ends.insert(
                id(1 + i * 6 + j),
                end(i as f32 * CELL_X, j as f32 * CELL_Z, 0),
            );
        }
    }
    ends.insert(id(100), end(0.0, 0.0, 1));
    ends.insert(id(101), end(3.0 * CELL_X, 2.0 * CELL_Z, 1));
    let mut state = 7u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as u32
    };
    let mut relations: Vec<Relation> = (0..150)
        .map(|_| Relation {
            a: id(1 + next() % 36),
            b: id(1 + next() % 36),
            kind: Kind::ALL[next() as usize % Kind::ALL.len()],
            candidate: false,
        })
        .collect();
    relations.push(Relation {
        a: id(100),
        b: id(101),
        kind: Kind::Unix,
        candidate: false,
    });
    (ends, relations)
}

const CELL_X: f32 = procscape_layout::CELL.x;
const CELL_Z: f32 = procscape_layout::CELL.y;

#[test]
fn should_take_levels_only_on_a_busy_floor_with_levels_auto() {
    let (ends, relations) = busy_and_quiet();
    let style = |levels| routes::Style {
        levels,
        ..routes::Style::default()
    };
    let auto = routes::route(&ends, &relations, style(Levels::Auto));
    let mode = |floor| {
        auto.floors
            .iter()
            .find(|t| t.floor == floor)
            .map(|t| t.busy)
    };
    assert_eq!(
        mode(0),
        Some(true),
        "the crowded floor is busy: {:?}",
        auto.floors
    );
    assert_ne!(mode(1), Some(true), "the quiet floor is not");
    assert!(auto.levels > 1, "the busy floor's buses take levels");
    // The quiet floor's bus is drawn as with levels off: on the tray plane, its drop from
    // the port vertical, with no ramp.
    let off = routes::route(&ends, &relations, style(Levels::Off));
    let quiet = |r: &routes::Routing| r.strands.iter().find(|s| s.relation == 150).cloned();
    assert_eq!(quiet(&auto), quiet(&off));
    // And the busy floor's crossings fall to what levels on draws there.
    let on = routes::route(&ends, &relations, style(Levels::On));
    assert!(
        auto.crossings < off.crossings && auto.crossings <= on.crossings + 1,
        "humps: auto {}, off {}, on {}",
        auto.crossings,
        off.crossings,
        on.crossings
    );
}

#[test]
fn should_climb_straight_between_a_busy_floor_and_a_quiet_one() {
    // A bus from the crowded floor 0, cruising at a level, up to the quiet floor 1's tray
    // plane: it changes height in its riser, which stays vertical, and never folds back.
    let (ends, mut relations) = busy_and_quiet();
    let (from, to) = (relations[0].a, relations[150].b);
    relations.push(Relation {
        a: from,
        b: to,
        kind: Kind::Unix,
        candidate: false,
    });
    let routing = routes::route(&ends, &relations, routes::Style::default());
    assert!(routing.busy().contains(&0) && !routing.busy().contains(&1));
    let strand = routing
        .strands
        .iter()
        .find(|s| s.relation == relations.len() - 1)
        .expect("the climbing bus is routed");
    let floor = procscape_layout::FLOOR_HEIGHT;
    let risers: Vec<_> = strand
        .points
        .windows(2)
        .filter(|w| (w[1].y - w[0].y).abs() > floor * 0.5)
        .collect();
    assert_eq!(
        risers.len(),
        1,
        "one climb between the floors: {:?}",
        strand.points
    );
    for w in risers {
        assert!(
            (w[0].x - w[1].x).abs() < 1e-3 && (w[0].z - w[1].z).abs() < 1e-3,
            "the riser stands vertical: {w:?}"
        );
    }
    let folded = sweep::fold_steps(&strand.points, &strand.counts, &strand.radii);
    assert!(folded.is_empty(), "{folded:?}");
}

#[test]
fn should_keep_a_busy_floor_busy_between_the_thresholds() {
    let (ends, relations) = busy_and_quiet();
    let style = routes::Style::default();
    let first = routes::route(&ends, &relations, style);
    let busy = first.busy();
    assert!(busy.contains(&0));
    // Routed again with the same floors remembered, it keeps its mode and its routing.
    let again = routes::route_after(&ends, &relations, style, &busy);
    assert_eq!(again.busy(), busy);
    assert_eq!(again.strands, first.strands);
}

/// Every (strand, tower) where the strand's swept band reaches into the selection box of a
/// tower other than its relation's two ends: the box picking uses, from the tower's floor
/// up to its top.
fn box_hits(
    routing: &routes::Routing,
    ends: &HashMap<ProcessId, Endpoint>,
    relations: &[Relation],
) -> Vec<(usize, ProcessId)> {
    const CELL: f32 = 8.0;
    let cell = |x: f32, z: f32| ((x / CELL).floor() as i32, (z / CELL).floor() as i32);
    let mut grid: HashMap<(i32, i32), Vec<(ProcessId, &Endpoint)>> = HashMap::new();
    for (id, e) in ends {
        let (x0, z0) = cell(e.at.x - e.half, e.at.z - e.half);
        let (x1, z1) = cell(e.at.x + e.half, e.at.z + e.half);
        for i in x0..=x1 {
            for j in z0..=z1 {
                grid.entry((i, j)).or_default().push((*id, e));
            }
        }
    }
    let inside = |p: Vec3, e: &Endpoint| {
        let floor = e.floor as f32 * procscape_layout::FLOOR_HEIGHT;
        (p.x - e.at.x).abs() < e.half - 1e-3
            && (p.z - e.at.z).abs() < e.half - 1e-3
            && p.y > floor + 1e-3
            && p.y < floor + e.top - 1e-3
    };
    let mut hits = Vec::new();
    for p in probes(routing) {
        let relation = &relations[routing.strands[p.strand].relation];
        let Some(near) = grid.get(&cell(p.at.x, p.at.z)) else {
            continue;
        };
        for &(id, e) in near {
            if id == relation.a || id == relation.b || hits.contains(&(p.strand, id)) {
                continue;
            }
            let hit = (0..5).any(|k| {
                let a = (k as f32 / 4.0 - 0.5) * p.width;
                [-0.5, 0.0, 0.5]
                    .into_iter()
                    .any(|u| inside(p.at + p.across * a + p.up * u * p.height, e))
            });
            if hit {
                hits.push((p.strand, id));
            }
        }
    }
    hits
}

#[test]
fn should_keep_every_bus_out_of_every_other_towers_box() {
    for (name, (ends, relations)) in [
        ("demo", demo_scene()),
        ("dense seed 7", dense_scene(200, 7)),
    ] {
        for style in sweeps(&[routes::TRUNK_AT]) {
            let routing = routes::route(&ends, &relations, style);
            let hits = box_hits(&routing, &ends, &relations);
            assert!(
                hits.is_empty(),
                "{name}, {style:?}: {} buses enter another tower's box, e.g. {:?}",
                hits.len(),
                hits.iter()
                    .take(3)
                    .map(|(s, id)| (s, id.pid, &routing.strands[*s].points))
                    .collect::<Vec<_>>()
            );
        }
    }
}

/// Prints how many buses enter another tower's box, with each switch, over the demo, the
/// dense demo and the live capture `PROCSCAPE_ROUTES` names: the quick half of the measures.
#[test]
#[ignore = "prints measures; run by hand"]
fn should_print_box_hits() {
    let mut scenes = vec![
        ("demo".to_owned(), demo_scene()),
        ("dense seed 7".to_owned(), dense_scene(200, 7)),
    ];
    if let Ok(path) = std::env::var("PROCSCAPE_ROUTES") {
        scenes.push(("live".to_owned(), captured_scene(&path)));
    }
    for (name, (ends, relations)) in scenes {
        for style in sweeps(&[routes::TRUNK_AT]) {
            let routing = routes::route(&ends, &relations, style);
            eprintln!(
                "BOXES {name} bundling {} levels {}: {} buses in another tower's box",
                style.bundling,
                style.levels.label(),
                box_hits(&routing, &ends, &relations).len()
            );
        }
    }
}

use bevy::{
    gizmos::retained::Gizmo,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::MeshTag,
    prelude::*,
};
use procscape_layout::{Point, Spot, Stratum};
use procscape_protocol::{Cpu, ProcessId, ProcessStats};

use super::{
    CoreLine, CoreSpec, Cores, DrawnCores,
    draw::{self, CorePart, busy_rgb},
    layout::{self, BASE, CORE_THICK, HEIGHT, PACKAGE_THICK},
    lines::{self, ALPHA},
    panel::CorePanel,
};
use crate::{
    faceted::{self, Faceted, HIDE_TOP},
    palette,
    scene::FloorBounds,
    select::{Selected, Selection},
    towers::{FullLayout, Tower},
};

fn pid(n: u32) -> ProcessId {
    ProcessId {
        pid: n,
        start_ticks: u64::from(n),
    }
}

/// `n` cores of two siblings in one package, numbered as Linux does: cpu k and k + n share a
/// core.
fn smt(n: u32) -> Vec<Cpu> {
    (0..2 * n)
        .map(|number| Cpu {
            number,
            core: number % n,
            package: 0,
            busy: 0,
        })
        .collect()
}

fn stats(state: u8, processor: u32) -> ProcessStats {
    ProcessStats {
        state,
        processor,
        ..ProcessStats::default()
    }
}

#[test]
fn should_draw_lines_for_running_processes_and_the_selected_one_and_count_each_cpus_last() {
    let processes = [
        (pid(1), stats(b'R', 3)),
        (pid(2), stats(b'S', 3)),
        (pid(3), stats(b'S', 0)),
        (pid(4), stats(b'R', 9)),
    ];
    let cores = Cores::of(
        &smt(2),
        processes.iter().map(|(id, s)| (*id, s)),
        Some(pid(3)),
    );
    assert_eq!(
        cores.lines,
        [
            CoreLine {
                id: pid(1),
                cpu: 3,
                running: true
            },
            CoreLine {
                id: pid(3),
                cpu: 0,
                running: false
            },
            CoreLine {
                id: pid(4),
                cpu: 9,
                running: true
            },
        ],
        "a sleeping process draws a line only while selected; one on an unknown CPU still \
         has its line, which drawing drops"
    );
    let last: Vec<(u32, u32)> = cores.cpus.iter().map(|c| (c.cpu.number, c.last)).collect();
    assert_eq!(last, [(0, 1), (1, 0), (2, 0), (3, 2)]);
}

#[test]
fn should_set_siblings_side_by_side_on_a_core_plate_and_cores_in_rows_on_their_package() {
    let laid = layout::lay(&smt(4), Vec2::new(100.0, -50.0));
    let top = Stratum::Machine.level(0);
    assert_eq!(laid.packages.len(), 1);
    assert_eq!(laid.cores.len(), 4);
    assert_eq!(laid.pyramids.len(), 8);
    let at = |n: u32| laid.pyramids[n as usize].base;
    // Siblings 0 and 4 share a core: side by side along x, 2.8 apart, at one depth.
    assert!(
        (at(4).x - at(0).x - 2.8).abs() < 1e-4,
        "{:?} {:?}",
        at(0),
        at(4)
    );
    assert!((at(4).z - at(0).z).abs() < 1e-4);
    // Four cores in two rows of two: core 1 beside core 0, core 2 behind it.
    assert!(at(1).x > at(4).x && (at(1).z - at(0).z).abs() < 1e-4);
    assert!((at(2).x - at(0).x).abs() < 1e-4 && at(2).z > at(0).z);
    // Pyramids stand on their core plates on the package on the slab topped at -36.
    for p in &laid.pyramids {
        assert!((p.base.y - (top + PACKAGE_THICK + CORE_THICK)).abs() < 1e-4);
        assert!((p.apex().y - p.base.y - HEIGHT).abs() < 1e-4);
    }
    let slab = laid.slab.expect("a slab under the cores");
    assert!(
        (slab.centre.y + slab.size.y * 0.5 - top).abs() < 1e-4,
        "its top at -36"
    );
    // Centred on the given footprint.
    assert!((slab.centre.xz() - Vec2::new(100.0, -50.0)).length() < 1e-3);
    let (lo, hi) = laid
        .pyramids
        .iter()
        .fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.base.xz()), hi.max(p.base.xz()))
        });
    assert!((((lo + hi) * 0.5) - Vec2::new(100.0, -50.0)).length() < 1e-3);
}

#[test]
fn should_lay_packages_in_a_row_and_nothing_without_cpus() {
    let mut cpus = smt(2);
    cpus.extend((4..8).map(|number| Cpu {
        number,
        core: number,
        package: 1,
        busy: 0,
    }));
    let laid = layout::lay(&cpus, Vec2::ZERO);
    assert_eq!(laid.packages.len(), 2);
    assert!(laid.packages[1].centre.x > laid.packages[0].centre.x);
    assert_eq!(
        laid.cores.len(),
        2 + 4,
        "package 1's CPUs each have a core of their own"
    );
    assert_eq!(layout::lay(&[], Vec2::ZERO), layout::Laid::default());
}

fn tower(n: u32, floor: u32, category: usize) -> Tower {
    Tower {
        id: pid(n),
        at: Spot {
            at: Point { x: 10.0, y: 20.0 },
            floor,
        },
        category,
        width: 2.0,
        height: 4.0,
    }
}

#[test]
fn should_drop_a_line_from_the_riser_spot_to_the_ground_then_to_the_apex() {
    let apex = Vec3::new(0.0, -33.1, 0.0);
    let spot = crate::beams::shape::riser_spot(Vec2::new(10.0, 20.0), 0);
    assert_eq!(
        lines::path(&tower(1, 0, 0), apex),
        [Vec3::new(spot.x, 0.0, spot.y), apex],
        "on the ground, straight from its spot"
    );
    let spot = crate::beams::shape::riser_spot(Vec2::new(10.0, 20.0), 2);
    assert_eq!(
        lines::path(&tower(1, 2, 0), apex),
        [
            Vec3::new(spot.x, 36.0, spot.y),
            Vec3::new(spot.x, 0.0, spot.y),
            apex
        ],
        "from an upper floor, down to the ground first"
    );
}

#[test]
fn should_colour_a_line_by_its_category_at_forty_percent_and_the_selected_one_in_full() {
    let cores = Cores {
        cpus: Vec::new(),
        lines: vec![
            CoreLine {
                id: pid(1),
                cpu: 0,
                running: true,
            },
            CoreLine {
                id: pid(2),
                cpu: 1,
                running: false,
            },
            CoreLine {
                id: pid(3),
                cpu: 7,
                running: true,
            },
            CoreLine {
                id: pid(4),
                cpu: 0,
                running: true,
            },
        ],
    };
    let drawn = DrawnCores(layout::lay(&smt(1), Vec2::ZERO).pyramids);
    let towers = [tower(1, 0, 3), tower(2, 0, 5), tower(3, 0, 1)];
    let colours: Vec<Color> = lines::lines(&cores, &drawn, Some(pid(2)), towers.iter())
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    assert_eq!(
        colours,
        [
            palette::CATEGORIES[3].with_alpha(ALPHA),
            palette::CATEGORIES[5].with_alpha(1.0),
        ],
        "no line to a CPU not drawn, nor from a process with no tower"
    );
}

#[test]
fn should_brighten_a_pyramid_with_its_busy_share() {
    let light = |busy| {
        let [r, g, b] = busy_rgb(busy);
        u32::from(r) + u32::from(g) + u32::from(b)
    };
    assert!(light(0) < light(50) && light(50) < light(100));
    assert_eq!(
        busy_rgb(100),
        busy_rgb(250),
        "a share past 100 reads as 100"
    );
}

#[test]
fn should_describe_a_core_by_its_siblings_load_and_who_runs_there() {
    let mut cpus = smt(2);
    cpus[1].busy = 37;
    let cores = Cores {
        cpus: cpus
            .iter()
            .map(|&cpu| CoreSpec {
                cpu,
                last: cpu.number * 10,
            })
            .collect(),
        lines: vec![
            CoreLine {
                id: pid(7),
                cpu: 1,
                running: true,
            },
            CoreLine {
                id: pid(8),
                cpu: 1,
                running: false,
            },
            CoreLine {
                id: pid(9),
                cpu: 2,
                running: true,
            },
        ],
    };
    let name = |id: ProcessId| (id.pid == 7).then(|| "firefox".to_owned());
    assert_eq!(
        CorePanel::of(&cores, 1, name),
        Some(CorePanel {
            number: 1,
            siblings: vec![3],
            package: 0,
            busy: 37,
            last: 10,
            running: vec![("firefox".into(), 7)],
            more: 0,
        }),
        "the selected-only line of pid 8 is not running here"
    );
    assert_eq!(CorePanel::of(&cores, 9, name), None);
}

/// An app with the cores' drawing systems and the resources they read.
fn app(cpus: &[Cpu]) -> App {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<GizmoAsset>>()
        .init_resource::<DrawnCores>()
        .init_resource::<Selected>()
        .insert_resource(FloorBounds {
            lo: Vec2::new(-40.0, -40.0),
            hi: Vec2::new(40.0, 40.0),
        })
        .insert_resource(Faceted {
            cube: Handle::default(),
            solid: Handle::default(),
            lid: Handle::default(),
            join: Handle::default(),
            slab: Handle::default(),
        })
        .insert_resource(Cores::of(cpus, [], None))
        .add_message::<FullLayout>()
        .add_systems(Startup, (draw::setup, lines::setup))
        .add_systems(Update, (draw::place, draw::shade, lines::follow).chain());
    app
}

fn pyramid_tags(app: &mut App) -> Vec<(u32, u32)> {
    let world = app.world_mut();
    let mut tags: Vec<(u32, u32)> = world
        .query::<(&CorePart, &MeshTag)>()
        .iter(world)
        .filter_map(|(part, tag)| match part {
            CorePart::Pyramid(n) => Some((*n, tag.value)),
            CorePart::Plate => None,
        })
        .collect();
    tags.sort_unstable();
    tags
}

#[test]
fn should_draw_a_shadowless_pyramid_per_cpu_and_retag_only_on_load() {
    let mut app = app(&smt(2));
    app.update();
    let world = app.world_mut();
    let parts: Vec<(CorePart, bool, Vec3)> = world
        .query::<(
            &CorePart,
            Has<NotShadowCaster>,
            Has<NotShadowReceiver>,
            &Transform,
        )>()
        .iter(world)
        .map(|(p, cast, take, t)| (*p, cast && take, t.scale))
        .collect();
    let pyramids = parts
        .iter()
        .filter(|p| matches!(p.0, CorePart::Pyramid(_)))
        .count();
    assert_eq!(pyramids, 4);
    assert_eq!(
        parts.len(),
        4 + 2 + 1 + 1,
        "pyramids, core plates, package, slab"
    );
    assert!(parts.iter().all(|p| p.1), "no part casts or takes a shadow");
    assert!(
        parts
            .iter()
            .filter(|p| matches!(p.0, CorePart::Pyramid(_)))
            .all(|p| p.2 == Vec3::new(BASE, HEIGHT, BASE))
    );
    assert_eq!(app.world().resource::<DrawnCores>().0.len(), 4);
    let idle = faceted::tag_value(busy_rgb(0), HIDE_TOP);
    assert!(pyramid_tags(&mut app).iter().all(|&(_, t)| t == idle));

    // Load moves: the same entities, retagged.
    let before: Vec<Entity> = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<CorePart>>()
            .iter(world)
            .collect()
    };
    let mut cpus = smt(2);
    cpus[2].busy = 80;
    app.insert_resource(Cores::of(&cpus, [], None));
    app.update();
    let tags = pyramid_tags(&mut app);
    assert_eq!(tags[2], (2, faceted::tag_value(busy_rgb(80), HIDE_TOP)));
    assert_eq!(tags[0], (0, idle));
    let world = app.world_mut();
    let after: Vec<Entity> = world
        .query_filtered::<Entity, With<CorePart>>()
        .iter(world)
        .collect();
    assert_eq!(before, after, "nothing respawned for a change of load");
}

#[test]
fn should_rebuild_the_lines_gizmo_when_a_line_or_the_selection_changes() {
    let mut app = app(&smt(2));
    let t = tower(5, 0, 2);
    app.world_mut().spawn(t);
    app.update();
    let lines_drawn = |app: &mut App| {
        let world = app.world_mut();
        let handle = world
            .query::<&Gizmo>()
            .single(world)
            .expect("one core lines gizmo")
            .handle
            .clone();
        let assets = world.resource::<Assets<GizmoAsset>>();
        assets.get(&handle).map_or(0, |a| {
            a.buffer().list_positions.len() + a.buffer().strip_positions.len()
        })
    };
    assert_eq!(lines_drawn(&mut app), 0, "no running process, no line");
    let s = stats(b'R', 1);
    app.insert_resource(Cores::of(&smt(2), [(pid(5), &s)], None));
    app.update();
    assert!(
        lines_drawn(&mut app) > 0,
        "a running process draws its line"
    );
    let root = app.world_mut().spawn_empty().id();
    app.insert_resource(Selected(Some(Selection {
        id: pid(5),
        root,
        focus: crate::select::Focus::Process,
    })));
    app.update();
    assert!(lines_drawn(&mut app) > 0);
}

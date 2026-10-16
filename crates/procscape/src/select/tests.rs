//! Tests of [`super`].

use super::*;
use super::{bus::*, pick::*};
use crate::sky::DrawnSky;
use crate::{buses::lines::BusLine, camera::FlyCamera, terminals::DrawnTerminal};
use bevy_egui::input::EguiWantsInput;
use procscape_layout::{Point, Spot};

fn size(width: f32, height: f32) -> Extent {
    Extent { width, height }
}

/// A tower root for process `pid`, `width` wide and `height` tall.
fn root(pid: u32, width: f32, height: f32) -> (Tower, Extent) {
    let tower = Tower {
        id: ProcessId {
            pid,
            start_ticks: 1,
        },
        at: Spot {
            at: Point { x: 0.0, y: 0.0 },
            floor: 0,
        },
        category: 0,
        width,
        height,
    };
    (tower, size(width, height))
}

/// The tower box `ray` enters first, each tower given by its key, ground point and size.
fn pick_towers<K>(ray: Ray3d, towers: impl IntoIterator<Item = (K, Vec3, Extent)>) -> Option<K> {
    pick(
        ray,
        towers.into_iter().map(|(key, ground, size)| {
            let (lo, hi) = tower_box(ground, size);
            (key, lo, hi)
        }),
    )
    .map(|(_, key)| key)
}

fn down_from(origin: Vec3, toward: Vec3) -> Ray3d {
    Ray3d::new(origin, Dir3::new(toward - origin).unwrap())
}

#[test]
fn should_pick_the_nearer_of_two_towers_on_the_ray() {
    let eye = Vec3::new(-50.0, 10.0, 0.0);
    let ray = down_from(eye, Vec3::new(50.0, 2.0, 0.0));
    let towers = [
        (2, Vec3::new(20.0, 0.0, 0.0), size(2.0, 8.0)),
        (1, Vec3::new(0.0, 0.0, 0.0), size(2.0, 8.0)),
    ];
    assert_eq!(pick_towers(ray, towers), Some(1));
}

#[test]
fn should_pick_a_tower_on_an_upper_floor_where_it_stands() {
    // Straight down over two stacked towers: the one on the floor above is met first.
    let ray = down_from(Vec3::new(0.0, 100.0, 0.0), Vec3::new(0.0, 20.0, 0.0));
    let towers = [
        (1, Vec3::new(0.0, 0.0, 0.0), size(2.0, 8.0)),
        (2, Vec3::new(0.0, 18.0, 0.0), size(2.0, 8.0)),
    ];
    assert_eq!(pick_towers(ray, towers), Some(2));
}

#[test]
fn should_miss_beside_a_tower_and_above_its_lid() {
    let t = || [(1, Vec3::ZERO, size(2.0, 8.0))];
    let beside = down_from(Vec3::new(1.5, 50.0, 0.0), Vec3::new(1.5, 0.0, 0.0));
    assert_eq!(pick_towers(beside, t()), None);
    let over = down_from(Vec3::new(-50.0, 9.0, 0.0), Vec3::new(50.0, 9.0, 0.0));
    assert_eq!(pick_towers(over, t()), None);
    let behind = down_from(Vec3::new(10.0, 4.0, 0.0), Vec3::new(20.0, 4.0, 0.0));
    assert_eq!(
        pick_towers(behind, t()),
        None,
        "a tower behind the eye is not picked"
    );
}

#[test]
fn should_pick_past_a_tower_the_camera_stands_inside() {
    let ray = down_from(Vec3::new(0.0, 4.0, 0.0), Vec3::new(20.0, 4.0, 0.0));
    let towers = [
        (1, Vec3::ZERO, size(2.0, 8.0)),
        (2, Vec3::new(20.0, 0.0, 0.0), size(2.0, 8.0)),
    ];
    assert_eq!(pick_towers(ray, towers), Some(2));
}

/// A listening terminal of `id`, its end-piece 0.8 on a side standing at (0, 0, 2.6).
fn listening(id: ProcessId) -> DrawnTerminal {
    DrawnTerminal {
        id,
        class: Class::Listening,
        count: 3,
        text: "tcp/22".into(),
        category: 3,
        base: Vec3::new(0.0, 0.0, 2.6),
        size: Vec3::splat(0.8),
    }
}

#[test]
fn should_select_a_terminals_process_with_the_terminal_in_focus() {
    let id = ProcessId {
        pid: 7,
        start_ticks: 1,
    };
    let root = Entity::from_bits(42);
    let towers = [(root, id, Vec3::ZERO, size(2.0, 8.0))];
    let terminals = [listening(id)];
    // Low from the front: through the end-piece, then the tower's +z face behind it.
    let through = down_from(Vec3::new(0.0, 3.0, 20.0), Vec3::new(0.0, 0.4, 2.6));
    assert_eq!(
        target_at(
            through,
            1e-3,
            &towers,
            &terminals,
            &[],
            &[],
            &[],
            &[],
            &DrawnSky::default()
        ),
        Some(Target::Object(Selection {
            id,
            root,
            focus: Focus::Terminal(Class::Listening),
        }))
    );
    // Over the end-piece's top at 0.8: the tower's face at mid-height.
    let over = down_from(Vec3::new(0.0, 3.0, 20.0), Vec3::new(0.0, 5.0, 0.0));
    assert_eq!(
        target_at(
            over,
            1e-3,
            &towers,
            &terminals,
            &[],
            &[],
            &[],
            &[],
            &DrawnSky::default()
        ),
        Some(Target::Object(Selection {
            id,
            root,
            focus: Focus::Process,
        }))
    );
    assert_eq!(
        target_at(
            through,
            1e-3,
            &[],
            &terminals,
            &[],
            &[],
            &[],
            &[],
            &DrawnSky::default()
        ),
        None,
        "a terminal whose tower is gone selects nothing"
    );
}

#[test]
fn should_select_a_drawn_terminal_by_pid_and_class() {
    let (mut app, selection) = selected_app();
    app.world_mut()
        .resource_mut::<DrawnTerminals>()
        .0
        .push(listening(selection.id));
    app.world_mut()
        .write_message(SelectRequest::Terminal(7, Class::Unpaired));
    app.update();
    assert_eq!(
        app.world().resource::<Selected>().0,
        Some(selection),
        "no unpaired terminal is drawn"
    );
    app.world_mut()
        .write_message(SelectRequest::Terminal(7, Class::Listening));
    app.update();
    assert_eq!(
        app.world().resource::<Selected>().0,
        Some(Selection {
            focus: Focus::Terminal(Class::Listening),
            ..selection
        })
    );
}

/// A beam of `id` rising from (−4.4, 4, 5.65) to a horizon at 54, its collar's top at 54.15.
fn beam(id: ProcessId) -> crate::beams::DrawnBeam {
    crate::beams::DrawnBeam {
        id,
        count: 12,
        text: "off host ×12".into(),
        category: 3,
        line: vec![
            Vec3::new(1.5, 4.0, 1.3),
            Vec3::new(1.5, 4.0, 4.95),
            Vec3::new(-4.4, 4.0, 4.95),
            Vec3::new(-4.4, 4.0, 5.65),
            Vec3::new(-4.4, 54.15, 5.65),
        ],
        width_px: 2.625,
        fans: Vec::new(),
    }
}

#[test]
fn should_select_a_beams_process_with_the_beam_in_focus_by_its_riser_or_its_collar() {
    let id = ProcessId {
        pid: 7,
        start_ticks: 1,
    };
    let root = Entity::from_bits(42);
    let towers = [(root, id, Vec3::ZERO, size(2.0, 8.0))];
    let beams = [beam(id)];
    let selection = Some(Target::Object(Selection {
        id,
        root,
        focus: Focus::Beam,
    }));
    // From the front, through the riser halfway up.
    let riser = down_from(Vec3::new(-4.4, 30.0, 40.0), Vec3::new(-4.4, 30.0, 5.65));
    assert_eq!(
        target_at(
            riser,
            1e-3,
            &towers,
            &[],
            &beams,
            &[],
            &[],
            &[],
            &DrawnSky::default()
        ),
        selection
    );
    // From above, onto the collar beside the riser.
    let collar = down_from(Vec3::new(-3.9, 80.0, 5.65), Vec3::new(-3.9, 54.0, 5.65));
    assert_eq!(
        target_at(
            collar,
            1e-3,
            &towers,
            &[],
            &beams,
            &[],
            &[],
            &[],
            &DrawnSky::default()
        ),
        selection
    );
    assert_eq!(
        target_at(
            riser,
            1e-3,
            &[],
            &[],
            &beams,
            &[],
            &[],
            &[],
            &DrawnSky::default()
        ),
        None,
        "a beam whose tower is gone selects nothing"
    );
}

#[test]
fn should_select_a_drawn_beam_by_pid() {
    let (mut app, selection) = selected_app();
    app.world_mut().write_message(SelectRequest::Beam(7));
    app.update();
    assert_eq!(
        app.world().resource::<Selected>().0,
        Some(selection),
        "no beam is drawn"
    );
    app.world_mut()
        .resource_mut::<crate::beams::DrawnBeams>()
        .0
        .push(beam(selection.id));
    app.world_mut().write_message(SelectRequest::Beam(7));
    app.update();
    assert_eq!(
        app.world().resource::<Selected>().0,
        Some(Selection {
            focus: Focus::Beam,
            ..selection
        })
    );
}

fn frame(pressed: bool, released: bool, cursor: f32, blocked: bool) -> PointerFrame {
    PointerFrame {
        pressed,
        released,
        cursor: Some(Vec2::new(100.0 + cursor, 100.0)),
        blocked,
    }
}

/// Steps a fresh press through `frames`, returning every click.
fn clicks(frames: &[PointerFrame]) -> Vec<Vec2> {
    let mut press = Press::default();
    frames.iter().filter_map(|f| press.step(f)).collect()
}

#[test]
fn should_click_where_pressed_when_the_pointer_stays_within_the_slop() {
    let at = Vec2::new(100.0, 100.0);
    assert_eq!(
        clicks(&[frame(true, true, 0.0, false)]),
        [at],
        "within one frame"
    );
    assert_eq!(
        clicks(&[
            frame(true, false, 0.0, false),
            frame(false, false, 4.0, false),
            frame(false, true, 1.0, false),
        ]),
        [at]
    );
}

#[test]
fn should_not_click_after_a_drag_even_one_that_returns() {
    assert!(
        clicks(&[
            frame(true, false, 0.0, false),
            frame(false, false, 6.0, false),
            frame(false, true, 0.0, false),
        ])
        .is_empty()
    );
}

#[test]
fn should_not_click_after_a_drag_out_of_the_window() {
    let gone = |released| PointerFrame {
        pressed: false,
        released,
        cursor: None,
        blocked: false,
    };
    assert!(clicks(&[frame(true, false, 0.0, false), gone(false), gone(true)]).is_empty());
    assert!(clicks(&[frame(true, false, 0.0, false), gone(true)]).is_empty());
}

#[test]
fn should_drop_a_press_on_a_blocked_frame() {
    // Pressed in orbit, released after flying or over a panel.
    assert!(
        clicks(&[
            frame(true, false, 0.0, false),
            frame(false, false, 0.0, true),
            frame(false, true, 0.0, false),
        ])
        .is_empty()
    );
    assert!(clicks(&[frame(true, true, 0.0, true)]).is_empty());
    assert!(
        clicks(&[frame(false, true, 0.0, false)]).is_empty(),
        "a release with no press"
    );
}

/// The select plugin as the viewer wires it, with the input it reads.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, SelectPlugin))
        .init_resource::<BusLines>()
        .init_resource::<crate::buses::Routed>()
        .init_resource::<Assets<GizmoAsset>>()
        .init_resource::<Assets<Mesh>>()
        .insert_resource(crate::faceted::Faceted {
            cube: Handle::default(),
            solid: Handle::default(),
            lid: Handle::default(),
            join: Handle::default(),
            slab: Handle::default(),
        })
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<EguiWantsInput>();
    app
}

fn outlined(app: &mut App) -> (Transform, bool) {
    let (at, drawn) = app
        .world_mut()
        .query_filtered::<(&Transform, Has<Gizmo>), With<Outline>>()
        .single(app.world())
        .unwrap();
    (*at, drawn)
}

/// An app with process 7's tower standing and selected.
fn selected_app() -> (App, Selection) {
    let mut app = app();
    let (tower, extent) = root(7, 2.0, 8.0);
    let at = Transform::from_xyz(10.0, 18.0, 4.0);
    let root = app
        .world_mut()
        .spawn((tower, extent, at, GlobalTransform::default()))
        .id();
    app.world_mut().write_message(SelectRequest::Pid(7));
    app.update();
    (
        app,
        Selection {
            id: tower.id,
            root,
            focus: Focus::Process,
        },
    )
}

#[test]
fn should_select_by_pid_and_outline_the_tower() {
    let (mut app, selection) = selected_app();
    assert_eq!(app.world().resource::<Selected>().0, Some(selection));
    let (at, drawn) = outlined(&mut app);
    assert!(drawn);
    // Sides and top 0.3 clear of the 2 × 8 tower on the floor at 18; the base 0.1 above it.
    let (lo, hi) = (
        at.translation - at.scale * 0.5,
        at.translation + at.scale * 0.5,
    );
    assert!(lo.abs_diff_eq(Vec3::new(8.7, 18.1, 2.7), 1e-4), "{lo}");
    assert!(hi.abs_diff_eq(Vec3::new(11.3, 26.3, 5.3), 1e-4), "{hi}");
}

#[test]
fn should_keep_the_selection_when_no_tower_has_the_pid() {
    let (mut app, selection) = selected_app();
    app.world_mut().write_message(SelectRequest::Pid(8));
    app.update();
    assert_eq!(app.world().resource::<Selected>().0, Some(selection));
}

#[test]
fn should_clear_the_selection_when_its_tower_goes() {
    let (mut app, selection) = selected_app();
    assert!(outlined(&mut app).1, "drawn before the tower goes");
    app.world_mut().despawn(selection.root);
    app.update();
    assert_eq!(app.world().resource::<Selected>().0, None);
    assert!(!outlined(&mut app).1, "the outline is no longer drawn");
}

#[test]
fn should_select_a_queued_tower_only_once_it_stands() {
    use crate::towers::{
        Backlog, FeedEvent,
        tests::{Frames, pid, spot, tower_of},
    };
    let mut frames = Frames::new();
    frames
        .app
        .add_plugins(SelectPlugin)
        .init_resource::<BusLines>()
        .init_resource::<crate::buses::Routed>()
        .init_resource::<Assets<GizmoAsset>>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<EguiWantsInput>();
    // More boxes than a frame spawns, process 60's tower last among them.
    let burst = (1..=60)
        .map(|n| tower_of(pid(n), 20, spot(n as f32 * 10.0)))
        .collect();
    frames.run(vec![FeedEvent::Upsert(burst)]);
    let select = |frames: &mut Frames| {
        frames.app.world_mut().write_message(SelectRequest::Pid(60));
        frames.run(Vec::new());
        selected_process(&frames.app)
    };
    assert_eq!(select(&mut frames), None, "still queued");
    while !frames.app.world().resource::<Backlog>().is_empty() {
        frames.run(Vec::new());
    }
    let selection = select(&mut frames).expect("it stands now");
    assert_eq!(selection.id, pid(60));
    let root = frames.app.world().entity(selection.root);
    assert_eq!(root.get::<Tower>().map(|t| t.id), Some(pid(60)));
}

fn press_escape(app: &mut App) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(KeyCode::Escape);
    keys.clear();
    keys.press(KeyCode::Escape);
    app.update();
}

#[test]
fn should_clear_on_escape_while_orbiting_but_not_while_flying() {
    let (mut app, selection) = selected_app();
    let camera = app
        .world_mut()
        .spawn(FlyCamera {
            yaw: 0.0,
            pitch: 0.0,
        })
        .id();
    press_escape(&mut app);
    assert_eq!(
        app.world().resource::<Selected>().0,
        Some(selection),
        "Esc leaves fly mode instead"
    );
    app.world_mut().entity_mut(camera).remove::<FlyCamera>();
    press_escape(&mut app);
    assert_eq!(app.world().resource::<Selected>().0, None);
}

#[test]
fn should_leave_the_selection_alone_on_escape_while_a_panel_has_the_keyboard() {
    let (mut app, selection) = selected_app();
    crate::camera::take_keyboard(&mut app);
    press_escape(&mut app);
    assert_eq!(
        app.world().resource::<Selected>().0,
        Some(selection),
        "Esc belongs to the text box"
    );
    crate::camera::return_keyboard(&mut app);
    press_escape(&mut app);
    assert_eq!(app.world().resource::<Selected>().0, None);
}

#[test]
fn should_not_select_a_tower_the_feed_spawns_in_the_same_frame() {
    use crate::{
        faceted::Faceted,
        hulls::Families,
        scene::FloorBounds,
        slabs::UpperFloors,
        slots::Stack,
        towers::{Feed, FeedEvent, TowerPlugin, TowerSpec},
    };
    use std::sync::{Mutex, mpsc};
    let (tx, rx) = mpsc::channel();
    let mut app = app();
    app.add_plugins(TowerPlugin)
        .insert_resource(Feed(Mutex::new(rx)))
        .insert_resource(Faceted {
            cube: Handle::default(),
            solid: Handle::default(),
            lid: Handle::default(),
            join: Handle::default(),
            slab: Handle::default(),
        })
        .init_resource::<FloorBounds>()
        .init_resource::<UpperFloors>()
        .init_resource::<Families>()
        .init_resource::<crate::buses::Relations>()
        .init_resource::<crate::terminals::SocketEnds>()
        .init_resource::<crate::firmware::FirmwareInfo>();
    let (tower, _) = root(9, 2.0, 1.0);
    tx.send(FeedEvent::Upsert(vec![TowerSpec {
        id: tower.id,
        name: "new".into(),
        category: 0,
        cards: Vec::new(),
        stack: Stack {
            slots: Vec::new(),
            height: 0.0,
            clipped: false,
        },
        at: tower.at,
        shade: 0.0,
    }]))
    .unwrap();
    app.world_mut().write_message(SelectRequest::Pid(9));
    app.update();
    assert_eq!(
        app.world().resource::<Selected>().0,
        None,
        "selection ran before the feed spawned the tower"
    );
    app.world_mut().write_message(SelectRequest::Pid(9));
    app.update();
    assert!(app.world().resource::<Selected>().0.is_some());
}

fn pid(pid: u32) -> ProcessId {
    ProcessId {
        pid,
        start_ticks: 1,
    }
}

/// A unix socket bus from `a` to `b` running straight along x from −5 to 5 at height `y` and
/// depth `z`, one band wide.
fn bus(a: u32, b: u32, y: f32, z: f32) -> BusLine {
    let (from, to) = (Vec3::new(-5.0, y, z), Vec3::new(5.0, y, z));
    BusLine {
        key: BusKey {
            a: pid(a),
            b: pid(b),
            kind: Kind::Unix,
        },
        strand: 0,
        candidate: false,
        group: (Kind::Unix, 0),
        corners: vec![from, to],
        counts: vec![1],
        radii: Vec::new(),
        drawn: vec![from, to],
        half_widths: vec![0.15, 0.15],
    }
}

#[test]
fn should_pick_whichever_of_a_bus_and_a_tower_the_ray_meets_first() {
    let eye = Vec3::new(0.0, 4.0, 20.0);
    let ray = down_from(eye, Vec3::new(0.0, 0.15, 0.0));
    let root = Entity::from_bits(42);
    let behind = [(root, pid(7), Vec3::new(0.0, 0.0, -3.0), size(2.0, 8.0))];
    let lines = [bus(7, 8, 0.15, 0.0)];
    let Some(Target::Bus(picked)) = target_at(
        ray,
        1e-3,
        &behind,
        &[],
        &[],
        &[],
        &lines,
        &[],
        &DrawnSky::default(),
    ) else {
        panic!("the bus stands before the tower");
    };
    assert_eq!(picked.key, lines[0].key);
    assert!(
        picked.at.abs_diff_eq(Vec3::new(0.0, 0.15, 0.0), 0.02),
        "{}",
        picked.at
    );
    let before = [(root, pid(7), Vec3::new(0.0, 0.0, 6.0), size(2.0, 8.0))];
    assert_eq!(
        target_at(
            ray,
            1e-3,
            &before,
            &[],
            &[],
            &[],
            &lines,
            &[],
            &DrawnSky::default()
        ),
        Some(Target::Object(Selection {
            id: pid(7),
            root,
            focus: Focus::Process,
        })),
        "a tower in front of the bus wins"
    );
}

/// `line` laid along z instead of x, through `x`, its points raised by `rise`.
fn across(mut line: BusLine, x: f32, rise: f32) -> BusLine {
    let turn = |p: &mut Vec3| *p = Vec3::new(x, p.y + rise, p.x);
    line.corners.iter_mut().for_each(turn);
    line.drawn.iter_mut().for_each(turn);
    line
}

#[test]
fn should_pick_the_bus_that_hops_over_another_where_the_ray_meets_both() {
    // 7 to 8 runs along x on the floor; 7 to 9 crosses it along z, hopping 0.35 over it.
    let under = bus(7, 8, 0.15, 0.0);
    let over = across(bus(7, 9, 0.15, 0.0), 0.0, 0.35);
    // Straight down onto the crossing, a little off the hopping bus's centreline and dead on
    // the floor bus's: both bands are under the ray, and the hop is the one seen.
    let ray = down_from(Vec3::new(0.05, 20.0, 0.0), Vec3::new(0.05, 0.0, 0.0));
    let Some(Target::Bus(picked)) = target_at(
        ray,
        1e-3,
        &[],
        &[],
        &[],
        &[],
        &[under, over],
        &[],
        &DrawnSky::default(),
    ) else {
        panic!("a bus under the ray");
    };
    assert_eq!(picked.key.b, pid(9), "the band on top");
}

#[test]
fn should_pick_a_tower_over_a_bus_running_along_its_foot_that_the_ray_only_nears() {
    let root = Entity::from_bits(42);
    let tower = [(root, pid(7), Vec3::ZERO, size(2.0, 8.0))];
    // A bus along z at the foot of the tower's +x face, 0.3 out.
    let foot = across(bus(7, 8, 0.15, 0.0), 1.3, 0.0);
    // From out in front, low onto the face 0.45 above the bus: the band is under no part of
    // the ray, which at 5 px of 4 milliradians passes within reach of it.
    let ray = down_from(Vec3::new(20.0, 2.0, 0.0), Vec3::new(1.0, 0.6, 0.0));
    assert_eq!(
        target_at(
            ray,
            4e-3,
            &tower,
            &[],
            &[],
            &[],
            std::slice::from_ref(&foot),
            &[],
            &DrawnSky::default()
        ),
        Some(Target::Object(Selection {
            id: pid(7),
            root,
            focus: Focus::Process,
        })),
        "the tower the ray meets"
    );
    // With no tower there, the near miss picks the bus.
    assert!(matches!(
        target_at(
            ray,
            4e-3,
            &[],
            &[],
            &[],
            &[],
            &[foot],
            &[],
            &DrawnSky::default()
        ),
        Some(Target::Bus(_))
    ));
}

/// A camera 10 from the origin on +z looking at it, with a 90° vertical field of view on a
/// 1600 × 900 window, as the renderer would compute it, and the orbit marking it as the
/// scene's camera.
fn spawn_camera(app: &mut App) {
    spawn_camera_at(
        app,
        Transform::from_xyz(0.0, 0.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
    );
}

/// The camera of [`spawn_camera`], standing and looking as `at` says.
fn spawn_camera_at(app: &mut App, at: Transform) {
    use bevy::camera::{
        CameraProjection, ComputedCameraValues, PerspectiveProjection, RenderTargetInfo,
    };
    let camera = Camera {
        computed: ComputedCameraValues {
            clip_from_view: PerspectiveProjection {
                fov: std::f32::consts::FRAC_PI_2,
                aspect_ratio: 16.0 / 9.0,
                ..default()
            }
            .get_clip_from_view(),
            target_info: Some(RenderTargetInfo {
                physical_size: UVec2::new(1600, 900),
                scale_factor: 1.0,
            }),
            ..default()
        },
        ..default()
    };
    app.world_mut().spawn((
        camera,
        at,
        GlobalTransform::from(at),
        OrbitCamera {
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            distance: 10.0,
        },
    ));
}

/// Routes `lines` as their own strands, each line's index its strand's, as a routing pass
/// leaves them.
fn route(app: &mut App, lines: Vec<BusLine>) {
    let (lines, strands) = routed(lines);
    app.world_mut()
        .resource_mut::<crate::buses::Routed>()
        .0
        .strands = strands;
    app.world_mut().resource_mut::<BusLines>().0 = lines;
}

/// `lines` with the strands a routing pass would leave for them.
fn routed(mut lines: Vec<BusLine>) -> (Vec<BusLine>, Vec<crate::routes::Strand>) {
    let strands = lines
        .iter_mut()
        .enumerate()
        .map(|(i, line)| {
            line.strand = i;
            crate::routes::Strand {
                points: line.corners.clone(),
                counts: line.counts.clone(),
                radii: line.radii.clone(),
                reversed: false,
                candidate: line.candidate,
                group: line.group,
                relation: i,
                level: 0,
            }
        })
        .collect();
    (lines, strands)
}

/// A routing pass waiting to land in the next update, where the bus plugin routes: after
/// that update's requests are applied and before the selection follows the routing.
#[derive(Resource, Default)]
struct PendingRoute(Option<(Vec<BusLine>, Vec<crate::routes::Strand>)>);

fn land_route(
    mut pending: ResMut<PendingRoute>,
    mut lines: ResMut<BusLines>,
    mut routing: ResMut<crate::buses::Routed>,
) {
    if let Some((next, strands)) = pending.0.take() {
        lines.0 = next;
        routing.0.strands = strands;
    }
}

/// 7 to 8 and 7 to 10 sharing a stretch along x from −5 to 5 across the middle of the view,
/// and 7 to 9 alone below it.
fn shared(app: &mut App) {
    let pair = |b| BusLine {
        counts: vec![2],
        ..bus(7, b, 0.0, 0.0)
    };
    route(app, vec![pair(8), pair(10), bus(7, 9, -3.0, 0.0)]);
}

/// The select plugin with a camera and the buses of [`shared`] routed.
fn bus_app() -> App {
    let mut app = app();
    spawn_camera(&mut app);
    shared(&mut app);
    app.update();
    app
}

fn selected_bus(app: &App) -> Option<BusSelection> {
    app.world().resource::<SelectedBus>().0
}

fn selected_process(app: &App) -> Option<Selection> {
    app.world().resource::<Selected>().0
}

fn key(a: u32, b: u32) -> BusKey {
    BusKey {
        a: pid(a),
        b: pid(b),
        kind: Kind::Unix,
    }
}

/// The highlight drawn: its colour and pattern tag, and how many vertices its meshes hold.
fn highlighted(app: &mut App) -> Option<(u32, usize)> {
    let drawn: Vec<(u32, Handle<Mesh>)> = app
        .world_mut()
        .query_filtered::<(&bevy::mesh::MeshTag, &Mesh3d), With<highlight::Highlight>>()
        .iter(app.world())
        .map(|(tag, mesh)| (tag.value, mesh.0.clone()))
        .collect();
    let meshes = app.world().resource::<Assets<Mesh>>();
    let vertices = drawn
        .iter()
        .map(|(_, h)| meshes.get(h).map_or(0, Mesh::count_vertices))
        .sum();
    drawn.first().map(|(tag, _)| (*tag, vertices))
}

/// How far along x the highlight reaches.
fn highlight_reach(app: &mut App) -> f32 {
    let drawn: Vec<Handle<Mesh>> = app
        .world_mut()
        .query_filtered::<&Mesh3d, With<highlight::Highlight>>()
        .iter(app.world())
        .map(|mesh| mesh.0.clone())
        .collect();
    let meshes = app.world().resource::<Assets<Mesh>>();
    drawn
        .iter()
        .filter_map(|h| {
            meshes
                .get(h)?
                .attribute(Mesh::ATTRIBUTE_POSITION)?
                .as_float3()
        })
        .flatten()
        .map(|p| p[0])
        .fold(f32::MIN, f32::max)
}

#[test]
fn should_redraw_the_highlight_when_only_the_routing_changes() {
    let mut app = bus_app();
    app.world_mut()
        .write_message(SelectRequest::Bus(7, 9, None));
    app.update();
    assert!((highlight_reach(&mut app) - 5.0).abs() < 0.1);
    let before = selected_bus(&app);
    // Rerouted longer: the tie at its middle stays put, so only the routing changed.
    let mut longer = bus(7, 9, -3.0, 0.0);
    longer.corners[1].x = 8.0;
    longer.drawn[1].x = 8.0;
    route(&mut app, vec![longer]);
    app.update();
    assert_eq!(selected_bus(&app), before, "the selection did not change");
    assert!(
        (highlight_reach(&mut app) - 8.0).abs() < 0.1,
        "the highlight follows the new route: {}",
        highlight_reach(&mut app)
    );
}

/// How many vertices one of [`bus`]'s bands sweeps into.
fn band_vertices() -> usize {
    let mut data = crate::sweep::MeshData::default();
    let line = bus(7, 8, 0.0, 0.0);
    data.sweep(&line.corners, &line.counts, &line.radii);
    data.positions.len()
}

#[test]
fn should_select_every_bus_on_a_clicked_stretch_and_highlight_them_until_one_is_chosen() {
    let mut app = bus_app();
    // 200 px right of centre and 2 px under the stretch, 45 px to a unit at its distance:
    // 4.44 along it.
    app.world_mut()
        .write_message(SelectRequest::At(Vec2::new(1000.0, 452.0)));
    app.update();
    let picked = selected_bus(&app).expect("the stretch under the click");
    assert!(!picked.chosen, "met by a click, not chosen");
    assert!(
        picked
            .at
            .abs_diff_eq(Vec3::new(200.0 / 45.0, 0.0, 0.0), 0.03),
        "{}",
        picked.at
    );
    let buses = app.world().resource::<BusLines>();
    let held: Vec<BusKey> = picked.held(buses).iter().map(|&i| buses.0[i].key).collect();
    assert_eq!(held, [key(7, 8), key(7, 10)]);
    let selection = highlight::colour();
    let tag = crate::faceted::tag_value(
        selection,
        crate::buses::pattern(Kind::Unix).bits() | crate::buses::arrows(Kind::Unix).bits(),
    );
    let one = band_vertices();
    assert_eq!(
        highlighted(&mut app),
        Some((tag, 2 * one)),
        "both buses, in the selection colour"
    );
    app.world_mut()
        .write_message(SelectRequest::Carried(key(7, 10)));
    app.update();
    let chosen = selected_bus(&app).unwrap();
    assert_eq!((chosen.key, chosen.chosen), (key(7, 10), true));
    assert!(chosen.at.abs_diff_eq(picked.at, 1e-4), "tied where clicked");
    assert_eq!(
        highlighted(&mut app),
        Some((tag, one)),
        "narrowed to the chosen bus"
    );
    // 60 px off the buses: empty floor clears it, and the colour goes back.
    app.world_mut()
        .write_message(SelectRequest::At(Vec2::new(1000.0, 510.0)));
    app.update();
    assert_eq!(selected_bus(&app), None);
    assert_eq!(highlighted(&mut app), None);
}

#[test]
fn should_select_a_bus_by_its_ends_pids_in_either_order_at_its_middle() {
    let mut app = bus_app();
    app.world_mut()
        .write_message(SelectRequest::Bus(9, 7, Some(Kind::Pipe)));
    app.update();
    assert_eq!(selected_bus(&app), None, "no pipe joins them");
    app.world_mut()
        .write_message(SelectRequest::Bus(9, 7, None));
    app.update();
    let picked = selected_bus(&app).expect("the bus between 7 and 9");
    assert_eq!((picked.key, picked.chosen), (key(7, 9), true));
    assert!(picked.at.abs_diff_eq(Vec3::new(0.0, -3.0, 0.0), 1e-5));
    assert_eq!(highlighted(&mut app).map(|h| h.1), Some(band_vertices()));
}

#[test]
fn should_keep_a_bus_and_a_process_selected_together_each_in_its_slot() {
    let (mut app, selection) = selected_app();
    shared(&mut app);
    app.world_mut()
        .write_message(SelectRequest::Bus(7, 9, None));
    app.update();
    assert_eq!(selected_bus(&app).map(|b| b.key), Some(key(7, 9)));
    assert_eq!(selected_process(&app), Some(selection), "the process stays");
    assert!(outlined(&mut app).1, "and so does its outline");
    app.world_mut().write_message(SelectRequest::Pid(7));
    app.world_mut()
        .write_message(SelectRequest::Bus(8, 7, None));
    app.update();
    assert_eq!(selected_bus(&app).map(|b| b.key), Some(key(7, 8)));
    assert_eq!(selected_process(&app), Some(selection));
    // A panel's close button closes its own slot only.
    app.world_mut()
        .write_message(SelectRequest::Close(Panel::Process));
    app.update();
    assert_eq!(selected_process(&app), None);
    assert!(selected_bus(&app).is_some());
    app.world_mut().write_message(SelectRequest::Pid(7));
    app.world_mut().write_message(SelectRequest::Clear);
    app.update();
    assert_eq!((selected_process(&app), selected_bus(&app)), (None, None));
}

#[test]
fn should_close_the_bus_panel_on_escape_before_the_process_selection() {
    let (mut app, selection) = selected_app();
    shared(&mut app);
    app.world_mut()
        .write_message(SelectRequest::Bus(7, 9, None));
    app.update();
    assert!(highlighted(&mut app).is_some());
    press_escape(&mut app);
    assert_eq!(selected_bus(&app), None);
    assert_eq!(selected_process(&app), Some(selection));
    assert_eq!(highlighted(&mut app), None, "closing restores the colour");
    press_escape(&mut app);
    assert_eq!(selected_process(&app), None);
}

#[test]
fn should_follow_the_selected_bus_when_rerouted_and_clear_it_once_unrouted() {
    let mut app = bus_app();
    app.world_mut()
        .write_message(SelectRequest::Bus(7, 9, None));
    app.update();
    // Rerouted a unit deeper: the tie moves onto it.
    route(&mut app, vec![bus(7, 9, -3.0, 1.0)]);
    app.update();
    let moved = selected_bus(&app).unwrap();
    assert!(
        moved.at.abs_diff_eq(Vec3::new(0.0, -3.0, 1.0), 1e-5),
        "{}",
        moved.at
    );
    route(&mut app, vec![bus(7, 8, 0.0, 0.0)]);
    app.update();
    assert_eq!(selected_bus(&app), None);
    assert_eq!(highlighted(&mut app), None);
}

/// A click on the middle of the shared stretch of [`shared`], 7 to 8 and 7 to 10.
fn click_shared(app: &mut App) -> BusSelection {
    app.world_mut()
        .write_message(SelectRequest::At(Vec2::new(800.0, 450.0)));
    app.update();
    let clicked = selected_bus(app).expect("the shared stretch");
    assert!(!clicked.chosen);
    clicked
}

/// The keys of the buses the selection holds.
fn held_keys(app: &App) -> Vec<BusKey> {
    let buses = app.world().resource::<BusLines>();
    selected_bus(app).map_or_else(Vec::new, |s| {
        s.held(buses).iter().map(|&i| buses.0[i].key).collect()
    })
}

#[test]
fn should_keep_a_clicked_stretch_selected_when_the_bus_it_was_keyed_to_closes() {
    let mut app = bus_app();
    let clicked = click_shared(&mut app);
    assert_eq!(held_keys(&app), [key(7, 8), key(7, 10)]);
    // 7 to 8 closes; 7 to 10 still runs along the stretch, alone now.
    route(&mut app, vec![bus(7, 10, 0.0, 0.0), bus(7, 9, -3.0, 0.0)]);
    app.update();
    let kept = selected_bus(&app).expect("the stretch still stands");
    assert_eq!(kept.key, key(7, 10));
    assert!(kept.at.abs_diff_eq(clicked.at, 1e-4), "{}", kept.at);
    assert_eq!(held_keys(&app), [key(7, 10)]);
    // And when every bus that ran there is gone, the selection goes.
    route(&mut app, vec![bus(7, 9, -3.0, 0.0)]);
    app.update();
    assert_eq!(selected_bus(&app), None);
}

#[test]
fn should_stay_on_a_stretch_clicked_in_the_frame_its_bus_reroutes_away() {
    let mut app = bus_app();
    app.init_resource::<PendingRoute>().add_systems(
        Update,
        land_route
            .in_set(crate::buses::BusesRouted)
            .after(crate::towers::FeedApplied),
    );
    // An earlier selection: 7 to 9, alone below the stretch.
    app.world_mut()
        .write_message(SelectRequest::Bus(7, 9, None));
    app.update();
    app.update();
    // In one frame the shared stretch is clicked, and 7 to 8, the bus the click lands on
    // first, is routed 3 deeper; 7 to 10 stays where the click was.
    app.world_mut().resource_mut::<PendingRoute>().0 = Some(routed(vec![
        bus(7, 8, 0.0, 3.0),
        BusLine {
            counts: vec![1],
            ..bus(7, 10, 0.0, 0.0)
        },
        bus(7, 9, -3.0, 0.0),
    ]));
    app.world_mut()
        .write_message(SelectRequest::At(Vec2::new(800.0, 450.0)));
    app.update();
    let kept = selected_bus(&app).expect("the stretch still stands");
    assert_eq!(
        kept.key,
        key(7, 10),
        "the bus the click held that is still there"
    );
}

#[test]
fn should_stay_on_a_clicked_stretch_when_the_bus_it_was_keyed_to_reroutes_away() {
    let mut app = bus_app();
    let clicked = click_shared(&mut app);
    // 7 to 8 now runs 3 deeper; 7 to 10 stays where the click was.
    route(
        &mut app,
        vec![
            bus(7, 8, 0.0, 3.0),
            bus(7, 10, 0.0, 0.0),
            bus(7, 9, -3.0, 0.0),
        ],
    );
    app.update();
    let kept = selected_bus(&app).expect("the stretch still stands");
    assert_eq!(kept.key, key(7, 10), "the bus that is still there");
    assert!(kept.at.abs_diff_eq(clicked.at, 1e-4), "{}", kept.at);
}

fn filter(app: &App) -> String {
    app.world()
        .resource::<crate::inspector::BusFilter>()
        .0
        .clone()
}

fn set_filter(app: &mut App, text: &str) {
    text.clone_into(
        &mut app
            .world_mut()
            .resource_mut::<crate::inspector::BusFilter>()
            .0,
    );
    app.update();
}

#[test]
fn should_keep_the_bus_filter_until_another_click_however_its_bus_moves() {
    let mut app = bus_app();
    app.add_plugins(crate::inspector::InspectorPlugin);
    click_shared(&mut app);
    set_filter(&mut app, "dbus");
    // The stretch's lanes shift by a hundredth: the tie moves with them.
    let shifted = |b| BusLine {
        counts: vec![2],
        ..bus(7, b, 0.0, 0.01)
    };
    route(
        &mut app,
        vec![shifted(8), shifted(10), bus(7, 9, -3.0, 0.0)],
    );
    app.update();
    assert!(selected_bus(&app).unwrap().at.z > 0.005, "the tie moved");
    assert_eq!(filter(&app), "dbus", "the same click, its stretch moved");
    // Choosing a bus from the list keeps the click, and so the filter.
    app.world_mut()
        .write_message(SelectRequest::Carried(key(7, 10)));
    app.update();
    assert_eq!(filter(&app), "dbus", "chosen from the list");
    // A click elsewhere on the stretch is a new click.
    app.world_mut()
        .write_message(SelectRequest::At(Vec2::new(900.0, 450.0)));
    app.update();
    assert!(selected_bus(&app).is_some());
    assert_eq!(filter(&app), "", "a new click");
    set_filter(&mut app, "dbus");
    app.world_mut()
        .write_message(SelectRequest::Close(Panel::Bus));
    app.update();
    assert_eq!(filter(&app), "", "the panel closed");
}

#[test]
fn should_build_the_bus_panel_when_the_selection_or_the_routing_changes() {
    let mut app = bus_app();
    app.add_plugins(crate::inspector::InspectorPlugin);
    let title = |app: &App| {
        app.world()
            .resource::<crate::inspector::BusPanelCache>()
            .title()
            .map(str::to_owned)
    };
    assert_eq!(title(&app), None, "no bus selected");
    click_shared(&mut app);
    assert_eq!(
        title(&app).as_deref(),
        Some("2 buses"),
        "built in the click's frame"
    );
    app.world_mut()
        .write_message(SelectRequest::Carried(key(7, 10)));
    app.update();
    assert_eq!(title(&app).as_deref(), Some("unix socket · 7 ↔ 10"));
    // 7 to 10 is routed again elsewhere: the chosen bus is followed, the panel rebuilt.
    route(&mut app, vec![bus(7, 10, -3.0, 2.0)]);
    app.update();
    assert_eq!(title(&app).as_deref(), Some("unix socket · 7 ↔ 10"));
    route(&mut app, vec![bus(7, 9, -3.0, 0.0)]);
    app.update();
    assert_eq!(title(&app), None, "its bus no longer routed");
}

#[test]
fn should_name_a_renamed_end_in_the_bus_panel() {
    let mut app = bus_app();
    app.add_plugins(crate::inspector::InspectorPlugin);
    let mut end = |pid: u32, name: &str| {
        let (tower, extent) = root(pid, 2.0, 8.0);
        app.world_mut()
            .spawn((tower, extent, Name::new(name.to_owned())))
            .id()
    };
    let shell = end(7, "bash");
    end(9, "cat");
    app.world_mut()
        .write_message(SelectRequest::Bus(7, 9, None));
    app.update();
    let ends = |app: &App| {
        app.world()
            .resource::<crate::inspector::BusPanelCache>()
            .panel()
            .and_then(|p| p.detail.clone())
            .map(|d| d.ends.map(|e| e.name))
    };
    assert_eq!(ends(&app), Some(["bash".to_owned(), "cat".to_owned()]));
    // A quiet frame, so nothing left over from the selection rebuilds the panel.
    app.update();
    // The process execs and is renamed in place, as the feed does; nothing is rerouted.
    app.world_mut().get_mut::<Name>(shell).unwrap().set("zsh");
    app.update();
    assert_eq!(
        ends(&app),
        Some(["zsh".to_owned(), "cat".to_owned()]),
        "the panel names it anew"
    );
}

/// The storage stratum's placed objects, as the storage plugin lays them out.
fn stratum(app: &mut App) {
    let storage = crate::demo::storage_fixture();
    let laid = crate::storage::layout::lay(&storage, Vec2::ZERO, -72.0);
    app.world_mut().resource_mut::<DrawnStorage>().0 = laid;
}

#[test]
fn should_select_a_drawn_disk_or_filesystem_in_its_own_slot_and_close_it_first() {
    let mut app = app();
    stratum(&mut app);
    let root = StorageKey::Fs(crate::demo::ROOT);
    app.world_mut().write_message(SelectRequest::Storage(root));
    app.update();
    assert_eq!(app.world().resource::<SelectedStorage>().0, Some(root));
    app.world_mut()
        .write_message(SelectRequest::Storage(StorageKey::Disk(77)));
    app.update();
    assert_eq!(
        app.world().resource::<SelectedStorage>().0,
        Some(root),
        "a disk not drawn changes nothing"
    );
    app.world_mut().write_message(SelectRequest::Escape);
    app.update();
    assert_eq!(
        app.world().resource::<SelectedStorage>().0,
        None,
        "Esc closes it first"
    );
}

#[test]
fn should_pick_a_filesystems_plate_before_the_disk_under_it() {
    let storage = crate::demo::storage_fixture();
    let laid = crate::storage::layout::lay(&storage, Vec2::ZERO, -72.0);
    let root = laid.find(StorageKey::Fs(crate::demo::ROOT)).unwrap().top();
    // Straight down onto the root filesystem's plate, from under the floor.
    let ray = Ray3d::new(root + Vec3::Y * 20.0, Dir3::NEG_Y);
    assert_eq!(
        storage_at(ray, &laid.placed),
        Some(StorageKey::Fs(crate::demo::ROOT))
    );
    let beside = Ray3d::new(Vec3::new(1e4, -50.0, 0.0), Dir3::NEG_Y);
    assert_eq!(storage_at(beside, &laid.placed), None);
}

/// Clicks the middle of the view of a camera at `eye` looking at the root filesystem's
/// plate on the demo stratum, with process 7 selected, and gives back what each slot holds.
fn click_the_root_plate_from(eye: Vec3) -> (Option<Selection>, Option<StorageKey>) {
    let (mut app, _) = selected_app();
    stratum(&mut app);
    let root = app
        .world()
        .resource::<DrawnStorage>()
        .0
        .find(StorageKey::Fs(crate::demo::ROOT))
        .unwrap()
        .top();
    let up = if (eye - root).normalize().y.abs() > 0.99 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    spawn_camera_at(
        &mut app,
        Transform::from_translation(eye).looking_at(root, up),
    );
    app.world_mut()
        .write_message(SelectRequest::At(Vec2::new(800.0, 450.0)));
    app.update();
    (
        app.world().resource::<Selected>().0,
        app.world().resource::<SelectedStorage>().0,
    )
}

#[test]
fn should_treat_a_click_on_empty_floor_over_the_stratum_as_empty_floor() {
    // From above, the opaque floor hides the stratum: the click lands on empty floor,
    // which closes every panel and selects nothing below it.
    let (process, storage) = click_the_root_plate_from(Vec3::new(0.5, 120.0, 0.5));
    assert_eq!(storage, None, "nothing hidden under the floor is selected");
    assert_eq!(process, None, "empty floor closes the process's panel");
}

#[test]
fn should_select_a_plate_clicked_from_below_the_floor() {
    let (process, storage) = click_the_root_plate_from(Vec3::new(0.5, -20.0, 0.5));
    assert_eq!(storage, Some(StorageKey::Fs(crate::demo::ROOT)));
    assert!(process.is_some(), "the process's panel stands beside it");
}

#[test]
fn should_select_a_plate_seen_from_above_past_the_floors_edge() {
    // Far beyond the floor's edge and below its level's height, so the ray reaches the
    // plate without crossing the floor.
    let (_, storage) = click_the_root_plate_from(Vec3::new(0.0, 20.0, 600.0));
    assert_eq!(storage, Some(StorageKey::Fs(crate::demo::ROOT)));
}

/// A sky on a deck at 100 with one service endpoint of id 5 on port 443.
fn one_endpoint_sky() -> DrawnSky {
    use procscape_protocol::{EndpointKey, Role, Transport};
    let key = EndpointKey {
        role: Role::Service,
        transport: Transport::Tcp,
        addr: std::net::IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 7)),
        port: 443,
    };
    let mut book = crate::sky::book::Book::default();
    book.update(&std::collections::BTreeMap::from([(5, key)]), 0.0);
    crate::sky::laid(&book, &std::collections::HashMap::new(), 100.0)
}

#[test]
fn should_pick_an_endpoint_over_its_own_cloud_square_from_below() {
    let sky = one_endpoint_sky();
    let vertex = sky.endpoint(5).unwrap().vertex;
    let up = down_from(vertex - Vec3::Y * 50.0, vertex + Vec3::Y);
    assert_eq!(
        target_at(up, 1e-3, &[], &[], &[], &[], &[], &[], &sky),
        Some(Target::Sky(SkyPick::Endpoint(5)))
    );
}

#[test]
fn should_pick_a_cloud_by_its_square_on_the_deck() {
    let sky = one_endpoint_sky();
    let cloud = &sky.clouds[0];
    let corner = cloud.squares[0].cell.as_vec2() * sky.square + Vec2::splat(0.3);
    let at = Vec3::new(corner.x, sky.deck, corner.y);
    let down = down_from(at + Vec3::Y * 40.0, at);
    assert_eq!(
        target_at(down, 1e-3, &[], &[], &[], &[], &[], &[], &sky),
        Some(Target::Sky(SkyPick::Cloud(cloud.key)))
    );
}

#[test]
fn should_close_the_sky_panel_on_escape_before_the_process_selection() {
    let (mut app, selection) = selected_app();
    app.insert_resource(one_endpoint_sky());
    app.world_mut()
        .write_message(SelectRequest::Sky(SkyPick::Endpoint(5)));
    app.update();
    let picked = |app: &App| app.world().resource::<SelectedSky>().0;
    assert_eq!(picked(&app), Some(SkyPick::Endpoint(5)));
    press_escape(&mut app);
    assert_eq!(picked(&app), None, "the sky's panel closes first");
    assert_eq!(selected_process(&app), Some(selection));
    press_escape(&mut app);
    assert_eq!(selected_process(&app), None);
}

#[test]
fn should_forget_a_selected_endpoint_once_it_is_no_longer_drawn() {
    let mut app = app();
    app.insert_resource(one_endpoint_sky());
    app.world_mut()
        .write_message(SelectRequest::Sky(SkyPick::Endpoint(5)));
    app.update();
    assert_eq!(
        app.world().resource::<SelectedSky>().0,
        Some(SkyPick::Endpoint(5))
    );
    app.insert_resource(DrawnSky::default());
    app.update();
    assert_eq!(app.world().resource::<SelectedSky>().0, None);
}

#[test]
fn should_select_a_core_its_ray_meets_before_any_tower() {
    use crate::cores::Pyramid;
    let cores = [
        Pyramid {
            number: 3,
            base: Vec3::new(0.0, -35.5, 0.0),
        },
        Pyramid {
            number: 4,
            base: Vec3::new(2.8, -35.5, 0.0),
        },
    ];
    // From below the floor, toward the second pyramid's middle.
    let ray = down_from(Vec3::new(2.8, -30.0, 40.0), Vec3::new(2.8, -34.5, 0.0));
    assert_eq!(
        target_at(
            ray,
            1e-3,
            &[],
            &[],
            &[],
            &[],
            &[],
            &cores,
            &DrawnSky::default()
        ),
        Some(Target::Core(4))
    );
    // A tower in front of it on the ray wins.
    let root = Entity::from_bits(42);
    let id = ProcessId {
        pid: 7,
        start_ticks: 1,
    };
    let towers = [(root, id, Vec3::new(2.8, -34.0, 20.0), size(4.0, 8.0))];
    assert!(matches!(
        target_at(
            ray,
            1e-3,
            &towers,
            &[],
            &[],
            &[],
            &[],
            &cores,
            &DrawnSky::default()
        ),
        Some(Target::Object(_))
    ));
}

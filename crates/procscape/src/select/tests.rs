//! Tests of [`super`].

use super::*;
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
        target_at(through, &towers, &terminals),
        Some(Selection {
            id,
            root,
            focus: Focus::Terminal(Class::Listening),
        })
    );
    // Over the end-piece's top at 0.8: the tower's face at mid-height.
    let over = down_from(Vec3::new(0.0, 3.0, 20.0), Vec3::new(0.0, 5.0, 0.0));
    assert_eq!(
        target_at(over, &towers, &terminals),
        Some(Selection {
            id,
            root,
            focus: Focus::Process,
        })
    );
    assert_eq!(
        target_at(through, &[], &terminals),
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
        .init_resource::<Assets<GizmoAsset>>()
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
        .init_resource::<crate::terminals::SocketEnds>();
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

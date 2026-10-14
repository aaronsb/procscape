//! Selecting a tower (SPEC §15).
//!
//! A left click that barely moves selects the nearest tower under the pointer; a drag
//! orbits instead. A click on empty floor, or `Esc` while orbiting, clears the selection, and
//! so does the selected process exiting. A click over an egui panel never reaches the scene.
//! Clicks, `Esc` and the dev socket all go through [`SelectRequest`], so they share one path.
//!
//! Picking tests the pointer's ray against each tower's box: its footprint by its widest box,
//! from its floor to the top of its lid, wherever it stands now, so a tower on an upper floor
//! or mid-glide picks where it is drawn.
//!
//! The selected tower is outlined by a wireframe box a little larger than the tower. The
//! outline is one retained gizmo built once; selecting moves and scales it. Retained gizmos
//! draw regardless of [`Visibility`], so the outline is hidden by removing its [`Gizmo`],
//! which happens only when the selection changes.

use bevy::{gizmos::retained::Gizmo, input::mouse::AccumulatedMouseMotion, prelude::*};
use bevy_egui::input::egui_wants_any_pointer_input;
use procscape_protocol::ProcessId;

use crate::{
    camera::{CameraControl, OrbitCamera, not_flying},
    palette,
    towers::Tower,
};

/// Most a press may travel, in pixels, and still count as a click rather than a drag.
const CLICK_SLOP: f32 = 5.0;
/// How far the outline stands off the tower on every side.
const OUTLINE_MARGIN: f32 = 0.3;
/// Outline line width, in pixels.
const OUTLINE_WIDTH: f32 = 2.0;

/// The selected tower.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selected(pub Option<Selection>);

/// A selected process and the root entity of its tower.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    /// The process.
    pub id: ProcessId,
    /// Its tower's root.
    pub root: Entity,
}

/// A change to the selection.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub enum SelectRequest {
    /// Select the tower under this viewport point, in logical pixels, or clear the selection
    /// when there is none.
    At(Vec2),
    /// Select the tower of the process with this PID, if one stands.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket selects by PID
    Pid(u32),
    /// Clear the selection.
    Clear,
}

/// The outline: a unit wireframe cube, drawn while its entity carries a [`Gizmo`].
#[derive(Component)]
struct Outline(Handle<GizmoAsset>);

/// Selection by click, `Esc` or request, and the outline.
pub struct SelectPlugin;

impl Plugin for SelectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Selected>()
            .add_message::<SelectRequest>()
            .add_systems(Startup, spawn_outline)
            .add_systems(
                Update,
                (
                    // `Esc` while flying is the camera's: it leaves fly mode.
                    clear_on_escape.run_if(not_flying),
                    click
                        .run_if(not_flying)
                        .run_if(not(egui_wants_any_pointer_input)),
                    apply_requests,
                )
                    .chain()
                    .before(CameraControl),
            )
            .add_systems(
                PostUpdate,
                outline.before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

/// Where a press started and how far it has travelled.
#[derive(Default)]
struct Press {
    down: bool,
    travel: f32,
}

/// Turns a left press and release that barely moved into a [`SelectRequest::At`].
fn click(
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    windows: Query<&Window>,
    mut press: Local<Press>,
    mut requests: MessageWriter<SelectRequest>,
) {
    if buttons.just_pressed(MouseButton::Left) {
        *press = Press {
            down: true,
            travel: 0.0,
        };
    }
    if press.down && buttons.pressed(MouseButton::Left) {
        press.travel += motion.delta.length();
    }
    if press.down && buttons.just_released(MouseButton::Left) {
        press.down = false;
        if press.travel <= CLICK_SLOP
            && let Some(at) = windows.iter().find_map(Window::cursor_position)
        {
            requests.write(SelectRequest::At(at));
        }
    }
}

fn clear_on_escape(keys: Res<ButtonInput<KeyCode>>, mut requests: MessageWriter<SelectRequest>) {
    if keys.just_pressed(KeyCode::Escape) {
        requests.write(SelectRequest::Clear);
    }
}

/// Where `ray` first enters the box `lo..hi`, as a distance along it.
fn enter(ray: Ray3d, lo: Vec3, hi: Vec3) -> Option<f32> {
    let inverse = ray.direction.recip();
    let a = (lo - ray.origin) * inverse;
    let b = (hi - ray.origin) * inverse;
    let near = a.min(b).max_element();
    let far = a.max(b).min_element();
    (near <= far && far >= 0.0).then_some(near.max(0.0))
}

/// The tower box `ray` meets first: each tower given by its key, its ground point and its
/// size.
fn pick<K>(ray: Ray3d, towers: impl IntoIterator<Item = (K, Vec3, Tower)>) -> Option<K> {
    towers
        .into_iter()
        .filter_map(|(key, ground, tower)| {
            let half = Vec3::new(tower.width * 0.5, 0.0, tower.width * 0.5);
            let lo = ground - half;
            let hi = ground + half + Vec3::Y * tower.height;
            enter(ray, lo, hi).map(|t| (t, key))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, key)| key)
}

fn apply_requests(
    mut requests: MessageReader<SelectRequest>,
    mut selected: ResMut<Selected>,
    cameras: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    towers: Query<(Entity, &Tower, &GlobalTransform)>,
) {
    for request in requests.read() {
        let next = match *request {
            SelectRequest::At(at) => {
                let Ok((camera, view)) = cameras.single() else {
                    continue;
                };
                let Ok(ray) = camera.viewport_to_world(view, at) else {
                    continue;
                };
                pick(
                    ray,
                    towers
                        .iter()
                        .map(|(root, tower, t)| ((root, tower.id), t.translation(), *tower)),
                )
                .map(|(root, id)| Selection { id, root })
            }
            SelectRequest::Pid(pid) => towers
                .iter()
                .find(|(_, tower, _)| tower.id.pid == pid)
                .map(|(root, tower, _)| Selection { id: tower.id, root }),
            SelectRequest::Clear => None,
        };
        selected.set_if_neq(Selected(next));
    }
}

fn spawn_outline(mut commands: Commands, mut assets: ResMut<Assets<GizmoAsset>>) {
    let mut cube = GizmoAsset::default();
    cube.cube(Transform::IDENTITY, palette::SELECTION);
    commands.spawn((Outline(assets.add(cube)), Transform::default()));
}

/// The outline's transform around a tower standing at `ground`: a unit cube scaled to the
/// tower and its margin.
fn around(ground: Vec3, tower: &Tower) -> Transform {
    let size = Vec3::new(tower.width, tower.height, tower.width) + 2.0 * OUTLINE_MARGIN;
    Transform::from_translation(ground + Vec3::Y * tower.height * 0.5).with_scale(size)
}

/// Keeps the outline on the selected tower, and clears the selection once its tower is gone.
/// Tower roots have no parent, so their transform is where they stand.
fn outline(
    mut commands: Commands,
    mut selected: ResMut<Selected>,
    roots: Query<(&Tower, &Transform), Without<Outline>>,
    mut outlines: Query<(Entity, &Outline, &mut Transform, Has<Gizmo>)>,
) {
    let Ok((entity, outline, mut transform, drawn)) = outlines.single_mut() else {
        return;
    };
    let mut shown = false;
    if let Some(selection) = selected.0 {
        if let Ok((tower, at)) = roots.get(selection.root) {
            transform.set_if_neq(around(at.translation, tower));
            shown = true;
        } else {
            selected.0 = None;
        }
    }
    if shown && !drawn {
        commands.entity(entity).insert(Gizmo {
            handle: outline.0.clone(),
            line_config: GizmoLineConfig {
                width: OUTLINE_WIDTH,
                ..default()
            },
            ..default()
        });
    } else if drawn && !shown {
        commands.entity(entity).remove::<Gizmo>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use procscape_layout::{Point, Spot};

    fn tower(pid: u32, width: f32, height: f32) -> Tower {
        Tower {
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
        }
    }

    fn down_from(origin: Vec3, toward: Vec3) -> Ray3d {
        Ray3d::new(origin, Dir3::new(toward - origin).unwrap())
    }

    #[test]
    fn should_pick_the_nearer_of_two_towers_on_the_ray() {
        let eye = Vec3::new(-50.0, 10.0, 0.0);
        let ray = down_from(eye, Vec3::new(50.0, 2.0, 0.0));
        let towers = [
            (2, Vec3::new(20.0, 0.0, 0.0), tower(2, 2.0, 8.0)),
            (1, Vec3::new(0.0, 0.0, 0.0), tower(1, 2.0, 8.0)),
        ];
        assert_eq!(pick(ray, towers), Some(1));
    }

    #[test]
    fn should_pick_a_tower_on_an_upper_floor_where_it_stands() {
        // Straight down over two stacked towers: the one on the floor above is met first.
        let ray = down_from(Vec3::new(0.0, 100.0, 0.0), Vec3::new(0.0, 20.0, 0.0));
        let towers = [
            (1, Vec3::new(0.0, 0.0, 0.0), tower(1, 2.0, 8.0)),
            (2, Vec3::new(0.0, 18.0, 0.0), tower(2, 2.0, 8.0)),
        ];
        assert_eq!(pick(ray, towers), Some(2));
    }

    #[test]
    fn should_miss_beside_a_tower_and_above_its_lid() {
        let t = || [(1, Vec3::ZERO, tower(1, 2.0, 8.0))];
        let beside = down_from(Vec3::new(1.5, 50.0, 0.0), Vec3::new(1.5, 0.0, 0.0));
        assert_eq!(pick(beside, t()), None);
        let over = down_from(Vec3::new(-50.0, 9.0, 0.0), Vec3::new(50.0, 9.0, 0.0));
        assert_eq!(pick(over, t()), None);
        let behind = down_from(Vec3::new(10.0, 4.0, 0.0), Vec3::new(20.0, 4.0, 0.0));
        assert_eq!(
            pick(behind, t()),
            None,
            "a tower behind the eye is not picked"
        );
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Selected>()
            .add_message::<SelectRequest>()
            .add_systems(Update, (apply_requests, outline).chain());
        app.world_mut()
            .spawn((Outline(Handle::default()), Transform::default()));
        app
    }

    #[test]
    fn should_select_by_pid_and_outline_the_tower() {
        let mut app = app();
        let t = tower(7, 2.0, 8.0);
        let root = app
            .world_mut()
            .spawn((
                t,
                Transform::from_xyz(10.0, 18.0, 4.0),
                GlobalTransform::default(),
            ))
            .id();
        app.world_mut().write_message(SelectRequest::Pid(7));
        app.update();
        assert_eq!(
            app.world().resource::<Selected>().0,
            Some(Selection { id: t.id, root })
        );
        let (at, drawn) = app
            .world_mut()
            .query_filtered::<(&Transform, Has<Gizmo>), With<Outline>>()
            .single(app.world())
            .unwrap();
        assert!(drawn);
        assert_eq!(at.translation, Vec3::new(10.0, 22.0, 4.0));
        assert_eq!(at.scale, Vec3::new(2.6, 8.6, 2.6));
    }

    #[test]
    fn should_clear_the_selection_when_its_tower_goes() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((
                tower(7, 2.0, 8.0),
                Transform::default(),
                GlobalTransform::default(),
            ))
            .id();
        app.world_mut().write_message(SelectRequest::Pid(7));
        app.update();
        app.world_mut().despawn(root);
        app.update();
        assert_eq!(app.world().resource::<Selected>().0, None);
        let drawn = app
            .world_mut()
            .query_filtered::<Has<Gizmo>, With<Outline>>()
            .single(app.world())
            .unwrap();
        assert!(!drawn, "the outline is no longer drawn");
    }
}

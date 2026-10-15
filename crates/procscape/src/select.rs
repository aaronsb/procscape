//! Selecting a tower (SPEC §15).
//!
//! A left click whose pointer stays within 5 pixels of where it was pressed selects the
//! nearest tower under the pointer; a drag orbits instead. A click on empty floor, or `Esc`
//! while orbiting, clears the selection, and so does the selected process exiting. A press is
//! dropped on any frame the camera flies or the pointer is over an egui area, so a click never
//! reaches the scene through a panel or out of fly mode. Clicks, `Esc` and the dev socket all
//! go through [`SelectRequest`], so they share one path.
//!
//! Picking tests the pointer's ray against each tower's box: its footprint by its widest box,
//! from its floor to the top of its lid as drawn ([`Extent`]), wherever it stands now, so a
//! tower on an upper floor or mid-glide picks where it is drawn. A box around the camera is
//! skipped: the tower it belongs to is not drawn from inside. The ray passes through the
//! translucent slabs of upper floors.
//!
//! The selected tower is outlined by a wireframe box a little larger than the tower. The
//! outline is one retained gizmo built once; selecting moves and scales it. Retained gizmos
//! draw regardless of [`Visibility`], so the outline is hidden by removing its [`Gizmo`],
//! which happens only when the selection changes.

use bevy::{gizmos::retained::Gizmo, prelude::*};
use bevy_egui::input::EguiWantsInput;
use procscape_protocol::ProcessId;

use crate::{
    camera::{CameraControl, FlyCamera, OrbitCamera, not_flying},
    palette,
    towers::{Extent, FeedApplied, Tower},
};

/// Farthest the pointer may stray from where it was pressed, in logical pixels, for the press
/// to count as a click rather than a drag.
const CLICK_SLOP: f32 = 5.0;
/// How far the outline stands off the tower on every side.
const OUTLINE_MARGIN: f32 = 0.3;
/// How far the outline's base hovers above the tower's floor, so its bottom edges are never
/// buried in it.
const OUTLINE_LIFT: f32 = 0.1;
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
    /// Select the tower of the process with this PID; nothing changes when none stands.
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
                    click,
                    apply_requests,
                )
                    .chain()
                    .before(CameraControl)
                    // Towers spawned by this frame's feed have no transform to pick by yet.
                    .before(FeedApplied),
            )
            .add_systems(
                PostUpdate,
                outline.before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

/// A left press in progress: where it started, and whether the pointer has strayed past
/// [`CLICK_SLOP`] from there.
#[derive(Default, Debug, PartialEq)]
struct Press {
    start: Option<Vec2>,
    strayed: bool,
}

/// One frame of the left button and the pointer, as [`Press::step`] reads it.
struct PointerFrame {
    pressed: bool,
    released: bool,
    cursor: Option<Vec2>,
    /// The camera flies, or the pointer is over egui.
    blocked: bool,
}

impl Press {
    /// Advances the press by one frame, returning where a click landed when this frame ends
    /// one. A blocked frame drops the press, so its release clicks nothing.
    fn step(&mut self, frame: &PointerFrame) -> Option<Vec2> {
        if frame.blocked {
            *self = Self::default();
            return None;
        }
        if frame.pressed {
            *self = Self {
                start: frame.cursor,
                strayed: false,
            };
        }
        let start = self.start?;
        // A pointer gone from the window has left the slop too.
        if frame
            .cursor
            .is_none_or(|at| at.distance(start) > CLICK_SLOP)
        {
            self.strayed = true;
        }
        if frame.released {
            let strayed = self.strayed;
            *self = Self::default();
            return (!strayed).then_some(start);
        }
        None
    }
}

/// Turns a left press and release that stayed in place into a [`SelectRequest::At`].
fn click(
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    flying: Query<(), With<FlyCamera>>,
    egui: Res<EguiWantsInput>,
    mut press: Local<Press>,
    mut requests: MessageWriter<SelectRequest>,
) {
    let frame = PointerFrame {
        pressed: buttons.just_pressed(MouseButton::Left),
        released: buttons.just_released(MouseButton::Left),
        cursor: windows.iter().find_map(Window::cursor_position),
        blocked: !flying.is_empty() || egui.wants_any_pointer_input(),
    };
    if let Some(at) = press.step(&frame) {
        requests.write(SelectRequest::At(at));
    }
}

fn clear_on_escape(keys: Res<ButtonInput<KeyCode>>, mut requests: MessageWriter<SelectRequest>) {
    if keys.just_pressed(KeyCode::Escape) {
        requests.write(SelectRequest::Clear);
    }
}

/// Where `ray` enters the box `lo..hi`, as a distance along it; `None` when it misses, or
/// starts inside.
fn enter(ray: Ray3d, lo: Vec3, hi: Vec3) -> Option<f32> {
    let inverse = ray.direction.recip();
    let a = (lo - ray.origin) * inverse;
    let b = (hi - ray.origin) * inverse;
    let near = a.min(b).max_element();
    let far = a.max(b).min_element();
    (near <= far && near >= 0.0).then_some(near)
}

/// The tower box `ray` enters first: each tower given by its key, its ground point and its
/// size.
fn pick<K>(ray: Ray3d, towers: impl IntoIterator<Item = (K, Vec3, Extent)>) -> Option<K> {
    towers
        .into_iter()
        .filter_map(|(key, ground, size)| {
            let half = Vec3::new(size.width * 0.5, 0.0, size.width * 0.5);
            let lo = ground - half;
            let hi = ground + half + Vec3::Y * size.height;
            enter(ray, lo, hi).map(|t| (t, key))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, key)| key)
}

fn apply_requests(
    mut requests: MessageReader<SelectRequest>,
    mut selected: ResMut<Selected>,
    cameras: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    towers: Query<(Entity, &Tower, &Extent, &GlobalTransform)>,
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
                        .map(|(root, tower, size, t)| ((root, tower.id), t.translation(), *size)),
                )
                .map(|(root, id)| Selection { id, root })
            }
            SelectRequest::Pid(pid) => {
                let Some((root, tower, ..)) = towers.iter().find(|(_, t, ..)| t.id.pid == pid)
                else {
                    continue;
                };
                Some(Selection { id: tower.id, root })
            }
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

/// The outline's transform around a tower of `size` standing at `ground`: a unit cube scaled
/// to stand [`OUTLINE_MARGIN`] clear of the tower's sides and top, its base
/// [`OUTLINE_LIFT`] above the floor.
fn around(ground: Vec3, size: Extent) -> Transform {
    let (bottom, top) = (OUTLINE_LIFT, size.height + OUTLINE_MARGIN);
    let across = size.width + 2.0 * OUTLINE_MARGIN;
    Transform::from_translation(ground + Vec3::Y * (bottom + top) * 0.5).with_scale(Vec3::new(
        across,
        top - bottom,
        across,
    ))
}

/// Keeps the outline on the selected tower, and clears the selection once its tower is gone.
/// Tower roots have no parent, so their transform is where they stand.
fn outline(
    mut commands: Commands,
    mut selected: ResMut<Selected>,
    roots: Query<(&Extent, &Transform), Without<Outline>>,
    mut outlines: Query<(Entity, &Outline, &mut Transform, Has<Gizmo>)>,
) {
    let Ok((entity, outline, mut transform, drawn)) = outlines.single_mut() else {
        return;
    };
    let mut shown = false;
    if let Some(selection) = selected.0 {
        if let Ok((size, at)) = roots.get(selection.root) {
            transform.set_if_neq(around(at.translation, *size));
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
        assert_eq!(pick(ray, towers), Some(1));
    }

    #[test]
    fn should_pick_a_tower_on_an_upper_floor_where_it_stands() {
        // Straight down over two stacked towers: the one on the floor above is met first.
        let ray = down_from(Vec3::new(0.0, 100.0, 0.0), Vec3::new(0.0, 20.0, 0.0));
        let towers = [
            (1, Vec3::new(0.0, 0.0, 0.0), size(2.0, 8.0)),
            (2, Vec3::new(0.0, 18.0, 0.0), size(2.0, 8.0)),
        ];
        assert_eq!(pick(ray, towers), Some(2));
    }

    #[test]
    fn should_miss_beside_a_tower_and_above_its_lid() {
        let t = || [(1, Vec3::ZERO, size(2.0, 8.0))];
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

    #[test]
    fn should_pick_past_a_tower_the_camera_stands_inside() {
        let ray = down_from(Vec3::new(0.0, 4.0, 0.0), Vec3::new(20.0, 4.0, 0.0));
        let towers = [
            (1, Vec3::ZERO, size(2.0, 8.0)),
            (2, Vec3::new(20.0, 0.0, 0.0), size(2.0, 8.0)),
        ];
        assert_eq!(pick(ray, towers), Some(2));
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
        (app, Selection { id: tower.id, root })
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
}

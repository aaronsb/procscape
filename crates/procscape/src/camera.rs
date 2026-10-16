//! Camera (SPEC §15). Orbit by default: left drag orbits, right drag pans, scroll zooms.
//! `F` toggles fly mode: the pointer is locked and the mouse looks around; W/S move along
//! the view, A/D strafe, E/Q rise and fall, Shift goes four times as fast, and the speed
//! scales with the size of the floor plan. `Esc`, `F` again, or the window losing focus
//! returns to orbit from where the camera is: around the floor point the camera looks at,
//! or a point ahead of it when it looks at no floor nearby. A view the orbit cannot hold,
//! level or upward, comes back tilted down to the orbit's lowest pitch. A layout's first
//! camera fit that arrives while flying is replaced by the orbit taken on landing.
//!
//! The far plane follows the camera and the landscape, so however far out the camera goes,
//! no part of the landscape is culled, from the sky deck down to bedrock.
//!
//! No light follows the camera: the sun and the fill stand fixed in the world (SPEC §13), so
//! shading and shadows hold still while the view orbits, pans or flies.

use bevy::{
    camera::visibility::VisibilitySystems,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
    transform::TransformSystems,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow, WindowFocused},
};

use bevy_egui::input::EguiWantsInput;

use crate::{
    ViewTarget, scene,
    sky::SkyScale,
    strata::{self, HeldHorizon},
};

/// Orbit state; the camera transform is derived from it each frame.
#[derive(Component, Debug, Clone, Copy)]
pub struct OrbitCamera {
    /// Point the camera looks at.
    pub target: Vec3,
    /// Rotation about the vertical axis, radians.
    pub yaw: f32,
    /// Elevation above the floor plane, radians.
    pub pitch: f32,
    /// Distance from the target.
    pub distance: f32,
}

impl OrbitCamera {
    /// Whether every field is finite and pitch and distance lie in the allowed ranges.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket sets orbits directly
    pub fn is_valid(&self) -> bool {
        self.target.is_finite()
            && self.yaw.is_finite()
            && (MIN_PITCH..=MAX_PITCH).contains(&self.pitch)
            && (MIN_DISTANCE..=MAX_DISTANCE).contains(&self.distance)
    }

    /// Clamps pitch and distance to the ranges the mouse controls allow.
    pub fn clamp_limits(&mut self) {
        self.pitch = self.pitch.clamp(MIN_PITCH, MAX_PITCH);
        self.distance = self.distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// The camera transform this orbit state describes.
    pub fn transform(&self) -> Transform {
        let rotation = Quat::from_euler(EulerRot::YXZ, self.yaw, -self.pitch, 0.0);
        let eye = self.target + rotation * Vec3::Z * self.distance;
        Transform::from_translation(eye).looking_at(self.target, Vec3::Y)
    }

    /// Points the camera at the middle of the floor plan from far enough to see all of it.
    pub fn fit(&mut self, bounds: &scene::FloorBounds) {
        let centre = (bounds.lo + bounds.hi) * 0.5;
        self.target = Vec3::new(centre.x, 0.0, centre.y);
        self.distance = (bounds.hi - bounds.lo).length() * 0.75;
        self.clamp_limits();
    }
}

/// How far past the landscape's farthest point the far plane stands, as a share of that
/// distance: room for rounding in the frustum's planes.
const FAR_SLACK: f32 = 1.05;

/// The far plane for a camera at `eye`: past the farthest point of the landscape box
/// `(lo, hi)`, its corner farthest from the eye. A point's depth along the view is never more
/// than its distance, so nothing in the box lies beyond the plane whichever way the camera looks.
fn far_plane(eye: Vec3, (lo, hi): (Vec3, Vec3)) -> f32 {
    (eye - lo).abs().max((eye - hi).abs()).length() * FAR_SLACK
}

/// Keeps the far plane past the whole landscape, sky deck to bedrock, wherever a fit, zoom,
/// pan, flight or dev request has taken the camera, so frustum culling never drops any of it.
/// Bevy draws a perspective with an infinite reversed-z projection, so `far` bounds culling
/// alone and costs no depth precision; the near plane stays where it is. Runs after the
/// camera's transform is final for the frame and before Bevy builds the frustum from it.
fn follow_landscape(
    bounds: Res<scene::FloorBounds>,
    (held, scale): (Res<HeldHorizon>, Res<SkyScale>),
    mut cameras: Query<(&GlobalTransform, &mut Projection), With<OrbitCamera>>,
) {
    let landscape = strata::landscape(&bounds, held.0, scale.deck(held.0));
    for (at, mut projection) in &mut cameras {
        let far = far_plane(at.translation(), landscape);
        if let Projection::Perspective(p) = projection.as_ref()
            && p.far.to_bits() != far.to_bits()
            && let Projection::Perspective(p) = projection.as_mut()
        {
            p.far = far;
        }
    }
}

/// Spawns the main camera and drives it from mouse input.
pub struct OrbitCameraPlugin;

impl Plugin for OrbitCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<FlyRequest>()
            .init_resource::<HeldHorizon>()
            .init_resource::<SkyScale>()
            .add_systems(Startup, spawn_camera)
            .add_systems(
                PostUpdate,
                follow_landscape
                    .after(TransformSystems::Propagate)
                    .before(VisibilitySystems::UpdateFrusta),
            )
            .add_systems(
                Update,
                (
                    fly_keys.run_if(keyboard_free),
                    switch_mode,
                    orbit_input.run_if(not_flying),
                    fly_input,
                    apply_orbit.run_if(not_flying),
                )
                    .chain()
                    .in_set(CameraControl),
            );
    }
}

/// The camera's input and mode systems; input that must see a key before the camera does
/// runs before this set.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CameraControl;

/// Fly mode: the camera's look angles; its position is its transform's.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct FlyCamera {
    /// Rotation about the vertical axis, radians, as for [`OrbitCamera::yaw`].
    pub yaw: f32,
    /// Look elevation, radians; negative looks down.
    pub pitch: f32,
}

/// Look elevation is held short of straight up or down, where yaw stops meaning anything.
pub const FLY_PITCH_LIMIT: f32 = 1.5;
const LOOK_SPEED: f32 = 0.003;
/// Fly speed per unit of floor-plan diagonal, per second, and its bounds.
const FLY_SPEED_SHARE: f32 = 0.08;
const FLY_SPEED: (f32, f32) = (15.0, 600.0);
const FLY_BOOST: f32 = 4.0;
/// How far ahead of the camera the orbit target lands on leaving fly mode when the view
/// meets no floor within [`ORBIT_FLOOR_REACH`].
const ORBIT_AHEAD: f32 = 40.0;
/// Farthest floor point the orbit target is placed on when leaving fly mode.
const ORBIT_FLOOR_REACH: f32 = 400.0;

impl FlyCamera {
    /// The camera rotation for these look angles.
    pub fn rotation(self) -> Quat {
        Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0)
    }

    /// Fly mode looking the way `orbit` looks, from where it stands.
    pub fn from_orbit(orbit: &OrbitCamera) -> (Self, Vec3) {
        let fly = Self {
            yaw: orbit.yaw,
            pitch: -orbit.pitch,
        };
        (fly, orbit.transform().translation)
    }

    /// The orbit that keeps the camera at `position`, looking the same way as far as the
    /// orbit's pitch range allows. Its target is the floor point the view meets, when that is
    /// within reach, so the orbit turns about something on the floor; otherwise a point
    /// [`ORBIT_AHEAD`] in front.
    pub fn to_orbit(self, position: Vec3) -> OrbitCamera {
        let mut orbit = OrbitCamera {
            target: Vec3::ZERO,
            yaw: self.yaw,
            pitch: -self.pitch,
            distance: ORBIT_AHEAD,
        };
        orbit.clamp_limits();
        let back = Quat::from_euler(EulerRot::YXZ, orbit.yaw, -orbit.pitch, 0.0) * Vec3::Z;
        // The view runs along -back; it meets the floor (y = 0) when it heads down from above.
        if position.y > 0.0 && back.y > 0.0 {
            let to_floor = position.y / back.y;
            if to_floor <= ORBIT_FLOOR_REACH {
                orbit.distance = to_floor;
            }
        }
        orbit.clamp_limits();
        orbit.target = position - back * orbit.distance;
        orbit
    }
}

/// Movement for one frame: `input` holds strafe (x), rise (y) and forward (z), each -1..1.
fn fly_step(rotation: Quat, input: Vec3, speed: f32, seconds: f32) -> Vec3 {
    let forward = rotation * Vec3::NEG_Z;
    let right = rotation * Vec3::X;
    (right * input.x + Vec3::Y * input.y + forward * input.z).normalize_or_zero() * speed * seconds
}

/// Enter fly mode at a pose, or leave it.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub enum FlyRequest {
    /// Fly from `position` with these look angles; from the current view when `None`.
    Enter(Option<(Vec3, FlyCamera)>),
    /// Return to orbit around a point ahead.
    Exit,
}

/// Whether the camera orbits rather than flies.
pub fn not_flying(flying: Query<(), With<FlyCamera>>) -> bool {
    flying.is_empty()
}

/// Whether the keyboard is the scene's: no egui widget, such as a panel's text box, has it.
/// Every key binding runs only while it is, so typing in a panel never drives the scene.
pub fn keyboard_free(egui: Res<EguiWantsInput>) -> bool {
    !egui.wants_any_keyboard_input()
}

/// Gives the keyboard to egui in `app`, as a focused text box would: an egui context with a
/// widget in focus, read into [`EguiWantsInput`] before each update.
#[cfg(test)]
pub(crate) fn take_keyboard(app: &mut App) {
    let mut context = bevy_egui::EguiContext::default();
    context
        .get_mut()
        .memory_mut(|m| m.request_focus(bevy_egui::egui::Id::new("typing")));
    app.world_mut().spawn(context);
    app.init_resource::<EguiWantsInput>()
        .add_systems(PreUpdate, bevy_egui::input::write_egui_wants_input_system);
}

/// Takes the keyboard back from egui in `app`, as clicking off a text box would.
#[cfg(test)]
pub(crate) fn return_keyboard(app: &mut App) {
    let contexts: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<bevy_egui::EguiContext>>()
        .iter(app.world())
        .collect();
    for entity in contexts {
        app.world_mut().despawn(entity);
    }
}

/// `F` toggles fly mode; `Esc` leaves it, and so does the window losing focus, since the
/// pointer lock may not survive it and mouse look must not run on a free pointer.
fn fly_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: MessageReader<WindowFocused>,
    flying: Query<(), With<FlyCamera>>,
    mut requests: MessageWriter<FlyRequest>,
) {
    let flying = !flying.is_empty();
    let lost_focus = focus.read().any(|f| !f.focused);
    if flying && lost_focus {
        requests.write(FlyRequest::Exit);
    } else if keys.just_pressed(KeyCode::KeyF) {
        requests.write(if flying {
            FlyRequest::Exit
        } else {
            FlyRequest::Enter(None)
        });
    } else if flying && keys.just_pressed(KeyCode::Escape) {
        requests.write(FlyRequest::Exit);
    }
}

/// Applies fly requests: on entry the pointer is locked and hidden, on exit it is freed and
/// the orbit picks up where the flight left off.
fn switch_mode(
    mut commands: Commands,
    mut requests: MessageReader<FlyRequest>,
    mut cameras: Query<(Entity, &mut OrbitCamera, &mut Transform, Option<&FlyCamera>)>,
    mut cursors: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let Ok((entity, mut orbit, mut transform, flying)) = cameras.single_mut() else {
        return;
    };
    let mut flying = flying.copied();
    for request in requests.read() {
        let lock = match *request {
            // Already flying, "from the current view" means stay as is.
            FlyRequest::Enter(None) if flying.is_some() => continue,
            FlyRequest::Enter(pose) => {
                let (fly, position) = pose.map_or_else(
                    || FlyCamera::from_orbit(&orbit),
                    |(position, fly)| (fly, position),
                );
                *transform = Transform::from_translation(position).with_rotation(fly.rotation());
                commands.entity(entity).insert(fly);
                flying = Some(fly);
                true
            }
            FlyRequest::Exit => {
                let Some(fly) = flying.take() else { continue };
                *orbit = fly.to_orbit(transform.translation);
                commands.entity(entity).remove::<FlyCamera>();
                false
            }
        };
        for mut cursor in &mut cursors {
            cursor.grab_mode = if lock {
                CursorGrabMode::Locked
            } else {
                CursorGrabMode::None
            };
            cursor.visible = !lock;
        }
    }
}

/// Mouse look and movement while flying.
fn fly_input(
    keys: Res<ButtonInput<KeyCode>>,
    motion: Res<AccumulatedMouseMotion>,
    time: Res<Time>,
    bounds: Res<scene::FloorBounds>,
    mut cameras: Query<(&mut FlyCamera, &mut Transform)>,
) {
    let Ok((mut fly, mut transform)) = cameras.single_mut() else {
        return;
    };
    if motion.delta != Vec2::ZERO {
        fly.yaw -= motion.delta.x * LOOK_SPEED;
        fly.pitch =
            (fly.pitch - motion.delta.y * LOOK_SPEED).clamp(-FLY_PITCH_LIMIT, FLY_PITCH_LIMIT);
        transform.rotation = fly.rotation();
    }
    let axis = |plus: KeyCode, minus: KeyCode| {
        f32::from(i8::from(keys.pressed(plus)) - i8::from(keys.pressed(minus)))
    };
    let input = Vec3::new(
        axis(KeyCode::KeyD, KeyCode::KeyA),
        axis(KeyCode::KeyE, KeyCode::KeyQ),
        axis(KeyCode::KeyW, KeyCode::KeyS),
    );
    if input != Vec3::ZERO {
        let boost = if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
            FLY_BOOST
        } else {
            1.0
        };
        let speed = ((bounds.hi - bounds.lo).length() * FLY_SPEED_SHARE)
            .clamp(FLY_SPEED.0, FLY_SPEED.1)
            * boost;
        transform.translation += fly_step(fly.rotation(), input, speed, time.delta_secs());
    }
}

fn spawn_camera(mut commands: Commands, target: Res<ViewTarget>) {
    // The tower system refits the distance when the first towers arrive.
    let orbit = OrbitCamera {
        target: Vec3::ZERO,
        yaw: 0.6,
        pitch: 0.55,
        distance: 400.0,
    };
    commands.spawn((
        Camera3d::default(),
        target.0.clone(),
        orbit,
        orbit.transform(),
    ));
}

const ORBIT_SPEED: f32 = 0.005;
const MIN_PITCH: f32 = 0.05;
const MAX_PITCH: f32 = 1.5;
const MIN_DISTANCE: f32 = 5.0;
const MAX_DISTANCE: f32 = 5_000.0;

/// Whether an egui panel holds the current mouse gesture: one that began over a panel stays
/// the panel's until every button is up, and one that began over the scene stays the camera's
/// even as the pointer crosses a panel. A gesture begins with the first button pressed while
/// none was held; pressing another button joins it.
#[derive(Default, Debug)]
struct PanelGesture {
    panel: bool,
    held: bool,
}

impl PanelGesture {
    /// Advances by one frame; whether drags this frame move the camera.
    fn camera_drags(&mut self, pressed: bool, any_down: bool, over_panel: bool) -> bool {
        if pressed && !self.held {
            self.panel = over_panel;
        } else if !any_down {
            self.panel = false;
        }
        self.held = any_down;
        !self.panel
    }
}

fn orbit_input(
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    egui: Res<EguiWantsInput>,
    mut gesture: Local<PanelGesture>,
    mut cameras: Query<&mut OrbitCamera>,
) {
    let Ok(mut orbit) = cameras.single_mut() else {
        return;
    };
    let mouse = [MouseButton::Left, MouseButton::Right];
    let drags = gesture.camera_drags(
        buttons.any_just_pressed(mouse),
        buttons.any_pressed(mouse),
        egui.wants_any_pointer_input(),
    );
    let delta = if drags { motion.delta } else { Vec2::ZERO };
    if buttons.pressed(MouseButton::Left) && delta != Vec2::ZERO {
        orbit.yaw -= delta.x * ORBIT_SPEED;
        orbit.pitch += delta.y * ORBIT_SPEED;
        orbit.clamp_limits();
    }
    if buttons.pressed(MouseButton::Right) && delta != Vec2::ZERO {
        let rotation = Quat::from_rotation_y(orbit.yaw);
        let scale = orbit.distance * 0.0015;
        let pan = rotation * Vec3::new(-delta.x, 0.0, -delta.y) * scale;
        orbit.target += pan;
    }
    // A scroll over a panel is the panel's.
    let lines = match scroll.unit {
        _ if egui.is_pointer_over_area() => 0.0,
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 40.0,
    };
    if lines != 0.0 {
        orbit.distance *= 0.9_f32.powf(lines);
        orbit.clamp_limits();
    }
}

/// Derives the camera transform from changed orbit state; requests that edit the orbit run before it.
pub fn apply_orbit(mut cameras: Query<(&OrbitCamera, &mut Transform), Changed<OrbitCamera>>) {
    for (orbit, mut transform) in &mut cameras {
        *transform = orbit.transform();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).abs().max_element() < 1e-3
    }

    #[test]
    fn should_enter_and_leave_fly_mode_without_moving_the_view() {
        let orbit = OrbitCamera {
            target: Vec3::new(10.0, 0.0, -20.0),
            yaw: 0.6,
            pitch: 0.55,
            distance: 120.0,
        };
        let view = orbit.transform();
        let (fly, position) = FlyCamera::from_orbit(&orbit);
        assert!(near(position, view.translation));
        assert!(near(fly.rotation() * Vec3::NEG_Z, view.forward().into()));

        let back = fly.to_orbit(position).transform();
        assert!(
            near(back.translation, view.translation),
            "{back:?} vs {view:?}"
        );
        assert!(near(back.forward().into(), view.forward().into()));
    }

    #[test]
    fn should_move_along_the_view_strafe_and_rise() {
        let fly = FlyCamera {
            yaw: 0.0,
            pitch: 0.0,
        };
        let r = fly.rotation();
        assert!(near(
            fly_step(r, Vec3::Z, 10.0, 1.0),
            Vec3::new(0.0, 0.0, -10.0)
        ));
        assert!(near(
            fly_step(r, Vec3::X, 10.0, 1.0),
            Vec3::new(10.0, 0.0, 0.0)
        ));
        assert!(near(
            fly_step(r, Vec3::Y, 10.0, 0.5),
            Vec3::new(0.0, 5.0, 0.0)
        ));
        // Diagonals are no faster than straight lines.
        let both = fly_step(r, Vec3::new(1.0, 0.0, 1.0), 10.0, 1.0);
        assert!((both.length() - 10.0).abs() < 1e-4);
    }

    #[test]
    fn should_land_on_the_floor_point_the_view_meets() {
        let fly = FlyCamera {
            yaw: 0.3,
            pitch: -0.8,
        };
        let orbit = fly.to_orbit(Vec3::new(5.0, 30.0, 5.0));
        assert!(
            orbit.target.y.abs() < 1e-3,
            "target on the floor: {orbit:?}"
        );
        assert!(near(
            orbit.transform().translation,
            Vec3::new(5.0, 30.0, 5.0)
        ));
    }

    #[test]
    fn should_tilt_a_level_or_upward_view_down_to_the_orbits_lowest_pitch() {
        // At the orbit's lowest pitch the floor lies 30 / sin(0.05), about 600, ahead: past
        // reach, so the target falls back to a point ahead.
        let position = Vec3::new(0.0, 30.0, 0.0);
        for pitch in [0.0, 0.8] {
            let orbit = FlyCamera { yaw: 1.0, pitch }.to_orbit(position);
            assert!((orbit.pitch - MIN_PITCH).abs() < 1e-6);
            assert!(
                near(orbit.transform().translation, position),
                "the camera stays put"
            );
            assert!(
                (orbit.distance - ORBIT_AHEAD).abs() < 1e-3,
                "no floor ahead to land on"
            );
        }
    }

    #[test]
    fn should_leave_a_gesture_with_whoever_it_was_pressed_over() {
        let mut g = PanelGesture::default();
        // Pressed over the scene, then dragged across a panel: still the camera's.
        assert!(g.camera_drags(true, true, false));
        assert!(g.camera_drags(false, true, true));
        // Released, then pressed on a panel and dragged off it: the panel's until let go.
        assert!(g.camera_drags(false, false, true));
        assert!(!g.camera_drags(true, true, true));
        assert!(!g.camera_drags(false, true, false));
        assert!(g.camera_drags(false, false, false), "released");
        // Panning from the scene, a second button pressed over a panel joins the pan.
        assert!(g.camera_drags(true, true, false));
        assert!(g.camera_drags(true, true, true));
        assert!(g.camera_drags(false, true, true));
    }

    /// How many fly requests the keys have made.
    #[derive(Resource, Default)]
    struct Requested(usize);

    fn count(mut requests: MessageReader<FlyRequest>, mut seen: ResMut<Requested>) {
        seen.0 += requests.read().count();
    }

    #[test]
    fn should_toggle_fly_mode_on_f_only_while_the_keyboard_is_the_scenes() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, OrbitCameraPlugin))
            .insert_resource(ViewTarget(bevy::camera::RenderTarget::default()))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<AccumulatedMouseMotion>()
            .init_resource::<AccumulatedMouseScroll>()
            .init_resource::<EguiWantsInput>()
            .init_resource::<scene::FloorBounds>()
            .init_resource::<Requested>()
            .add_message::<WindowFocused>()
            .add_systems(Last, count);
        let press_f = |app: &mut App| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.release(KeyCode::KeyF);
            keys.clear();
            keys.press(KeyCode::KeyF);
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .clear();
        };
        crate::camera::take_keyboard(&mut app);
        press_f(&mut app);
        assert_eq!(
            app.world().resource::<Requested>().0,
            0,
            "typed into a panel"
        );
        crate::camera::return_keyboard(&mut app);
        press_f(&mut app);
        assert_eq!(
            app.world().resource::<Requested>().0,
            1,
            "the scene's key again"
        );
    }
}

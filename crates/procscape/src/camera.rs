//! Orbit camera (SPEC §15): left drag orbits, right drag pans, scroll zooms.
//! The key light follows the camera so faces toward the viewer are lit (SPEC §13).

use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
};

use crate::{ViewTarget, scene};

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
}

/// Spawns the main camera and drives it from mouse input.
pub struct OrbitCameraPlugin;

impl Plugin for OrbitCameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_camera)
            .add_systems(Update, (orbit_input, apply_orbit, follow_key_light).chain());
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

fn orbit_input(
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    mut cameras: Query<&mut OrbitCamera>,
) {
    let Ok(mut orbit) = cameras.single_mut() else {
        return;
    };
    let delta = motion.delta;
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
    let lines = match scroll.unit {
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

/// Points the key light along the view, raised and swung to one side so shading reads.
fn follow_key_light(
    cameras: Query<&OrbitCamera, Changed<OrbitCamera>>,
    mut lights: Query<&mut Transform, With<scene::KeyLight>>,
) {
    let Ok(orbit) = cameras.single() else {
        return;
    };
    let rotation = Quat::from_euler(
        EulerRot::YXZ,
        orbit.yaw + 0.5,
        -(orbit.pitch + 0.35).min(1.4),
        0.0,
    );
    for mut light in &mut lights {
        *light = Transform::from_translation(rotation * Vec3::Z).looking_at(Vec3::ZERO, Vec3::Y);
    }
}

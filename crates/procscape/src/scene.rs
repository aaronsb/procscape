//! Static scene furniture (floor, grid, lights) and a synthetic demo field of towers.
//!
//! The demo towers stand in until the viewer reads the collector socket; they exercise
//! the renderer at the reference scale (~1,000 processes) with deterministic content.
//!
//! Bevy is y-up; SPEC coordinates are z-up. Floor plans here use (x, z) as SPEC (x, y).

use bevy::{
    asset::RenderAssetUsages,
    light::CascadeShadowConfigBuilder,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::palette;

/// Neighbor pitch along x and along the floor's depth axis (SPEC §5).
const PITCH: Vec2 = Vec2::new(9.6, 13.0);
/// Nominal tower footprint (SPEC §5).
const FOOTPRINT: f32 = 2.2;
/// Lid overhang and height (SPEC §7).
const LID_OVERHANG: f32 = 0.3;
const LID_HEIGHT: f32 = 0.35;
/// Demo field size in towers: 40 × 26 = 1,040, the reference process count.
const DEMO_COLUMNS: u32 = 40;
const DEMO_ROWS: u32 = 26;
/// Grid line spacing on the floor.
const GRID_CELL: f32 = 4.8;

/// Builds the static scene and the demo tower field.
pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(palette::BACKGROUND))
            .insert_resource(GlobalAmbientLight {
                color: Color::srgb(0.55, 0.65, 0.8),
                brightness: 250.0,
                ..default()
            })
            .add_systems(Startup, (spawn_floor, spawn_key_light, spawn_demo_towers));
    }
}

/// Marks the camera-following key light (SPEC §13).
#[derive(Component)]
pub struct KeyLight;

/// Marks a demo tower body.
#[derive(Component)]
pub struct Tower;

/// Half-extent of the demo field on the floor plane.
pub fn demo_extent() -> Vec2 {
    PITCH * Vec2::new(DEMO_COLUMNS as f32, DEMO_ROWS as f32) * 0.5
}

fn spawn_floor(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let half = demo_extent() + Vec2::splat(40.0);

    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(half.x * 2.0, half.y * 2.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: palette::FLOOR,
            perceptual_roughness: 1.0,
            // Default dielectric reflectance turns a dark floor grey at grazing angles.
            reflectance: 0.05,
            ..default()
        })),
    ));

    commands.spawn((
        Mesh3d(meshes.add(grid_mesh(half, GRID_CELL))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: palette::GRID,
            unlit: true,
            ..default()
        })),
        Transform::from_xyz(0.0, 0.01, 0.0),
    ));
}

/// A line-list mesh of grid lines covering `[-half, half]` on the floor plane.
#[allow(clippy::cast_possible_truncation)] // line counts are small and non-negative
fn grid_mesh(half: Vec2, cell: f32) -> Mesh {
    let mut positions = Vec::new();
    let nx = (half.x / cell).floor() as i32;
    let nz = (half.y / cell).floor() as i32;
    for i in -nx..=nx {
        let x = i as f32 * cell;
        positions.push([x, 0.0, -half.y]);
        positions.push([x, 0.0, half.y]);
    }
    for j in -nz..=nz {
        let z = j as f32 * cell;
        positions.push([-half.x, 0.0, z]);
        positions.push([half.x, 0.0, z]);
    }
    let count = u32::try_from(positions.len()).expect("grid fits in u32 indices");
    Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_indices(Indices::U32((0..count).collect()))
}

fn spawn_key_light(mut commands: Commands) {
    commands.spawn((
        KeyLight,
        DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            maximum_distance: 900.0,
            first_cascade_far_bound: 60.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(0.0, 1.0, 0.0).looking_at(Vec3::new(-0.4, 0.0, -0.6), Vec3::Y),
    ));
}

/// Deterministic hash for demo content (the `SplitMix64` finalizer).
fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Uniform value in `[0, 1)` from a hash.
fn unit(h: u64) -> f32 {
    (h >> 40) as f32 / (1u64 << 24) as f32
}

fn spawn_demo_towers(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let bodies: Vec<_> = palette::CATEGORIES
        .iter()
        .map(|&c| {
            materials.add(StandardMaterial {
                base_color: c.mix(&palette::BACKGROUND, 0.35),
                perceptual_roughness: 0.35,
                ..default()
            })
        })
        .collect();
    let lids: Vec<_> = palette::CATEGORIES
        .iter()
        .map(|&c| {
            materials.add(StandardMaterial {
                base_color: c,
                perceptual_roughness: 0.2,
                ..default()
            })
        })
        .collect();

    let origin = -demo_extent() + PITCH * 0.5;
    for row in 0..DEMO_ROWS {
        for col in 0..DEMO_COLUMNS {
            let h = hash(u64::from(row) << 32 | u64::from(col));
            let category = usize::try_from(h % bodies.len() as u64).unwrap_or(0);
            // Log-ish spread of heights: most towers modest, a few tall.
            let height = 1.0 + 15.0 * unit(hash(h)).powi(3);
            let width = FOOTPRINT * (0.7 + 0.8 * unit(hash(h ^ 1)));
            let at = origin + PITCH * Vec2::new(col as f32, row as f32);

            commands.spawn((
                Tower,
                Mesh3d(cube.clone()),
                MeshMaterial3d(bodies[category].clone()),
                Transform::from_xyz(at.x, height * 0.5, at.y)
                    .with_scale(Vec3::new(width, height, width)),
            ));
            let lid = width + LID_OVERHANG;
            commands.spawn((
                Mesh3d(cube.clone()),
                MeshMaterial3d(lids[category].clone()),
                Transform::from_xyz(at.x, height + LID_HEIGHT * 0.5, at.y)
                    .with_scale(Vec3::new(lid, LID_HEIGHT, lid)),
            ));
        }
    }
}

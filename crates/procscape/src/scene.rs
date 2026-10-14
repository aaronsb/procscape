//! Static scene furniture: background, floor, grid and lights.
//!
//! Bevy is y-up; SPEC coordinates are z-up. Floor plans here use (x, z) as SPEC (x, y).

use bevy::{
    asset::RenderAssetUsages,
    light::CascadeShadowConfigBuilder,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::palette;

/// Half-extent of the floor; covers a single-floor grid of ~1,500 towers.
const FLOOR_HALF: Vec2 = Vec2::new(260.0, 240.0);
/// Grid line spacing on the floor.
const GRID_CELL: f32 = 4.8;

/// Builds the static scene.
pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(palette::BACKGROUND))
            .insert_resource(GlobalAmbientLight {
                color: Color::srgb(0.55, 0.65, 0.8),
                brightness: 250.0,
                ..default()
            })
            .add_systems(Startup, (spawn_floor, spawn_key_light));
    }
}

/// Marks the camera-following key light (SPEC §13).
#[derive(Component)]
pub struct KeyLight;

fn spawn_floor(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let half = FLOOR_HALF;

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

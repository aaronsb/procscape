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

/// Half-extent of the floor before the first layout arrives.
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
            .init_resource::<FloorBounds>()
            .add_systems(Startup, (spawn_floor, spawn_key_light))
            .add_systems(Update, fit_floor);
    }
}

/// Marks the camera-following key light (SPEC §13).
#[derive(Component)]
pub struct KeyLight;

/// The floor plan's extent in Bevy `(x, z)`; the floor and grid follow it.
#[derive(Resource, Clone, Copy, PartialEq)]
pub struct FloorBounds {
    /// Smallest tower centre.
    pub lo: Vec2,
    /// Largest tower centre.
    pub hi: Vec2,
}

impl Default for FloorBounds {
    fn default() -> Self {
        Self {
            lo: -FLOOR_HALF,
            hi: FLOOR_HALF,
        }
    }
}

impl FloorBounds {
    /// The floor drawn for these bounds, as its centre and half-extent in Bevy `(x, z)`:
    /// the towers' extent and a margin, snapped to whole grid cells so the lines stay put in
    /// the world as the floor grows.
    pub fn floor(&self) -> (Vec2, Vec2) {
        let centre = ((self.lo + self.hi) * 0.5 / GRID_CELL).round() * GRID_CELL;
        let half = (((self.hi - self.lo) * 0.5 + Vec2::splat(FLOOR_MARGIN)) / GRID_CELL).ceil()
            * GRID_CELL;
        (centre, half)
    }
}

/// Margin of floor beyond the outermost towers.
const FLOOR_MARGIN: f32 = 24.0;

/// Marks the floor slab.
#[derive(Component)]
struct FloorSlab;

/// Marks the floor grid.
#[derive(Component)]
struct FloorGrid;

fn spawn_floor(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        FloorSlab,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(1.0, 1.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: palette::FLOOR,
            perceptual_roughness: 1.0,
            // Default dielectric reflectance turns a dark floor grey at grazing angles.
            reflectance: 0.05,
            ..default()
        })),
    ));
    commands.spawn((
        FloorGrid,
        Mesh3d(meshes.add(grid_mesh(FLOOR_HALF, GRID_CELL))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: palette::GRID,
            unlit: true,
            ..default()
        })),
    ));
}

/// Resizes the floor and its grid to the layout whenever the layout's bounds change.
fn fit_floor(
    bounds: Res<FloorBounds>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut slabs: Query<&mut Transform, (With<FloorSlab>, Without<FloorGrid>)>,
    mut grids: Query<(&mut Transform, &mut Mesh3d), With<FloorGrid>>,
) {
    if !bounds.is_changed() {
        return;
    }
    let (centre, half) = bounds.floor();
    for mut slab in &mut slabs {
        *slab = Transform::from_xyz(centre.x, 0.0, centre.y).with_scale(Vec3::new(
            half.x * 2.0,
            1.0,
            half.y * 2.0,
        ));
    }
    for (mut transform, mut mesh) in &mut grids {
        *transform = Transform::from_xyz(centre.x, 0.01, centre.y);
        mesh.0 = meshes.add(grid_mesh(half, GRID_CELL));
    }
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

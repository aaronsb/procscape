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
            .init_resource::<FloorBounds>()
            .insert_resource(Fill::from_env())
            .add_systems(Startup, (spawn_floor, spawn_lights))
            .add_systems(Update, fit_floor);
    }
}

/// Marks the sun: the world-fixed light that casts every shadow (SPEC §13).
#[derive(Component)]
pub struct Sun;

/// Prototype fill settings, from `PROCSCAPE_FILL` (`key=value,...`) and `PROCSCAPE_SUN`
/// (`azimuth elevation lux`, radians).
#[allow(missing_docs)]
#[derive(Resource, Clone, Copy, Debug)]
pub struct Fill {
    pub sun: (f32, f32, f32),
    pub ambient: f32,
    /// Illuminance of a world-fixed fill opposite the sun; 0 for none.
    pub sky: f32,
    /// Elevation of that fill.
    pub sky_elevation: f32,
    /// Illuminance a tower's own light lays on its near faces; 0 for none.
    pub towers: f32,
    /// As `towers`, only for towers in no hull.
    pub singles: f32,
    /// Illuminance a cluster's light lays at half its range; 0 for none.
    pub clusters: f32,
    /// How far a cluster light leans to its family's category colour, 0..1.
    pub tint: f32,
    /// Range of a tower light.
    pub tower_range: f32,
}

impl Fill {
    fn from_env() -> Self {
        let mut f = Self {
            sun: (1.9, 0.85, 10_000.0),
            ambient: 250.0,
            sky: 0.0,
            sky_elevation: 0.45,
            towers: 0.0,
            singles: 0.0,
            clusters: 0.0,
            tint: 0.0,
            tower_range: 12.0,
        };
        if let Ok(v) = std::env::var("PROCSCAPE_SUN") {
            let n: Vec<f32> = v
                .split_whitespace()
                .filter_map(|w| w.parse().ok())
                .collect();
            if let [a, e, l] = n[..] {
                f.sun = (a, e, l);
            }
        }
        if let Ok(v) = std::env::var("PROCSCAPE_FILL") {
            for kv in v.split(',') {
                let Some((k, v)) = kv.split_once('=') else {
                    continue;
                };
                let Ok(v) = v.parse::<f32>() else { continue };
                match k {
                    "ambient" => f.ambient = v,
                    "sky" => f.sky = v,
                    "skyel" => f.sky_elevation = v,
                    "towers" => f.towers = v,
                    "singles" => f.singles = v,
                    "clusters" => f.clusters = v,
                    "tint" => f.tint = v,
                    "range" => f.tower_range = v,
                    _ => {}
                }
            }
        }
        info!("lighting: {f:?}");
        f
    }

    /// Unit vector toward the sun.
    pub fn sun_dir(&self) -> Vec3 {
        sky_dir(self.sun.0, self.sun.1)
    }
}

/// Unit vector toward a light at this azimuth (measured as the orbit's yaw) and elevation.
pub fn sky_dir(azimuth: f32, elevation: f32) -> Vec3 {
    Vec3::new(
        azimuth.sin() * elevation.cos(),
        elevation.sin(),
        azimuth.cos() * elevation.cos(),
    )
}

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

fn spawn_lights(mut commands: Commands, fill: Res<Fill>) {
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.55, 0.65, 0.8),
        brightness: fill.ambient,
        ..default()
    });
    commands.spawn((
        Sun,
        DirectionalLight {
            illuminance: fill.sun.2,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            maximum_distance: 900.0,
            first_cascade_far_bound: 60.0,
            ..default()
        }
        .build(),
        Transform::from_translation(fill.sun_dir()).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    if fill.sky > 0.0 {
        commands.spawn((
            DirectionalLight {
                illuminance: fill.sky,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(sky_dir(
                fill.sun.0 + std::f32::consts::PI,
                fill.sky_elevation,
            ))
            .looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }
}

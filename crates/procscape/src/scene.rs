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
            .add_systems(Startup, (spawn_floor, spawn_lights))
            .add_systems(Update, fit_floor);
    }
}

/// Marks the sun: the world-fixed light that casts every shadow (SPEC §13).
#[derive(Component)]
pub struct Sun;

/// Marks the fill: a world-fixed light from opposite the sun that casts no shadow.
#[derive(Component)]
pub struct Fill;

/// Where the sun stands, as an orbit yaw and an elevation (about 49°), radians. Seen from the
/// default orbit it stands to the left and a little toward the viewer, so the towers' +z faces
/// take the sun, their +x faces the fill, and their shadows fall to the right and away, onto
/// the floor and their neighbours.
const SUN_AT: (f32, f32) = (-std::f32::consts::FRAC_PI_4, 0.85);
/// The sun's illuminance: Bevy's default for a directional light.
const SUN_LUX: f32 = 10_000.0;
/// The fill comes from opposite the sun and lower, so every side face of a tower takes some light.
const FILL_ELEVATION: f32 = 0.5;
const FILL_LUX: f32 = 3_500.0;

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

/// A directional light shining from `yaw` and `elevation` (as an orbit's) toward the origin.
fn shining_from(yaw: f32, elevation: f32) -> Transform {
    let toward = Quat::from_euler(EulerRot::YXZ, yaw, -elevation, 0.0) * Vec3::Z;
    Transform::from_translation(toward).looking_at(Vec3::ZERO, Vec3::Y)
}

/// Spawns the sun and the fill. Both stay where they are in the world whatever the camera
/// does, so shading and shadows hold still as the view moves.
fn spawn_lights(mut commands: Commands) {
    commands.spawn((
        Sun,
        DirectionalLight {
            illuminance: SUN_LUX,
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            maximum_distance: 900.0,
            first_cascade_far_bound: 60.0,
            ..default()
        }
        .build(),
        shining_from(SUN_AT.0, SUN_AT.1),
    ));
    commands.spawn((
        Fill,
        DirectionalLight {
            illuminance: FILL_LUX,
            shadow_maps_enabled: false,
            ..default()
        },
        shining_from(SUN_AT.0 + std::f32::consts::PI, FILL_ELEVATION),
    ));
}

#[cfg(test)]
mod tests {
    use bevy::{
        camera::{CameraProjectionPlugin, RenderTarget, primitives::Frustum},
        ecs::system::RunSystemOnce,
        input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll},
        light::{Cascades, DirectionalLightShadowMap, cascade::build_directional_light_cascades},
        shape::ViewFrustum,
        window::WindowFocused,
    };
    use bevy_egui::input::EguiWantsInput;
    use procscape_layout::Horizon;

    use super::*;
    use crate::{
        ViewTarget,
        camera::{FlyCamera, FlyRequest, OrbitCamera, OrbitCameraPlugin},
        strata::HeldHorizon,
    };

    /// The scene and the orbit camera as the viewer wires them, with the input they read and
    /// Bevy's frustum update, which culling reads.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            CameraProjectionPlugin,
            ScenePlugin,
            OrbitCameraPlugin,
        ))
        .add_message::<WindowFocused>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AccumulatedMouseMotion>()
        .init_resource::<AccumulatedMouseScroll>()
        .init_resource::<EguiWantsInput>()
        .init_resource::<DirectionalLightShadowMap>()
        .insert_resource(ViewTarget(RenderTarget::Image(
            Handle::<Image>::default().into(),
        )));
        app.update();
        app
    }

    /// A gesture a person makes with the mouse and keyboard.
    #[derive(Clone, Copy, Debug)]
    enum Gesture {
        /// A drag with this button.
        Drag(MouseButton, Vec2),
        /// A scroll by this many lines.
        Scroll(f32),
        /// `F` for one frame, entering fly mode, then a mouse look.
        Fly(Vec2),
    }

    /// Orbit (yaw and pitch), pan, zoom, and a look around in fly mode, in that order.
    const GESTURES: [(&str, Gesture); 5] = [
        (
            "yaw",
            Gesture::Drag(MouseButton::Left, Vec2::new(140.0, 0.0)),
        ),
        (
            "pitch",
            Gesture::Drag(MouseButton::Left, Vec2::new(0.0, 60.0)),
        ),
        (
            "pan",
            Gesture::Drag(MouseButton::Right, Vec2::new(-90.0, 45.0)),
        ),
        ("zoom", Gesture::Scroll(2.0)),
        ("fly", Gesture::Fly(Vec2::new(120.0, -40.0))),
    ];

    /// One frame with the input `press` sets, released afterwards.
    fn frame(app: &mut App, press: impl FnOnce(&mut World)) {
        press(app.world_mut());
        app.update();
        let world = app.world_mut();
        world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
        world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
        world.resource_mut::<AccumulatedMouseMotion>().delta = Vec2::ZERO;
        world.resource_mut::<AccumulatedMouseScroll>().delta = Vec2::ZERO;
    }

    /// Makes `gesture` through the input the camera's systems read.
    fn drive(app: &mut App, gesture: Gesture) {
        let motion =
            |delta| move |w: &mut World| w.resource_mut::<AccumulatedMouseMotion>().delta = delta;
        match gesture {
            Gesture::Drag(button, delta) => frame(app, |w| {
                w.resource_mut::<ButtonInput<MouseButton>>().press(button);
                motion(delta)(w);
            }),
            Gesture::Scroll(lines) => frame(app, |w| {
                w.resource_mut::<AccumulatedMouseScroll>().delta = Vec2::new(0.0, lines);
            }),
            Gesture::Fly(delta) => {
                frame(app, |w| {
                    w.resource_mut::<ButtonInput<KeyCode>>()
                        .press(KeyCode::KeyF);
                });
                frame(app, motion(delta));
            }
        }
    }

    /// The camera: its orbit, its transform, and whether it flies.
    fn camera(app: &mut App) -> (OrbitCamera, Transform, bool) {
        let world = app.world_mut();
        let (orbit, at, flying) = world
            .query::<(&OrbitCamera, &Transform, Has<FlyCamera>)>()
            .single(world)
            .unwrap();
        (*orbit, *at, flying)
    }

    /// Every directional light: whether it is the sun, whether it is the fill, whether it
    /// casts shadows, and where it stands, sun first.
    fn lights(app: &mut App) -> Vec<(bool, bool, bool, Transform)> {
        let world = app.world_mut();
        let mut lights: Vec<_> = world
            .query::<(Has<Sun>, Has<Fill>, &DirectionalLight, &GlobalTransform)>()
            .iter(world)
            .map(|(sun, fill, light, at)| {
                (sun, fill, light.shadow_maps_enabled, at.compute_transform())
            })
            .collect();
        lights.sort_by_key(|l| !l.0);
        lights
    }

    /// The app loads `ScenePlugin` and `OrbitCameraPlugin` only, with no renderer, and drives
    /// the camera through the same input systems the viewer runs: every gesture moves the
    /// camera and leaves both lights where they stand.
    #[test]
    fn should_hold_every_light_still_while_the_camera_orbits_pans_zooms_and_flies() {
        let mut app = app();
        let start = lights(&mut app);
        assert_eq!(start.len(), 2, "a sun and a fill");
        assert!(
            start[0].0 && !start[0].1 && start[0].2,
            "the sun casts the shadows"
        );
        assert!(
            !start[1].0 && start[1].1 && !start[1].2,
            "the fill casts none"
        );
        for (name, gesture) in GESTURES {
            let before = camera(&mut app);
            drive(&mut app, gesture);
            let after = camera(&mut app);
            assert_ne!(after.1, before.1, "{name} moved the camera");
            let (a, b) = (after.0, before.0);
            let changed = match name {
                "yaw" => (a.yaw - b.yaw).abs(),
                "pitch" => (a.pitch - b.pitch).abs(),
                "pan" => a.target.distance(b.target),
                "zoom" => (a.distance - b.distance).abs(),
                _ => {
                    assert!(after.2, "{name} entered fly mode");
                    after.1.rotation.angle_between(before.1.rotation)
                }
            };
            assert!(
                changed > 1e-3,
                "{name} changed the view: {before:?} to {after:?}"
            );
            assert_eq!(lights(&mut app), start, "{name} moved a light");
        }
    }

    /// A floor plan the size of the demo's 1,040 towers: about 1,330 across, so its fit stands
    /// the camera about 1,000 from the middle.
    const DEMO: FloorBounds = FloorBounds {
        lo: Vec2::new(-530.0, -400.0),
        hi: Vec2::new(530.0, 400.0),
    };

    /// The corners of the landscape over `bounds` with the horizon held at floor 8: the floor
    /// drawn, from bedrock's slab at -108 up to a band of 16 over the sky deck at 234.
    fn landscape_corners(bounds: &FloorBounds) -> [Vec3; 8] {
        let (centre, half) = bounds.floor();
        let mut corners = [Vec3::ZERO; 8];
        for (i, corner) in corners.iter_mut().enumerate() {
            let side = |bit: usize| if i & bit == 0 { -1.0 } else { 1.0 };
            let y = if i & 2 == 0 { -108.0 } else { 250.0 };
            *corner = Vec3::new(centre.x + side(1) * half.x, y, centre.y + side(4) * half.y);
        }
        corners
    }

    /// The landscape corners the camera's far plane culls, and the farthest corner's
    /// distance from the camera.
    fn beyond_far(app: &mut App) -> (Vec<Vec3>, f32) {
        let world = app.world_mut();
        let bounds = *world.resource::<FloorBounds>();
        let (frustum, at) = world
            .query_filtered::<(&Frustum, &GlobalTransform), With<OrbitCamera>>()
            .single(world)
            .unwrap();
        let far = frustum.half_spaces[ViewFrustum::FAR_PLANE_IDX];
        let corners = landscape_corners(&bounds);
        let farthest = corners
            .iter()
            .map(|c| c.distance(at.translation()))
            .fold(0.0, f32::max);
        let culled = corners
            .into_iter()
            .filter(|c| far.normal_d().dot(c.extend(1.0)) <= 0.0)
            .collect();
        (culled, farthest)
    }

    /// Sets the orbit as a request would, and lets a frame run.
    fn orbit(app: &mut App, set: impl FnOnce(&mut OrbitCamera)) {
        let world = app.world_mut();
        let mut orbit = world.query::<&mut OrbitCamera>().single_mut(world).unwrap();
        set(&mut orbit);
        orbit.clamp_limits();
        app.update();
    }

    /// The default far plane culls most of a demo-sized landscape from its fitted view. The
    /// far plane follows the camera instead: from the fit, turned all the way round at the
    /// lowest and highest pitch, zoomed out to the limit, and flown far off above and below,
    /// every corner of the landscape, sky deck to bedrock, stays inside it.
    #[test]
    fn should_keep_the_whole_landscape_inside_the_far_plane_however_far_the_camera_goes() {
        let mut app = app();
        app.insert_resource(DEMO)
            .insert_resource(HeldHorizon(Horizon::laid_out(8)));
        orbit(&mut app, |o| o.fit(&DEMO));
        let (culled, farthest) = beyond_far(&mut app);
        assert!(
            farthest > bevy::camera::PerspectiveProjection::default().far,
            "the fitted view reaches past Bevy's default far plane: {farthest}"
        );
        assert_eq!(culled, [], "the fitted view culls part of the landscape");

        for yaw in [0.0, 1.6, 3.2, 4.8] {
            for pitch in [0.0, 2.0] {
                orbit(&mut app, |o| (o.yaw, o.pitch) = (yaw, pitch));
                let (culled, _) = beyond_far(&mut app);
                assert_eq!(culled, [], "fitted, turned to yaw {yaw}, pitch {pitch}");
            }
        }

        drive(&mut app, Gesture::Scroll(-200.0));
        let mut limit = camera(&mut app).0;
        limit.distance = f32::MAX;
        limit.clamp_limits();
        assert!((camera(&mut app).0.distance - limit.distance).abs() < 1e-3);
        assert_eq!(beyond_far(&mut app).0, [], "zoomed out to the limit");

        for (position, pitch) in [
            (Vec3::new(9_000.0, 4_000.0, -7_000.0), -0.3),
            (Vec3::new(-2_000.0, -3_000.0, 1_500.0), 0.9),
        ] {
            app.world_mut().write_message(FlyRequest::Enter(Some((
                position,
                FlyCamera { yaw: 2.0, pitch },
            ))));
            app.update();
            assert!(camera(&mut app).2, "flying");
            assert_eq!(beyond_far(&mut app).0, [], "flown to {position}");
        }
    }

    /// Where a fixed world point falls in each of the sun's shadow cascades for the current
    /// view, in shadow-map texels.
    fn texels(app: &mut App, at: Vec3) -> Vec<Vec2> {
        app.world_mut()
            .run_system_once(build_directional_light_cascades)
            .unwrap();
        let world = app.world_mut();
        let half = world.resource::<DirectionalLightShadowMap>().size as f32 * 0.5;
        let view = world
            .query_filtered::<Entity, With<OrbitCamera>>()
            .single(world)
            .unwrap();
        let cascades = world
            .query_filtered::<&Cascades, With<Sun>>()
            .single(world)
            .unwrap();
        cascades.cascades[&view]
            .iter()
            .map(|c| c.clip_from_world.project_point3(at).truncate() * half)
            .collect()
    }

    /// Bevy refits the cascades to the view every frame, but sizes each from the frustum's
    /// shape alone and snaps it to whole texels in the light's frame. With the sun fixed, a
    /// camera move slides each shadow map by whole texels, so shadow edges hold still rather
    /// than swim as the view pans, turns, zooms or flies.
    #[test]
    fn should_slide_the_suns_shadow_maps_by_whole_texels_as_the_camera_moves() {
        let mut app = app();
        let probes = [Vec3::new(12.3, 0.0, -7.9), Vec3::new(-41.7, 18.0, 33.1)];
        for (name, gesture) in GESTURES {
            let before: Vec<Vec2> = probes.map(|p| texels(&mut app, p)).concat();
            drive(&mut app, gesture);
            let after: Vec<Vec2> = probes.map(|p| texels(&mut app, p)).concat();
            assert_eq!(after.len(), before.len());
            for (a, b) in after.iter().zip(&before) {
                let shift = *a - *b;
                assert!(
                    (shift - shift.round()).abs().max_element() < 0.01,
                    "{name} slid a shadow map by {shift} texels"
                );
            }
        }
    }
}

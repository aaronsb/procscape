//! The sky behind the landscape (ADR-316): near-black overhead, deepening from a lit band where
//! the held horizon meets the distance, with today's background below it.
//!
//! It is one mesh with a material of its own (`sky.wesl`) drawn at infinite depth, so it shows
//! only where nothing else is drawn. It casts and takes no shadow, has no prepass, and the
//! pickers never see it, since they test their own boxes and lines. Only the dark sky is built;
//! ADR-316 defines twilight and light for later.

use bevy::{
    asset::embedded_asset,
    camera::visibility::NoFrustumCulling,
    light::{NotShadowCaster, NotShadowReceiver},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};

use crate::{
    palette,
    scene::FloorBounds,
    strata::{HeldHorizon, hold_horizon},
};

/// How far the band's glow reaches above its centre, in radians as an e-fold: about 4°.
const GLOW_UP: f32 = 0.07;
/// How far it reaches below, toward the ground: about 1°, so the skyline's foot stays dark.
const GLOW_DOWN: f32 = 0.018;

/// The sky's colours, overhead to below the band.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyColours {
    /// Straight overhead.
    pub zenith: Color,
    /// Just above the band's glow.
    pub low: Color,
    /// The band's peak, at the horizon.
    pub band: Color,
    /// Below the band, where the ground runs on past the floor.
    pub ground: Color,
}

/// The dark sky, the default (ADR-316 decision 2).
pub const DARK: SkyColours = SkyColours {
    zenith: palette::SKY_ZENITH,
    low: palette::SKY_LOW,
    band: palette::SKY_BAND,
    ground: palette::BACKGROUND,
};

/// What the sky's shader reads: its colours, linear, and where the band stands.
#[derive(ShaderType, Clone, Copy, Debug, PartialEq)]
struct SkyUniform {
    zenith: Vec4,
    low: Vec4,
    band: Vec4,
    ground: Vec4,
    /// The floor's centre (Bevy x, z), its half-diagonal, and the horizon's height.
    frame: Vec4,
    /// The glow's reach above and below the band, radians.
    reach: Vec4,
}

impl SkyUniform {
    fn new(colours: SkyColours, bounds: &FloorBounds, horizon: HeldHorizon) -> Self {
        let linear = |c: Color| Vec4::from_array(c.to_linear().to_f32_array());
        let (centre, half) = bounds.floor();
        Self {
            zenith: linear(colours.zenith),
            low: linear(colours.low),
            band: linear(colours.band),
            ground: linear(colours.ground),
            frame: Vec4::new(centre.x, centre.y, half.length(), horizon.0.height()),
            reach: Vec4::new(GLOW_UP, GLOW_DOWN, 0.0, 0.0),
        }
    }
}

/// The sky's material.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct SkyMaterial {
    #[uniform(0)]
    sky: SkyUniform,
}

impl Material for SkyMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://procscape/sky.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://procscape/sky.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// Marks the sky.
#[derive(Component)]
struct Sky;

/// Draws the sky and keeps its band on the held horizon.
pub struct SkyboxPlugin;

impl Plugin for SkyboxPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "sky.wesl");
        app.add_plugins(MaterialPlugin::<SkyMaterial>::default())
            .add_systems(Startup, spawn_sky)
            .add_systems(Update, fit_sky.after(hold_horizon));
    }
}

/// A unit sphere seen from inside: its positions are the directions the sky is drawn in.
fn dome() -> Mesh {
    Sphere::new(1.0)
        .mesh()
        .ico(3)
        .expect("three subdivisions are within the icosphere's limit")
        .with_inverted_winding()
        .expect("an icosphere is an indexed triangle list")
}

fn spawn_sky(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
    bounds: Res<FloorBounds>,
    horizon: Res<HeldHorizon>,
) {
    commands.spawn((
        Sky,
        Mesh3d(meshes.add(dome())),
        MeshMaterial3d(materials.add(SkyMaterial {
            sky: SkyUniform::new(DARK, &bounds, *horizon),
        })),
        Transform::default(),
        NoFrustumCulling,
        NotShadowCaster,
        NotShadowReceiver,
    ));
}

/// Moves the band with the floor and the held horizon.
fn fit_sky(
    bounds: Res<FloorBounds>,
    horizon: Res<HeldHorizon>,
    skies: Query<&MeshMaterial3d<SkyMaterial>, With<Sky>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    if !bounds.is_changed() && !horizon.is_changed() {
        return;
    }
    let next = SkyUniform::new(DARK, &bounds, *horizon);
    for handle in &skies {
        if materials.get(handle).is_some_and(|m| m.sky != next)
            && let Some(mut material) = materials.get_mut(handle)
        {
            material.sky = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use procscape_layout::Horizon;

    use super::*;

    /// WCAG's relative luminance of an sRGB colour.
    fn luminance(c: Color) -> f32 {
        let l = c.to_linear();
        0.2126 * l.red + 0.7152 * l.green + 0.0722 * l.blue
    }

    /// WCAG's contrast ratio between two colours.
    fn contrast(a: Color, b: Color) -> f32 {
        let (hi, lo) = {
            let (x, y) = (luminance(a), luminance(b));
            (x.max(y), x.min(y))
        };
        (hi + 0.05) / (lo + 0.05)
    }

    /// The dark sky deepens upward and keeps today's background below the band, so a view
    /// that sees no sky looks as it did.
    #[test]
    fn should_deepen_upward_from_the_band_and_keep_the_background_below_it() {
        assert_eq!(DARK.ground, palette::BACKGROUND);
        assert!(luminance(DARK.zenith) < luminance(DARK.low));
        assert!(luminance(DARK.low) < luminance(DARK.band));
        assert!(luminance(DARK.ground) < luminance(DARK.band));
    }

    /// What stands against the sky reads against it: the horizon's outline in grid colour
    /// stays brighter than the band, and steel (ADR-304 decision 8) and every category colour
    /// keep at least 4.5:1 against both the band and the zenith.
    #[test]
    fn should_keep_the_horizons_outline_steel_and_every_category_legible_on_the_sky() {
        assert!(luminance(palette::GRID) > luminance(DARK.band));
        for (part, sky) in [("band", DARK.band), ("zenith", DARK.zenith)] {
            assert!(
                contrast(palette::STEEL, sky) >= 4.5,
                "steel reads against the {part}"
            );
            for (i, &c) in palette::CATEGORIES.iter().enumerate() {
                assert!(
                    contrast(c, sky) >= 4.5,
                    "category {i} reads against the {part}"
                );
            }
        }
    }

    /// The sky lands at depth 0 only because the camera's projection sends every point at
    /// infinity there: its z row is (0, 0, 0, near), whatever the direction. An oblique near
    /// plane or a finite reversed-z projection would break this (ADR-316 decision 1).
    #[test]
    fn should_send_every_direction_to_the_far_end_under_the_cameras_projection() {
        use bevy::camera::{CameraProjection, PerspectiveProjection};
        let p = PerspectiveProjection::default();
        let m = p.get_clip_from_view();
        assert_eq!(m.row(2), Vec4::new(0.0, 0.0, 0.0, p.near));
    }

    /// The scene's sky over a floor and a held horizon at their defaults.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<SkyMaterial>>()
            .init_resource::<FloorBounds>()
            .init_resource::<HeldHorizon>()
            .add_systems(Startup, spawn_sky)
            .add_systems(Update, fit_sky);
        app.update();
        app
    }

    /// The sky's frame (floor centre, half-diagonal, horizon height) and the tick at which its
    /// materials were last written.
    fn frame(app: &mut App) -> (Vec4, u32) {
        let world = app.world_mut();
        let handle = world
            .query_filtered::<&MeshMaterial3d<SkyMaterial>, With<Sky>>()
            .single(world)
            .unwrap()
            .0
            .clone();
        let written = world
            .get_resource_change_ticks::<Assets<SkyMaterial>>()
            .unwrap()
            .changed
            .get();
        let sky = world
            .resource::<Assets<SkyMaterial>>()
            .get(&handle)
            .unwrap()
            .sky;
        (sky.frame, written)
    }

    /// A floor of its own, away from the default.
    const WIDER: FloorBounds = FloorBounds {
        lo: Vec2::new(-40.0, -10.0),
        hi: Vec2::new(80.0, 30.0),
    };

    /// A new floor moves the band's wall and keeps its height.
    #[test]
    // The frame is the very arithmetic the expectations repeat, so they compare exactly.
    #[allow(clippy::float_cmp)]
    fn should_move_the_band_with_the_floor_alone() {
        let mut app = app();
        let (start, written) = frame(&mut app);
        *app.world_mut().resource_mut::<FloorBounds>() = WIDER;
        app.update();
        let (moved, rewritten) = frame(&mut app);
        assert_ne!(rewritten, written, "a moved floor writes the material");
        let (centre, half) = WIDER.floor();
        assert_eq!(moved.truncate(), centre.extend(half.length()));
        assert_eq!(moved.w, start.w, "the horizon's height is unchanged");
    }

    /// A new held horizon moves the band's height and keeps its wall.
    #[test]
    #[allow(clippy::float_cmp)]
    fn should_move_the_band_with_the_held_horizon_alone() {
        let mut app = app();
        let (start, _) = frame(&mut app);
        assert_eq!(start.w, Horizon::default().height());
        app.world_mut().resource_mut::<HeldHorizon>().0 = Horizon::laid_out(2);
        app.update();
        let (moved, _) = frame(&mut app);
        assert_eq!(moved.w, Horizon::laid_out(2).height());
        assert_eq!(moved.truncate(), start.truncate(), "the wall is unchanged");
    }

    /// With neither the floor nor the horizon changed, or the floor set to the value it
    /// already had, the material is not written, so its bind group is not prepared again
    /// (ADR-316 decision 7).
    #[test]
    fn should_leave_the_material_unwritten_when_nothing_moved() {
        let mut app = app();
        let (_, before) = frame(&mut app);
        app.update();
        app.update();
        assert_eq!(frame(&mut app).1, before, "an idle frame writes nothing");
        let same = *app.world().resource::<FloorBounds>();
        *app.world_mut().resource_mut::<FloorBounds>() = same;
        app.update();
        assert_eq!(frame(&mut app).1, before, "the same floor writes nothing");
    }
}

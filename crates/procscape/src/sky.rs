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
pub struct SkyPlugin;

impl Plugin for SkyPlugin {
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

    /// What stands against the sky reads against its brightest part: the horizon's outline in
    /// grid colour stays brighter than the band, and the steel of the frame's labels, collars
    /// and off-host lines and the category colours keep at least 4.5:1 against it.
    #[test]
    fn should_keep_the_horizons_outline_steel_and_every_category_legible_on_the_band() {
        assert!(luminance(palette::GRID) > luminance(DARK.band));
        assert!(contrast(palette::STEEL, DARK.band) >= 4.5);
        for (i, &c) in palette::CATEGORIES.iter().enumerate() {
            assert!(
                contrast(c, DARK.band) >= 4.5,
                "category {i} reads against the band"
            );
        }
    }

    /// The band follows the floor and the held horizon as each changes.
    #[test]
    // The frame is the very arithmetic the expectations repeat, so they compare exactly.
    #[allow(clippy::float_cmp)]
    fn should_move_the_band_with_the_floor_and_the_held_horizon() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<SkyMaterial>>()
            .init_resource::<FloorBounds>()
            .init_resource::<HeldHorizon>()
            .add_systems(Startup, spawn_sky)
            .add_systems(Update, fit_sky);
        app.update();
        let frame = |app: &mut App| {
            let world = app.world_mut();
            let handle = world
                .query_filtered::<&MeshMaterial3d<SkyMaterial>, With<Sky>>()
                .single(world)
                .unwrap()
                .0
                .clone();
            world
                .resource::<Assets<SkyMaterial>>()
                .get(&handle)
                .unwrap()
                .sky
                .frame
        };
        let start = frame(&mut app);
        assert_eq!(start.w, Horizon::default().height());

        app.world_mut().resource_mut::<HeldHorizon>().0 = Horizon::laid_out(2);
        *app.world_mut().resource_mut::<FloorBounds>() = FloorBounds {
            lo: Vec2::new(-40.0, -10.0),
            hi: Vec2::new(80.0, 30.0),
        };
        app.update();
        let moved = frame(&mut app);
        let (centre, half) = app.world().resource::<FloorBounds>().floor();
        assert_eq!(moved.w, Horizon::laid_out(2).height());
        assert_eq!(moved.truncate(), centre.extend(half.length()));
        assert_ne!(moved, start);
    }
}

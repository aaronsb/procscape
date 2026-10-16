//! The strata frame (ADR-308): the level of each stratum of the landscape, drawn before the
//! viewer draws anything to stand in them.
//!
//! The ground is today's floor. Above it the horizon is the floor's outline at the held
//! horizon's height; the sky deck has no surface of its own, only its label, until clouds
//! stand on it. Below it each stratum is a plate at its slab's top, the floor's extent
//! drawn as a faint double-sided fill and an outline, so it shows from below in fly mode
//! and through the gap past the floor's edge from above, while the floor stays opaque.
//! Each stratum is labelled with its name and what it holds; one whose objects the viewer
//! does not draw yet says so, and nothing stands in for them. Once a family's objects stand in
//! a stratum, its slab under them ([`crate::cores`]) replaces the empty plate, and the outline
//! still marks the level.
//!
//! The horizon follows [`Horizon`]: set at each [`FullLayout`] the feed announces, moved only
//! when a newcomer comes within reach of the horizon. The deck stands where the sky's scale
//! puts it above the horizon, and its label and the box the landscape stands in follow it.

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::PrimitiveTopology,
    prelude::*,
};
use bevy_egui::egui;
use procscape_layout::{Horizon, OBJECT_BAND, Stratum};

use crate::{
    palette::{self, STEEL},
    scene::FloorBounds,
    towers::{FeedApplied, FullLayout, Tower},
};

/// Opacity of an empty stratum's plate.
const PLATE_ALPHA: f32 = 0.04;
/// Height of an outline over its plate.
const OUTLINE_LIFT: f32 = 0.01;
/// What the label and legend row of a stratum whose objects are not drawn say. It holds
/// whether or not the collector reads them, since the viewer is what draws them.
pub const NOT_DRAWN: &str = "not yet drawn";
/// Text size of the note under the legend's Strata rows.
const NOTE_FONT: f32 = 10.0;

/// What of a stratum's objects the viewer does not draw yet: none of the ground's, storage's
/// (its disks and filesystems, ADR-305 §10), bedrock's (its firmware, ADR-305 §11) or the
/// sky's (its endpoints and clouds, ADR-305 §4), and of the machine's everything but the cores
/// (ADR-305 §8). Each object family that is built takes its objects off this list (ADR-308).
#[must_use]
fn not_drawn(stratum: Stratum) -> Option<&'static str> {
    match stratum {
        Stratum::Ground | Stratum::Storage | Stratum::Bedrock | Stratum::Sky => None,
        Stratum::Machine => Some("memory, device nodes"),
        Stratum::Horizon => Some(stratum.holds()),
    }
}

/// Whether a family lays its own slab under its objects in this stratum, replacing the empty
/// plate (ADR-308): the machine's, under the cores (ADR-305 §8). Storage's disks and
/// bedrock's firmware stand on their plates.
#[must_use]
fn slabbed(stratum: Stratum) -> bool {
    stratum == Stratum::Machine
}

/// Whether the viewer draws any of a stratum's objects yet.
#[must_use]
pub fn drawn(stratum: Stratum) -> bool {
    not_drawn(stratum) != Some(stratum.holds())
}

/// A stratum's label, on one line so the strata's labels stack close: its name, what it
/// holds, and what of that is not drawn there yet.
#[must_use]
fn label(stratum: Stratum) -> String {
    let mut text = format!("{} · {}", stratum.name(), stratum.holds());
    match not_drawn(stratum) {
        None => {}
        Some(all) if all == stratum.holds() => {
            text.push_str(" · ");
            text.push_str(NOT_DRAWN);
        }
        Some(rest) => {
            text.push_str(" · ");
            text.push_str(rest);
            text.push(' ');
            text.push_str(NOT_DRAWN);
        }
    }
    text
}

/// Every stratum's label, written once and kept.
pub struct Labels([(Stratum, String); 6]);

impl Default for Labels {
    fn default() -> Self {
        Self(Stratum::ALL.map(|stratum| (stratum, label(stratum))))
    }
}

impl Labels {
    /// Each stratum's label and its anchor, for a camera at `eye` seeing through `project`.
    /// `sight` gives the part of the view a label's anchor must stand in for the label to
    /// read whole, or `None` when the view is too small for it. A stratum with no corner in
    /// sight has none.
    pub fn placed(
        &self,
        bounds: &FloorBounds,
        (held, deck): (Horizon, f32),
        eye: Vec3,
        project: impl Fn(Vec3) -> Option<Vec2>,
        sight: impl Fn(&str) -> Option<Rect>,
    ) -> impl Iterator<Item = (&str, Vec3)> {
        let floor = bounds.floor();
        self.0.iter().filter_map(move |(stratum, text)| {
            let view = sight(text)?;
            let at = label_anchor(level(*stratum, held, deck), floor, eye, &project, view)?;
            Some((text.as_str(), at))
        })
    }
}

/// The horizon as held now; the frame above the ground follows it.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct HeldHorizon(pub Horizon);

/// A stratum's level under the held horizon, the sky's at `deck`: the deck stands where the
/// sky's scale puts it rather than at the layout's own level (ADR-202).
fn level(stratum: Stratum, held: Horizon, deck: f32) -> f32 {
    if stratum == Stratum::Sky {
        deck
    } else {
        stratum.level(held.floor())
    }
}

/// The box the whole landscape stands in, as its lowest and highest corners: the floor's
/// extent across, and from bedrock's slab up to a band of objects on the sky deck at `deck`.
#[must_use]
pub fn landscape(bounds: &FloorBounds, held: Horizon, deck: f32) -> (Vec3, Vec3) {
    let (centre, half) = bounds.floor();
    let (lo, hi) = (centre - half, centre + half);
    (
        Vec3::new(lo.x, Stratum::Bedrock.level(held.floor()), lo.y),
        Vec3::new(hi.x, deck + OBJECT_BAND, hi.y),
    )
}

/// Marks one piece of the frame: the stratum whose level it stands at, and whether it is
/// that level's outline rather than its plate.
#[derive(Component, Clone, Copy)]
struct FramePart {
    stratum: Stratum,
    outline: bool,
}

/// Keeps the strata frame on the floor's extent and the held horizon, which it takes from
/// the [`FullLayout`]s the tower feed announces.
pub struct StrataPlugin;

impl Plugin for StrataPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HeldHorizon>()
            .add_systems(Startup, spawn_frame)
            .add_systems(Update, (hold_horizon, fit_frame).chain().after(FeedApplied));
    }
}

/// A closed unit square in the floor plane, as a line strip.
fn outline_mesh() -> Mesh {
    let corners = [
        [-0.5, 0.0, -0.5],
        [0.5, 0.0, -0.5],
        [0.5, 0.0, 0.5],
        [-0.5, 0.0, 0.5],
        [-0.5, 0.0, -0.5],
    ];
    Mesh::new(
        PrimitiveTopology::LineStrip,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, corners.to_vec())
}

/// An outline for the horizon and each stratum below the ground, and a plate under each of
/// the latter that no family's slab has replaced. They are sized and placed by [`fit_frame`].
fn spawn_frame(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let outline = meshes.add(outline_mesh());
    let plate = meshes.add(Plane3d::default().mesh().size(1.0, 1.0));
    let line = materials.add(StandardMaterial {
        base_color: palette::GRID,
        unlit: true,
        ..default()
    });
    let fill = materials.add(StandardMaterial {
        base_color: STEEL.with_alpha(PLATE_ALPHA),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    for stratum in Stratum::ALL {
        let below = stratum.level(0) < 0.0;
        if below || stratum == Stratum::Horizon {
            commands.spawn((
                FramePart {
                    stratum,
                    outline: true,
                },
                Mesh3d(outline.clone()),
                MeshMaterial3d(line.clone()),
                Transform::default(),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
        if below && !slabbed(stratum) {
            commands.spawn((
                FramePart {
                    stratum,
                    outline: false,
                },
                Mesh3d(plate.clone()),
                MeshMaterial3d(fill.clone()),
                Transform::default(),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
    }
}

/// Sets the horizon at each full layout and lets newcomers move it (ADR-308).
pub(crate) fn hold_horizon(
    mut layouts: MessageReader<FullLayout>,
    towers: Query<&Tower, Changed<Tower>>,
    mut held: ResMut<HeldHorizon>,
) {
    let mut next = held.0;
    if let Some(layout) = layouts.read().last() {
        next = Horizon::laid_out(layout.highest);
    }
    for tower in &towers {
        next.admit(tower.at.floor);
    }
    held.set_if_neq(HeldHorizon(next));
}

/// Places every frame part over the floor's extent at its stratum's level.
fn fit_frame(
    bounds: Res<FloorBounds>,
    held: Res<HeldHorizon>,
    mut parts: Query<(&FramePart, &mut Transform)>,
) {
    if !bounds.is_changed() && !held.is_changed() {
        return;
    }
    let (centre, half) = bounds.floor();
    for (part, mut transform) in &mut parts {
        // An outline stands a hair over its plate, so the two never fight for depth.
        let lift = if part.outline { OUTLINE_LIFT } else { 0.0 };
        let y = part.stratum.level(held.0.floor()) + lift;
        *transform = Transform::from_xyz(centre.x, y, centre.y).with_scale(Vec3::new(
            half.x * 2.0,
            1.0,
            half.y * 2.0,
        ));
    }
}

/// The four corners of a rectangle given by its centre and half-extent.
fn corners(centre: Vec2, half: Vec2) -> [Vec2; 4] {
    [
        centre + Vec2::new(-half.x, -half.y),
        centre + Vec2::new(half.x, -half.y),
        centre + Vec2::new(half.x, half.y),
        centre + Vec2::new(-half.x, half.y),
    ]
}

/// Whether the floor hides `at` from `eye`: seen from above, a point below the ground is
/// hidden when the line to it crosses the floor. From below the floor hides nothing, since
/// only its grid is drawn from that side.
pub(crate) fn hidden_by_floor(eye: Vec3, at: Vec3, centre: Vec2, half: Vec2) -> bool {
    if eye.y <= 0.0 || at.y >= 0.0 {
        return false;
    }
    let crossing = eye + (at - eye) * (eye.y / (eye.y - at.y));
    let offset = (crossing.xz() - centre).abs();
    offset.x < half.x && offset.y < half.y
}

/// Whether `ray`, from above the ground, crosses the floor on its way below it: the floor
/// then hides from it whatever stands below.
#[must_use]
pub(crate) fn ray_crosses_floor(ray: Ray3d, bounds: &FloorBounds) -> bool {
    if ray.origin.y <= 0.0 || ray.direction.y >= 0.0 {
        return false;
    }
    let (centre, half) = bounds.floor();
    let below = ray.get_point(ray.origin.y / -ray.direction.y + 1.0);
    hidden_by_floor(ray.origin, below, centre, half)
}

/// Where a stratum's label stands: of its level's four corners over the floor's extent,
/// the rightmost on screen among those inside `view` that the floor does not hide, which
/// keeps it clear of the legend at the bottom left.
/// `project` gives a point's place on screen, or `None` behind the camera.
fn label_anchor(
    level: f32,
    (centre, half): (Vec2, Vec2),
    eye: Vec3,
    project: &impl Fn(Vec3) -> Option<Vec2>,
    view: Rect,
) -> Option<Vec3> {
    corners(centre, half)
        .into_iter()
        .map(|c| Vec3::new(c.x, level, c.y))
        .filter(|&at| !hidden_by_floor(eye, at, centre, half))
        .filter_map(|at| project(at).filter(|p| view.contains(*p)).map(|p| (p.x, at)))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, at)| at)
}

/// The legend's Strata rows: each stratum's name, top to bottom, outlined in grid colour as
/// the scene outlines its level. The ground's swatch is filled in the floor's colour; those
/// whose objects are not drawn yet are empty and dimmed. What each holds is on its label in
/// the scene.
pub fn legend_rows(ui: &mut egui::Ui) {
    let egui_rgb = |color: Color| {
        let [r, g, b, _] = color.to_srgba().to_u8_array();
        egui::Color32::from_rgb(r, g, b)
    };
    let (grid, floor) = (egui_rgb(palette::GRID), egui_rgb(palette::FLOOR));
    let dim = egui::Color32::from_gray(0x66);
    ui.label(egui::RichText::new("Strata").strong().size(11.0));
    for stratum in Stratum::ALL {
        let here = drawn(stratum);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            let painter = ui.painter();
            if here {
                painter.rect_filled(rect, 0.0, floor);
            }
            painter.rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(1.0, grid),
                egui::StrokeKind::Inside,
            );
            let text = egui::RichText::new(stratum.name()).size(11.0);
            ui.label(if here { text } else { text.color(dim) });
        });
    }
    ui.label(
        egui::RichText::new(format!("dimmed: {NOT_DRAWN}"))
            .size(NOTE_FONT)
            .italics()
            .color(dim),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        light::{NotShadowCaster, NotShadowReceiver},
        render::render_resource::Face,
    };
    use procscape_layout::{Point, Spot};

    fn spot(floor: u32) -> Spot {
        Spot {
            at: Point { x: 0.0, y: 0.0 },
            floor,
        }
    }

    #[test]
    fn should_give_each_stratum_a_band_one_tower_cap_tall() {
        assert!((OBJECT_BAND - crate::cards::TOWER_CAP).abs() < f32::EPSILON);
    }

    #[test]
    fn should_label_each_stratum_saying_which_are_not_drawn_yet() {
        let Labels(labels) = Labels::default();
        assert_eq!(
            labels.map(|(_, text)| text),
            [
                "sky · remote endpoints",
                "horizon · network interfaces · not yet drawn",
                "ground · processes",
                "machine · cores, memory, device nodes · memory, device nodes not yet drawn",
                "storage · disks, filesystems",
                "bedrock · firmware, EFI variables, TPM",
            ]
        );
    }

    #[test]
    fn should_stand_the_sky_label_and_the_landscape_top_on_the_deck_given() {
        let held = Horizon::laid_out(1);
        let deck = held.height() + 216.0;
        assert!((level(Stratum::Sky, held, deck) - deck).abs() < f32::EPSILON);
        assert!(
            (level(Stratum::Horizon, held, deck) - held.height()).abs() < f32::EPSILON,
            "only the sky follows the deck"
        );
        let (lo, hi) = landscape(&FloorBounds::default(), held, deck);
        assert!((hi.y - (deck + OBJECT_BAND)).abs() < f32::EPSILON);
        assert!((lo.y - Stratum::Bedrock.level(1)).abs() < f32::EPSILON);
    }

    /// What the frame spawns and fits over a floor, the horizon held at floor 1: each part's
    /// stratum, whether it is an outline, its mesh's topology, its height, and its scale.
    #[test]
    fn should_frame_the_floor_with_the_horizon_and_a_plate_under_each_level_below() {
        let bounds = FloorBounds {
            lo: Vec2::new(-30.0, -10.0),
            hi: Vec2::new(50.0, 10.0),
        };
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .insert_resource(bounds)
            .insert_resource(HeldHorizon(Horizon::laid_out(1)))
            .add_systems(Startup, spawn_frame)
            .add_systems(Update, fit_frame);
        app.update();

        let world = app.world_mut();
        let mut parts: Vec<_> = world
            .query::<(
                &FramePart,
                &Mesh3d,
                &MeshMaterial3d<StandardMaterial>,
                &Transform,
                Has<NotShadowCaster>,
                Has<NotShadowReceiver>,
            )>()
            .iter(world)
            .map(|(part, mesh, material, t, no_cast, no_take)| {
                let meshes = world.resource::<Assets<Mesh>>();
                let materials = world.resource::<Assets<StandardMaterial>>();
                let topology = meshes.get(&mesh.0).unwrap().primitive_topology();
                let material = materials.get(&material.0).unwrap().clone();
                (
                    part.stratum,
                    part.outline,
                    topology,
                    *t,
                    material,
                    no_cast && no_take,
                )
            })
            .collect();
        parts.sort_by(|a, b| b.3.translation.y.total_cmp(&a.3.translation.y));

        let (outline, plate) = (
            PrimitiveTopology::LineStrip,
            PrimitiveTopology::TriangleList,
        );
        let lift = OUTLINE_LIFT;
        assert_eq!(
            parts
                .iter()
                .map(|p| (p.0, p.1, p.2, p.3.translation.y))
                .collect::<Vec<_>>(),
            [
                (Stratum::Horizon, true, outline, 72.0 + lift),
                (Stratum::Machine, true, outline, -36.0 + lift),
                (Stratum::Storage, true, outline, -72.0 + lift),
                (Stratum::Storage, false, plate, -72.0),
                (Stratum::Bedrock, true, outline, -108.0 + lift),
                (Stratum::Bedrock, false, plate, -108.0),
            ]
        );
        let (centre, half) = bounds.floor();
        for (stratum, _, _, t, _, shadowless) in &parts {
            assert_eq!(t.translation.xz(), centre, "{stratum:?}");
            assert_eq!(t.scale, Vec3::new(half.x * 2.0, 1.0, half.y * 2.0));
            assert!(shadowless, "{stratum:?} casts or takes a shadow");
        }
        for (_, is_outline, _, _, material, _) in &parts {
            assert!(material.unlit);
            if *is_outline {
                assert_eq!(material.base_color, palette::GRID);
                assert_eq!(material.alpha_mode, AlphaMode::Opaque);
            } else {
                assert_eq!(material.base_color, STEEL.with_alpha(0.04));
                assert_eq!(material.alpha_mode, AlphaMode::Blend);
                assert_eq!(material.cull_mode, None::<Face>);
                assert!(material.double_sided);
            }
        }
    }

    /// An app with the horizon rule and a tower feed of our own.
    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<HeldHorizon>()
            .add_message::<FullLayout>()
            .add_systems(Update, hold_horizon);
        app
    }

    fn tower(floor: u32) -> Tower {
        Tower {
            id: procscape_protocol::ProcessId {
                pid: floor + 1,
                start_ticks: 0,
            },
            at: spot(floor),
            category: 0,
            width: 1.0,
            height: 1.0,
        }
    }

    fn held(app: &App) -> (u32, f32, f32) {
        let h = app.world().resource::<HeldHorizon>().0;
        (h.floor(), h.height(), h.deck())
    }

    #[test]
    fn should_hold_the_horizon_from_the_full_layout_until_a_newcomer_nears_it() {
        let mut app = app();
        app.world_mut().write_message(FullLayout { highest: 2 });
        app.world_mut().spawn(tower(2));
        app.update();
        assert_eq!(held(&app), (2, 90.0, 126.0));
        app.world_mut().spawn(tower(3));
        app.update();
        assert_eq!(held(&app), (2, 90.0, 126.0), "one floor up: held");
        app.world_mut().spawn(tower(4));
        app.update();
        assert_eq!(held(&app), (3, 108.0, 144.0), "two floors up: moved");
        app.world_mut().write_message(FullLayout { highest: 0 });
        app.update();
        assert_eq!(
            held(&app),
            (0, 54.0, 90.0),
            "the next layout sets it afresh"
        );
    }

    #[test]
    fn should_stand_a_label_at_the_rightmost_corner_in_sight() {
        let floor = (Vec2::new(10.0, 0.0), Vec2::new(50.0, 40.0));
        // Seen from above, x across the screen and z down it, tilted a little so that the
        // far corner of each side stands a little further right.
        let eye = Vec3::new(10.0, 500.0, 0.0);
        let project = |p: Vec3| Some(Vec2::new(p.x - 0.01 * p.z, p.z));
        let all = Rect::new(-1000.0, -1000.0, 1000.0, 1000.0);
        assert_eq!(
            label_anchor(54.0, floor, eye, &project, all),
            Some(Vec3::new(60.0, 54.0, -40.0))
        );
        // With the right edge out of sight, a left-hand corner.
        let left = Rect::new(-1000.0, -1000.0, 0.0, 1000.0);
        assert_eq!(
            label_anchor(54.0, floor, eye, &project, left),
            Some(Vec3::new(-40.0, 54.0, -40.0))
        );
        // Behind the camera, or below the floor seen from above: none.
        assert_eq!(label_anchor(54.0, floor, eye, &|_| None, all), None);
        assert_eq!(label_anchor(-36.0, floor, eye, &project, all), None);
    }

    #[test]
    fn should_tell_a_ray_that_crosses_the_floor_from_one_that_passes_its_edge() {
        let bounds = FloorBounds {
            lo: Vec2::new(-30.0, -30.0),
            hi: Vec2::new(30.0, 30.0),
        };
        let ray = |from: Vec3, to: Vec3| Ray3d::new(from, Dir3::new(to - from).unwrap());
        let above = Vec3::new(0.0, 100.0, 0.0);
        assert!(ray_crosses_floor(
            ray(above, Vec3::new(0.0, -36.0, 0.0)),
            &bounds
        ));
        let (centre, half) = bounds.floor();
        let past = Vec3::new(centre.x + half.x + 50.0, -36.0, 0.0);
        let beside = Vec3::new(centre.x + half.x + 50.0, 100.0, 0.0);
        assert!(
            !ray_crosses_floor(ray(beside, past), &bounds),
            "past the floor's edge"
        );
        assert!(
            !ray_crosses_floor(ray(Vec3::new(0.0, -10.0, 0.0), Vec3::NEG_Y * 36.0), &bounds),
            "from below"
        );
        assert!(
            !ray_crosses_floor(ray(above, above + Vec3::X), &bounds),
            "level"
        );
    }

    #[test]
    fn should_hide_a_label_below_the_ground_only_behind_the_floor() {
        let (centre, half) = (Vec2::ZERO, Vec2::new(50.0, 50.0));
        let corner = Vec3::new(50.0, -36.0, 50.0);
        // From above and outside the corner, the line to it passes beyond the floor's edge.
        assert!(!hidden_by_floor(
            Vec3::new(150.0, 100.0, 150.0),
            corner,
            centre,
            half
        ));
        // From above the far side, it crosses the floor.
        assert!(hidden_by_floor(
            Vec3::new(-150.0, 100.0, -150.0),
            corner,
            centre,
            half
        ));
        // From below, nothing is hidden; nor is anything above the ground.
        assert!(!hidden_by_floor(
            Vec3::new(-150.0, -200.0, -150.0),
            corner,
            centre,
            half
        ));
        assert!(!hidden_by_floor(
            Vec3::new(-150.0, 100.0, -150.0),
            Vec3::new(50.0, 54.0, 50.0),
            centre,
            half
        ));
    }
}

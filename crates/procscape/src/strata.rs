//! The strata frame (ADR-308): the level of each stratum of the landscape, drawn before anything is
//! collected to stand in them.
//!
//! The ground is today's floor. Above it the horizon is the floor's outline at the held
//! horizon's height; the sky deck has no surface of its own, only its label, until clouds
//! stand on it. Below it each stratum is a plate at its slab's top, the floor's extent
//! drawn as a faint double-sided fill and an outline, so it shows from below in fly mode
//! and through the gap past the floor's edge from above, while the floor stays opaque.
//! Each stratum is labelled with its name and what it holds; one whose objects are not
//! collected yet says so, and nothing stands in for them.
//!
//! The horizon and the deck follow [`Horizon`]: set at each full layout, moved only when a
//! newcomer comes within reach of the horizon.

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::PrimitiveTopology,
    prelude::*,
};
use bevy_egui::egui;
use procscape_layout::{Horizon, Spot, Stratum};

use crate::{
    palette,
    scene::FloorBounds,
    towers::{FeedApplied, Tower},
};

/// The neutral of objects no category classifies: the frame's labels and plates.
pub const STEEL: Color = Color::srgb_u8(0x9a, 0xa6, 0xb2);
/// Opacity of an empty stratum's plate.
const PLATE_ALPHA: f32 = 0.04;
/// Height of an outline over its plate.
const OUTLINE_LIFT: f32 = 0.01;
/// What an empty stratum's label and legend row say.
pub const NOT_COLLECTED: &str = "not yet collected";
/// Text size of the note under the legend's Strata rows.
const NOTE_FONT: f32 = 10.0;

/// Whether the viewer draws a stratum's objects yet. Only the ground's are collected; each
/// object family that is built turns its stratum on (ADR-308).
#[must_use]
pub fn collected(stratum: Stratum) -> bool {
    stratum == Stratum::Ground
}

/// A stratum's label, on one line so the strata's labels stack close: its name, what it
/// holds, and that nothing is collected there yet when that is so.
#[must_use]
pub fn label(stratum: Stratum) -> String {
    let mut text = format!("{} · {}", stratum.name(), stratum.holds());
    if !collected(stratum) {
        text.push_str(" · ");
        text.push_str(NOT_COLLECTED);
    }
    text
}

/// A full layout ran, as the feed's reset says: the highest floor it put a tower on.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullLayout {
    /// Highest floor index; 0 for a single floor or no towers.
    pub highest: u32,
}

impl FullLayout {
    /// The full layout that placed towers at `spots`.
    pub fn of(spots: impl IntoIterator<Item = Spot>) -> Self {
        Self {
            highest: spots.into_iter().map(|s| s.floor).max().unwrap_or(0),
        }
    }
}

/// The horizon as held now; the frame above the ground follows it.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct HeldHorizon(pub Horizon);

/// Marks one piece of the frame: the stratum whose level it stands at, and whether it is
/// that level's outline rather than its plate.
#[derive(Component, Clone, Copy)]
struct FramePart {
    stratum: Stratum,
    outline: bool,
}

/// Keeps the strata frame on the floor's extent and the held horizon.
pub struct StrataPlugin;

impl Plugin for StrataPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HeldHorizon>()
            .add_message::<FullLayout>()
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

/// An outline for the horizon and each stratum below the ground, and a plate under each
/// of the latter. They are sized and placed by [`fit_frame`].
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
        if below {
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
fn hold_horizon(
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
fn hidden_by_floor(eye: Vec3, at: Vec3, centre: Vec2, half: Vec2) -> bool {
    if eye.y <= 0.0 || at.y >= 0.0 {
        return false;
    }
    let crossing = eye + (at - eye) * (eye.y / (eye.y - at.y));
    let offset = (crossing.xz() - centre).abs();
    offset.x < half.x && offset.y < half.y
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

/// Each stratum's label and its anchor, for a camera at `eye` drawing into `view` through
/// `project`; a stratum with no corner in sight has none.
pub fn labels(
    bounds: &FloorBounds,
    held: Horizon,
    eye: Vec3,
    project: impl Fn(Vec3) -> Option<Vec2>,
    view: Rect,
) -> Vec<(String, Vec3)> {
    let floor = bounds.floor();
    Stratum::ALL
        .into_iter()
        .filter_map(|stratum| {
            let at = label_anchor(stratum.level(held.floor()), floor, eye, &project, view)?;
            Some((label(stratum), at))
        })
        .collect()
}

/// The legend's Strata rows: each stratum's name, top to bottom, those not collected yet
/// dimmed beside an empty swatch, the outline the scene draws for them. What each holds is on
/// its label in the scene.
pub fn legend_rows(ui: &mut egui::Ui) {
    let [r, g, b, _] = STEEL.to_srgba().to_u8_array();
    let steel = egui::Color32::from_rgb(r, g, b);
    let [r, g, b, _] = palette::GRID.to_srgba().to_u8_array();
    let grid = egui::Color32::from_rgb(r, g, b);
    let dim = egui::Color32::from_gray(0x66);
    ui.label(egui::RichText::new("Strata").strong().size(11.0));
    for stratum in Stratum::ALL {
        let here = collected(stratum);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            let painter = ui.painter();
            if here {
                painter.rect_filled(rect, 0.0, grid);
            }
            painter.rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(1.0, steel),
                egui::StrokeKind::Inside,
            );
            let text = egui::RichText::new(stratum.name()).size(11.0);
            ui.label(if here { text } else { text.color(dim) });
        });
    }
    ui.label(
        egui::RichText::new(format!("dimmed: {NOT_COLLECTED}"))
            .size(NOTE_FONT)
            .italics()
            .color(dim),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use procscape_layout::{OBJECT_BAND, Point};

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
    fn should_say_which_strata_are_not_collected_yet() {
        assert_eq!(label(Stratum::Ground), "ground · processes");
        assert_eq!(
            label(Stratum::Machine),
            "machine · cores, memory, device nodes · not yet collected"
        );
        let empty: Vec<&str> = Stratum::ALL
            .into_iter()
            .filter(|&s| !collected(s))
            .map(Stratum::name)
            .collect();
        assert_eq!(empty, ["sky", "horizon", "machine", "storage", "bedrock"]);
    }

    #[test]
    fn should_take_a_full_layouts_highest_floor() {
        assert_eq!(FullLayout::of([spot(0), spot(4), spot(2)]).highest, 4);
        assert_eq!(FullLayout::of([]).highest, 0);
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

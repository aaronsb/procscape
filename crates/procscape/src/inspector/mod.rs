//! The inspector (ADR-309): the selected object's panel, standing beside the object in screen
//! space and joined to it by a hairline that ends where the object is drawn.
//!
//! Selecting a tower opens its process's panel, the details of SPEC §15; selecting a terminal
//! opens that terminal's panel and selects its process (ADR-303 decision 8 as ADR-309 amends
//! it). The hairline's anchor is read every frame from the geometry as drawn: the centre of
//! the tower's lid, or of the top of the terminal's end-piece. The panel floats beside the
//! anchor ([`place`]); `I` or the panel's own button docks it at the window's top right, where
//! it keeps its hairline. Only one panel is open at a time.
//!
//! The panel is placed before any label, and labels give way to it ([`Reserved`]). Where a
//! tower stands between the camera and the anchor, the panel stays and its hairline is dashed;
//! where the anchor leaves the window or goes behind the camera, the panel waits at the window
//! edge toward it, its hairline ending in an arrowhead that points where the object went.
//!
//! The panel shows only what the collector reported: the process's details, or the terminal's
//! counts, ports and notes from the same read.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui, input::EguiWantsInput};

use crate::{
    camera::{OrbitCamera, not_flying},
    details,
    link::Link,
    palette,
    select::{Focus, SelectRequest, Selected, Selection, enter, tower_box},
    terminals::{Class, DrawnTerminal, DrawnTerminals},
    towers::{Extent, Tower},
};

mod place;
use place::{Side, Sight, Spot};

/// The key that docks the panel at the window's side, or floats it again.
pub const DOCK_KEY: KeyCode = KeyCode::KeyI;
/// How far below a panel's top its hairline lands, in points: level with its title.
const LAND_PT: f32 = 14.0;
/// The height of a panel's title bar, its dock button and its margins, in points, until egui
/// has drawn the panel once: an estimate, which the panel's own measure then replaces.
const CHROME_PT: f32 = 64.0;
/// A panel's size before egui has measured it, in points.
const FIRST_SIZE_PT: Vec2 = Vec2::new(316.0, 160.0);
/// The hairline's width, in points.
const LEADER_WIDTH: f32 = 1.5;
/// How opaque the hairline is.
const LEADER_ALPHA: f32 = 0.9;
/// The dot on the anchor, in points.
const DOT_RADIUS: f32 = 3.0;
/// A hidden hairline's dashes, in points.
const DASH_PT: f32 = 4.0;
/// The gaps between a hidden hairline's dashes, in points.
const DASH_GAP_PT: f32 = 3.0;
/// The arrowhead's length, in points.
const ARROW_PT: f32 = 9.0;
/// How far short of the anchor a ray may meet a tower for the anchor to count as hidden: a
/// tower's own lid holds its anchor.
const HIDDEN_SLACK: f32 = 0.05;

/// Opens the selected object's panel and keeps it beside the object.
pub struct InspectorPlugin;

impl Plugin for InspectorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Docked>()
            .init_resource::<Reserved>()
            .add_systems(Update, toggle_dock.run_if(not_flying))
            .add_systems(EguiPrimaryContextPass, show.in_set(InspectorPass));
    }
}

/// The inspector's egui pass, which labels follow so they give way to its panel.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct InspectorPass;

/// Whether the panel is docked at the window's top right rather than floating beside its
/// object.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Docked(pub bool);

/// Where the open panel stands this frame, in logical pixels: no label is drawn over it.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct Reserved(pub Option<Rect>);

/// What the open panel is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    /// The selected process: its details.
    Process,
    /// One of its terminals, drawn at this count.
    Terminal { class: Class, count: u32 },
}

/// The panel a selection opens: what it is about, the point its hairline ends on, the
/// object's box, and the process's category, which colours the hairline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inspected {
    /// What the panel is about.
    pub subject: Subject,
    /// Where the object is drawn: the centre of the tower's lid, or of the top of the
    /// terminal's end-piece.
    pub anchor: Vec3,
    /// The box the panel keeps off, by its lowest and highest corners: the tower as drawn,
    /// and for a terminal, its end-piece with it.
    pub bounds: (Vec3, Vec3),
    /// The process's category.
    pub category: usize,
}

/// The panel `selection` opens, its tower standing at `ground` with `size`: the terminal in
/// focus while it is drawn, else the process's own.
#[must_use]
pub fn inspected(
    selection: Selection,
    ground: Vec3,
    size: Extent,
    category: usize,
    terminals: &[DrawnTerminal],
) -> Inspected {
    let terminal = match selection.focus {
        Focus::Process => None,
        Focus::Terminal(class) => terminals
            .iter()
            .find(|t| t.id == selection.id && t.class == class),
    };
    let tower = tower_box(ground, size);
    match terminal {
        Some(t) => {
            let (lo, hi) = t.bounds();
            Inspected {
                subject: Subject::Terminal {
                    class: t.class,
                    count: t.count,
                },
                anchor: t.top(),
                bounds: (lo.min(tower.0), hi.max(tower.1)),
                category: t.category,
            }
        }
        None => Inspected {
            subject: Subject::Process,
            anchor: ground + Vec3::Y * size.height,
            bounds: tower,
            category,
        },
    }
}

/// Whether a box stands between `eye` and `anchor`, each box given by its lowest and highest
/// corners.
#[must_use]
pub fn hidden(eye: Vec3, anchor: Vec3, boxes: impl IntoIterator<Item = (Vec3, Vec3)>) -> bool {
    let Ok(direction) = Dir3::new(anchor - eye) else {
        return false;
    };
    let ray = Ray3d::new(eye, direction);
    let reach = eye.distance(anchor) - HIDDEN_SLACK;
    boxes
        .into_iter()
        .any(|(lo, hi)| enter(ray, lo, hi).is_some_and(|t| t < reach))
}

/// The outline on screen of the box `lo..hi` seen by `camera` from `view`: the bounds of its
/// corners that lie before the camera, or `None` when none do.
#[must_use]
pub fn outline(camera: &Camera, view: &GlobalTransform, (lo, hi): (Vec3, Vec3)) -> Option<Rect> {
    (0..8)
        .filter_map(|i| {
            let corner = Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            );
            camera.world_to_viewport(view, corner).ok()
        })
        .map(|p| Rect::from_center_size(p, Vec2::ZERO))
        .reduce(|a, b| a.union(b))
}

/// Where `anchor` stands in `viewport` seen by `camera` from `view`: its projection when it is
/// in the window; otherwise the window's edge toward it, found from where it lies before or
/// behind the camera.
#[must_use]
pub fn sight_of(camera: &Camera, view: &GlobalTransform, anchor: Vec3, viewport: Rect) -> Sight {
    let local = view.affine().inverse().transform_point3(anchor);
    place::sight(
        camera.world_to_viewport(view, anchor).ok(),
        Vec2::new(local.x, -local.y),
        viewport,
    )
}

fn toggle_dock(
    keys: Res<ButtonInput<KeyCode>>,
    egui: Res<EguiWantsInput>,
    mut docked: ResMut<Docked>,
) {
    if keys.just_pressed(DOCK_KEY) && !egui.wants_any_keyboard_input() {
        docked.0 = !docked.0;
    }
}

fn color32(color: Color, alpha: f32) -> egui::Color32 {
    let [r, g, b, _] = color.to_srgba().to_u8_array();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    egui::Color32::from_rgba_unmultiplied(r, g, b, (alpha * 255.0) as u8)
}

/// The panel's title.
fn title(subject: Subject, name: &str, pid: u32) -> String {
    match subject {
        Subject::Process => format!("{name} · {pid}"),
        Subject::Terminal { class, .. } => format!("{} · {name} · {pid}", class.label()),
    }
}

#[allow(clippy::too_many_arguments)]
fn show(
    mut contexts: EguiContexts,
    selected: Res<Selected>,
    mut docked: ResMut<Docked>,
    mut reserved: ResMut<Reserved>,
    link: Res<Link>,
    cameras: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    towers: Query<(&Tower, &Extent, &Name, &GlobalTransform)>,
    terminals: Res<DrawnTerminals>,
    mut requests: MessageWriter<SelectRequest>,
    mut held: Local<Option<(Selection, Side)>>,
) -> Result {
    reserved.0 = None;
    let Some(selection) = selected.0 else {
        return Ok(());
    };
    let (Ok((tower, extent, name, at)), Ok((camera, view))) =
        (towers.get(selection.root), cameras.single())
    else {
        return Ok(());
    };
    let Some(viewport) = camera.logical_viewport_rect() else {
        return Ok(());
    };
    let shown = inspected(
        selection,
        at.translation(),
        *extent,
        tower.category,
        &terminals.0,
    );
    let sight = sight_of(camera, view, shown.anchor, viewport);
    let hid = matches!(sight, Sight::In(_))
        && hidden(
            view.translation(),
            shown.anchor,
            towers
                .iter()
                .map(|(_, size, _, t)| tower_box(t.translation(), *size)),
        );

    let ctx = contexts.ctx_mut()?;
    // egui's points are logical pixels divided by its zoom factor.
    let zoom = ctx.zoom_factor();
    let id = egui::Id::new((
        "inspector",
        matches!(shown.subject, Subject::Terminal { .. }),
    ));
    let size_px = ctx
        .memory(|m| m.area_rect(id))
        .map_or(FIRST_SIZE_PT, |r| Vec2::new(r.width(), r.height()))
        * zoom;
    let land = LAND_PT * zoom;
    let rect = if docked.0 {
        place::docked(size_px, viewport)
    } else {
        let keep = held.filter(|(s, _)| *s == selection).map(|(_, side)| side);
        let spot = spot_of(camera, view, sight, shown.bounds, viewport);
        let (rect, side) = place::place(spot, size_px, viewport, land, keep);
        *held = Some((selection, side));
        rect
    };

    let terminal = match shown.subject {
        Subject::Process => None,
        Subject::Terminal { class, count } => Some((class, count)),
    };
    let frame = Frame {
        id,
        title: title(shown.subject, name.as_str(), selection.id.pid),
        at: egui::pos2(rect.min.x / zoom, rect.min.y / zoom),
        tallest: (viewport.height() - 2.0 * place::EDGE_PX) / zoom,
        docked: docked.0,
    };
    let (response, open, toggle) = window(ctx, frame, |ui| {
        details::contents(ui, &link, selection.id, terminal);
    });
    if toggle {
        docked.0 = !docked.0;
    }
    if !open {
        requests.write(SelectRequest::Clear);
    }
    let Some(response) = response else {
        return Ok(());
    };
    let drawn = response.rect;
    let panel = Rect::new(drawn.min.x, drawn.min.y, drawn.max.x, drawn.max.y);
    reserved.0 = Some(Rect::from_corners(panel.min * zoom, panel.max * zoom));
    ctx.layer_painter(response.layer_id).extend(hairline(
        panel,
        sight.scaled(1.0 / zoom),
        hid,
        color32(palette::CATEGORIES[shown.category], LEADER_ALPHA),
    ));
    Ok(())
}

/// What the floating panel stands beside in `viewport`: the anchor where it is seen, or the
/// window's edge toward it, and the part in the window of the outline on screen of the box
/// `bounds` around it. The outline is clipped rather than dropped as the anchor crosses the
/// edge, so the panel moves on without a jump; with none of it in the window, the anchor
/// stands for it.
fn spot_of(
    camera: &Camera,
    view: &GlobalTransform,
    sight: Sight,
    bounds: (Vec3, Vec3),
    viewport: Rect,
) -> Spot {
    let at = sight.point();
    let seen = outline(camera, view, bounds)
        .map(|o| o.intersect(viewport))
        .filter(|o| !o.is_empty());
    Spot {
        anchor: at,
        object: seen.map_or(Rect::from_center_size(at, Vec2::ZERO), |o| {
            o.union_point(at)
        }),
    }
}

/// The panel's window as this frame draws it, in egui's points.
struct Frame {
    id: egui::Id,
    title: String,
    /// Its top left corner.
    at: egui::Pos2,
    /// The most the whole window may take in height; its contents scroll past what that
    /// leaves beside the title and dock button.
    tallest: f32,
    docked: bool,
}

/// Draws the panel's window: its title and close button, its dock button, and `body` in a
/// scroll area. Returns its response, whether it is still open, and whether its dock button
/// was clicked.
///
/// The scroll area takes what `frame.tallest` leaves past the window's chrome, its title bar,
/// dock button and margins, as measured when the window was last drawn, or [`CHROME_PT`]
/// before then.
fn window(
    ctx: &egui::Context,
    frame: Frame,
    body: impl FnOnce(&mut egui::Ui),
) -> (Option<egui::Response>, bool, bool) {
    let chrome_id = frame.id.with("chrome");
    let chrome = ctx
        .data(|d| d.get_temp::<f32>(chrome_id))
        .unwrap_or(CHROME_PT);
    let (mut open, mut toggle, mut contents) = (true, false, None);
    let shown = egui::Window::new(frame.title)
        .id(frame.id)
        .fixed_pos(frame.at)
        .auto_sized()
        .collapsible(false)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(details::PANEL_WIDTH);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if frame.docked { "float" } else { "dock" };
                    toggle = ui
                        .small_button(label)
                        .on_hover_text(format!("{label} the panel ({DOCK_KEY:?})"))
                        .clicked();
                });
            });
            let scrolled = egui::ScrollArea::vertical()
                .max_height((frame.tallest - chrome).max(0.0))
                .show(ui, body);
            contents = Some(scrolled.inner_rect.height());
        });
    if let (Some(shown), Some(contents)) = (&shown, contents) {
        let measured = shown.response.rect.height() - contents;
        ctx.data_mut(|d| d.insert_temp(chrome_id, measured));
    }
    (shown.map(|r| r.response), open, toggle)
}

/// The hairline from `panel` to `sight`, all in points: #40's leader and a dot to an anchor
/// in view, dashed with the dot hollow when it is `hidden`; to the window's edge with an
/// arrowhead when the anchor is out of view.
fn hairline(panel: Rect, sight: Sight, hidden: bool, color: egui::Color32) -> Vec<egui::Shape> {
    let stroke = egui::Stroke::new(LEADER_WIDTH, color);
    let pos = |v: Vec2| egui::pos2(v.x, v.y);
    let at = sight.point();
    let path = place::leader(at, place::landing(panel, at, LAND_PT)).map(pos);
    match sight {
        Sight::In(_) if hidden => {
            let mut shapes = egui::Shape::dashed_line(&path, stroke, DASH_PT, DASH_GAP_PT);
            shapes.push(egui::Shape::circle_stroke(pos(at), DOT_RADIUS, stroke));
            shapes
        }
        Sight::In(_) => vec![
            egui::Shape::line(path.to_vec(), stroke),
            egui::Shape::circle_filled(pos(at), DOT_RADIUS, color),
        ],
        Sight::Out { toward, .. } => {
            let side = toward.perp() * ARROW_PT * 0.45;
            let base = at - toward * ARROW_PT;
            vec![
                egui::Shape::line(path.to_vec(), stroke),
                egui::Shape::convex_polygon(
                    vec![pos(at), pos(base + side), pos(base - side)],
                    color,
                    egui::Stroke::NONE,
                ),
            ]
        }
    }
}

#[cfg(test)]
mod tests;

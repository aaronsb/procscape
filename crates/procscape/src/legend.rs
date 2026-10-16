//! The legend (SPEC §6, §9, §15): category swatches, the memory role colors and marks, the
//! bus kinds, the terminals (ADR-303), the strata (ADR-308), the machine's cores and core lines
//! (ADR-305 §8), the storage stratum's objects and links (ADR-305 §10) and the firmware on
//! bedrock (ADR-305 §11), in a small translucent panel at the bottom left.
//!
//! Off-host connections rise as beams (ADR-304 decision 6, which replaces ADR-303's edge
//! gateway): the Terminals group's last row shows a beam's icon and counts them across the
//! landscape, as each beam's collar counts its process's.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use procscape_protocol::classify::Role;

use crate::{
    buses,
    cards::Mark,
    category, cores,
    faceted::Pattern,
    palette,
    routes::Kind,
    terminals::{CLOUD_GREY, Class, OffHost},
};

/// Draws the legend every frame.
pub struct LegendPlugin;

impl Plugin for LegendPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(EguiPrimaryContextPass, show);
    }
}

/// One repeat of a pattern in a swatch or bar, in points.
const PATTERN_PERIOD: f32 = 4.0;

fn color32([r, g, b]: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}

/// The neutral a marked swatch shows its pattern on, since a mark can fall on any role.
pub(crate) const MARK_GROUND: egui::Color32 = egui::Color32::from_rgb(0x3a, 0x44, 0x4e);

/// Stripes across `rect`, rising to the right when `rising`, else falling.
fn diagonals(painter: &egui::Painter, rect: egui::Rect, stroke: egui::Stroke, rising: bool) {
    let (h, mut t) = (rect.height(), -rect.height());
    while t < rect.width() {
        let (low, high) = (
            egui::pos2(rect.left() + t, rect.bottom()),
            egui::pos2(rect.left() + t + h, rect.top()),
        );
        let (a, b) = if rising {
            (low, high)
        } else {
            (
                egui::pos2(low.x, rect.top()),
                egui::pos2(high.x, rect.bottom()),
            )
        };
        painter.line_segment([a, b], stroke);
        t += PATTERN_PERIOD;
    }
}

/// Fills `rect` with `color` and draws `pattern` over it in `ink`, as the scene draws it.
fn fill(
    painter: &egui::Painter,
    rect: egui::Rect,
    color: egui::Color32,
    pattern: Pattern,
    ink: egui::Color32,
) {
    painter.rect_filled(rect, 0.0, color);
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let line = egui::Stroke::new(1.2, ink);
    match pattern {
        Pattern::Solid => {}
        Pattern::Diagonal => diagonals(&painter, rect, line, true),
        Pattern::Crosshatch => {
            let thin = egui::Stroke::new(0.8, ink);
            diagonals(&painter, rect, thin, true);
            diagonals(&painter, rect, thin, false);
        }
        Pattern::Vertical => {
            let mut x = rect.left() + PATTERN_PERIOD * 0.5;
            while x < rect.right() {
                painter.vline(x, rect.y_range(), line);
                x += PATTERN_PERIOD;
            }
        }
        Pattern::Dots => {
            let mut y = rect.top() + PATTERN_PERIOD * 0.5;
            while y < rect.bottom() {
                let mut x = rect.left() + PATTERN_PERIOD * 0.5;
                while x < rect.right() {
                    painter.circle_filled(egui::pos2(x, y), 0.9, ink);
                    x += PATTERN_PERIOD;
                }
                y += PATTERN_PERIOD;
            }
        }
    }
}

/// One row: a swatch in its color and pattern, and its name.
pub(crate) fn row(ui: &mut egui::Ui, color: egui::Color32, pattern: Pattern, name: &str) {
    inked_row(ui, color, pattern, color32(pattern.ink()), name);
}

/// One row whose pattern is drawn in `ink` rather than the pattern's own.
fn inked_row(
    ui: &mut egui::Ui,
    color: egui::Color32,
    pattern: Pattern,
    ink: egui::Color32,
    name: &str,
) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        // Plain swatches keep rounded corners; a pattern needs the square edge it is clipped to.
        let corner = if pattern == Pattern::Solid { 2.0 } else { 0.0 };
        if pattern == Pattern::Solid {
            ui.painter().rect_filled(rect, corner, color);
        } else {
            fill(ui.painter(), rect, color, pattern, ink);
        }
        // An outline keeps dark swatches, such as guard, visible on the dark panel.
        ui.painter().rect_stroke(
            rect,
            corner,
            egui::Stroke::new(1.0, egui::Color32::from_gray(90)),
            egui::StrokeKind::Inside,
        );
        ui.label(egui::RichText::new(name).size(11.0));
    });
}

/// One bus kind's row: its pattern in a lighter tone of the neutral ground, as a bus draws it.
pub(crate) fn bus_row(ui: &mut egui::Ui, kind: Kind) {
    let ground = MARK_GROUND.to_array();
    let ink = color32(buses::ink([ground[0], ground[1], ground[2]]));
    inked_row(ui, MARK_GROUND, buses::pattern(kind), ink, kind.label());
}

/// Paints a terminal class's icon in `rect` as the end-piece is seen from the default view:
/// a filled circle on a stub, a dashed square, or grey lobes.
fn terminal_icon(painter: &egui::Painter, rect: egui::Rect, class: Class) {
    let c = rect.center();
    match class {
        Class::Listening => {
            let stub = egui::Stroke::new(3.0, MARK_GROUND);
            painter.line_segment([egui::pos2(rect.left(), c.y), c], stub);
            painter.circle_filled(egui::pos2(c.x + 1.0, c.y), 4.0, BALL_ICON);
        }
        Class::Unpaired => {
            let ground = MARK_GROUND.to_array();
            let ink = color32(buses::ink([ground[0], ground[1], ground[2]]));
            let square = rect.shrink(1.0);
            let corners = [
                square.left_top(),
                square.right_top(),
                square.right_bottom(),
                square.left_bottom(),
                square.left_top(),
            ];
            for side in corners.windows(2) {
                painter.extend(egui::Shape::dashed_line(
                    side,
                    egui::Stroke::new(1.4, ink),
                    3.0,
                    2.0,
                ));
            }
        }
        Class::Unplaced => {
            let [r, g, b] = CLOUD_GREY;
            let lobe = egui::Color32::from_rgba_unmultiplied(r, g, b, 170);
            painter.circle_filled(egui::pos2(c.x - 2.0, c.y + 1.0), 3.2, lobe);
            painter.circle_filled(egui::pos2(c.x + 2.2, c.y + 0.5), 3.4, lobe);
            painter.circle_filled(egui::pos2(c.x, c.y - 1.5), 3.0, lobe);
        }
    }
}

/// The listening ball's icon fill: a light neutral, as a lit ball reads on the panel.
const BALL_ICON: egui::Color32 = egui::Color32::from_rgb(0xc8, 0xd0, 0xd8);

/// One terminal class's row: its icon and its name.
pub(crate) fn terminal_row(ui: &mut egui::Ui, class: Class) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        terminal_icon(ui.painter(), rect, class);
        ui.label(egui::RichText::new(class.label()).size(11.0));
    });
}

/// Paints a beam's icon in `rect` as it is seen from the default view: an upright band in the
/// network kind's dots, through a steel collar near its top.
fn beam_icon(painter: &egui::Painter, rect: egui::Rect) {
    let ground = MARK_GROUND.to_array();
    let ink = color32(buses::ink([ground[0], ground[1], ground[2]]));
    let band = egui::Rect::from_center_size(rect.center(), egui::vec2(4.0, rect.height()));
    fill(painter, band, MARK_GROUND, buses::pattern(Kind::Inet), ink);
    let [r, g, b, _] = palette::STEEL.to_srgba().to_u8_array();
    let collar = egui::Rect::from_min_size(
        rect.left_top() + egui::vec2(0.0, 1.5),
        egui::vec2(rect.width(), 2.5),
    );
    painter.rect_filled(collar, 0.0, color32([r, g, b]));
}

/// The off-host row: a beam's icon, since off-host connections rise as beams.
pub(crate) fn off_host_row(ui: &mut egui::Ui, name: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        beam_icon(ui.painter(), rect);
        ui.label(egui::RichText::new(name).size(11.0));
    });
}

/// The off-host row's text in the legend: the landscape's count; the details panel gives
/// each process's.
fn off_host_text(off: OffHost) -> String {
    format!("off host ×{}", off.connections)
}

/// The Machine rows (ADR-305 §8): a core's pyramid in steel, a dim one beside a bright one as
/// load brightens it, and a core line as a hairline falling to an apex.
pub(crate) fn machine_rows(ui: &mut egui::Ui) {
    ui.label(egui::RichText::new("Machine").strong().size(11.0));
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        let painter = ui.painter();
        for (x, busy) in [(0.0, 10), (5.0, 90)] {
            let base = rect.left_bottom() + egui::vec2(x, 0.0);
            let points = vec![
                base,
                base + egui::vec2(5.0, 0.0),
                base + egui::vec2(2.5, -rect.height()),
            ];
            painter.add(egui::Shape::convex_polygon(
                points,
                color32(cores::busy_rgb(busy)),
                egui::Stroke::NONE,
            ));
        }
        ui.label(egui::RichText::new("core: brighter when busy").size(11.0));
    });
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        let [r, g, b, _] = palette::STEEL.to_srgba().to_u8_array();
        ui.painter().line_segment(
            [rect.left_top(), rect.right_bottom()],
            egui::Stroke::new(1.5, color32([r, g, b])),
        );
        ui.label(egui::RichText::new("core line: CPU it last ran on").size(11.0));
    });
}

/// Paints a piece of firmware's icon in `rect`: a tablet seen edge on, a flat steel bar, or
/// the TPM's cube, a steel square.
fn firmware_icon(painter: &egui::Painter, rect: egui::Rect, tpm: bool) {
    let [r, g, b, _] = palette::STEEL.to_srgba().to_u8_array();
    let shape = if tpm {
        rect
    } else {
        egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), 3.0))
    };
    painter.rect_filled(shape, 0.0, color32([r, g, b]));
}

/// The Firmware group's rows: a tablet and the TPM's cube.
fn firmware_rows(ui: &mut egui::Ui) {
    ui.label(egui::RichText::new("Firmware").strong().size(11.0));
    for (tpm, name) in [(false, "firmware tablet"), (true, "TPM")] {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            firmware_icon(ui.painter(), rect, tpm);
            ui.label(egui::RichText::new(name).size(11.0));
        });
    }
}

/// One row showing a bus's direction marks as `ArchiMate` draws them (ADR-302): a filled
/// arrowhead pointing right, or two pointing apart.
fn arrow_row(ui: &mut egui::Ui, two_way: bool, name: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, MARK_GROUND);
        let ink = egui::Color32::from_gray(0xe8);
        let (c, h) = (rect.center(), rect.height() * 0.32);
        // A filled arrowhead with its tip at `tip` and its base at `base`, along x.
        let head = |tip: f32, base: f32| {
            let points = vec![
                egui::pos2(c.x + tip, c.y),
                egui::pos2(c.x + base, c.y - h),
                egui::pos2(c.x + base, c.y + h),
            ];
            painter.add(egui::Shape::convex_polygon(points, ink, egui::Stroke::NONE));
        };
        if two_way {
            head(4.5, 1.0);
            head(-4.5, -1.0);
        } else {
            head(3.0, -3.0);
        }
        ui.label(egui::RichText::new(name).size(11.0));
    });
}

/// A plate's swatch: its used share solid, the rest faint, as the scene draws a filesystem.
fn plate_row(ui: &mut egui::Ui, [r, g, b]: [u8; 3], pattern: Pattern, dashed: bool, name: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        let painter = ui.painter();
        let faint = egui::Color32::from_rgba_unmultiplied(r, g, b, 70);
        painter.rect_filled(rect, 0.0, faint);
        let used = egui::Rect::from_min_max(rect.min, egui::pos2(rect.left() + 6.0, rect.bottom()));
        if dashed {
            let corners = [
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
                rect.left_top(),
            ];
            for side in corners.windows(2) {
                painter.extend(egui::Shape::dashed_line(
                    side,
                    egui::Stroke::new(1.2, color32([r, g, b])),
                    2.5,
                    1.5,
                ));
            }
        } else {
            fill(
                painter,
                used,
                color32([r, g, b]),
                pattern,
                color32(pattern.ink()),
            );
        }
        ui.label(egui::RichText::new(name).size(11.0));
    });
}

/// A link's swatch: a short diagonal hairline in a process's colour, faint for a mapped
/// file's.
fn link_row(ui: &mut egui::Ui, alpha: u8, name: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        let [r, g, b, _] = palette::CATEGORIES[10].to_srgba().to_u8_array();
        ui.painter().line_segment(
            [rect.left_top(), rect.right_bottom()],
            egui::Stroke::new(1.5, egui::Color32::from_rgba_unmultiplied(r, g, b, alpha)),
        );
        ui.label(egui::RichText::new(name).size(11.0));
    });
}

/// The storage stratum's rows (ADR-305 §10).
fn storage_rows(ui: &mut egui::Ui) {
    use crate::storage::layout::{disk_color, holder_color, plate_color, swap_color};
    use procscape_protocol::FsKind;
    ui.label(egui::RichText::new("Storage").strong().size(11.0));
    row(
        ui,
        color32(disk_color()),
        Pattern::Solid,
        "disk or partition",
    );
    row(
        ui,
        color32(holder_color()),
        Pattern::Solid,
        "holder (LUKS, LVM, md)",
    );
    plate_row(
        ui,
        plate_color(FsKind::Local),
        Pattern::Solid,
        false,
        "filesystem: used solid",
    );
    plate_row(
        ui,
        plate_color(FsKind::Memory),
        Pattern::Solid,
        false,
        "in memory (tmpfs)",
    );
    plate_row(
        ui,
        plate_color(FsKind::Network),
        Pattern::Solid,
        true,
        "network: not measured",
    );
    plate_row(
        ui,
        plate_color(FsKind::Fuse),
        Pattern::Dots,
        false,
        "FUSE: behind a process",
    );
    plate_row(ui, swap_color(), Pattern::Solid, false, "swap");
    let [r, g, b, _] = palette::CATEGORIES[1].to_srgba().to_u8_array();
    row(
        ui,
        egui::Color32::from_rgba_unmultiplied(r, g, b, 160),
        Pattern::Solid,
        "disk I/O glow",
    );
    link_row(ui, 255, "file link, with its count");
    link_row(ui, 115, "mapped-file link");
}

/// Draws the legend, its off-host row written again only when the count changes.
fn show(
    mut contexts: EguiContexts,
    off_host: Res<OffHost>,
    mut off_host_row: Local<String>,
) -> Result {
    if off_host.is_changed() {
        *off_host_row = off_host_text(*off_host);
    }
    legend(contexts.ctx_mut()?, &off_host_row);
    Ok(())
}

fn legend(ctx: &egui::Context, off_host: &str) {
    egui::Area::new(egui::Id::new("legend"))
        .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(12.0, -12.0))
        // Interactable, so egui reports the pointer over it and a click there selects nothing.
        .interactable(true)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgba_unmultiplied(3, 9, 14, 200))
                .stroke(egui::Stroke::new(
                    1.0,
                    egui::Color32::from_rgb(0x1c, 0x3c, 0x4c),
                ))
                .corner_radius(4.0)
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Processes").strong().size(11.0));
                            for (color, name) in palette::CATEGORIES.iter().zip(category::NAMES) {
                                let [r, g, b, _] = color.to_srgba().to_u8_array();
                                row(ui, color32([r, g, b]), Pattern::Solid, name);
                            }
                            ui.add_space(4.0);
                            crate::strata::legend_rows(ui);
                            ui.add_space(4.0);
                            machine_rows(ui);
                            firmware_rows(ui);
                        });
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Memory").strong().size(11.0));
                            for role in Role::ALL {
                                row(ui, color32(role.rgb()), Pattern::Solid, role.label());
                            }
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new("Marked").strong().size(11.0));
                            for mark in Mark::ALL {
                                let pattern = palette::mark_pattern(mark);
                                row(ui, MARK_GROUND, pattern, mark.label());
                            }
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new("Buses").strong().size(11.0));
                            for kind in Kind::ALL {
                                bus_row(ui, kind);
                            }
                            arrow_row(ui, false, "pipe: one way");
                            arrow_row(ui, true, "socket: both ways");
                            let ground = MARK_GROUND.to_array();
                            let ink = color32(buses::ink([ground[0], ground[1], ground[2]]));
                            inked_row(ui, MARK_GROUND, Pattern::Dots, ink, "inferred: no marks");
                            ui.add_space(4.0);
                            ui.label(egui::RichText::new("Terminals").strong().size(11.0));
                            for class in Class::ALL {
                                terminal_row(ui, class);
                            }
                            off_host_row(ui, off_host);
                        });
                        ui.add_space(12.0);
                        ui.vertical(storage_rows);
                    });
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether egui reports the pointer at `at` as over egui after a pass with the legend,
    /// run the way `bevy_egui` runs the primary context's pass.
    fn over_egui(at: egui::Pos2) -> bool {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0));
        let pass = |events| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            // No renderer takes the font atlas; drop it as handled.
            ctx.run_ui(input, |ui| legend(ui.ctx(), "off host ×0"))
                .textures_delta
                .clear();
        };
        pass(Vec::new());
        pass(vec![egui::Event::PointerMoved(at)]);
        ctx.is_pointer_over_egui()
    }

    #[test]
    fn should_count_off_host_connections_in_the_legend() {
        let off = OffHost { connections: 37 };
        assert_eq!(off_host_text(off), "off host ×37");
    }

    #[test]
    fn should_report_the_pointer_over_the_legend_and_not_over_the_scene() {
        assert!(
            over_egui(egui::pos2(30.0, 870.0)),
            "a click on the legend must not reach the scene"
        );
        assert!(!over_egui(egui::pos2(800.0, 450.0)));
    }
}

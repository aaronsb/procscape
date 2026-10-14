//! The legend (SPEC §6, §15): category swatches and the memory role colors, in a small
//! translucent panel at the bottom left.

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use procscape_protocol::classify::Role;

use crate::{category, palette};

/// Draws the legend every frame.
pub struct LegendPlugin;

impl Plugin for LegendPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(EguiPrimaryContextPass, show);
    }
}

fn color32([r, g, b]: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}

/// One row: a swatch and its name.
fn row(ui: &mut egui::Ui, color: egui::Color32, name: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        // An outline keeps dark swatches, such as guard, visible on the dark panel.
        ui.painter().rect(
            rect,
            2.0,
            color,
            egui::Stroke::new(1.0, egui::Color32::from_gray(90)),
            egui::StrokeKind::Inside,
        );
        ui.label(egui::RichText::new(name).size(11.0));
    });
}

fn show(mut contexts: EguiContexts) -> Result {
    let ctx = contexts.ctx_mut()?;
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
                                row(ui, color32([r, g, b]), name);
                            }
                        });
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Memory").strong().size(11.0));
                            for role in Role::ALL {
                                row(ui, color32(role.rgb()), role.label());
                            }
                        });
                    });
                });
        });
    Ok(())
}

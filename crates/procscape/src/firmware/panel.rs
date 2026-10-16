//! A piece of firmware's inspector panel (ADR-307, ADR-311): what the collector read of it at
//! its start, row by row, and what was not read.

use bevy_egui::egui;
use procscape_protocol::{Efi, Firmware};

use super::Piece;
use crate::details::PANEL_WIDTH;

/// The panel's title.
#[must_use]
pub fn title(piece: Piece) -> String {
    match piece {
        Piece::Microcode => "microcode · bedrock".to_owned(),
        Piece::Disk(_) => format!("{} firmware · bedrock", piece.name()),
        Piece::Gpu(_) => format!("{} VBIOS · bedrock", piece.name()),
        Piece::System => "system firmware · bedrock".to_owned(),
        Piece::Efi => "EFI variables · bedrock".to_owned(),
        Piece::Tpm => "TPM · bedrock".to_owned(),
    }
}

/// The panel's rows, label and value, and the note at its foot.
#[must_use]
pub fn rows(piece: Piece, firmware: &Firmware) -> (Vec<(&'static str, String)>, &'static str) {
    let mut rows = Vec::new();
    let note = match piece {
        Piece::Microcode => {
            for (i, revision) in firmware.microcode.iter().enumerate() {
                rows.push((if i == 0 { "Revision" } else { "Also" }, revision.clone()));
            }
            rows.push(("Beneath", "the cores (not drawn yet)".to_owned()));
            "From /proc/cpuinfo, read once at the collector's start."
        }
        Piece::Disk(_) => {
            let name = piece.name();
            device_rows(&mut rows, firmware.disks.iter(), &name);
            rows.push(("Beneath", format!("{name}'s disk (not drawn yet)")));
            "From /sys/class/nvme/*/firmware_rev, read once at the collector's start. The \
             controller's serial is not read."
        }
        Piece::Gpu(_) => {
            let name = piece.name();
            device_rows(&mut rows, firmware.gpus.iter(), &name);
            rows.push(("Beneath", format!("{name}'s device node (not drawn yet)")));
            "From /sys/class/drm/*/device/vbios_version, read once at the collector's start."
        }
        Piece::System => {
            if let Some(s) = &firmware.system {
                for (label, value) in [
                    ("Vendor", &s.vendor),
                    ("Version", &s.version),
                    ("Date", &s.date),
                    ("Board", &s.board),
                ] {
                    let shown = if value.is_empty() {
                        "not given".to_owned()
                    } else {
                        value.clone()
                    };
                    rows.push((label, shown));
                }
            }
            "From the DMI table in /sys/class/dmi/id, read once at the collector's start. Serial \
             numbers and the UUID are root's and are not read."
        }
        Piece::Efi => {
            let count = match firmware.efi {
                Efi::Variables(n) => n.to_string(),
                Efi::Unlisted => "not listed: efivarfs is not mounted".to_owned(),
                Efi::Absent => "none: not booted through EFI".to_owned(),
            };
            rows.push(("Variables", count));
            "A listing of /sys/firmware/efi/efivars, read once at the collector's start; no \
             variable's contents are read."
        }
        Piece::Tpm => {
            let version = firmware
                .tpm
                .map_or_else(|| "none".to_owned(), |v| v.to_string());
            rows.push(("Version", version));
            "From /sys/class/tpm/tpm0/tpm_version_major, read once at the collector's start. Its \
             PCRs are not read."
        }
    };
    (rows, note)
}

/// The rows of the device `name` among `devices`: its firmware revision.
fn device_rows<'a>(
    rows: &mut Vec<(&'static str, String)>,
    mut devices: impl Iterator<Item = &'a procscape_protocol::DeviceFirmware>,
    name: &str,
) {
    if let Some(d) = devices.find(|d| d.name == name) {
        rows.push(("Device", d.name.clone()));
        rows.push(("Revision", d.version.clone()));
    }
}

/// Draws the panel's contents for `piece`, or says the firmware is gone when it is.
pub fn contents(ui: &mut egui::Ui, piece: Piece, firmware: Option<&Firmware>) {
    ui.set_width(PANEL_WIDTH);
    let Some(firmware) = firmware else {
        ui.weak("No firmware read yet.");
        return;
    };
    let (rows, note) = rows(piece, firmware);
    egui::Grid::new("firmware").num_columns(2).show(ui, |ui| {
        for (label, value) in rows {
            ui.weak(label);
            ui.label(value);
            ui.end_row();
        }
    });
    ui.add_space(6.0);
    ui.add(egui::Label::new(egui::RichText::new(note).small().weak()).wrap());
}

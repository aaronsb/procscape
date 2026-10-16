//! What the host's firmware says about itself, read once at the collector's start (ADR-305
//! §11): the system firmware's identity, how many EFI variables there are, the TPM's version,
//! and the firmware revision of the CPUs, GPUs and NVMe controllers.
//!
//! Every value comes from a world-readable `/sys` attribute or `/proc/cpuinfo`, so it travels
//! in every mode, `--conceal` included: any process of the user could read it. No serial
//! number, UUID, asset tag or variable's contents is read or sent; the EFI variables travel as
//! a count of their names.

use serde::{Deserialize, Serialize};

/// The longest text sent for any one value, in bytes; a longer one is cut at a character
/// boundary. Firmware strings are short; this bounds a firmware that says otherwise.
pub const MAX_TEXT: usize = 96;
/// The most devices of one kind sent, and the most distinct microcode revisions.
pub const MAX_DEVICES: usize = 16;

/// The host's firmware as the collector read it at its start.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Firmware {
    /// The system firmware's identity (DMI), when the host has a DMI table.
    pub system: Option<SystemFirmware>,
    /// The EFI variables.
    pub efi: Efi,
    /// The TPM's major version (1 or 2), when the host has a TPM.
    pub tpm: Option<u8>,
    /// The CPUs' microcode revisions as `/proc/cpuinfo` gives them, distinct, in the order
    /// first met: one on almost any host; none where the kernel reports none.
    pub microcode: Vec<String>,
    /// Each GPU's video BIOS, by DRM card, in card order.
    pub gpus: Vec<DeviceFirmware>,
    /// Each NVMe controller's firmware, by controller, in controller order.
    pub disks: Vec<DeviceFirmware>,
}

impl Firmware {
    /// Whether nothing was read: no DMI table, no EFI, no TPM and no device firmware.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.system.is_none()
            && self.efi == Efi::Absent
            && self.tpm.is_none()
            && self.microcode.is_empty()
            && self.gpus.is_empty()
            && self.disks.is_empty()
    }
}

/// The system firmware's identity from `/sys/class/dmi/id`. A field the table leaves empty, or
/// that could not be read, is empty.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SystemFirmware {
    /// `bios_vendor`.
    pub vendor: String,
    /// `bios_version`.
    pub version: String,
    /// `bios_date`, as the table writes it (usually `MM/DD/YYYY`).
    pub date: String,
    /// `board_name`: the board's model, not its serial.
    pub board: String,
}

/// The EFI variables (NVRAM).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Efi {
    /// The host did not boot through EFI (`/sys/firmware/efi` is absent).
    #[default]
    Absent,
    /// It booted through EFI, but `efivarfs` could not be listed (not mounted, or refused).
    Unlisted,
    /// This many variables are listed in `/sys/firmware/efi/efivars`.
    Variables(u32),
}

/// One device's firmware revision.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct DeviceFirmware {
    /// The device's kernel name: `card1` for a GPU, `nvme0` for an NVMe controller.
    pub name: String,
    /// Its firmware revision as the driver reports it.
    pub version: String,
}

/// Whether `c` is an invisible format character: a zero-width space, joiner or mark, a
/// bidirectional embedding, override or isolate, a word joiner or invisible operator, or a
/// byte-order mark. Each changes how a label reads without being seen.
fn is_format(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}')
}

/// `text` made fit to send: control and invisible format characters dropped, surrounding
/// blanks trimmed, and cut to at most [`MAX_TEXT`] bytes at a character boundary.
#[must_use]
pub fn clean(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|&c| !c.is_control() && !is_format(c))
        .collect();
    let trimmed = kept.trim();
    let mut end = trimmed.len().min(MAX_TEXT);
    while !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    trimmed[..end].trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_drop_control_characters_trim_and_bound_text() {
        assert_eq!(clean("  2.A91\n"), "2.A91");
        assert_eq!(clean("a\u{1b}[31mb\t"), "a[31mb");
        assert_eq!(
            clean("2.\u{202E}A91\u{200B}\u{2066}x\u{2069}\u{FEFF}"),
            "2.A91x"
        );
        let long = "é".repeat(MAX_TEXT);
        let cut = clean(&long);
        assert!(cut.len() <= MAX_TEXT && cut.chars().all(|c| c == 'é'));
        assert_eq!(cut.len(), MAX_TEXT);
        assert_eq!(
            clean(&format!("{}é", "a".repeat(MAX_TEXT - 1))).len(),
            MAX_TEXT - 1
        );
    }

    #[test]
    fn should_call_a_host_with_nothing_read_empty() {
        assert!(Firmware::default().is_empty());
        let tpm = Firmware {
            tpm: Some(2),
            ..Firmware::default()
        };
        assert!(!tpm.is_empty());
    }
}

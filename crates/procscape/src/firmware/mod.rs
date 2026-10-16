//! Firmware on bedrock (ADR-305 §11, ADR-304's lowest stratum): data that outlives the disks,
//! drawn as steel tablets lying on bedrock's level.
//!
//! The collector reads the firmware once at its start and sends it in every snapshot
//! ([`procscape_protocol::Firmware`]). Each piece it read is one object:
//!
//! - **system firmware:** a tablet 4.8 square, labelled with the firmware's vendor, version
//!   and date;
//! - **EFI variables:** a tablet 2.4 square stepping with the variable count by ADR-303's
//!   doubling rule, up to 4.8; a host that booted through EFI but whose `efivarfs` could not be
//!   listed gets the tablet at its first step, labelled so;
//! - **TPM:** a cube 1.2 across, labelled with its major version;
//! - **device firmware:** a tablet 2.4 square for the CPUs' microcode, for each GPU's video
//!   BIOS and for each NVMe controller's firmware.
//!
//! A host without a DMI table, EFI, a TPM or any of the devices draws nothing for it.
//!
//! **Placement.** ADR-304 decision 4 puts a device's firmware directly beneath its device. No
//! device a tablet belongs beneath (the cores, a GPU's node, a disk's slab) is drawn yet, so
//! every tablet stands in one row along x, centred on the floor's centre, in a stable order:
//! microcode, the NVMe controllers, the GPUs, then the system firmware, the EFI variables and
//! the TPM. [`Piece::beneath`] names the device each belongs beneath, the hook a later family
//! uses to give it its column.
//!
//! Every tablet and the cube share the faceted box mesh and the opaque faceted material, each
//! tagged steel (the selected one in the selection's colour), so they draw in the batch the
//! towers' boxes draw in. They are spawned once for each firmware the feed sends and moved in
//! place when the floor's extent changes; nothing here changes while the collector runs.

use bevy::{light::NotShadowCaster, mesh::MeshTag, prelude::*};
use procscape_layout::Stratum;
use procscape_protocol::{Efi, Firmware};

use crate::{
    faceted::{self, Faceted},
    palette,
    scene::FloorBounds,
    terminals::scale,
    towers::FeedApplied,
};

pub mod panel;

/// The side of the system firmware's tablet.
pub const SYSTEM_SIDE: f32 = 4.8;
/// The side of a device's firmware tablet, and of the EFI variables' at its first step.
pub const DEVICE_SIDE: f32 = 2.4;
/// A tablet's thickness.
pub const THICKNESS: f32 = 0.3;
/// The TPM cube's side.
pub const TPM_SIDE: f32 = 1.2;
/// The space between neighbours in the row: half a grid cell, so their labels clear each
/// other from the default view.
pub const GAP: f32 = 2.4;
/// How far above bedrock's level a tablet's underside lies, so it never fights its plate for
/// depth seen from below.
const LIFT: f32 = 0.02;

/// One piece of firmware: what a tablet, or the cube, stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Piece {
    /// The CPUs' microcode.
    Microcode,
    /// An NVMe controller's firmware, by controller number (`nvme0` is 0).
    Disk(u32),
    /// A GPU's video BIOS, by DRM card number (`card1` is 1).
    Gpu(u32),
    /// The system firmware's identity.
    System,
    /// The EFI variables.
    Efi,
    /// The TPM.
    Tpm,
}

/// A device that a piece of firmware belongs beneath (ADR-304 decision 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(dead_code)] // the hook a family drawing the devices takes up
pub enum Device {
    /// The cores, in the machine stratum.
    Cores,
    /// A GPU's device node, by DRM card number (`/dev/dri/card<N>`).
    GpuNode(u32),
    /// A disk's slab in storage, by NVMe controller number (its namespaces are
    /// `nvme<N>n<M>`).
    DiskSlab(u32),
}

impl Piece {
    /// The device it belongs beneath, or `None` for the system's own firmware, which stands
    /// beneath nothing.
    #[must_use]
    #[allow(dead_code)] // the hook a family drawing the devices takes up
    pub fn beneath(self) -> Option<Device> {
        match self {
            Self::Microcode => Some(Device::Cores),
            Self::Gpu(card) => Some(Device::GpuNode(card)),
            Self::Disk(controller) => Some(Device::DiskSlab(controller)),
            Self::System | Self::Efi | Self::Tpm => None,
        }
    }

    /// Its short name, as the dev socket's `select firmware` takes it: `microcode`, `system`,
    /// `efi`, `tpm`, or the device's kernel name (`card1`, `nvme0`).
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Microcode => "microcode".to_owned(),
            Self::Disk(n) => format!("{DISK_PREFIX}{n}"),
            Self::Gpu(n) => format!("{GPU_PREFIX}{n}"),
            Self::System => "system".to_owned(),
            Self::Efi => "efi".to_owned(),
            Self::Tpm => "tpm".to_owned(),
        }
    }

    /// The piece named `name`, as [`Piece::name`] gives it.
    #[must_use]
    #[cfg_attr(not(any(feature = "dev", test)), allow(dead_code))] // the dev socket names a piece
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "microcode" => Some(Self::Microcode),
            "system" => Some(Self::System),
            "efi" => Some(Self::Efi),
            "tpm" => Some(Self::Tpm),
            _ => device_number(name, DISK_PREFIX)
                .map(Self::Disk)
                .or_else(|| device_number(name, GPU_PREFIX).map(Self::Gpu)),
        }
    }
}

/// The kernel's name for an NVMe controller, before its number.
const DISK_PREFIX: &str = "nvme";
/// The kernel's name for a DRM card, before its number.
const GPU_PREFIX: &str = "card";

/// The number in a device's kernel name, `card1` or `nvme0`, past `prefix`.
fn device_number(name: &str, prefix: &str) -> Option<u32> {
    name.strip_prefix(prefix)?.parse().ok()
}

/// A piece of firmware as drawn: what it is, its label, and its box.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnPiece {
    /// What it stands for.
    pub piece: Piece,
    /// Its label.
    pub text: String,
    /// The centre of its underside.
    pub at: Vec3,
    /// Its size along x, y and z.
    pub size: Vec3,
}

impl DrawnPiece {
    /// Its box, from its lowest corner to its highest.
    #[must_use]
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let half = Vec3::new(self.size.x, 0.0, self.size.z) * 0.5;
        (self.at - half, self.at + half + Vec3::Y * self.size.y)
    }

    /// The centre of its top: where its label and its inspector's hairline stand.
    #[must_use]
    pub fn top(&self) -> Vec3 {
        self.at + Vec3::Y * self.size.y
    }

    /// The transform of the unit box drawing it.
    fn transform(&self) -> Transform {
        Transform::from_translation(self.at + Vec3::Y * self.size.y * 0.5).with_scale(self.size)
    }
}

/// The firmware as the feed last sent it; `None` until a snapshot or the demo sends one.
#[derive(Resource, Default, Debug, PartialEq)]
pub struct FirmwareInfo(pub Option<Firmware>);

/// Every piece of firmware as drawn, in row order.
#[derive(Resource, Default, Debug)]
pub struct DrawnFirmware(pub Vec<DrawnPiece>);

impl DrawnFirmware {
    /// The drawn piece `piece`, if it is drawn.
    #[must_use]
    pub fn find(&self, piece: Piece) -> Option<&DrawnPiece> {
        self.0.iter().find(|d| d.piece == piece)
    }
}

/// The selected piece of firmware, in a panel slot of its own: an object independent of the
/// process selection (ADR-311).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectedFirmware(pub Option<Piece>);

/// Marks the box drawing the piece at this index of [`DrawnFirmware`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct FirmwarePart(usize);

/// Draws the firmware on bedrock and keeps it under the floor's centre.
pub struct FirmwarePlugin;

impl Plugin for FirmwarePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FirmwareInfo>()
            .init_resource::<DrawnFirmware>()
            .init_resource::<SelectedFirmware>()
            .add_systems(Update, follow.after(FeedApplied));
    }
}

/// The label of the system firmware: its vendor, version and date, whichever the table gave.
fn system_text(vendor: &str, version: &str, date: &str) -> String {
    let name = [vendor, version]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    match (name.is_empty(), date.is_empty()) {
        (true, true) => "system firmware".to_owned(),
        (true, false) => format!("system firmware · {date}"),
        (false, true) => name,
        (false, false) => format!("{name} · {date}"),
    }
}

/// Each piece `firmware` holds, in row order, with its label and size.
#[must_use]
pub fn pieces(firmware: &Firmware) -> Vec<(Piece, String, Vec3)> {
    let tablet = |side: f32| Vec3::new(side, THICKNESS, side);
    let mut out = Vec::new();
    if let Some(first) = firmware.microcode.first() {
        let more = firmware.microcode.len() - 1;
        let text = if more == 0 {
            format!("microcode {first}")
        } else {
            format!("microcode {first} +{more}")
        };
        out.push((Piece::Microcode, text, tablet(DEVICE_SIDE)));
    }
    for d in &firmware.disks {
        if let Some(n) = device_number(&d.name, DISK_PREFIX) {
            let text = format!("{} firmware {}", d.name, d.version);
            out.push((Piece::Disk(n), text, tablet(DEVICE_SIDE)));
        }
    }
    for d in &firmware.gpus {
        if let Some(n) = device_number(&d.name, GPU_PREFIX) {
            let text = format!("{} VBIOS {}", d.name, d.version);
            out.push((Piece::Gpu(n), text, tablet(DEVICE_SIDE)));
        }
    }
    if let Some(s) = &firmware.system {
        let text = system_text(&s.vendor, &s.version, &s.date);
        out.push((Piece::System, text, tablet(SYSTEM_SIDE)));
    }
    match firmware.efi {
        Efi::Absent => {}
        Efi::Unlisted => out.push((
            Piece::Efi,
            "EFI variables · not listed".to_owned(),
            tablet(DEVICE_SIDE),
        )),
        Efi::Variables(n) => out.push((
            Piece::Efi,
            format!("EFI variables ×{n}"),
            tablet(DEVICE_SIDE * scale(n)),
        )),
    }
    if let Some(version) = firmware.tpm {
        out.push((Piece::Tpm, format!("TPM {version}"), Vec3::splat(TPM_SIDE)));
    }
    out
}

/// Lays `firmware`'s pieces in one row along x on bedrock, centred on `centre`, the floor's
/// centre in `(x, z)`.
#[must_use]
pub fn lay(firmware: &Firmware, centre: Vec2) -> Vec<DrawnPiece> {
    let pieces = pieces(firmware);
    let span = pieces.iter().map(|(_, _, size)| size.x).sum::<f32>()
        + GAP * pieces.len().saturating_sub(1) as f32;
    let y = Stratum::Bedrock.level(0) + LIFT;
    let mut x = centre.x - span * 0.5;
    pieces
        .into_iter()
        .map(|(piece, text, size)| {
            let at = Vec3::new(x + size.x * 0.5, y, centre.y);
            x += size.x + GAP;
            DrawnPiece {
                piece,
                text,
                at,
                size,
            }
        })
        .collect()
}

/// The tag of a piece's box: steel, or the selection's colour while it is selected.
fn tag(selected: bool) -> MeshTag {
    let color = if selected {
        palette::SELECTION
    } else {
        palette::STEEL
    };
    let [r, g, b, _] = color.to_srgba().to_u8_array();
    MeshTag::new(faceted::tag_value([r, g, b], 0))
}

/// Draws the firmware: spawns its boxes when the feed sends a firmware, moves them when the
/// floor's extent changes, and retags them when the selection changes. A selection whose piece
/// is no longer drawn is cleared.
#[allow(clippy::too_many_arguments)]
fn follow(
    mut commands: Commands,
    faceted: Res<Faceted>,
    info: Res<FirmwareInfo>,
    bounds: Res<FloorBounds>,
    mut drawn: ResMut<DrawnFirmware>,
    mut selected: ResMut<SelectedFirmware>,
    mut parts: Query<(Entity, &FirmwarePart, &mut Transform, &mut MeshTag)>,
) {
    let respawn = info.is_changed();
    if !respawn && !bounds.is_changed() && !selected.is_changed() {
        return;
    }
    if respawn || bounds.is_changed() {
        let centre = bounds.floor().0;
        drawn.0 = info.0.as_ref().map(|f| lay(f, centre)).unwrap_or_default();
    }
    if selected.0.is_some_and(|p| drawn.find(p).is_none()) {
        selected.0 = None;
    }
    let chosen = |piece: Piece| selected.0 == Some(piece);
    if respawn {
        for (entity, ..) in &parts {
            commands.entity(entity).despawn();
        }
        for (i, piece) in drawn.0.iter().enumerate() {
            commands.spawn((
                FirmwarePart(i),
                Mesh3d(faceted.cube.clone()),
                MeshMaterial3d(faceted.solid.clone()),
                tag(chosen(piece.piece)),
                piece.transform(),
                NotShadowCaster,
            ));
        }
        return;
    }
    for (_, part, mut transform, mut mesh_tag) in &mut parts {
        let Some(piece) = drawn.0.get(part.0) else {
            continue;
        };
        transform.set_if_neq(piece.transform());
        let wanted = tag(chosen(piece.piece));
        if *mesh_tag != wanted {
            *mesh_tag = wanted;
        }
    }
}

#[cfg(test)]
mod tests;

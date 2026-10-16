//! A disk's or a filesystem's panel (ADR-305 §10): what the collector sent of it, and for a
//! filesystem the processes holding files open on it, the reason ADR-203 sends every
//! process's counts. Built when the selection, storage or a tower's name changes; drawn by
//! the inspector beside the object.

use std::fmt::Write as _;

use bevy_egui::egui;
use procscape_protocol::{BlockDevice, Filesystem, FsKind, ProcessId, SwapKind, decode_dev};

use super::{DiskRates, Rate, StorageKey, StorageScene};
use crate::details::binary;

/// Most processes a filesystem's panel lists; the rest are counted.
pub const MAX_HOLDERS: usize = 40;

/// What a storage object's panel shows.
#[derive(Clone, Debug, PartialEq)]
pub struct StoragePanel {
    /// Its title.
    pub title: String,
    /// Label and value rows.
    pub facts: Vec<(String, String)>,
    /// A heading for the list, when it has one.
    pub list_title: Option<String>,
    /// The list's rows: partitions of a disk, processes holding files on a filesystem.
    pub list: Vec<String>,
    /// A note under the list.
    pub note: Option<String>,
}

/// A device number as `major:minor`.
fn dev_text(dev: u32) -> String {
    let (major, minor) = decode_dev(dev);
    format!("{major}:{minor}")
}

/// The name of the device or partition `dev`, or its number.
fn device_name(scene: &StorageScene, dev: u32) -> String {
    scene
        .storage
        .devices
        .iter()
        .find_map(|d| {
            if d.dev == dev {
                return Some(d.display_name().to_owned());
            }
            d.partitions
                .iter()
                .find(|p| p.dev == dev)
                .map(|p| p.name.clone())
        })
        .unwrap_or_else(|| dev_text(dev))
}

/// A rate in bytes a second.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn per_second(bytes: f64) -> String {
    format!("{}/s", binary(bytes.max(0.0) as u64))
}

/// The panel of `key`, while storage holds it; `name` gives a process's name.
#[must_use]
pub fn panel(
    scene: &StorageScene,
    rates: &DiskRates,
    key: StorageKey,
    name: impl Fn(ProcessId) -> Option<String>,
) -> Option<StoragePanel> {
    match key {
        StorageKey::Disk(dev) => {
            let disk = scene.storage.devices.iter().find(|d| d.dev == dev)?;
            Some(disk_panel(scene, disk, rates.0.get(&dev).copied()))
        }
        StorageKey::Fs(dev) => {
            let fs = scene.storage.filesystems.iter().find(|f| f.dev == dev)?;
            Some(fs_panel(scene, fs, name))
        }
    }
}

/// What lies on `dev`: its filesystems' mount points, or a swap area.
fn on_it(scene: &StorageScene, dev: u32) -> Option<String> {
    let filesystems: Vec<String> = scene
        .storage
        .filesystems
        .iter()
        .filter(|f| f.on == Some(dev) && f.kind != FsKind::Overlay)
        .map(|f| format!("{} {}", f.fstype, f.label()))
        .collect();
    if !filesystems.is_empty() {
        return Some(filesystems.join(", "));
    }
    scene
        .storage
        .swaps
        .iter()
        .any(|s| s.kind == SwapKind::Partition && s.on == Some(dev))
        .then(|| "swap".to_owned())
        .or_else(|| {
            scene
                .storage
                .devices
                .iter()
                .find(|d| d.slaves.contains(&dev))
                .map(|d| format!("under {}", d.display_name()))
        })
}

fn disk_panel(scene: &StorageScene, disk: &BlockDevice, rate: Option<Rate>) -> StoragePanel {
    let mut facts = vec![
        (
            "Device".to_owned(),
            format!("{} ({})", disk.name, dev_text(disk.dev)),
        ),
        ("Kind".to_owned(), disk.kind.label().to_owned()),
        ("Size".to_owned(), binary(disk.bytes())),
    ];
    let mut traits = Vec::new();
    if disk.removable {
        traits.push("removable");
    }
    if disk.rotational {
        traits.push("rotational");
    }
    if !traits.is_empty() {
        facts.push(("Is".to_owned(), traits.join(", ")));
    }
    if !disk.slaves.is_empty() {
        let parts: Vec<String> = disk.slaves.iter().map(|&s| device_name(scene, s)).collect();
        facts.push(("Built from".to_owned(), parts.join(", ")));
    }
    if let Some(what) = on_it(scene, disk.dev) {
        facts.push(("Holds".to_owned(), what));
    }
    match rate {
        Some(r) => {
            facts.push(("Reads".to_owned(), per_second(r.read)));
            facts.push(("Writes".to_owned(), per_second(r.write)));
            facts.push(("Busy".to_owned(), format!("{:.0}%", r.busy * 100.0)));
        }
        None if !disk.slaves.is_empty() || scene.storage.io.iter().any(|io| io.dev == disk.dev) => {
            facts.push(("I/O".to_owned(), "measuring…".to_owned()));
        }
        None => {}
    }
    let list: Vec<String> = disk
        .partitions
        .iter()
        .map(|p| {
            let holds = on_it(scene, p.dev).map_or_else(String::new, |w| format!(" · {w}"));
            format!(
                "{} · {}{holds}",
                p.name,
                binary(p.sectors.saturating_mul(512))
            )
        })
        .collect();
    StoragePanel {
        title: format!("disk · {}", disk.display_name()),
        facts,
        list_title: (!list.is_empty()).then(|| "Partitions".to_owned()),
        list,
        note: None,
    }
}

/// Why a filesystem has no usage.
fn unmeasured(kind: FsKind) -> &'static str {
    match kind {
        FsKind::Local | FsKind::Memory => {
            "not measured: the walk to its mount point was refused, or it is withheld"
        }
        FsKind::Overlay => "never measured: its upper filesystem's figures stand for it",
        FsKind::Network => "never measured: statfs would wait on its server",
        FsKind::Fuse => "never measured: statfs would wait on its daemon",
    }
}

fn fs_panel(
    scene: &StorageScene,
    fs: &Filesystem,
    name: impl Fn(ProcessId) -> Option<String>,
) -> StoragePanel {
    let mut facts = vec![
        (
            "Type".to_owned(),
            format!("{} · {}", fs.fstype, fs.kind.label()),
        ),
        ("Device".to_owned(), dev_text(fs.dev)),
    ];
    let mut mounts = fs.mounts.join("\n");
    if fs.more_mounts > 0 {
        let _ = write!(mounts, "\n+{} more", fs.more_mounts);
    }
    facts.push(("Mounted at".to_owned(), mounts));
    if let Some(on) = fs.on {
        let on = match fs.kind {
            FsKind::Overlay => scene
                .storage
                .filesystems
                .iter()
                .find(|f| f.dev == on)
                .map_or_else(|| dev_text(on), |f| format!("{} (upper layer)", f.label())),
            _ => device_name(scene, on),
        };
        facts.push(("On".to_owned(), on));
    }
    match fs.usage {
        Some(u) => {
            facts.push((
                "Used".to_owned(),
                format!(
                    "{} of {} ({:.0}%)",
                    binary(u.used),
                    binary(u.size),
                    u.used_share() * 100.0
                ),
            ));
            facts.push(("Available".to_owned(), binary(u.available)));
        }
        None => facts.push(("Usage".to_owned(), unmeasured(fs.kind).to_owned())),
    }
    if fs.read_only {
        facts.push(("Mounted".to_owned(), "read-only".to_owned()));
    }
    if let Some(source) = &fs.source {
        facts.push(("Source".to_owned(), source.clone()));
    }
    if let Some(fuse) = &fs.fuse {
        let owner = fuse
            .owner
            .map_or_else(|| "unknown".to_owned(), |u| u.to_string());
        facts.push((
            "FUSE".to_owned(),
            format!("{} · for uid {owner} · served by a process", fuse.subtype),
        ));
    }
    let mut holders: Vec<(u32, ProcessId)> = scene
        .files
        .iter()
        .filter_map(|(id, links)| {
            links
                .files
                .iter()
                .find(|f| f.0 == fs.dev)
                .map(|&(_, n)| (n, *id))
        })
        .collect();
    holders.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let files: u64 = holders.iter().map(|h| u64::from(h.0)).sum();
    let processes = holders.len();
    let list = holders
        .iter()
        .take(MAX_HOLDERS)
        .map(|&(n, id)| {
            let who = name(id).unwrap_or_else(|| "?".to_owned());
            format!("{who} · {} · ×{n}", id.pid)
        })
        .collect();
    let note = Some(if processes > MAX_HOLDERS {
        format!(
            "{} more processes; {files} files in all. Counts of the processes this run could read.",
            processes - MAX_HOLDERS
        )
    } else {
        "Counts of the processes this run could read.".to_owned()
    });
    StoragePanel {
        title: format!("filesystem · {}", fs.label()),
        facts,
        list_title: Some(if processes == 0 {
            "No process holds a file open on it".to_owned()
        } else {
            format!("{processes} processes hold {files} files open")
        }),
        list,
        note,
    }
}

/// Draws the panel's body.
pub fn contents(ui: &mut egui::Ui, panel: &StoragePanel) {
    egui::Grid::new("storage-facts")
        .num_columns(2)
        .show(ui, |ui| {
            for (label, value) in &panel.facts {
                ui.weak(label);
                ui.label(value);
                ui.end_row();
            }
        });
    if let Some(title) = &panel.list_title {
        ui.add_space(6.0);
        ui.strong(title);
    }
    for row in &panel.list {
        ui.label(row);
    }
    if let Some(note) = &panel.note {
        ui.add_space(4.0);
        ui.weak(note);
    }
}

//! Data at rest (ADR-203): block devices and what they stand on, filesystems with their
//! usage, swap areas, each disk's I/O totals, and each process's open regular files counted
//! per filesystem.
//!
//! Every device number is packed as [`crate::encode_dev`] packs a region's, so a mapped
//! region's device names the filesystem holding its file. A filesystem is keyed by its
//! superblock's device, as `/proc/PID/mountinfo` prints it. No path, inode or label of a
//! file travels: only mount points and a network filesystem's source, as the kernel prints
//! them to every local user.

use serde::{Deserialize, Serialize};

use crate::ProcessId;

/// Most filesystems one process's [`FileLinks`] names; the rest count as elsewhere.
pub const MAX_FILE_LINKS: usize = 32;
/// Most mount points a [`Filesystem`] carries; [`Filesystem::more_mounts`] counts the rest.
pub const MAX_MOUNTS: usize = 3;

/// What a block device is, from its kernel name.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DiskKind {
    /// `nvme*`.
    Nvme,
    /// `sd*`: SATA, SAS and USB disks.
    Scsi,
    /// `vd*`.
    Virtio,
    /// `mmcblk*`.
    Mmc,
    /// `loop*`.
    Loop,
    /// `dm-*`: device-mapper (LUKS, LVM).
    Dm,
    /// `md*`: software RAID.
    Md,
    /// `zram*`.
    Zram,
    /// `nbd*`.
    Nbd,
    /// Anything else.
    Other,
}

impl DiskKind {
    /// The kind a kernel name says.
    #[must_use]
    pub fn of(name: &str) -> Self {
        let digit_after = |prefix: &str| {
            name.strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        };
        if digit_after("nvme") {
            Self::Nvme
        } else if digit_after("mmcblk") {
            Self::Mmc
        } else if digit_after("loop") {
            Self::Loop
        } else if digit_after("dm-") {
            Self::Dm
        } else if digit_after("md") {
            Self::Md
        } else if digit_after("zram") {
            Self::Zram
        } else if digit_after("nbd") {
            Self::Nbd
        } else if name.starts_with("sd") && name.len() > 2 {
            Self::Scsi
        } else if name.starts_with("vd") && name.len() > 2 {
            Self::Virtio
        } else {
            Self::Other
        }
    }

    /// A short name for panels and logs.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Nvme => "NVMe",
            Self::Scsi => "SCSI/SATA/USB",
            Self::Virtio => "virtio",
            Self::Mmc => "MMC",
            Self::Loop => "loop",
            Self::Dm => "device-mapper",
            Self::Md => "md RAID",
            Self::Zram => "zram",
            Self::Nbd => "network block",
            Self::Other => "other",
        }
    }
}

/// One partition of a block device.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Partition {
    /// Its device number.
    pub dev: u32,
    /// Its kernel name (`nvme0n1p2`).
    pub name: String,
    /// First sector on its device, in 512-byte sectors.
    pub start: u64,
    /// Size in 512-byte sectors.
    pub sectors: u64,
}

/// A block device from `/sys/block`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct BlockDevice {
    /// Its device number.
    pub dev: u32,
    /// Its kernel name (`nvme0n1`, `dm-0`).
    pub name: String,
    /// What it is.
    pub kind: DiskKind,
    /// Size in 512-byte sectors.
    pub sectors: u64,
    /// The kernel says it is removable.
    pub removable: bool,
    /// The kernel says it is rotational.
    pub rotational: bool,
    /// Its device-mapper name, for a `dm-*` device.
    pub dm_name: Option<String>,
    /// The devices or partitions it is built from, by device number (`slaves`).
    pub slaves: Vec<u32>,
    /// Its partitions, in start order.
    pub partitions: Vec<Partition>,
}

impl BlockDevice {
    /// Size in bytes.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.sectors.saturating_mul(512)
    }

    /// The name to show: the device-mapper name when it has one.
    #[must_use]
    pub fn display_name(&self) -> &str {
        self.dm_name.as_deref().unwrap_or(&self.name)
    }
}

/// What holds a filesystem's data, by its type (ADR-203 decision 2).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FsKind {
    /// On a block device: ext4, btrfs, xfs, vfat and the like.
    Local,
    /// In memory: tmpfs, ramfs.
    Memory,
    /// An overlay, standing on its upper layer's filesystem.
    Overlay,
    /// On a server: nfs, cifs, 9p, ceph, afs.
    Network,
    /// Served by a process through FUSE.
    Fuse,
}

impl FsKind {
    /// A short name for panels and logs.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Memory => "memory",
            Self::Overlay => "overlay",
            Self::Network => "network",
            Self::Fuse => "FUSE",
        }
    }

    /// Whether the collector measures its usage: local and memory filesystems only.
    #[must_use]
    pub fn measured(self) -> bool {
        matches!(self, Self::Local | Self::Memory)
    }
}

/// A filesystem's size and use, in bytes, from `statfs`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Usage {
    /// Total size.
    pub size: u64,
    /// Used.
    pub used: u64,
    /// Available to an unprivileged user.
    pub available: u64,
}

impl Usage {
    /// The used share of the size, 0 to 1.
    #[must_use]
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // a share for drawing
    pub fn used_share(&self) -> f32 {
        if self.size == 0 {
            0.0
        } else {
            (self.used as f64 / self.size as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// What a FUSE filesystem says of itself.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Fuse {
    /// Its subtype (`sshfs` of `fuse.sshfs`), empty for none.
    pub subtype: String,
    /// The uid it is mounted for, from `user_id=`.
    pub owner: Option<u32>,
}

/// One filesystem: one superblock, however many times it is mounted.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Filesystem {
    /// Its superblock's device number: the key, and the device of every region mapping a
    /// file on it.
    pub dev: u32,
    /// What holds its data.
    pub kind: FsKind,
    /// Its type (`btrfs`, `fuse.sshfs`).
    pub fstype: String,
    /// Up to [`MAX_MOUNTS`] mount points, as the kernel prints them, decoded.
    pub mounts: Vec<String>,
    /// Mount points left out.
    pub more_mounts: u32,
    /// Mounted read-only.
    pub read_only: bool,
    /// What it stands on: a block device or partition for a local filesystem, the
    /// filesystem of its upper layer for an overlay; `None` when nothing is known.
    pub on: Option<u32>,
    /// A network filesystem's source (`server:/export`).
    pub source: Option<String>,
    /// A FUSE filesystem's subtype and owner.
    pub fuse: Option<Fuse>,
    /// Size and use, for a local or memory filesystem the collector measured.
    pub usage: Option<Usage>,
    /// A string of it was cut at its bound.
    pub cut: bool,
}

impl Filesystem {
    /// Its first mount point, or its type when it has none to show.
    #[must_use]
    pub fn label(&self) -> &str {
        self.mounts.first().map_or(&self.fstype, String::as_str)
    }
}

/// What a swap area lies on.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SwapKind {
    /// A partition or a whole device (zram included).
    Partition,
    /// A file on a filesystem.
    File,
}

/// One swap area from `/proc/swaps`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SwapArea {
    /// What it lies on.
    pub kind: SwapKind,
    /// Size in bytes.
    pub size: u64,
    /// Used, in bytes.
    pub used: u64,
    /// Its priority.
    pub priority: i32,
    /// The device or partition it is, or the filesystem holding its file.
    pub on: Option<u32>,
}

/// One disk's running totals from `/proc/diskstats`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DiskIo {
    /// The block device.
    pub dev: u32,
    /// Sectors read since boot.
    pub sectors_read: u64,
    /// Sectors written since boot.
    pub sectors_written: u64,
    /// Milliseconds spent doing I/O since boot.
    pub io_ms: u64,
}

/// A process's open regular files counted per filesystem (ADR-203 decision 6).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct FileLinks {
    /// Filesystems by device with how many of the process's regular files are open on each,
    /// most first, at most [`MAX_FILE_LINKS`].
    pub files: Vec<(u32, u32)>,
    /// Regular files on no filesystem sent: a memfd, another mount namespace's own
    /// filesystem, a mount not read, or past [`MAX_FILE_LINKS`].
    pub elsewhere: u32,
}

impl FileLinks {
    /// Whether there is nothing to say.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.elsewhere == 0
    }

    /// Counts per filesystem from `counts`, ordered by count and then device, cut at
    /// [`MAX_FILE_LINKS`] with the rest added to `elsewhere`.
    #[must_use]
    pub fn from_counts(counts: impl IntoIterator<Item = (u32, u32)>, elsewhere: u32) -> Self {
        let mut files: Vec<(u32, u32)> = counts.into_iter().filter(|c| c.1 > 0).collect();
        files.sort_unstable_by_key(|&(dev, n)| (std::cmp::Reverse(n), dev));
        let past: u32 = files
            .iter()
            .skip(MAX_FILE_LINKS)
            .map(|c| c.1)
            .fold(0, u32::saturating_add);
        files.truncate(MAX_FILE_LINKS);
        Self {
            files,
            elsewhere: elsewhere.saturating_add(past),
        }
    }
}

/// Everything at rest, whole: in a snapshot.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Storage {
    /// Block devices, by device number.
    pub devices: Vec<BlockDevice>,
    /// Filesystems. In a snapshot, every kind but FUSE, then the user's own FUSE mounts,
    /// then other users'; a delta adds new ones last.
    pub filesystems: Vec<Filesystem>,
    /// Swap areas, as `/proc/swaps` lists them.
    pub swaps: Vec<SwapArea>,
    /// Each block device's I/O totals.
    pub io: Vec<DiskIo>,
}

/// How storage changed, in a delta (ADR-203 decision 8).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct StorageChange {
    /// Block devices added or changed, whole.
    pub devices: Vec<BlockDevice>,
    /// Block devices removed, by device number.
    pub devices_removed: Vec<u32>,
    /// Filesystems added or changed, whole.
    pub filesystems: Vec<Filesystem>,
    /// Filesystems removed, by device number.
    pub filesystems_removed: Vec<u32>,
    /// Filesystems whose usage alone changed.
    pub usage: Vec<(u32, Option<Usage>)>,
    /// Every swap area, when any changed.
    pub swaps: Option<Vec<SwapArea>>,
    /// I/O totals of each disk that moved.
    pub io: Vec<DiskIo>,
}

impl StorageChange {
    /// Whether nothing changed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The change that turns `old` into `new`, the usage of a filesystem whose other fields
    /// stand sent alone.
    #[must_use]
    pub fn between(old: &Storage, new: &Storage) -> Self {
        let mut change = Self::default();
        let old_devices: std::collections::HashMap<u32, &BlockDevice> =
            old.devices.iter().map(|d| (d.dev, d)).collect();
        change.devices = new
            .devices
            .iter()
            .filter(|d| old_devices.get(&d.dev) != Some(d))
            .cloned()
            .collect();
        let new_devices: std::collections::HashSet<u32> =
            new.devices.iter().map(|d| d.dev).collect();
        change.devices_removed = old
            .devices
            .iter()
            .map(|d| d.dev)
            .filter(|dev| !new_devices.contains(dev))
            .collect();
        let old_fs: std::collections::HashMap<u32, &Filesystem> =
            old.filesystems.iter().map(|f| (f.dev, f)).collect();
        for fs in &new.filesystems {
            match old_fs.get(&fs.dev) {
                Some(was) if *was == fs => {}
                Some(was)
                    if Filesystem {
                        usage: fs.usage,
                        ..(*was).clone()
                    } == *fs =>
                {
                    change.usage.push((fs.dev, fs.usage));
                }
                _ => change.filesystems.push(fs.clone()),
            }
        }
        let new_fs: std::collections::HashSet<u32> =
            new.filesystems.iter().map(|f| f.dev).collect();
        change.filesystems_removed = old
            .filesystems
            .iter()
            .map(|f| f.dev)
            .filter(|dev| !new_fs.contains(dev))
            .collect();
        if old.swaps != new.swaps {
            change.swaps = Some(new.swaps.clone());
        }
        let old_io: std::collections::HashMap<u32, &DiskIo> =
            old.io.iter().map(|io| (io.dev, io)).collect();
        change.io = new
            .io
            .iter()
            .filter(|io| old_io.get(&io.dev) != Some(io))
            .copied()
            .collect();
        change
    }

    /// Applies this change to `storage`. A device or filesystem changed takes its place, a
    /// new one goes last; I/O totals for a device not held are kept all the same.
    pub fn apply(self, storage: &mut Storage) {
        storage
            .devices
            .retain(|d| !self.devices_removed.contains(&d.dev));
        for device in self.devices {
            match storage.devices.iter_mut().find(|d| d.dev == device.dev) {
                Some(d) => *d = device,
                None => storage.devices.push(device),
            }
        }
        storage.devices.sort_unstable_by_key(|d| d.dev);
        storage
            .filesystems
            .retain(|f| !self.filesystems_removed.contains(&f.dev));
        for fs in self.filesystems {
            match storage.filesystems.iter_mut().find(|f| f.dev == fs.dev) {
                Some(f) => *f = fs,
                None => storage.filesystems.push(fs),
            }
        }
        for (dev, usage) in self.usage {
            if let Some(f) = storage.filesystems.iter_mut().find(|f| f.dev == dev) {
                f.usage = usage;
            }
        }
        if let Some(swaps) = self.swaps {
            storage.swaps = swaps;
        }
        storage
            .io
            .retain(|io| !self.devices_removed.contains(&io.dev));
        for io in self.io {
            match storage.io.iter_mut().find(|i| i.dev == io.dev) {
                Some(i) => *i = io,
                None => storage.io.push(io),
            }
        }
    }
}

/// Each process's [`FileLinks`] that has something to say, sorted by identity.
pub type ProcessFiles = Vec<(ProcessId, FileLinks)>;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn disk(dev: u32, name: &str) -> BlockDevice {
        BlockDevice {
            dev,
            name: name.into(),
            kind: DiskKind::of(name),
            sectors: 1 << 30,
            removable: false,
            rotational: false,
            dm_name: None,
            slaves: Vec::new(),
            partitions: vec![Partition {
                dev: dev + 1,
                name: format!("{name}p1"),
                start: 2048,
                sectors: 1 << 29,
            }],
        }
    }

    fn fs(dev: u32, at: &str, used: u64) -> Filesystem {
        Filesystem {
            dev,
            kind: FsKind::Local,
            fstype: "ext4".into(),
            mounts: vec![at.into()],
            more_mounts: 0,
            read_only: false,
            on: Some(dev),
            source: None,
            fuse: None,
            usage: Some(Usage {
                size: 100,
                used,
                available: 100 - used,
            }),
            cut: false,
        }
    }

    pub(crate) fn sample() -> Storage {
        Storage {
            devices: vec![disk(0x800, "sda"), disk(0x10300, "nvme0n1")],
            filesystems: vec![fs(0x10301, "/", 40), fs(0x801, "/home", 10)],
            swaps: vec![SwapArea {
                kind: SwapKind::Partition,
                size: 8 << 30,
                used: 1 << 20,
                priority: -2,
                on: Some(0x802),
            }],
            io: vec![DiskIo {
                dev: 0x10300,
                sectors_read: 10,
                sectors_written: 20,
                io_ms: 30,
            }],
        }
    }

    #[test]
    fn should_name_a_disks_kind_by_its_kernel_name() {
        for (name, kind) in [
            ("nvme0n1", DiskKind::Nvme),
            ("sda", DiskKind::Scsi),
            ("vdb", DiskKind::Virtio),
            ("mmcblk0", DiskKind::Mmc),
            ("loop7", DiskKind::Loop),
            ("dm-0", DiskKind::Dm),
            ("md127", DiskKind::Md),
            ("zram0", DiskKind::Zram),
            ("nbd3", DiskKind::Nbd),
            ("sr0", DiskKind::Other),
            ("nvme", DiskKind::Other),
            ("sd", DiskKind::Other),
            ("mdx", DiskKind::Other),
        ] {
            assert_eq!(DiskKind::of(name), kind, "{name}");
        }
    }

    #[test]
    fn should_order_file_links_by_count_and_cut_them_into_elsewhere() {
        let links = FileLinks::from_counts([(5, 2), (3, 9), (4, 2), (6, 0)], 1);
        assert_eq!(links.files, [(3, 9), (4, 2), (5, 2)]);
        assert_eq!(links.elsewhere, 1);
        let many = FileLinks::from_counts((0..40).map(|dev| (dev, 1)), 0);
        assert_eq!(many.files.len(), MAX_FILE_LINKS);
        assert_eq!(many.elsewhere, 8, "the eight past the cap");
        assert!(FileLinks::from_counts([], 0).is_empty());
    }

    #[test]
    fn should_send_a_usage_change_alone_and_apply_it() {
        let old = sample();
        let mut new = old.clone();
        new.filesystems[0].usage = Some(Usage {
            size: 100,
            used: 41,
            available: 59,
        });
        new.io[0].sectors_written += 8;
        let change = StorageChange::between(&old, &new);
        assert!(change.filesystems.is_empty(), "{change:?}");
        assert_eq!(change.usage, [(0x10301, new.filesystems[0].usage)]);
        assert_eq!(change.io.len(), 1);
        assert_eq!(change.swaps, None);
        let mut applied = old.clone();
        change.apply(&mut applied);
        assert_eq!(applied, new);
        assert!(StorageChange::between(&new, &new).is_empty());
    }

    #[test]
    fn should_add_change_and_remove_devices_and_filesystems() {
        let old = sample();
        let mut new = old.clone();
        new.devices.remove(0);
        new.io.clear();
        new.filesystems[1].mounts.push("/srv".into());
        new.filesystems.push(fs(0x20, "/mnt", 1));
        new.swaps.clear();
        let change = StorageChange::between(&old, &new);
        assert_eq!(change.devices_removed, [0x800]);
        assert_eq!(change.filesystems.len(), 2, "one changed, one added");
        assert_eq!(change.swaps, Some(Vec::new()));
        let mut applied = old.clone();
        change.apply(&mut applied);
        // The I/O totals of a device still held stay as last sent.
        new.io = old.io.clone();
        assert_eq!(applied, new);
    }

    /// Every field that travels, named. A new field fails to compile here until someone
    /// has checked it carries no path, inode or label of a file (ADR-203 decision 6) and
    /// added it.
    #[test]
    fn should_send_only_the_reviewed_fields() {
        let Storage {
            devices,
            filesystems,
            swaps,
            io,
        } = sample();
        let BlockDevice {
            dev: _,
            name: _,
            kind: _,
            sectors: _,
            removable: _,
            rotational: _,
            dm_name: _,
            slaves: _,
            partitions,
        } = devices[0].clone();
        let Partition {
            dev: _,
            name: _,
            start: _,
            sectors: _,
        } = partitions[0].clone();
        let Filesystem {
            dev: _,
            kind: _,
            fstype: _,
            mounts: _,
            more_mounts: _,
            read_only: _,
            on: _,
            source: _,
            fuse: _,
            usage: _,
            cut: _,
        } = filesystems[0].clone();
        let Fuse {
            subtype: _,
            owner: _,
        } = Fuse::default();
        let SwapArea {
            kind: _,
            size: _,
            used: _,
            priority: _,
            on: _,
        } = swaps[0];
        let DiskIo {
            dev: _,
            sectors_read: _,
            sectors_written: _,
            io_ms: _,
        } = io[0];
        let FileLinks {
            files: _,
            elsewhere: _,
        } = FileLinks::default();
    }
}

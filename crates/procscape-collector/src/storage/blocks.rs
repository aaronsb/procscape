//! Block devices from `/sys/block` (ADR-203 decision 1), read at start and again whenever
//! `/proc/partitions` differs from the copy last read.
//!
//! For each device: its `dev`, `size`, `removable` and `queue/rotational`; its `slaves`,
//! the devices it is built from; `dm/name` where it exists; and each partition, a
//! subdirectory holding a `partition` file, with its `dev`, `start` and `size`. No model,
//! serial, WWID, label, UUID or loop backing file is read. Each file stops at
//! [`MAX_SYSFS_FILE`]; every count is bounded, and a malformed value drops what it
//! describes.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use procscape_protocol::{BlockDevice, DiskKind, Partition, encode_dev};

/// Most bytes read from one sysfs file.
pub const MAX_SYSFS_FILE: u64 = 4096;
/// Most block devices read.
pub const MAX_DEVICES: usize = 1024;
/// Most `/sys/block` entries listed, unattached loop devices among them, which take no
/// place among [`MAX_DEVICES`].
pub const MAX_LISTED: usize = 16 * MAX_DEVICES;
/// Most partitions read across all devices.
pub const MAX_PARTITIONS: usize = 4096;
/// Most devices one device is built from.
pub const MAX_SLAVES: usize = 16;
/// Longest kernel name kept; a longer one is cut.
pub const MAX_NAME: usize = 32;
/// Longest device-mapper name kept; a longer one is cut.
pub const MAX_DM_NAME: usize = 128;
/// Most bytes of `/proc/partitions` read for the change check.
pub const MAX_PARTITIONS_FILE: u64 = 1 << 20;

/// Reads at most [`MAX_SYSFS_FILE`] bytes of a small sysfs file, trimmed.
fn small(path: &Path) -> Option<String> {
    let mut text = String::new();
    File::open(path)
        .ok()?
        .take(MAX_SYSFS_FILE)
        .read_to_string(&mut text)
        .ok()?;
    Some(text.trim().to_owned())
}

/// A number from a small sysfs file.
fn number(path: &Path) -> Option<u64> {
    small(path)?.parse().ok()
}

/// A `major:minor` file, packed.
fn dev(path: &Path) -> Option<u32> {
    let text = small(path)?;
    let (major, minor) = text.split_once(':')?;
    Some(encode_dev(major.parse().ok()?, minor.parse().ok()?))
}

/// `text` cut to `max` bytes at a character boundary, and whether it was cut.
pub fn bounded(text: &str, max: usize) -> (String, bool) {
    if text.len() <= max {
        return (text.to_owned(), false);
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_owned(), true)
}

/// Directory entries' names under `dir`, sorted, at most `limit`.
fn names(dir: &Path, limit: usize) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .take(limit)
                .collect()
        })
        .unwrap_or_default();
    out.sort_unstable();
    out
}

/// What reading `/sys/block` found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blocks {
    /// The devices, sorted by device number.
    pub devices: Vec<BlockDevice>,
    /// Some bound was reached: more devices, partitions or slaves than are read.
    pub cut: bool,
}

impl Blocks {
    /// The device or partition with this kernel name, by device number.
    #[must_use]
    pub fn named(&self, name: &[u8]) -> Option<u32> {
        self.devices.iter().find_map(|d| {
            if d.name.as_bytes() == name {
                return Some(d.dev);
            }
            d.partitions
                .iter()
                .find(|p| p.name.as_bytes() == name)
                .map(|p| p.dev)
        })
    }

    /// The device-mapper device with this name, by device number.
    #[must_use]
    pub fn mapped(&self, name: &[u8]) -> Option<u32> {
        self.devices
            .iter()
            .find(|d| d.dm_name.as_deref().map(str::as_bytes) == Some(name))
            .map(|d| d.dev)
    }

    /// Whether a user may serve the I/O of the device or partition `dev`: it lies on a loop
    /// device, whose backing file may sit on a user's FUSE mount, or a network block
    /// device, or on a holder built from one, however deep.
    #[must_use]
    pub fn served_by_a_user(&self, dev: u32) -> bool {
        let mut todo = vec![dev];
        let mut seen = Vec::new();
        while let Some(dev) = todo.pop() {
            if seen.contains(&dev) || seen.len() > MAX_DEVICES {
                continue;
            }
            seen.push(dev);
            let Some(device) = self
                .devices
                .iter()
                .find(|d| d.dev == dev || d.partitions.iter().any(|p| p.dev == dev))
            else {
                continue;
            };
            if matches!(device.kind, DiskKind::Loop | DiskKind::Nbd) {
                return true;
            }
            todo.extend(&device.slaves);
        }
        false
    }

    /// Reads every device under `root` (`/sys/block`).
    #[must_use]
    pub fn read(root: &Path) -> Self {
        Self::read_at_most(root, MAX_DEVICES)
    }

    /// Reads at most `limit` devices under `root`. Loop devices come last and an
    /// unattached one, with no size and nothing on it, is dropped before it counts, so
    /// however many loop devices a user has udisks2 make, the disks are read first.
    fn read_at_most(root: &Path, limit: usize) -> Self {
        let mut blocks = Self::default();
        let mut listed = names(root, MAX_LISTED + 1);
        blocks.cut = listed.len() > MAX_LISTED;
        listed.truncate(MAX_LISTED);
        listed.sort_by_cached_key(|name| (DiskKind::of(name) == DiskKind::Loop, name.clone()));
        let mut partitions_left = MAX_PARTITIONS;
        for name in listed {
            let dir = root.join(&name);
            if DiskKind::of(&name) == DiskKind::Loop && number(&dir.join("size")) == Some(0) {
                continue;
            }
            if blocks.devices.len() == limit {
                blocks.cut = true;
                break;
            }
            let Some(device) = read_device(&dir, &name, &mut partitions_left) else {
                continue;
            };
            blocks.cut |= device.1;
            blocks.devices.push(device.0);
        }
        blocks.cut |= partitions_left == 0;
        blocks.devices.sort_unstable_by_key(|d| d.dev);
        blocks
    }
}

/// One device's directory; with whether a bound cut it.
fn read_device(dir: &Path, name: &str, partitions_left: &mut usize) -> Option<(BlockDevice, bool)> {
    let (name, mut cut) = bounded(name, MAX_NAME);
    let dm_name = small(&dir.join("dm/name")).map(|n| {
        let (n, was_cut) = bounded(&n, MAX_DM_NAME);
        cut |= was_cut;
        n
    });
    let slaves_listed = names(&dir.join("slaves"), MAX_SLAVES + 1);
    cut |= slaves_listed.len() > MAX_SLAVES;
    let slaves = slaves_listed
        .iter()
        .take(MAX_SLAVES)
        .filter_map(|s| dev(&dir.join("slaves").join(s).join("dev")))
        .collect();
    let mut partitions = Vec::new();
    for entry in names(dir, 4096) {
        let sub: PathBuf = dir.join(&entry);
        if !sub.join("partition").is_file() {
            continue;
        }
        if *partitions_left == 0 {
            cut = true;
            break;
        }
        *partitions_left -= 1;
        let (Some(dev), Some(start), Some(sectors)) = (
            dev(&sub.join("dev")),
            number(&sub.join("start")),
            number(&sub.join("size")),
        ) else {
            continue;
        };
        let (entry, was_cut) = bounded(&entry, MAX_NAME);
        cut |= was_cut;
        partitions.push(Partition {
            dev,
            name: entry,
            start,
            sectors,
        });
    }
    partitions.sort_unstable_by_key(|p| p.start);
    Some((
        BlockDevice {
            dev: dev(&dir.join("dev"))?,
            kind: DiskKind::of(&name),
            name,
            sectors: number(&dir.join("size"))?,
            removable: number(&dir.join("removable")) == Some(1),
            rotational: number(&dir.join("queue/rotational")) == Some(1),
            dm_name,
            slaves,
            partitions,
        },
        cut,
    ))
}

/// `/proc/partitions` as it reads now, for the change check; `None` when unreadable.
#[must_use]
pub fn partitions_text() -> Option<Vec<u8>> {
    let mut text = Vec::new();
    File::open("/proc/partitions")
        .ok()?
        .take(MAX_PARTITIONS_FILE)
        .read_to_end(&mut text)
        .ok()?;
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake `/sys/block` under a temporary directory.
    struct Fake(PathBuf);

    impl Fake {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("procscape-sysblock-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn file(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        fn disk(&self, name: &str, dev: &str, size: u64) {
            self.file(&format!("{name}/dev"), &format!("{dev}\n"));
            self.file(&format!("{name}/size"), &format!("{size}\n"));
            self.file(&format!("{name}/removable"), "0\n");
            self.file(&format!("{name}/queue/rotational"), "0\n");
        }
        fn partition(&self, disk: &str, name: &str, dev: &str, start: u64, size: u64) {
            let at = format!("{disk}/{name}");
            self.file(&format!("{at}/partition"), "1\n");
            self.file(&format!("{at}/dev"), &format!("{dev}\n"));
            self.file(&format!("{at}/start"), &format!("{start}\n"));
            self.file(&format!("{at}/size"), &format!("{size}\n"));
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn should_read_disks_partitions_and_a_luks_holder() {
        let fake = Fake::new("luks");
        fake.disk("nvme0n1", "259:0", 1000);
        fake.partition("nvme0n1", "nvme0n1p2", "259:2", 600, 400);
        fake.partition("nvme0n1", "nvme0n1p1", "259:1", 2, 598);
        fake.disk("dm-0", "254:0", 390);
        fake.file("dm-0/dm/name", "root\n");
        fake.file("dm-0/slaves/nvme0n1p2/dev", "259:2\n");
        fake.disk("loop3", "7:3", 0);
        let blocks = Blocks::read(&fake.0);
        let names: Vec<&str> = blocks.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(
            names,
            ["dm-0", "nvme0n1"],
            "sorted by device; the empty loop left out"
        );
        let disk = &blocks.devices[1];
        assert_eq!(disk.kind, DiskKind::Nvme);
        assert_eq!(disk.sectors, 1000);
        let parts: Vec<(&str, u64)> = disk
            .partitions
            .iter()
            .map(|p| (p.name.as_str(), p.start))
            .collect();
        assert_eq!(parts, [("nvme0n1p1", 2), ("nvme0n1p2", 600)]);
        let holder = &blocks.devices[0];
        assert_eq!(holder.dm_name.as_deref(), Some("root"));
        assert_eq!(holder.slaves, [encode_dev(259, 2)]);
        assert_eq!(blocks.named(b"nvme0n1p2"), Some(encode_dev(259, 2)));
        assert_eq!(blocks.mapped(b"root"), Some(encode_dev(254, 0)));
        assert!(!blocks.cut);
    }

    #[test]
    fn should_drop_a_device_whose_numbers_do_not_parse_and_bound_its_strings() {
        let fake = Fake::new("bad");
        fake.disk("sda", "8:0", 10);
        fake.disk("sdb", "8:16", 10);
        fake.file("sdb/size", "lots\n");
        fake.disk("dm-1", "254:1", 10);
        fake.file("dm-1/dm/name", &"n".repeat(300));
        for i in 0..20 {
            fake.file(&format!("dm-1/slaves/s{i:02}/dev"), &format!("8:{i}\n"));
        }
        let blocks = Blocks::read(&fake.0);
        let names: Vec<&str> = blocks.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["sda", "dm-1"]);
        assert_eq!(
            blocks.devices[1].dm_name.as_ref().map(String::len),
            Some(MAX_DM_NAME)
        );
        assert_eq!(blocks.devices[1].slaves.len(), MAX_SLAVES);
        assert!(blocks.cut);
        assert_eq!(
            bounded("añb", 2),
            ("a".to_owned(), true),
            "cut at a character"
        );
    }

    #[test]
    fn should_keep_the_disks_however_many_loop_devices_come_first() {
        let fake = Fake::new("loops");
        for i in 0..6 {
            fake.disk(&format!("loop{i}"), &format!("7:{i}"), 0);
        }
        fake.disk("loop7", "7:7", 64);
        fake.disk("sda", "8:0", 10);
        fake.disk("sdb", "8:16", 10);
        let blocks = Blocks::read_at_most(&fake.0, 2);
        let names: Vec<&str> = blocks.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["sda", "sdb"], "the disks before any loop device");
        assert!(blocks.cut, "the attached loop device past the bound");
        let all = Blocks::read_at_most(&fake.0, 3);
        assert_eq!(all.devices.len(), 3);
        assert!(!all.cut, "the unattached loop devices take no place");
    }

    #[test]
    fn should_tell_a_device_a_user_may_serve_through_its_holders() {
        let fake = Fake::new("served");
        fake.disk("loop0", "7:0", 64);
        fake.partition("loop0", "loop0p1", "259:9", 2, 60);
        fake.disk("nbd0", "43:0", 64);
        fake.disk("sda", "8:0", 64);
        fake.partition("sda", "sda1", "8:1", 2, 60);
        fake.disk("dm-0", "254:0", 60);
        fake.file("dm-0/slaves/loop0p1/dev", "259:9\n");
        fake.disk("dm-1", "254:1", 60);
        fake.file("dm-1/slaves/dm-0/dev", "254:0\n");
        fake.disk("dm-2", "254:2", 60);
        fake.file("dm-2/slaves/sda1/dev", "8:1\n");
        let blocks = Blocks::read(&fake.0);
        for served in [(7, 0), (259, 9), (43, 0), (254, 0), (254, 1)] {
            assert!(
                blocks.served_by_a_user(encode_dev(served.0, served.1)),
                "{served:?}"
            );
        }
        for disk in [(8, 0), (8, 1), (254, 2), (9, 9)] {
            assert!(
                !blocks.served_by_a_user(encode_dev(disk.0, disk.1)),
                "{disk:?}"
            );
        }
    }

    #[test]
    fn should_read_this_hosts_block_devices() {
        let blocks = Blocks::read(Path::new("/sys/block"));
        // A host with no block devices at all is possible in a container; then nothing.
        for d in &blocks.devices {
            assert!(!d.name.is_empty());
            assert!(d.partitions.iter().all(|p| p.sectors <= d.sectors));
        }
        assert!(partitions_text().is_some_and(|t| t.starts_with(b"major")));
    }
}

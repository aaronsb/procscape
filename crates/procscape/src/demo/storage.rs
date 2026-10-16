//! The demo's storage (ADR-203, ADR-305 §10): a SATA disk holding the root filesystem and
//! swap, an `nvme` disk under LUKS holding `/home`, a removable USB stick, zram swap, memory
//! filesystems, two container overlays on the root, a network share and an sshfs mount;
//! file counts for a desktop's processes; and I/O totals that move each second, so every
//! storage form shows without a collector. The root filesystem is the device every demo
//! map's files carry, so the selected process's mapped-file links reach it.

use std::collections::HashMap;

use procscape_layout::Node;
use procscape_protocol::{
    BlockDevice, DiskIo, DiskKind, FileLinks, Filesystem, FsKind, Fuse, Partition, ProcessId,
    Storage, SwapArea, SwapKind, Usage, encode_dev,
};

use crate::storage::StorageScene;

const GIB: u64 = 1 << 30;
/// 512-byte sectors in a GiB.
const SECTORS_PER_GIB: u64 = GIB / 512;

/// The device the demo's maps give every file: the root filesystem's.
pub(crate) const ROOT: u32 = 0x803;

fn disk(dev: u32, name: &str, gib: u64, partitions: Vec<Partition>) -> BlockDevice {
    BlockDevice {
        dev,
        name: name.into(),
        kind: DiskKind::of(name),
        sectors: gib * SECTORS_PER_GIB,
        removable: false,
        rotational: false,
        dm_name: None,
        slaves: Vec::new(),
        partitions,
    }
}

fn part(dev: u32, name: &str, start_gib: u64, gib: u64) -> Partition {
    Partition {
        dev,
        name: name.into(),
        start: start_gib * SECTORS_PER_GIB + 2048,
        sectors: gib * SECTORS_PER_GIB,
    }
}

fn fs(dev: u32, kind: FsKind, fstype: &str, mounts: &[&str], on: Option<u32>) -> Filesystem {
    Filesystem {
        dev,
        kind,
        fstype: fstype.into(),
        mounts: mounts.iter().map(|m| (*m).to_owned()).collect(),
        more_mounts: 0,
        read_only: false,
        on,
        source: None,
        fuse: None,
        usage: None,
        cut: false,
    }
}

fn used(mut f: Filesystem, size_gib: u64, used_gib: u64) -> Filesystem {
    f.usage = Some(Usage {
        size: size_gib * GIB,
        used: used_gib * GIB,
        available: (size_gib - used_gib) * GIB,
    });
    f
}

/// The demo's disks, filesystems and swap.
#[allow(clippy::too_many_lines)] // a table of synthetic storage
pub(crate) fn storage() -> Storage {
    let mut usb = disk(
        encode_dev(8, 16),
        "sdb",
        58,
        vec![part(encode_dev(8, 17), "sdb1", 0, 58)],
    );
    usb.removable = true;
    let luks = BlockDevice {
        dm_name: Some("home".into()),
        slaves: vec![encode_dev(259, 1)],
        partitions: Vec::new(),
        ..disk(encode_dev(254, 0), "dm-0", 1862, Vec::new())
    };
    let zram = disk(encode_dev(252, 0), "zram0", 8, Vec::new());
    let mut home = used(
        fs(
            encode_dev(0, 40),
            FsKind::Local,
            "btrfs",
            &["/home", "/home/demo/.cache", "/var/lib/flatpak"],
            Some(luks.dev),
        ),
        1862,
        1210,
    );
    home.more_mounts = 2;
    let mut nas = fs(
        encode_dev(0, 60),
        FsKind::Network,
        "nfs4",
        &["/mnt/nas"],
        None,
    );
    nas.source = Some("nas.lan:/export/media".into());
    let mut sshfs = fs(
        encode_dev(0, 61),
        FsKind::Fuse,
        "fuse.sshfs",
        &["/home/demo/remote"],
        None,
    );
    sshfs.fuse = Some(Fuse {
        subtype: "sshfs".into(),
        owner: Some(1000),
    });
    let overlay = |minor: u32, at: &str| {
        fs(
            encode_dev(0, minor),
            FsKind::Overlay,
            "overlay",
            &[at],
            Some(ROOT),
        )
    };
    let mut efi = used(
        fs(
            encode_dev(8, 1),
            FsKind::Local,
            "vfat",
            &["/efi"],
            Some(encode_dev(8, 1)),
        ),
        1,
        0,
    );
    efi.usage = efi.usage.map(|u| Usage {
        used: u.size / 5,
        available: u.size - u.size / 5,
        ..u
    });
    Storage {
        devices: vec![
            disk(
                encode_dev(8, 0),
                "sda",
                931,
                vec![
                    part(encode_dev(8, 1), "sda1", 0, 1),
                    part(encode_dev(8, 2), "sda2", 1, 16),
                    part(encode_dev(8, 3), "sda3", 17, 914),
                ],
            ),
            usb,
            zram,
            luks,
            disk(
                encode_dev(259, 0),
                "nvme0n1",
                1863,
                vec![part(encode_dev(259, 1), "nvme0n1p1", 0, 1862)],
            ),
        ],
        filesystems: vec![
            used(
                fs(ROOT, FsKind::Local, "ext4", &["/"], Some(ROOT)),
                914,
                412,
            ),
            efi,
            home,
            used(
                fs(
                    encode_dev(8, 17),
                    FsKind::Local,
                    "exfat",
                    &["/run/media/demo/USB"],
                    Some(encode_dev(8, 17)),
                ),
                58,
                21,
            ),
            used(
                fs(encode_dev(0, 26), FsKind::Memory, "tmpfs", &["/run"], None),
                12,
                0,
            ),
            used(
                fs(encode_dev(0, 38), FsKind::Memory, "tmpfs", &["/tmp"], None),
                32,
                3,
            ),
            used(
                fs(
                    encode_dev(0, 31),
                    FsKind::Memory,
                    "tmpfs",
                    &["/dev/shm"],
                    None,
                ),
                32,
                1,
            ),
            overlay(97, "/var/lib/docker/overlay2/3f0c/merged"),
            overlay(98, "/var/lib/docker/overlay2/9a71/merged"),
            nas,
            sshfs,
        ],
        swaps: vec![
            SwapArea {
                kind: SwapKind::Partition,
                size: 8 * GIB,
                used: GIB,
                priority: 100,
                on: Some(encode_dev(252, 0)),
            },
            SwapArea {
                kind: SwapKind::Partition,
                size: 16 * GIB,
                used: GIB / 5,
                priority: -2,
                on: Some(encode_dev(8, 2)),
            },
        ],
        io: Vec::new(),
    }
}

/// Each disk's I/O totals `seconds` into the demo: the SATA disk busy writing, the `nvme` disk
/// reading, the stick idle.
#[must_use]
pub(crate) fn io(seconds: u64) -> Vec<DiskIo> {
    let total = |dev, read: u64, write: u64, busy: u64| DiskIo {
        dev,
        sectors_read: 1_000_000 + read * seconds,
        sectors_written: 2_000_000 + write * seconds,
        io_ms: 50_000 + busy * seconds,
    };
    vec![
        total(encode_dev(8, 0), 2_000, 120_000, 400),
        total(encode_dev(8, 16), 0, 0, 0),
        total(encode_dev(259, 0), 400_000, 6_000, 300),
        total(encode_dev(254, 0), 400_000, 6_000, 300),
        total(encode_dev(252, 0), 50, 80, 2),
    ]
}

/// Open files of a desktop's processes, per filesystem.
pub(crate) fn files(nodes: &[Node]) -> HashMap<ProcessId, FileLinks> {
    let nth = |name: &str, k: usize| nodes.iter().filter(|n| n.name == name).nth(k).map(|n| n.id);
    let (root, home, run, tmp, shm, usb) = (
        ROOT,
        encode_dev(0, 40),
        encode_dev(0, 26),
        encode_dev(0, 38),
        encode_dev(0, 31),
        encode_dev(8, 17),
    );
    let links = |counts: &[(u32, u32)], elsewhere| {
        FileLinks::from_counts(counts.iter().copied(), elsewhere)
    };
    [
        (nth("systemd-journald", 0), links(&[(root, 8), (run, 3)], 0)),
        (nth("kwin_wayland", 0), links(&[(root, 4), (run, 2)], 6)),
        (nth("plasmashell", 0), links(&[(home, 23), (root, 9)], 4)),
        (nth("pipewire", 0), links(&[(run, 2)], 24)),
        (nth("baloo_file", 0), links(&[(home, 5)], 1)),
        (nth("udisksd", 0), links(&[(usb, 1), (run, 2)], 0)),
        (
            nth("chrome", 0),
            links(&[(home, 22), (shm, 6), (tmp, 1)], 10),
        ),
        (nth("code", 0), links(&[(home, 40), (root, 5), (tmp, 2)], 3)),
        (nth("konsole", 1), links(&[(home, 3), (tmp, 2)], 1)),
        (nth("zsh", 1), links(&[(root, 3), (tmp, 2)], 0)),
        (
            nth("cargo", 1),
            links(&[(home, 30), (tmp, 5), (root, 2)], 0),
        ),
    ]
    .into_iter()
    .filter_map(|(id, l)| Some((id?, l)))
    .collect()
}

/// The demo's storage scene `seconds` into the demo.
#[must_use]
pub(crate) fn scene(nodes: &[Node], seconds: u64) -> StorageScene {
    let mut storage = storage();
    storage.io = io(seconds);
    StorageScene {
        storage,
        files: files(nodes),
        at_ms: seconds * 1000,
    }
}

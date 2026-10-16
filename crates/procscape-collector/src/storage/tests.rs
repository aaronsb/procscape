use std::time::{Duration, Instant};

use procscape_protocol::{BlockDevice, DiskKind, FsKind, Partition, ProcessId, encode_dev};

use super::{
    FileCounts, MAX_REREAD_WAIT, StorageState, UsagePolicy, describe, holder,
    mountinfo::{Mount, MountTable, kind_of},
    place, spacing,
};
use crate::storage::blocks::Blocks;

/// Text room for a filesystem that is never short of it.
static ROOM: usize = usize::MAX;

fn mount(id: u64, dev: (u32, u32), point: &str, fstype: &str, source: &str) -> Mount {
    Mount {
        id,
        parent: 1,
        dev: encode_dev(dev.0, dev.1),
        major: dev.0,
        point: point.as_bytes().to_vec(),
        kind: kind_of(fstype.as_bytes()),
        fstype: fstype.as_bytes().to_vec(),
        source: source.as_bytes().to_vec(),
        read_only: false,
        upperdir: None,
        user_id: None,
    }
}

fn blocks() -> Blocks {
    let part = |name: &str, minor| Partition {
        dev: encode_dev(259, minor),
        name: name.into(),
        start: 2048,
        sectors: 100,
    };
    Blocks {
        devices: vec![
            BlockDevice {
                dev: encode_dev(259, 0),
                name: "nvme0n1".into(),
                kind: DiskKind::Nvme,
                sectors: 1000,
                removable: false,
                rotational: false,
                dm_name: None,
                slaves: Vec::new(),
                partitions: vec![part("nvme0n1p1", 1), part("nvme0n1p2", 2)],
            },
            BlockDevice {
                dev: encode_dev(254, 0),
                name: "dm-0".into(),
                kind: DiskKind::Dm,
                sectors: 90,
                removable: false,
                rotational: false,
                dm_name: Some("root".into()),
                slaves: vec![encode_dev(259, 2)],
                partitions: Vec::new(),
            },
        ],
        cut: false,
    }
}

#[test]
fn should_stand_each_filesystem_on_what_its_text_names() {
    let mut overlay = mount(9, (0, 90), "/var/lib/c/merged", "overlay", "overlay");
    overlay.upperdir = Some(b"/var/lib/c/upper".to_vec());
    let table = MountTable::of(vec![
        mount(1, (0, 28), "/", "btrfs", "/dev/mapper/root"),
        mount(2, (259, 1), "/efi", "vfat", "/dev/nvme0n1p1"),
        mount(3, (0, 40), "/var/lib", "ext4", "/dev/nvme0n1p2"),
        mount(4, (0, 50), "/tank", "zfs", "tank/home"),
        overlay,
    ]);
    let b = blocks();
    let on = |id| {
        let m = table.get(id).unwrap();
        describe(m.dev, &[m], &b, &table, &mut ROOM.clone()).on
    };
    assert_eq!(
        on(1),
        Some(encode_dev(254, 0)),
        "a LUKS holder by its mapper name"
    );
    assert_eq!(on(2), Some(encode_dev(259, 1)), "its own block device");
    assert_eq!(
        on(3),
        Some(encode_dev(259, 2)),
        "a partition by its source's name"
    );
    assert_eq!(on(4), None, "a ZFS dataset names a pool, not a device");
    assert_eq!(
        on(9),
        Some(encode_dev(0, 40)),
        "the longest mount point over its upper layer"
    );
}

#[test]
fn should_send_three_mount_points_a_network_source_and_a_fuse_owner() {
    let b = blocks();
    let points = ["/", "/home", "/srv", "/opt"];
    let mounts: Vec<Mount> = points
        .iter()
        .enumerate()
        .map(|(i, p)| mount(i as u64 + 1, (0, 28), p, "btrfs", "/dev/x"))
        .collect();
    let refs: Vec<&Mount> = mounts.iter().collect();
    let table = MountTable::of(mounts.clone());
    let fs = describe(refs[0].dev, &refs, &b, &table, &mut ROOM.clone());
    assert_eq!(fs.mounts, ["/", "/home", "/srv"]);
    assert_eq!(fs.more_mounts, 1);
    assert_eq!(
        (fs.source, fs.fuse),
        (None, None),
        "a local source is not sent"
    );

    let nfs = mount(5, (0, 60), "/net", "nfs4", "server:/export");
    let fs = describe(nfs.dev, &[&nfs], &b, &table, &mut ROOM.clone());
    assert_eq!(fs.source.as_deref(), Some("server:/export"));

    let mut sshfs = mount(6, (0, 61), "/home/u/r", "fuse.sshfs", "u@host:/secret/path");
    sshfs.user_id = Some(1000);
    let fs = describe(sshfs.dev, &[&sshfs], &b, &table, &mut ROOM.clone());
    assert_eq!(fs.kind, FsKind::Fuse);
    assert_eq!(
        fs.source, None,
        "a FUSE source is whatever its daemon writes"
    );
    let fuse = fs.fuse.unwrap();
    assert_eq!((fuse.subtype.as_str(), fuse.owner), ("sshfs", Some(1000)));
}

#[test]
fn should_bound_mount_point_text_and_replace_invalid_utf8() {
    let b = blocks();
    let long = format!("/{}", "a".repeat(5000));
    let mut odd = mount(1, (0, 28), &long, "ext4", "");
    let table = MountTable::of(vec![odd.clone()]);
    let fs = describe(odd.dev, &[&odd], &b, &table, &mut ROOM.clone());
    assert!(fs.cut);
    assert_eq!(fs.mounts[0].len(), super::MAX_MOUNT_POINT);
    odd.point = b"/mnt/\xff\x01".to_vec();
    let fs = describe(odd.dev, &[&odd], &b, &table, &mut ROOM.clone());
    assert_eq!(
        fs.mounts[0], "/mnt/\u{fffd}\u{1}",
        "a control byte travels; --dump escapes it"
    );
    // Past the shared text budget, only the count of mount points goes.
    let mut left = 3;
    let fs = describe(odd.dev, &[&odd], &b, &table, &mut left);
    assert!(fs.mounts.is_empty());
    assert_eq!((fs.more_mounts, left), (1, 3));
}

/// A state over `mounts`, whose usage is never measured, so nothing walks the host.
fn state(mounts: Vec<Mount>) -> StorageState {
    let mut state = StorageState::new(1000, UsagePolicy::Withheld);
    state.table = std::sync::Arc::new(MountTable::of(mounts));
    state
}

#[test]
fn should_fill_filesystems_with_every_other_kind_before_fuse_and_own_fuse_first() {
    let fuse = |id, uid| {
        let mut m = mount(
            id,
            (0, u32::try_from(id).unwrap()),
            &format!("/f{id}"),
            "fuse.x",
            "",
        );
        m.user_id = Some(uid);
        m
    };
    let mut s = state(vec![
        fuse(10, 2000),
        fuse(11, 1000),
        mount(1, (0, 28), "/", "btrfs", ""),
        mount(2, (0, 2), "/proc", "proc", "proc"),
        fuse(12, 2000),
        mount(3, (8, 17), "/run/media/u/usb", "ext4", "/dev/sdb1"),
    ]);
    let filesystems = s.filesystems(&blocks());
    let order: Vec<&str> = filesystems
        .iter()
        .map(procscape_protocol::Filesystem::label)
        .collect();
    assert_eq!(
        order,
        ["/", "/run/media/u/usb", "/f11", "/f10", "/f12"],
        "no pseudo filesystem"
    );
    assert!(filesystems.iter().all(|f| f.usage.is_none()));
    assert_eq!(s.report.refused.len(), 2, "both local filesystems withheld");
}

#[test]
fn should_place_files_on_their_mounts_filesystem_and_the_rest_elsewhere() {
    let by_mount = [(1, 28), (2, 28), (3, 40)].into_iter().collect();
    let links = place(
        FileCounts {
            by_mount: &[(1, 2), (2, 3), (3, 1), (99, 4)],
            unplaced: 1,
        },
        &by_mount,
    );
    assert_eq!(
        links.files,
        [(28, 5), (40, 1)],
        "a btrfs's two subvolume mounts are one"
    );
    assert_eq!(
        links.elsewhere, 5,
        "a mount not in the table, and one with no mount id"
    );
}

fn id(pid: u32) -> ProcessId {
    ProcessId {
        pid,
        start_ticks: u64::from(pid),
    }
}

#[test]
fn should_send_file_links_when_they_change_on_scans_and_clear_a_hidden_process_at_once() {
    let mut s = state(vec![mount(1, (0, 28), "/", "btrfs", "")]);
    s.sent.filesystems = s.filesystems(&blocks());
    let three: &[(u64, u32)] = &[(1, 3)];
    let four: &[(u64, u32)] = &[(1, 4)];
    let counts = |by_mount| {
        Some(FileCounts {
            by_mount,
            unplaced: 0,
        })
    };
    let changed = s.files(
        [(id(1), counts(three), true), (id(2), None, true)].into_iter(),
        true,
    );
    assert_eq!(changed.len(), 1, "a process with no files says nothing");
    assert_eq!(changed[0].1.files, [(encode_dev(0, 28), 3)]);
    assert!(
        s.files([(id(1), counts(three), true)].into_iter(), true)
            .is_empty(),
        "unchanged"
    );
    assert!(
        s.files([(id(1), counts(four), true)].into_iter(), false)
            .is_empty(),
        "counts move only on a scan tick"
    );
    let changed = s.files([(id(1), counts(four), false)].into_iter(), false);
    assert_eq!(
        changed,
        [(id(1), procscape_protocol::FileLinks::default())],
        "hidden at once"
    );
    assert!(s.snapshot().1.is_empty());
    s.files([(id(1), counts(four), true)].into_iter(), true);
    assert_eq!(s.snapshot().1.len(), 1);
    assert!(
        s.files(std::iter::empty(), false).is_empty(),
        "an exit says nothing"
    );
    assert!(s.snapshot().1.is_empty(), "and leaves the snapshot");
}

#[test]
fn should_space_rereads_by_their_cost_up_to_thirty_seconds() {
    assert_eq!(
        spacing(Duration::from_micros(79)),
        Duration::from_micros(7900)
    );
    assert_eq!(spacing(Duration::from_millis(180)), Duration::from_secs(18));
    assert_eq!(spacing(Duration::from_secs(1)), MAX_REREAD_WAIT);
}

#[test]
fn should_latch_a_reported_change_until_the_rate_limit_lets_it_be_read() {
    let mut s = StorageState::new(rustix::process::getuid().as_raw(), UsagePolicy::Withheld);
    s.tick(true);
    assert!(
        s.report.mounts_us.is_some(),
        "the first scan reads the table"
    );
    assert!(!s.table.mounts.is_empty());
    assert!(!s.pending);
    // A change reported while the limit holds waits, and is not lost.
    s.pending = true;
    s.next_read = Some(Instant::now() + Duration::from_mins(1));
    s.tick(true);
    assert!(s.report.mounts_us.is_none());
    assert!(s.report.pending && s.pending);
    s.next_read = Some(Instant::now());
    s.tick(true);
    assert!(s.report.mounts_us.is_some());
    assert!(!s.pending, "only a re-read clears it");
}

#[test]
fn should_walk_nothing_while_a_change_to_the_mount_table_is_pending() {
    let mut s = StorageState::new(rustix::process::getuid().as_raw(), UsagePolicy::Any);
    s.tick(true);
    assert_eq!(s.report.walk_held, None, "the first scan walks");
    let measured: Vec<(u32, Option<procscape_protocol::Usage>)> = s
        .sent
        .filesystems
        .iter()
        .map(|f| (f.dev, f.usage))
        .collect();
    s.pending = true;
    s.next_read = Some(Instant::now() + Duration::from_mins(1));
    s.tick(true);
    assert_eq!(s.report.walk_held, Some(super::usage::Held::Pending));
    let kept: Vec<(u32, Option<procscape_protocol::Usage>)> = s
        .sent
        .filesystems
        .iter()
        .map(|f| (f.dev, f.usage))
        .collect();
    assert_eq!(
        kept.iter().map(|k| k.0).collect::<Vec<_>>(),
        measured.iter().map(|m| m.0).collect::<Vec<_>>()
    );
    assert!(
        kept.iter()
            .zip(&measured)
            .all(|(k, m)| k.1.is_some() == m.1.is_some()),
        "each filesystem keeps its last usage"
    );
}

#[test]
fn should_send_storage_whole_at_first_and_then_only_what_moved() {
    let mut s = StorageState::new(rustix::process::getuid().as_raw(), UsagePolicy::Any);
    let first = s.tick(true);
    assert_eq!(first.filesystems.len(), s.sent.filesystems.len());
    assert_eq!(first.devices.len(), s.sent.devices.len());
    let between = s.tick(false);
    assert!(between.devices.is_empty() && between.filesystems.is_empty());
    assert!(between.usage.is_empty() && between.swaps.is_none());
    let (storage, _) = s.snapshot();
    assert_eq!(storage, s.sent);
}

#[test]
fn should_hold_a_swap_file_on_the_longest_mount_point_over_it() {
    let table = MountTable::of(vec![
        mount(1, (0, 28), "/", "btrfs", ""),
        mount(2, (0, 49), "/scratch", "btrfs", ""),
        mount(3, (0, 50), "/scratchy", "btrfs", ""),
    ]);
    let sent = [encode_dev(0, 28), encode_dev(0, 49), encode_dev(0, 50)]
        .into_iter()
        .collect();
    assert_eq!(
        holder(&table, b"/scratch/swap/file", &sent),
        Some(encode_dev(0, 49))
    );
    assert_eq!(holder(&table, b"/swapfile", &sent), Some(encode_dev(0, 28)));
}

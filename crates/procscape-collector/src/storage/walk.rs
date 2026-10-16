//! A filesystem's usage, measured by a walk that looks names up only inside local and
//! memory mounts, and devtmpfs (ADR-203 decision 3).
//!
//! The walk starts at `/` and takes a mount point one component at a time, each opened
//! with `openat2(O_PATH | O_NOFOLLOW, RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS)` relative
//! to the directory before it. Before each lookup it reads that directory's mount id from
//! `/proc/self/fdinfo`, which calls into no filesystem, and looks the name up only when that
//! mount is one the walk may pass through: a local or memory mount in the table, or
//! devtmpfs, the kernel's own shmem-backed `/dev`, which no user can mount and which has no
//! userspace revalidation, so `/dev/shm` can be reached. Only local and memory filesystems
//! are measured and sent; devtmpfs is passed through, never measured or sent. Where the
//! table has a mount at the next component, the walk judges it by the topmost mount there,
//! the one a lookup lands on, and steps onto it only when the walk may pass through that
//! too: never onto a network, FUSE or autofs mount, nor a trigger with nothing on top. A
//! FUSE mount slipped onto a component after the table was read is met at its root, which
//! makes no call into FUSE, and refused at the next step as a mount the table does not
//! hold. At the end the descriptor's mount must be the measured mount's own; then
//! `fstatfs`.
//!
//! Mount ids are reused, so a stale table could name a mount slipped in since it was read.
//! Before each lookup and before `fstatfs` the walk asks whether the mount table has
//! changed since the table it judges by was read (the caller polls the held `mountinfo`),
//! and gives up at once if it has: a mount exists before the walk can stand on it, so its
//! change is reported before the step that would meet it.
//!
//! Each open is `O_PATH` without `O_DIRECTORY` on one component, so it carries no
//! `LOOKUP_OPEN` and mounts no automount.
//!
//! Under `--conceal` with privilege, a filesystem is measured only when the user could
//! reach it: every directory looked up in must grant the user search. This slice judges by
//! the mode bits alone and refuses any directory with an access ACL; the kernel's ACL order
//! (ADR-203 decision 3) is not evaluated yet, so it withholds usage the user could read, and
//! never sends usage the user could not (GH #106).

use std::{
    ffi::OsStr,
    fs::File,
    io::Read,
    os::{fd::AsRawFd, unix::ffi::OsStrExt},
};

use procscape_protocol::{FsKind, Usage};
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, CWD, Mode, OFlags, ResolveFlags, StatxFlags},
    io::Errno,
};

use super::mountinfo::{Mount, MountTable};

/// Why a filesystem was not measured.
pub type Refusal = &'static str;

/// Why a walk gave up because the mount table changed under it.
pub const TABLE_CHANGED: Refusal = "the mount table changed during the walk";

/// Whether a mount's filesystem is measured: local or memory.
fn measured(mount: &Mount) -> bool {
    mount.kind.is_some_and(FsKind::measured)
}

/// Whether the walk may look names up inside a mount, or step onto it: a measured one, or
/// devtmpfs, passed through to reach `/dev/shm` and never measured itself.
fn walkable(mount: &Mount) -> bool {
    measured(mount) || mount.fstype == b"devtmpfs"
}

/// Whether the walk may look up the next component, reaching `next`, from a directory on
/// mount `here`.
///
/// # Errors
/// Why it may not.
pub fn judge(table: &MountTable, here: u64, next: &[u8]) -> Result<(), Refusal> {
    let mount = table
        .get(here)
        .ok_or("a directory on a mount the table does not hold")?;
    if !walkable(mount) {
        return Err("a name inside a mount that is not local, memory or devtmpfs");
    }
    if table.has_point(next) {
        let top = table
            .topmost(next)
            .ok_or("a mount point with no single topmost mount")?;
        if !walkable(top) {
            return Err("a mount point whose topmost mount is not local, memory or devtmpfs");
        }
    }
    Ok(())
}

/// The components of a mount point, refusing `.` and `..`, which the kernel never prints.
fn components(point: &[u8]) -> Result<Vec<&[u8]>, Refusal> {
    let parts: Vec<&[u8]> = point
        .split(|&b| b == b'/')
        .filter(|c| !c.is_empty())
        .collect();
    if parts.iter().any(|c| *c == b"." || *c == b"..") {
        return Err("a mount point with a dot component");
    }
    Ok(parts)
}

/// `mnt_id:` in `fdinfo` text.
#[must_use]
pub fn parse_mnt_id(text: &[u8]) -> Option<u64> {
    let line = text
        .split(|&b| b == b'\n')
        .find_map(|l| l.strip_prefix(b"mnt_id:"))?;
    std::str::from_utf8(line).ok()?.trim().parse().ok()
}

/// The mount id of an open descriptor, from this process's `fdinfo`.
fn mount_id(fd: &OwnedFd) -> Option<u64> {
    let mut text = Vec::new();
    File::open(format!("/proc/self/fdinfo/{}", fd.as_raw_fd()))
        .ok()?
        .take(4096)
        .read_to_end(&mut text)
        .ok()?;
    parse_mnt_id(&text)
}

/// The user whose reach bounds the walk under `--conceal` with privilege.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    /// The user's uid.
    pub uid: u32,
}

impl Reach {
    /// Whether the user may search `mode`, owned by `owner`, judged without the user's
    /// groups: owned, by the owner's bit; otherwise only when both the group's and other's
    /// bits grant it, which is the answer whichever class the user falls in.
    #[must_use]
    pub fn may_search(self, owner: u32, mode: u32) -> bool {
        if owner == self.uid {
            mode & 0o100 != 0
        } else {
            mode & 0o010 != 0 && mode & 0o001 != 0
        }
    }

    /// Whether the user could search the directory `dir`; any access ACL refuses it.
    fn check(self, dir: &OwnedFd) -> Result<(), Refusal> {
        let st = rustix::fs::statx(
            dir,
            "",
            AtFlags::EMPTY_PATH | AtFlags::STATX_DONT_SYNC,
            StatxFlags::MODE | StatxFlags::UID,
        )
        .map_err(|_| "a directory whose owner could not be read")?;
        // Only ENODATA says there is no ACL; any other answer refuses.
        match rustix::fs::getxattr(
            format!("/proc/self/fd/{}", dir.as_raw_fd()),
            "system.posix_acl_access",
            &mut [0u8; 0][..],
        ) {
            Err(Errno::NODATA) => {}
            _ => return Err("a directory with an access ACL, not evaluated in this slice"),
        }
        if self.may_search(st.stx_uid, u32::from(st.stx_mode)) {
            Ok(())
        } else {
            Err("a directory the user could not search")
        }
    }
}

/// Measures `target`'s filesystem through its mount point, walking from `/`; with `reach`,
/// only when that user could reach it. `changed` says whether the mount table has changed
/// since `table` was read; it is asked before each lookup and before `fstatfs`.
///
/// # Errors
/// Why it was refused; [`TABLE_CHANGED`] when `changed` said so.
pub fn measure(
    table: &MountTable,
    target: &Mount,
    reach: Option<Reach>,
    changed: &dyn Fn() -> bool,
) -> Result<Usage, Refusal> {
    if !measured(target) {
        return Err("not a local or memory filesystem");
    }
    let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let resolve = ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS;
    let mut dir = rustix::fs::openat2(CWD, "/", flags, Mode::empty(), resolve)
        .map_err(|_| "the root could not be opened")?;
    let mut path: Vec<u8> = Vec::new();
    for name in components(&target.point)? {
        let here = mount_id(&dir).ok_or("a directory's mount could not be read")?;
        let next = [path.as_slice(), b"/", name].concat();
        if changed() {
            return Err(TABLE_CHANGED);
        }
        judge(table, here, &next)?;
        if let Some(reach) = reach {
            reach.check(&dir)?;
        }
        dir = rustix::fs::openat2(&dir, OsStr::from_bytes(name), flags, Mode::empty(), resolve)
            .map_err(|_| "a component could not be looked up")?;
        path = next;
    }
    if mount_id(&dir) != Some(target.id) {
        return Err("the walk landed on another mount");
    }
    if changed() {
        return Err(TABLE_CHANGED);
    }
    let st = rustix::fs::fstatfs(&dir).map_err(|_| "statfs failed")?;
    let unit = u64::try_from(st.f_frsize)
        .ok()
        .filter(|&u| u > 0)
        .or_else(|| u64::try_from(st.f_bsize).ok())
        .unwrap_or(0);
    Ok(Usage {
        size: st.f_blocks.saturating_mul(unit),
        used: st.f_blocks.saturating_sub(st.f_bfree).saturating_mul(unit),
        available: st.f_bavail.saturating_mul(unit),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::mountinfo::kind_of;

    fn at(id: u64, parent: u64, point: &[u8], fstype: &[u8]) -> Mount {
        Mount {
            id,
            parent,
            dev: u32::try_from(id).unwrap(),
            major: 0,
            point: point.to_vec(),
            kind: kind_of(fstype),
            fstype: fstype.to_vec(),
            source: Vec::new(),
            read_only: false,
            upperdir: None,
            user_id: None,
        }
    }

    fn table() -> MountTable {
        MountTable::of(vec![
            at(1, 0, b"/", b"btrfs"),
            at(2, 1, b"/home", b"btrfs"),
            at(3, 2, b"/home/u/remote", b"fuse.sshfs"),
            at(4, 3, b"/home/u/remote/disk", b"ext4"),
            at(5, 1, b"/net", b"nfs4"),
            at(6, 1, b"/efi", b"autofs"),
            at(7, 6, b"/efi", b"vfat"),
            at(8, 1, b"/boot", b"autofs"),
            at(9, 1, b"/proc", b"proc"),
            at(10, 1, b"/tmp", b"tmpfs"),
            at(11, 1, b"/dev", b"devtmpfs"),
            at(12, 11, b"/dev/shm", b"tmpfs"),
            at(13, 11, b"/dev/hugepages", b"hugetlbfs"),
        ])
    }

    #[test]
    fn should_pass_through_devtmpfs_to_reach_dev_shm_and_no_further() {
        let t = table();
        assert_eq!(judge(&t, 1, b"/dev"), Ok(()), "onto devtmpfs");
        assert_eq!(judge(&t, 11, b"/dev/shm"), Ok(()), "inside it, onto tmpfs");
        assert!(
            judge(&t, 11, b"/dev/hugepages").is_err(),
            "onto a pseudo filesystem"
        );
        assert!(
            !measured(t.get(11).unwrap()),
            "devtmpfs itself is never measured"
        );
    }

    #[test]
    fn should_look_names_up_only_inside_local_and_memory_mounts() {
        let t = table();
        assert_eq!(judge(&t, 1, b"/home"), Ok(()));
        assert_eq!(judge(&t, 2, b"/home/u"), Ok(()));
        assert_eq!(judge(&t, 10, b"/tmp/x"), Ok(()));
        assert!(
            judge(&t, 3, b"/home/u/remote/disk").is_err(),
            "a name inside FUSE"
        );
        assert!(
            judge(&t, 9, b"/proc/x").is_err(),
            "a name inside a pseudo filesystem"
        );
        assert!(
            judge(&t, 77, b"/x").is_err(),
            "a mount slipped in after the table"
        );
    }

    #[test]
    fn should_step_onto_a_mount_point_only_when_its_topmost_mount_is_local_or_memory() {
        let t = table();
        assert!(judge(&t, 2, b"/home/u/remote").is_err(), "onto FUSE");
        assert!(
            judge(&t, 1, b"/net").is_err(),
            "onto NFS, which revalidates its root"
        );
        assert!(
            judge(&t, 1, b"/boot").is_err(),
            "onto an automount trigger with nothing on it"
        );
        assert_eq!(
            judge(&t, 1, b"/efi"),
            Ok(()),
            "onto vfat stacked on its trigger"
        );
    }

    #[test]
    fn should_judge_search_by_the_users_class_without_knowing_their_groups() {
        let me = Reach { uid: 1000 };
        assert!(me.may_search(1000, 0o700));
        assert!(!me.may_search(1000, 0o070));
        assert!(me.may_search(0, 0o755));
        assert!(me.may_search(0, 0o711));
        assert!(
            !me.may_search(0, 0o701),
            "a group the user may be in is refused"
        );
        assert!(!me.may_search(0, 0o750), "other refused");
        assert!(!me.may_search(0, 0o700));
    }

    #[test]
    fn should_refuse_dot_components_and_parse_fdinfo() {
        assert!(components(b"/a/../b").is_err());
        assert_eq!(components(b"/a//b/").unwrap(), [&b"a"[..], b"b"]);
        assert_eq!(
            parse_mnt_id(b"pos:\t0\nflags:\t010000000\nmnt_id:\t31\n"),
            Some(31)
        );
        assert_eq!(parse_mnt_id(b"pos:\t0\n"), None);
        assert_eq!(parse_mnt_id(b"mnt_id:\tx\n"), None);
    }

    fn live() -> MountTable {
        let file = std::io::BufReader::new(File::open("/proc/self/mountinfo").unwrap());
        MountTable::read(file, rustix::process::getuid().as_raw()).unwrap()
    }

    #[test]
    fn should_measure_the_root_filesystem_of_this_host() {
        let t = live();
        let root = t.topmost(b"/").expect("a root mount").clone();
        match measure(&t, &root, None, &|| false) {
            Ok(usage) => {
                assert!(usage.size > 0 && usage.used <= usage.size, "{usage:?}");
            }
            // A container's root is an overlay, which is never measured.
            Err(why) => assert!(!measured(&root), "{why}"),
        }
    }

    #[test]
    fn should_refuse_a_walk_that_lands_on_another_mount() {
        let t = live();
        let mut root = t.topmost(b"/").unwrap().clone();
        root.kind = Some(FsKind::Local);
        root.id = u64::MAX;
        assert_eq!(
            measure(&t, &root, None, &|| false),
            Err("the walk landed on another mount")
        );
    }

    #[test]
    fn should_give_up_when_the_mount_table_changes_during_the_walk() {
        let t = live();
        // A mount below the root that this host lets the walk measure.
        let Some(tmp) = t
            .mounts
            .iter()
            .find(|m| m.point.len() > 1 && measure(&t, m, None, &|| false).is_ok())
            .cloned()
        else {
            return;
        };
        let asked = std::cell::Cell::new(0);
        let after_first = || {
            asked.set(asked.get() + 1);
            asked.get() > 1
        };
        assert_eq!(
            measure(&t, &tmp, None, &after_first),
            Err(TABLE_CHANGED),
            "a change reported after the first step stops the walk"
        );
        let root = t.topmost(b"/").unwrap().clone();
        if measured(&root) {
            assert_eq!(
                measure(&t, &root, None, &|| true),
                Err(TABLE_CHANGED),
                "asked again before statfs"
            );
        }
    }

    #[test]
    fn should_refuse_a_directory_the_user_could_not_search() {
        let dir = std::env::temp_dir().join(format!("procscape-reach-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fd = rustix::fs::open(&dir, OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).unwrap();
        let me = rustix::process::getuid().as_raw();
        let set = |mode| {
            std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(mode))
                .unwrap();
        };
        set(0o700);
        assert_eq!(Reach { uid: me }.check(&fd), Ok(()));
        let other = Reach {
            uid: me.wrapping_add(1),
        };
        assert!(other.check(&fd).is_err());
        set(0o711);
        assert_eq!(other.check(&fd), Ok(()));
        drop(fd);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

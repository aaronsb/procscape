//! The launch child: the collector's own binary, started by [`super::spawn`] with the
//! socket pair's end on standard input, which becomes the viewer (ADR-402 decision 3 (a)).
//!
//! It runs single-threaded, so the per-thread id calls below change the whole process. In
//! order, it:
//! 1. leaves the collector's session and terminal (`setsid`) and moves to `/`, so the
//!    viewer can neither read the operator's terminal nor push input into it; its standard
//!    output and error are a pipe the collector reads (see [`super::spawn`]);
//! 2. drops to the invoking user's groups, gid and uid (`setgroups`, `setresgid`,
//!    `setresuid`), sets `PR_SET_NO_NEW_PRIVS`, clears the ambient set and empties the
//!    inheritable, permitted and effective sets;
//! 3. reads its own `/proc/self/status` back and refuses to go on if any uid or gid is 0 or
//!    not the user's, any group is 0, any capability remains, or `NoNewPrivs` is not set;
//! 4. with `--check-self`, refuses a collector binary the user can write;
//! 5. refuses a viewer that is not a root-owned executable the user cannot write, judged by
//!    the kernel with `faccessat(W_OK, AT_EACCESS)` on the file and every directory above
//!    it, which counts the user's groups and ACLs, along the path as given and as resolved;
//!    every directory of the resolved path must be root's, and every component on a local
//!    filesystem it knows, never FUSE, which a user can mount over a directory of their own;
//! 6. refuses where the user has a Vulkan loader settings file, or the loader cannot be
//!    pinned and the user has implicit layers;
//! 7. moves the pair's end to descriptor 3, puts `/dev/null` on standard input, closes
//!    every descriptor from 4 up (`close_range`) and execs the viewer with
//!    `--collector-fd 3` in the allowlisted environment it was started with.
//!
//! Without `--viewer` it stops after step 4: the check a privileged collector makes of its
//! own binary before serving the fallback socket.
//!
//! Signal dispositions: the exec resets every handled signal, and the standard library
//! resets the signal mask and `SIGPIPE`; a signal the collector's invoker left ignored stays
//! ignored, as resetting it would take a third unsafe site (ADR-402, Revisions).

use std::{
    ffi::OsString,
    io,
    os::{
        fd::{AsFd, AsRawFd},
        unix::{fs::MetadataExt, process::CommandExt},
    },
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

use rustix::{
    fs::{Access, AtFlags, CWD},
    process::{Gid, Uid},
};

use crate::privilege::Status;

/// The child's arguments, as [`super::spawn`] passes them.
#[derive(Debug, PartialEq, Eq)]
struct Args {
    uid: u32,
    gid: u32,
    groups: Vec<u32>,
    viewer: Option<PathBuf>,
    check_self: bool,
}

fn parse(args: &[OsString]) -> Result<Args, String> {
    let mut it = args.iter();
    let (mut uid, mut gid, mut groups, mut viewer, mut check_self) =
        (None, None, None, None, false);
    let number = |v: Option<&OsString>| -> Result<u32, String> {
        v.and_then(|v| v.to_str()?.parse().ok())
            .ok_or_else(|| "a number was expected".to_owned())
    };
    while let Some(arg) = it.next() {
        match arg.to_str() {
            Some("--uid") => uid = Some(number(it.next())?),
            Some("--gid") => gid = Some(number(it.next())?),
            Some("--groups") => {
                let list = it
                    .next()
                    .and_then(|v| v.to_str())
                    .ok_or("--groups needs a list")?;
                groups = Some(
                    list.split(',')
                        .map(str::parse)
                        .collect::<Result<Vec<u32>, _>>()
                        .map_err(|_| "--groups must list numbers")?,
                );
            }
            Some("--viewer") => {
                viewer = Some(PathBuf::from(it.next().ok_or("--viewer needs a path")?));
            }
            Some("--check-self") => check_self = true,
            _ => return Err(format!("unexpected argument {}", arg.display())),
        }
    }
    Ok(Args {
        uid: uid.ok_or("--uid is required")?,
        gid: gid.ok_or("--gid is required")?,
        groups: groups.ok_or("--groups is required")?,
        viewer,
        check_self,
    })
}

/// Runs the launch child with the arguments after [`super::CHILD_FLAG`]. Returns only on a
/// refusal, or after a check with no viewer to start.
pub fn main(args: &[OsString]) -> ExitCode {
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("procscape-collector: refused: {why}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[OsString]) -> Result<(), String> {
    let args = parse(args)?;
    if args.uid == 0 || args.gid == 0 || args.groups.contains(&0) {
        return Err("the viewer never runs with an id of 0".into());
    }
    if args.viewer.is_some() {
        let st = rustix::fs::fstat(rustix::stdio::stdin()).map_err(|e| e.to_string())?;
        if rustix::fs::FileType::from_raw_mode(st.st_mode) != rustix::fs::FileType::Socket {
            return Err("standard input is not the collector's socket pair".into());
        }
        rustix::process::setsid().map_err(|e| format!("cannot leave the terminal: {e}"))?;
        std::env::set_current_dir("/").map_err(|e| format!("cannot move to /: {e}"))?;
    }
    drop_privilege(&args).map_err(|e| format!("cannot drop privilege: {e}"))?;
    let status = std::fs::read_to_string("/proc/self/status")
        .map_err(|e| format!("cannot read back this process's status: {e}"))?;
    dropped(&status, &args)?;

    if args.check_self {
        let exe = std::fs::read_link("/proc/self/exe").map_err(|e| e.to_string())?;
        installed(&exe).map_err(|e| {
            format!("{e}; a privileged collector runs only from a root-owned path the user cannot write (install it, e.g. to /usr/local/bin)")
        })?;
    }
    let Some(viewer) = args.viewer else {
        return Ok(());
    };
    let viewer = installed(&viewer).map_err(|e| {
        format!("{e}; --viewer takes an installed viewer (e.g. /usr/local/bin/procscape)")
    })?;
    let home = std::env::var_os("HOME").map(PathBuf::from);
    vulkan_pinnable(home.as_deref())?;
    no_loader_settings(home.as_deref())?;

    let _pair = descriptors()?;
    let err = Command::new(&viewer).arg("--collector-fd").arg("3").exec();
    Err(format!("cannot start {}: {err}", viewer.display()))
}

/// Drops to the target's groups, gid and uid, sets no-new-privileges and empties every
/// capability set. The calls act on the calling thread, which is the only one.
fn drop_privilege(args: &Args) -> io::Result<()> {
    let mut wanted: Vec<Gid> = args.groups.iter().map(|&g| Gid::from_raw(g)).collect();
    wanted.sort_unstable_by_key(|g| g.as_raw());
    let mut current = rustix::process::getgroups()?;
    current.sort_unstable_by_key(|g| g.as_raw());
    // A setpriv --init-groups launch already holds the user's groups, and may lack the
    // capability to set them again.
    if current != wanted {
        rustix::thread::set_thread_groups(&wanted)?;
    }
    let (uid, gid) = (Uid::from_raw(args.uid), Gid::from_raw(args.gid));
    rustix::thread::set_thread_res_gid(gid, gid, gid)?;
    rustix::thread::set_thread_res_uid(uid, uid, uid)?;
    rustix::thread::set_no_new_privs(true)?;
    rustix::thread::clear_ambient_capability_set()?;
    let none = rustix::thread::CapabilitySet::empty();
    rustix::thread::set_capabilities(
        None,
        rustix::thread::CapabilitySets {
            effective: none,
            permitted: none,
            inheritable: none,
        },
    )?;
    Ok(())
}

/// Refuses unless `status` shows the drop held: every uid and gid the target's and not 0,
/// exactly the target's groups with none 0, no capability in any set, and no-new-privileges.
fn dropped(status: &str, args: &Args) -> Result<(), String> {
    let s = Status::parse(status).ok_or("this process's status does not parse")?;
    let mut groups = s.groups.clone();
    groups.sort_unstable();
    let mut wanted = args.groups.clone();
    wanted.sort_unstable();
    if s.uids != [args.uid; 4]
        || s.gids != [args.gid; 4]
        || s.uids.contains(&0)
        || s.gids.contains(&0)
    {
        return Err(format!(
            "after the drop, uids {:?} and gids {:?}; wanted {} and {}",
            s.uids, s.gids, args.uid, args.gid
        ));
    }
    if groups != wanted || groups.contains(&0) {
        return Err(format!(
            "after the drop, groups {groups:?}; wanted {wanted:?}"
        ));
    }
    if !s.no_capabilities() {
        return Err(format!(
            "after the drop, capabilities remain: {:x?}",
            s.caps
        ));
    }
    if !s.no_new_privs {
        return Err("after the drop, no-new-privileges is not set".into());
    }
    Ok(())
}

/// The first of `path` and the directories above it that this process can write, judged by
/// the kernel (`faccessat` with `AT_EACCESS`, counting groups and ACLs); `None` when the
/// whole chain is closed to it. A read-only filesystem counts as closed.
///
/// # Errors
/// Fails when the kernel answers anything but yes, no or read-only for a component.
pub fn writable_component(path: &Path) -> Result<Option<PathBuf>, String> {
    for p in path.ancestors() {
        if p.as_os_str().is_empty() {
            continue;
        }
        match rustix::fs::accessat(CWD, p, Access::WRITE_OK, AtFlags::EACCESS) {
            Ok(()) => return Ok(Some(p.to_path_buf())),
            Err(rustix::io::Errno::ACCESS | rustix::io::Errno::ROFS | rustix::io::Errno::PERM) => {}
            Err(e) => return Err(format!("{}: {e}", p.display())),
        }
    }
    Ok(None)
}

/// Local filesystems whose files' owners and modes mean what they say. FUSE is refused: a
/// user can mount it over a directory of their own, and its files are whatever its server
/// says, root-owned included. So is any type not named here, network filesystems among them.
const LOCAL_FILESYSTEMS: &[(u64, &str)] = &[
    (0xEF53, "ext2/3/4"),
    (0x9123_683E, "btrfs"),
    (0x5846_5342, "xfs"),
    (0x0102_1994, "tmpfs"),
    (0x794C_7630, "overlayfs"),
    (0x7371_7368, "squashfs"),
    (0xF2F5_2010, "f2fs"),
    (0x2FC1_2FC1, "zfs"),
    (0xCA45_1A4E, "bcachefs"),
    (0xE0F5_E1E2, "erofs"),
    (0x8584_58F6, "ramfs"),
];
/// `FUSE_SUPER_MAGIC`.
const FUSE: u64 = 0x6573_5546;

/// Refuses a filesystem `magic` that is FUSE or not known to be local.
fn local_filesystem(magic: u64, path: &Path) -> Result<(), String> {
    if magic == FUSE {
        return Err(format!(
            "{} is on a FUSE filesystem, which a user can mount",
            path.display()
        ));
    }
    if LOCAL_FILESYSTEMS.iter().any(|(m, _)| *m == magic) {
        Ok(())
    } else {
        Err(format!(
            "{} is on a filesystem of unknown type {magic:#x}",
            path.display()
        ))
    }
}

/// The resolved path of an installed binary: absolute; along the path as given and as
/// resolved, nothing this process can write; every directory of the resolved path root's,
/// and every component on a local filesystem; the file a regular executable owned by root
/// that no group or other user can write.
fn installed(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err(format!("{} is not an absolute path", path.display()));
    }
    // The path as given: a link in a directory the user can write could be repointed.
    if let Some(open) = writable_component(path)? {
        return Err(format!(
            "{} is writable by the invoking user, so {} could be repointed",
            open.display(),
            path.display()
        ));
    }
    // Resolved, so the chain checked is the one exec follows.
    let real = std::fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
    for component in real.ancestors() {
        let fs =
            rustix::fs::statfs(component).map_err(|e| format!("{}: {e}", component.display()))?;
        local_filesystem(u64::try_from(fs.f_type).unwrap_or(0), component)?;
        if component != real {
            let dir = std::fs::metadata(component)
                .map_err(|e| format!("{}: {e}", component.display()))?;
            // A directory the user owns, even unwritable, is one fusermount lets them mount on.
            if dir.uid() != 0 || dir.mode() & 0o022 != 0 {
                return Err(format!(
                    "{} must be root's and writable by no group or other user",
                    component.display()
                ));
            }
        }
    }
    let meta = std::fs::metadata(&real).map_err(|e| format!("{}: {e}", real.display()))?;
    if !meta.file_type().is_file() || meta.mode() & 0o111 == 0 {
        return Err(format!("{} is not an executable file", real.display()));
    }
    if meta.uid() != 0 || meta.mode() & 0o022 != 0 {
        return Err(format!(
            "{} must be owned by root and writable by no group or other user",
            real.display()
        ));
    }
    if let Some(open) = writable_component(&real)? {
        return Err(format!(
            "{} is writable by the invoking user, so {} could be replaced",
            open.display(),
            real.display()
        ));
    }
    Ok(real)
}

/// The Vulkan loader honours `VK_IMPLICIT_LAYER_PATH` from this version on (Vulkan-Loader
/// built with headers 1.3.296).
const IMPLICIT_PATH_SINCE: (u32, u32, u32) = (1, 3, 296);

/// The installed loader's version, read from the name `libvulkan.so.1` resolves to.
fn loader_version() -> Option<(u32, u32, u32)> {
    [
        "/usr/lib",
        "/usr/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/lib/x86_64-linux-gnu",
    ]
    .iter()
    .find_map(|dir| std::fs::canonicalize(Path::new(dir).join("libvulkan.so.1")).ok())
    .and_then(|real| version_of(real.file_name()?.to_str()?))
}

fn version_of(name: &str) -> Option<(u32, u32, u32)> {
    let mut parts = name.strip_prefix("libvulkan.so.")?.split('.');
    let v = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(v)
}

/// The user's implicit-layer manifests, which a loader that ignores
/// `VK_IMPLICIT_LAYER_PATH` would load into the viewer.
fn user_implicit_layers(home: &Path) -> Vec<PathBuf> {
    [
        ".config/vulkan/implicit_layer.d",
        ".local/share/vulkan/implicit_layer.d",
    ]
    .iter()
    .filter_map(|d| std::fs::read_dir(home.join(d)).ok())
    .flatten()
    .flatten()
    .map(|e| e.path())
    .collect()
}

/// Refuses when the loader cannot be pinned to the system's implicit layers and the user
/// has implicit layers of their own. ICDs are always pinned, by `VK_DRIVER_FILES` and, for
/// older loaders, `VK_ICD_FILENAMES`.
fn vulkan_pinnable(home: Option<&Path>) -> Result<(), String> {
    let honoured = loader_version().is_some_and(|v| v >= IMPLICIT_PATH_SINCE);
    let layers = home.map(user_implicit_layers).unwrap_or_default();
    if honoured || layers.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the installed Vulkan loader cannot be pinned to the system's implicit layers, and the user has their own ({}); remove them or update the loader",
        layers[0].display()
    ))
}

/// The Vulkan loader's settings files under the user's home, which can enable layers and
/// redirect drivers; the viewer is also started with `XDG_CONFIG_HOME` and `XDG_DATA_HOME`
/// pointed at the system's directories, so a file made after this check is never read.
const LOADER_SETTINGS: [&str; 2] = [
    ".config/vulkan/loader_settings.d/vk_loader_settings.json",
    ".local/share/vulkan/loader_settings.d/vk_loader_settings.json",
];

/// Refuses when the user has a Vulkan loader settings file.
fn no_loader_settings(home: Option<&Path>) -> Result<(), String> {
    let Some(home) = home else { return Ok(()) };
    match LOADER_SETTINGS
        .iter()
        .map(|f| home.join(f))
        .find(|p| std::fs::symlink_metadata(p).is_ok())
    {
        Some(found) => Err(format!(
            "the user has a Vulkan loader settings file ({}), which can load layers into the viewer; remove it",
            found.display()
        )),
        None => Ok(()),
    }
}

/// Moves the pair's end from standard input to descriptor 3, without close-on-exec, puts
/// `/dev/null` on standard input, and closes every descriptor from 4 up. Returns the end,
/// which must stay open until the exec.
fn descriptors() -> Result<std::os::fd::OwnedFd, String> {
    let pair = rustix::io::fcntl_dupfd_cloexec(rustix::stdio::stdin(), 3)
        .map_err(|e| format!("cannot move the socket pair: {e}"))?;
    if pair.as_raw_fd() != 3 {
        return Err(format!(
            "descriptor 3 is already open (the pair landed on {}); start the collector without inherited descriptors",
            pair.as_raw_fd()
        ));
    }
    rustix::io::fcntl_setfd(&pair, rustix::io::FdFlags::empty())
        .map_err(|e| format!("cannot pass the socket pair: {e}"))?;
    let null = std::fs::File::open("/dev/null").map_err(|e| format!("/dev/null: {e}"))?;
    rustix::stdio::dup2_stdin(null.as_fd()).map_err(|e| format!("/dev/null: {e}"))?;
    drop(null);
    close_from_4()?;
    Ok(pair)
}

/// Closes every descriptor from 4 up, so the viewer inherits nothing of the collector's
/// but standard input, output, error and the pair at 3.
#[allow(unsafe_code)]
fn close_from_4() -> Result<(), String> {
    // SAFETY: close_range only closes descriptors; it touches no memory. This process is
    // the launch child, single-threaded and about to exec, and nothing in it owns a
    // descriptor from 4 up: `/dev/null` was dropped above and the pair sits at 3. Any
    // descriptor there was inherited and is exactly what must not reach the viewer, so no
    // live `OwnedFd` is closed behind its owner's back.
    let closed = unsafe { libc::close_range(4, libc::c_uint::MAX, 0) };
    if closed == 0 {
        Ok(())
    } else {
        Err(format!(
            "cannot close inherited descriptors: {}",
            io::Error::last_os_error()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;
    use std::os::unix::fs::PermissionsExt;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn peer_launch_child_should_parse_its_arguments() {
        assert_eq!(
            parse(&args(&[
                "--uid",
                "1000",
                "--gid",
                "1000",
                "--groups",
                "1000,10",
                "--viewer",
                "/usr/local/bin/procscape",
                "--check-self",
            ]))
            .unwrap(),
            Args {
                uid: 1000,
                gid: 1000,
                groups: vec![1000, 10],
                viewer: Some(PathBuf::from("/usr/local/bin/procscape")),
                check_self: true,
            }
        );
        assert!(parse(&args(&["--uid", "1000", "--gid", "1000"])).is_err());
        assert!(parse(&args(&["--uid", "x", "--gid", "1", "--groups", "1"])).is_err());
        assert!(parse(&args(&["--bogus"])).is_err());
    }

    /// A status after a drop to uid and gid 1000, with `edit` applied.
    fn status(edit: &[(&str, &str)]) -> String {
        let mut fields = [
            ("Uid", "1000\t1000\t1000\t1000"),
            ("Gid", "1000\t1000\t1000\t1000"),
            ("Groups", "10 1000"),
            ("NoNewPrivs", "1"),
            ("CapInh", "0000000000000000"),
            ("CapPrm", "0000000000000000"),
            ("CapEff", "0000000000000000"),
            ("CapAmb", "0000000000000000"),
        ];
        for (name, value) in edit {
            fields.iter_mut().find(|(n, _)| n == name).unwrap().1 = value;
        }
        fields.iter().fold(String::new(), |mut out, (n, v)| {
            let _ = writeln!(out, "{n}:\t{v}");
            out
        })
    }

    fn target() -> Args {
        Args {
            uid: 1000,
            gid: 1000,
            groups: vec![1000, 10],
            viewer: None,
            check_self: false,
        }
    }

    #[test]
    fn peer_launch_child_should_accept_a_clean_drop() {
        dropped(&status(&[]), &target()).unwrap();
    }

    #[test]
    fn peer_launch_child_should_refuse_any_id_or_capability_left() {
        for edit in [
            ("Uid", "0\t1000\t1000\t1000"),
            ("Uid", "1000\t1000\t0\t1000"),
            ("Uid", "1000\t1000\t1000\t1001"),
            ("Gid", "1000\t0\t1000\t1000"),
            ("Groups", "0 10 1000"),
            ("Groups", "10 1000 27"),
            ("CapPrm", "0000000000080000"),
            ("CapEff", "0000000000000001"),
            ("CapInh", "0000000000080000"),
            ("CapAmb", "0000008000000000"),
            ("NoNewPrivs", "0"),
            ("Uid", "garbage"),
        ] {
            assert!(dropped(&status(&[edit]), &target()).is_err(), "{edit:?}");
        }
        let root = Args { uid: 0, ..target() };
        assert!(
            dropped(&status(&[("Uid", "0\t0\t0\t0")]), &root).is_err(),
            "uid 0 is refused even when asked for"
        );
    }

    #[test]
    fn peer_launch_child_should_find_a_writable_component_of_a_user_tree() {
        let base = std::env::temp_dir().join(format!("procscape-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("a").join("b");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("viewer");
        std::fs::write(&file, b"#!/bin/true\n").unwrap();
        let mode =
            |p: &Path, m| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();

        mode(&file, 0o755);
        assert_eq!(writable_component(&file).unwrap(), Some(file.clone()));
        // Closing the file leaves its directory open: the file can be replaced.
        mode(&file, 0o555);
        assert_eq!(writable_component(&file).unwrap(), Some(dir.clone()));
        // Closing every directory of the tree leaves the temporary directory above it.
        mode(&dir, 0o555);
        mode(&base.join("a"), 0o555);
        mode(&base, 0o555);
        let open = writable_component(&file)
            .unwrap()
            .expect("the temp dir is writable");
        assert!(
            base.starts_with(&open),
            "{} is above the tree",
            open.display()
        );
        // And the installed-binary check refuses the tree, writable above the file.
        let err = installed(&file).unwrap_err();
        assert!(err.contains("writable by the invoking user"), "{err}");

        for p in [&base, &base.join("a"), &dir] {
            mode(p, 0o755);
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn peer_launch_child_should_accept_a_root_owned_system_binary() {
        // A positive control on the host: a system binary under root-owned directories.
        let true_bin = ["/usr/bin/true", "/bin/true"]
            .into_iter()
            .map(Path::new)
            .find(|p| p.exists())
            .expect("a true binary");
        let real = installed(true_bin).unwrap();
        assert!(real.is_absolute());
        assert_eq!(writable_component(&real).unwrap(), None);
        assert!(installed(Path::new("usr/bin/true")).is_err(), "relative");
        assert!(installed(Path::new("/nonexistent/procscape")).is_err());
    }

    #[test]
    fn peer_launch_child_should_refuse_fuse_and_unknown_filesystems() {
        let p = Path::new("/mnt/view");
        let err = local_filesystem(FUSE, p).unwrap_err();
        assert!(err.contains("FUSE"), "{err}");
        let err = local_filesystem(0x6969, p).unwrap_err();
        assert!(err.contains("unknown type 0x6969"), "NFS: {err}");
        local_filesystem(0x9123_683E, p).unwrap();
        local_filesystem(0xEF53, p).unwrap();
        // This host's own root, as a positive control.
        let root = rustix::fs::statfs("/").unwrap();
        local_filesystem(u64::try_from(root.f_type).unwrap(), Path::new("/")).unwrap();
    }

    #[test]
    fn peer_launch_child_should_refuse_a_root_binary_reached_through_a_user_link() {
        let dir = std::env::temp_dir().join(format!("procscape-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let link = dir.join("procscape");
        let target = ["/usr/bin/true", "/bin/true"]
            .into_iter()
            .map(Path::new)
            .find(|p| p.exists())
            .unwrap();
        std::os::unix::fs::symlink(target, &link).unwrap();
        let err = installed(&link).unwrap_err();
        assert!(err.contains("repointed"), "{err}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn peer_launch_child_should_refuse_a_loader_settings_file() {
        let home = std::env::temp_dir().join(format!("procscape-lset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        no_loader_settings(Some(&home)).unwrap();
        for file in LOADER_SETTINGS {
            let path = home.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"{}").unwrap();
            let err = no_loader_settings(Some(&home)).unwrap_err();
            assert!(err.contains("loader settings"), "{err}");
            std::fs::remove_file(&path).unwrap();
        }
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn peer_launch_child_should_read_the_loader_version() {
        assert_eq!(version_of("libvulkan.so.1.4.363"), Some((1, 4, 363)));
        assert_eq!(version_of("libvulkan.so.1.3.295"), Some((1, 3, 295)));
        assert_eq!(version_of("libvulkan.so.1"), None);
        assert_eq!(version_of("libvulkan.so.1.3.296.1"), None);
        assert!((1, 3, 295) < IMPLICIT_PATH_SINCE && (1, 4, 0) >= IMPLICIT_PATH_SINCE);
    }

    #[test]
    fn peer_launch_child_should_refuse_user_layers_only_where_the_loader_cannot_be_pinned() {
        let home = std::env::temp_dir().join(format!("procscape-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let layers = home.join(".local/share/vulkan/implicit_layer.d");
        std::fs::create_dir_all(&layers).unwrap();
        assert!(user_implicit_layers(&home).is_empty());
        std::fs::write(layers.join("evil.json"), b"{}").unwrap();
        assert_eq!(user_implicit_layers(&home), [layers.join("evil.json")]);
        let refused = vulkan_pinnable(Some(&home));
        let pinnable = loader_version().is_some_and(|v| v >= IMPLICIT_PATH_SINCE);
        assert_eq!(refused.is_ok(), pinnable, "{refused:?}");
        std::fs::remove_dir_all(&home).unwrap();
    }
}

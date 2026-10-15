//! `--viewer`: the collector starts the viewer it will serve, over a socket pair, as the
//! invoking user (ADR-402 decision 3 (a)).
//!
//! The collector calls [`spawn`] after parsing its arguments and before it starts any thread
//! or opens any `/proc` descriptor. It makes the pair, works out who the invoking user is and
//! what environment the viewer gets, and starts itself again as a short-lived child
//! ([`child`]) with the pair's end on standard input. The child drops to the user, checks
//! that it holds nothing, checks the viewer path with the kernel as that user, puts the
//! pair's end at descriptor 3, closes every other descriptor above 2 and execs the viewer.
//! The collector serves its end alone and exits when the viewer does.

pub mod child;

use std::{
    ffi::OsString,
    io,
    os::unix::{fs::MetadataExt, net::UnixStream, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

/// The first argument that makes the collector its own launch child.
pub const CHILD_FLAG: &str = "--internal-launch-child";

/// Directories of the system's Vulkan ICD manifests: root's, never the user's.
const ICD_DIRS: [&str; 2] = ["/usr/share/vulkan/icd.d", "/etc/vulkan/icd.d"];
/// Directories of the system's implicit Vulkan layers, to which the loader is pinned.
pub const IMPLICIT_LAYER_DIRS: [&str; 2] = [
    "/usr/share/vulkan/implicit_layer.d",
    "/etc/vulkan/implicit_layer.d",
];
/// GPU selectors the viewer keeps: names or numbers that pick a device, nothing that loads
/// code (ADR-402 decision 3 (a)).
const GPU_SELECTORS: [&str; 7] = [
    "WGPU_BACKEND",
    "WGPU_POWER_PREF",
    "WGPU_ADAPTER_NAME",
    "DRI_PRIME",
    "__NV_PRIME_RENDER_OFFLOAD",
    "__GLX_VENDOR_LIBRARY_NAME",
    "MESA_VK_DEVICE_SELECT",
];

/// The invoking user the viewer runs as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// User id; never 0.
    pub uid: u32,
    /// Primary group id; never 0.
    pub gid: u32,
    /// Supplementary groups, the primary one included; none is 0.
    pub groups: Vec<u32>,
    /// User name from the user's entry.
    pub name: String,
    /// Home directory from the user's entry.
    pub home: String,
}

/// One `/etc/passwd` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    name: String,
    uid: u32,
    gid: u32,
    home: String,
}

fn entry_for(passwd: &str, uid: u32) -> Option<Entry> {
    passwd.lines().find_map(|line| {
        let f: Vec<&str> = line.split(':').collect();
        let [name, _, id, gid, _, home, ..] = f[..] else {
            return None;
        };
        if id.parse() != Ok(uid) {
            return None;
        }
        Some(Entry {
            name: name.to_owned(),
            uid,
            gid: gid.parse().ok()?,
            home: home.to_owned(),
        })
    })
}

/// The user's groups from `/etc/group`: `gid` first, then every group listing `name`.
fn groups_of(group: &str, name: &str, gid: u32) -> Vec<u32> {
    let mut groups = vec![gid];
    for line in group.lines() {
        let f: Vec<&str> = line.split(':').collect();
        let [_, _, id, members] = f[..] else { continue };
        if members.split(',').any(|m| m == name)
            && let Ok(id) = id.parse()
            && !groups.contains(&id)
        {
            groups.push(id);
        }
    }
    groups
}

/// Who the viewer runs as. The collector's real ids when they are not 0 (the `setpriv
/// --reuid` launch, whose groups `--init-groups` already set), otherwise `SUDO_UID` and
/// `SUDO_GID` with the groups from that user's entry (the `sudo` launch). Refused when the
/// user has no entry in `/etc/passwd`, or any id would be 0.
///
/// # Errors
/// A message naming why no user can be found.
fn target(
    real: (u32, u32, Vec<u32>),
    sudo: (Option<&str>, Option<&str>),
    passwd: &str,
    group: &str,
) -> Result<Target, String> {
    let (uid, gid, groups) = if real.0 == 0 {
        let (Some(uid), Some(gid)) = sudo else {
            return Err(
                "running as root with no SUDO_UID and SUDO_GID: no user to start the viewer as"
                    .into(),
            );
        };
        let uid: u32 = uid.parse().map_err(|_| "SUDO_UID is not a number")?;
        let gid: u32 = gid.parse().map_err(|_| "SUDO_GID is not a number")?;
        (uid, gid, None)
    } else {
        (real.0, real.1, Some(real.2))
    };
    let entry =
        entry_for(passwd, uid).ok_or_else(|| format!("uid {uid} has no entry in /etc/passwd"))?;
    let mut groups = groups.unwrap_or_else(|| groups_of(group, &entry.name, gid));
    if !groups.contains(&gid) {
        groups.insert(0, gid);
    }
    if uid == 0 || gid == 0 || groups.contains(&0) {
        return Err(format!(
            "the viewer would run with uid {uid}, gid {gid} or a group of 0; it never runs as root"
        ));
    }
    Ok(Target {
        uid,
        gid,
        groups,
        name: entry.name,
        home: entry.home,
    })
}

/// `/run/user/<uid>`, when it is a real directory owned by `uid` with mode 0700. Plain
/// `sudo` drops `XDG_RUNTIME_DIR`, so it is derived, never taken from the environment.
///
/// # Errors
/// Fails if it is missing or not private to `uid`.
pub fn runtime_dir(uid: u32) -> io::Result<PathBuf> {
    let dir = PathBuf::from(format!("/run/user/{uid}"));
    let meta = std::fs::symlink_metadata(&dir)?;
    if !meta.file_type().is_dir() || meta.uid() != uid || meta.mode() & 0o777 != 0o700 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "{} must be a directory owned by uid {uid} with mode 0700",
                dir.display()
            ),
        ));
    }
    Ok(dir)
}

/// Whether `path` names a regular file owned by `uid` that no one else can write, as an
/// `XAUTHORITY` the viewer may be given must be.
fn private_file(path: &Path, uid: u32) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|m| m.file_type().is_file() && m.uid() == uid && m.mode() & 0o022 == 0)
}

/// The system's ICD manifests, sorted.
fn system_icds() -> Vec<String> {
    let mut icds: Vec<String> = ICD_DIRS
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .filter_map(|p| p.to_str().map(str::to_owned))
        .collect();
    icds.sort();
    icds
}

/// What the viewer's environment is built from, gathered by [`spawn`].
pub struct EnvInputs<'a> {
    /// The collector's environment.
    pub env: &'a [(OsString, OsString)],
    /// The user the viewer runs as.
    pub target: &'a Target,
    /// The checked runtime directory, if there is one.
    pub runtime: Option<&'a Path>,
    /// Whether `XAUTHORITY` (if set) names a file private to the user.
    pub xauthority_private: bool,
    /// The system's ICD manifests.
    pub icds: &'a [String],
}

/// The viewer's environment: an allowlist (ADR-402 decision 3 (a)). Locale and terminal
/// pass; `HOME` and `USER` come from the user's entry; `XDG_RUNTIME_DIR` is the checked
/// directory; the display passes when the launch preserved it, `XAUTHORITY` only when
/// private to the user; the GPU selectors pass. The Vulkan loader is pinned to the system's
/// manifests, and `XDG_CONFIG_HOME` and `XDG_DATA_HOME` to the system's directories, so no
/// loader settings, layer or driver manifest in the user's home is read, one written after
/// the launch child's checks included. Everything else, every other `VK_*`, `MESA_*`,
/// `WGPU_*`, `LD_*`, `XDG_DATA_*` and `XDG_CONFIG_*` included, is dropped.
#[must_use]
pub fn viewer_env(inputs: &EnvInputs<'_>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = inputs
        .env
        .iter()
        .filter_map(|(k, v)| Some((k.to_str()?, v.to_str()?)))
        .filter(|(k, _)| {
            matches!(*k, "LANG" | "TERM" | "WAYLAND_DISPLAY" | "DISPLAY")
                || k.starts_with("LC_")
                || GPU_SELECTORS.contains(k)
                || (*k == "XAUTHORITY" && inputs.xauthority_private)
        })
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    out.push(("HOME".into(), inputs.target.home.clone()));
    out.push(("USER".into(), inputs.target.name.clone()));
    if let Some(dir) = inputs.runtime.and_then(Path::to_str) {
        out.push(("XDG_RUNTIME_DIR".into(), dir.to_owned()));
    }
    // With no system ICD the loader is pinned to none, so it never falls back to the
    // user's directories.
    let icds = if inputs.icds.is_empty() {
        "/dev/null".to_owned()
    } else {
        inputs.icds.join(":")
    };
    out.push(("VK_DRIVER_FILES".into(), icds.clone()));
    out.push(("VK_ICD_FILENAMES".into(), icds));
    out.push((
        "VK_IMPLICIT_LAYER_PATH".into(),
        IMPLICIT_LAYER_DIRS.join(":"),
    ));
    out.push(("XDG_CONFIG_HOME".into(), "/etc/xdg".into()));
    out.push(("XDG_DATA_HOME".into(), "/usr/share".into()));
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// The running collector and the viewer it started.
pub struct Launched {
    /// The collector's end of the pair.
    pub stream: UnixStream,
    /// The viewer (first the launch child, which execs it in place).
    pub child: Child,
    /// The viewer's standard output and error, which never reach the operator's terminal
    /// directly; [`forward`] copies them to the collector's standard error.
    pub output: std::io::PipeReader,
}

/// Copies the viewer's output to standard error line by line, `viewer: ` before each and
/// every control character but tab replaced, until the viewer closes it.
pub fn forward(output: std::io::PipeReader) {
    use std::io::{BufRead, Read, Write};
    let mut lines = std::io::BufReader::new(output);
    let mut line = Vec::new();
    loop {
        line.clear();
        // A line is cut at 4 KiB; the rest follows as further lines.
        match lines.by_ref().take(4096).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                let shown: String = String::from_utf8_lossy(&line)
                    .trim_end_matches('\n')
                    .chars()
                    .map(|c| if c.is_control() && c != '\t' { '?' } else { c })
                    .collect();
                let _ = writeln!(std::io::stderr(), "viewer: {shown}");
            }
        }
    }
}

/// The real ids and groups of this process.
fn own_ids() -> io::Result<(u32, u32, Vec<u32>)> {
    Ok((
        rustix::process::getuid().as_raw(),
        rustix::process::getgid().as_raw(),
        rustix::process::getgroups()?
            .into_iter()
            .map(rustix::process::Gid::as_raw)
            .collect(),
    ))
}

/// The user a privileged run's viewer, or its own checks, run as.
///
/// # Errors
/// A message naming why no user can be found.
pub fn invoking_user() -> Result<Target, String> {
    let ids = own_ids().map_err(|e| format!("cannot read this process's ids: {e}"))?;
    let read = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
    let from_sudo = (
        std::env::var("SUDO_UID").ok(),
        std::env::var("SUDO_GID").ok(),
    );
    target(
        ids,
        (from_sudo.0.as_deref(), from_sudo.1.as_deref()),
        &read("/etc/passwd")?,
        &read("/etc/group")?,
    )
}

/// The launch child's arguments for `target`.
fn child_command(target: &Target) -> Command {
    let groups: Vec<String> = target.groups.iter().map(u32::to_string).collect();
    let mut command = Command::new("/proc/self/exe");
    command
        .arg0("procscape-collector")
        .arg(CHILD_FLAG)
        .args(["--uid", &target.uid.to_string()])
        .args(["--gid", &target.gid.to_string()])
        .args(["--groups", &groups.join(",")]);
    command
}

/// Starts the viewer at `viewer` as the invoking user over a socket pair. `privileged`
/// makes the child also refuse a collector binary the user can write.
///
/// Runs `/proc/self/exe`, the binary this process runs, never a path someone could have
/// replaced since it started.
///
/// # Errors
/// A message naming what was refused: a relative path, no user to run as, or a failure to
/// make the pair or start the child. The child refuses the rest itself, and its exit is the
/// collector's cue to exit.
pub fn spawn(viewer: &Path, privileged: bool) -> Result<Launched, String> {
    if !viewer.is_absolute() {
        return Err(format!(
            "--viewer must be an absolute path, not {}",
            viewer.display()
        ));
    }
    let target = invoking_user()?;
    let runtime = runtime_dir(target.uid)
        .map_err(|e| eprintln!("procscape-collector: no XDG_RUNTIME_DIR for the viewer: {e}"))
        .ok();
    let env: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    let xauthority_private =
        std::env::var_os("XAUTHORITY").is_some_and(|p| private_file(Path::new(&p), target.uid));
    let env = viewer_env(&EnvInputs {
        env: &env,
        target: &target,
        runtime: runtime.as_deref(),
        xauthority_private,
        icds: &system_icds(),
    });

    let (ours, theirs) = rustix::net::socketpair(
        rustix::net::AddressFamily::UNIX,
        rustix::net::SocketType::STREAM,
        rustix::net::SocketFlags::CLOEXEC,
        None,
    )
    .map_err(|e| format!("cannot make the socket pair: {e}"))?;
    let mut command = child_command(&target);
    command.arg("--viewer").arg(viewer);
    if privileged {
        command.arg("--check-self");
    }
    // The viewer's output goes to a pipe, never to the operator's terminal, which it could
    // otherwise read or push input into.
    let (output, writer) =
        std::io::pipe().map_err(|e| format!("cannot make the viewer's output pipe: {e}"))?;
    let error = writer
        .try_clone()
        .map_err(|e| format!("cannot make the viewer's output pipe: {e}"))?;
    // The child's standard input is the pair's end, which it moves to descriptor 3.
    let child = command
        .env_clear()
        .envs(env)
        .stdin(Stdio::from(theirs))
        .stdout(Stdio::from(writer))
        .stderr(Stdio::from(error))
        .spawn()
        .map_err(|e| format!("cannot start the launch child: {e}"))?;
    Ok(Launched {
        stream: UnixStream::from(ours),
        child,
        output,
    })
}

/// Checks, as the invoking user, that this collector's own binary is not one the user can
/// write (ADR-402 decision 3 (a)): a privileged run from `~/.cargo/bin` is refused.
///
/// # Errors
/// A message naming why the check could not run or what it refused.
pub fn check_self() -> Result<(), String> {
    let target = invoking_user()?;
    let status = child_command(&target)
        .arg("--check-self")
        .env_clear()
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("cannot start the check: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("this collector's binary failed its check (see above)".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const PASSWD: &str = "root:x:0:0::/root:/bin/bash\n\
        aaron:x:1000:1000:Aaron:/home/aaron:/bin/zsh\n\
        broken:x:notanumber:1000::/home/broken:/bin/sh\n\
        grouproot:x:1002:0::/home/gr:/bin/sh\n";
    const GROUP: &str = "root:x:0:\nwheel:x:10:aaron\nvideo:x:985:aaron,other\n\
        aaron:x:1000:\nother:x:1001:otheraaron\nrootish:x:0:grouproot\n";

    #[test]
    fn peer_launch_should_drop_to_sudo_s_user_with_their_groups() {
        let t = target((0, 0, vec![0]), (Some("1000"), Some("1000")), PASSWD, GROUP).unwrap();
        assert_eq!(
            t,
            Target {
                uid: 1000,
                gid: 1000,
                groups: vec![1000, 10, 985],
                name: "aaron".into(),
                home: "/home/aaron".into(),
            }
        );
    }

    #[test]
    fn peer_launch_should_keep_the_real_ids_of_a_setpriv_launch() {
        let t = target(
            (1000, 1000, vec![1000, 10]),
            (Some("4242"), Some("4242")),
            PASSWD,
            GROUP,
        )
        .unwrap();
        assert_eq!((t.uid, t.gid, t.groups), (1000, 1000, vec![1000, 10]));
    }

    #[test]
    fn peer_launch_should_refuse_without_a_user() {
        assert!(target((0, 0, vec![]), (None, None), PASSWD, GROUP).is_err());
        assert!(target((0, 0, vec![]), (Some("1000"), None), PASSWD, GROUP).is_err());
        assert!(target((0, 0, vec![]), (Some("x"), Some("1")), PASSWD, GROUP).is_err());
        assert!(
            target((0, 0, vec![]), (Some("0"), Some("0")), PASSWD, GROUP).is_err(),
            "SUDO_UID 0 is root"
        );
        assert!(
            target((0, 0, vec![]), (Some("4242"), Some("4242")), PASSWD, GROUP).is_err(),
            "no entry"
        );
        assert!(
            target((1000, 0, vec![1000]), (None, None), PASSWD, GROUP).is_err(),
            "gid 0"
        );
        assert!(
            target((1000, 1000, vec![1000, 0]), (None, None), PASSWD, GROUP).is_err(),
            "group 0"
        );
        assert!(
            target((0, 0, vec![]), (Some("1002"), Some("1002")), PASSWD, GROUP).is_err(),
            "a member of group 0"
        );
    }

    fn env(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs
            .iter()
            .map(|(k, v)| (OsString::from(k), OsString::from(v)))
            .collect()
    }

    fn aaron() -> Target {
        Target {
            uid: 1000,
            gid: 1000,
            groups: vec![1000],
            name: "aaron".into(),
            home: "/home/aaron".into(),
        }
    }

    #[test]
    fn peer_launch_should_build_the_environment_from_an_allowlist() {
        let given = env(&[
            ("LANG", "en_US.UTF-8"),
            ("LC_TIME", "en_GB.UTF-8"),
            ("TERM", "xterm-256color"),
            ("HOME", "/root"),
            ("USER", "root"),
            ("XDG_RUNTIME_DIR", "/tmp/evil"),
            ("WAYLAND_DISPLAY", "wayland-0"),
            ("DISPLAY", ":0"),
            ("XAUTHORITY", "/home/aaron/.Xauthority"),
            ("WGPU_BACKEND", "vulkan"),
            ("WGPU_POWER_PREF", "high"),
            ("WGPU_ADAPTER_NAME", "Radeon"),
            ("DRI_PRIME", "1"),
            ("__NV_PRIME_RENDER_OFFLOAD", "1"),
            ("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
            ("MESA_VK_DEVICE_SELECT", "1002:73bf"),
            // Every one of these loads code or redirects what is loaded.
            ("LD_PRELOAD", "/home/aaron/evil.so"),
            ("LD_LIBRARY_PATH", "/home/aaron/lib"),
            ("VK_INSTANCE_LAYERS", "VK_LAYER_evil"),
            ("VK_LAYER_PATH", "/home/aaron/layers"),
            ("VK_ADD_IMPLICIT_LAYER_PATH", "/home/aaron/layers"),
            ("VK_DRIVER_FILES", "/home/aaron/icd.json"),
            ("MESA_LOADER_DRIVER_OVERRIDE", "evil"),
            ("WGPU_DX12_COMPILER", "x"),
            ("XDG_DATA_HOME", "/home/aaron/share"),
            ("XDG_DATA_DIRS", "/home/aaron/share"),
            ("XDG_CONFIG_HOME", "/home/aaron/config"),
            ("XDG_CONFIG_DIRS", "/home/aaron/config"),
            ("PATH", "/home/aaron/bin:/usr/bin"),
            ("RUST_LOG", "trace"),
            ("SUDO_UID", "1000"),
            ("TMUX", "/tmp/tmux-1000/default"),
        ]);
        let target = aaron();
        let built = viewer_env(&EnvInputs {
            env: &given,
            target: &target,
            runtime: Some(Path::new("/run/user/1000")),
            xauthority_private: true,
            icds: &[
                "/usr/share/vulkan/icd.d/radeon_icd.json".into(),
                "/usr/share/vulkan/icd.d/nvidia_icd.json".into(),
            ],
        });
        let icds =
            "/usr/share/vulkan/icd.d/radeon_icd.json:/usr/share/vulkan/icd.d/nvidia_icd.json";
        let expected: Vec<(String, String)> = [
            ("DISPLAY", ":0"),
            ("DRI_PRIME", "1"),
            ("HOME", "/home/aaron"),
            ("LANG", "en_US.UTF-8"),
            ("LC_TIME", "en_GB.UTF-8"),
            ("MESA_VK_DEVICE_SELECT", "1002:73bf"),
            ("TERM", "xterm-256color"),
            ("USER", "aaron"),
            ("VK_DRIVER_FILES", icds),
            ("VK_ICD_FILENAMES", icds),
            (
                "VK_IMPLICIT_LAYER_PATH",
                "/usr/share/vulkan/implicit_layer.d:/etc/vulkan/implicit_layer.d",
            ),
            ("WAYLAND_DISPLAY", "wayland-0"),
            ("WGPU_ADAPTER_NAME", "Radeon"),
            ("WGPU_BACKEND", "vulkan"),
            ("WGPU_POWER_PREF", "high"),
            ("XAUTHORITY", "/home/aaron/.Xauthority"),
            ("XDG_CONFIG_HOME", "/etc/xdg"),
            ("XDG_DATA_HOME", "/usr/share"),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
            ("__GLX_VENDOR_LIBRARY_NAME", "nvidia"),
            ("__NV_PRIME_RENDER_OFFLOAD", "1"),
        ]
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
        assert_eq!(built, expected);
    }

    #[test]
    fn peer_launch_should_drop_what_it_cannot_vouch_for() {
        let given = env(&[("XAUTHORITY", "/tmp/shared"), ("TERM", "dumb")]);
        let target = aaron();
        let built = viewer_env(&EnvInputs {
            env: &given,
            target: &target,
            runtime: None,
            xauthority_private: false,
            icds: &[],
        });
        let keys: Vec<&str> = built.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "HOME",
                "TERM",
                "USER",
                "VK_DRIVER_FILES",
                "VK_ICD_FILENAMES",
                "VK_IMPLICIT_LAYER_PATH",
                "XDG_CONFIG_HOME",
                "XDG_DATA_HOME"
            ]
        );
        assert!(
            built
                .iter()
                .any(|(k, v)| k == "VK_DRIVER_FILES" && v == "/dev/null"),
            "with no system ICD the loader is pinned to none"
        );
    }

    #[test]
    fn peer_launch_should_check_xauthority_and_the_runtime_directory() {
        let dir = std::env::temp_dir().join(format!("procscape-xauth-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("xauth");
        std::fs::write(&file, b"cookie").unwrap();
        let uid = rustix::process::getuid().as_raw();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(private_file(&file, uid));
        assert!(!private_file(&file, uid + 1), "another user's file");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o620)).unwrap();
        assert!(!private_file(&file, uid), "group-writable");
        std::fs::remove_dir_all(dir).unwrap();

        // This test run's own runtime directory, where the host has one.
        if Path::new(&format!("/run/user/{uid}")).is_dir() {
            assert_eq!(
                runtime_dir(uid).unwrap(),
                PathBuf::from(format!("/run/user/{uid}"))
            );
        }
        assert!(runtime_dir(uid + 100_000).is_err());
    }

    #[test]
    fn peer_launch_should_refuse_a_relative_viewer_before_anything_starts() {
        let err = spawn(Path::new("procscape"), true).err().unwrap();
        assert!(err.contains("absolute"), "{err}");
    }
}

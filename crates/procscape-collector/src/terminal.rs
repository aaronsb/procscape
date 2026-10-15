//! Whether the collector's terminal is a known desktop terminal emulator or the console,
//! rather than a multiplexer, a remote shell or a program the user installed (ADR-402
//! decision 3 (b), revised after the implementation security reviews). This is best effort,
//! as the operator chose: desktop terminals still expose what they show to other programs
//! of the user (VTE terminals over the AT-SPI accessibility bus, Alacritty over its IPC
//! socket, Konsole over D-Bus), so no terminal check stops a program of the user reading
//! the code. `--viewer` prints no code and is the safe launch; a stronger authorization flow
//! is #98.
//!
//! The fallback prints its code on the collector's terminal, so anything that can type
//! `code` there and read the reply can take the code. Recognizing such tools by name in the
//! collector's ancestry misses every relay (`ssh localhost` inside tmux, a container's
//! shell, an editor's terminal). So the collector instead finds who holds the other side of
//! its terminal: the process with a `/dev/ptmx` descriptor whose `fdinfo` names the
//! terminal's `tty-index`. It follows only privilege relays (`sudo`, `su`, `run0`,
//! `systemd-run`), which hold a pseudo-terminal of their own and forward the terminal on
//! their standard input, and admits only an allowlist of desktop terminal emulators, each a
//! root-owned binary in a root-owned directory. Everything else (tmux, screen, zellij,
//! abduco, dtach, `sshd`, `script`, VS Code, kitty and `WezTerm` with their remote control,
//! any binary the user installed) is refused. The Linux console is admitted.
//!
//! The same walk tells whether the terminal is an X client, where any client can read its
//! keystrokes and window (ADR-402's X11 rule, on the collector's side too).

use std::{
    collections::HashMap,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

/// A terminal, as `/proc/<pid>/fd/0` names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tty {
    /// `/dev/pts/<n>`, a pseudo-terminal.
    Pts(u32),
    /// `/dev/tty<n>`, a virtual console of the kernel.
    Console(u32),
    /// Anything else: a pipe, a socket, a file, a serial line.
    Other(String),
}

impl Tty {
    /// Reads a descriptor link's text.
    #[must_use]
    pub fn from_link(link: &Path) -> Self {
        let text = link.to_string_lossy();
        if let Some(n) = text.strip_prefix("/dev/pts/").and_then(|n| n.parse().ok()) {
            return Self::Pts(n);
        }
        if let Some(n) = text.strip_prefix("/dev/tty").and_then(|n| n.parse().ok()) {
            return Self::Console(n);
        }
        Self::Other(text.into_owned())
    }
}

/// Known desktop terminal emulators. Admitting one is best effort: it is no multiplexer or
/// remote shell, but other programs of the user may still read it through accessibility,
/// IPC or D-Bus (see the module's documentation). The
/// flag marks those that are always X clients.
const EMULATORS: &[(&str, bool)] = &[
    ("foot", false),
    ("konsole", false),
    ("yakuake", false),
    ("alacritty", false),
    ("gnome-terminal-server", false),
    ("kgx", false),
    ("ptyxis", false),
    ("ptyxis-agent", false),
    ("ghostty", false),
    ("xfce4-terminal", false),
    ("mate-terminal", false),
    ("lxterminal", false),
    ("qterminal", false),
    ("tilix", false),
    ("terminology", false),
    ("sakura", false),
    ("xterm", true),
    ("uxterm", true),
    ("urxvt", true),
    ("urxvtd", true),
    ("rxvt", true),
    ("st", true),
];

/// Privilege relays: each holds a pseudo-terminal for the command it runs and forwards the
/// terminal on its own standard input, so the walk goes on from there.
const RELAYS: &[&str] = &["sudo", "su", "run0", "systemd-run"];

/// How many relays the walk follows before it gives up.
const MAX_HOPS: usize = 8;

/// What the walk needs to know about processes; read from `/proc` by [`ProcTable`].
pub trait Procs {
    /// Processes holding the master side of `/dev/pts/<pts>`.
    fn holders(&self, pts: u32) -> Vec<u32>;
    /// A process's executable name, and whether it is a root-owned file in a root-owned
    /// directory that no group or other user can write.
    fn exe(&self, pid: u32) -> Option<(String, bool)>;
    /// The terminal on a process's standard input.
    fn stdin_tty(&self, pid: u32) -> Option<Tty>;
    /// Whether a process's environment makes it an X client; `None` when unreadable.
    fn x_client(&self, pid: u32) -> Option<bool>;
}

/// The terminal the operator types into, once the walk admits it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terminal {
    /// The emulator's name, or `the Linux console`.
    pub name: String,
    /// Whether it is an X client.
    pub x11: bool,
}

/// Walks from `own` to the terminal emulator behind it, following relays, and admits it
/// only when it is a plain emulator.
///
/// # Errors
/// A message naming what holds the terminal, or why it cannot be told.
pub fn judge(own: &Tty, procs: &impl Procs) -> Result<Terminal, String> {
    let mut tty = own.clone();
    for _ in 0..MAX_HOPS {
        let pts = match tty {
            Tty::Console(n) => {
                return Ok(Terminal {
                    name: format!("the Linux console (tty{n})"),
                    x11: false,
                });
            }
            Tty::Other(what) => return Err(format!("the terminal is {what}, not a terminal")),
            Tty::Pts(n) => n,
        };
        let holders = procs.holders(pts);
        if holders.is_empty() {
            return Err(format!(
                "no readable process holds the other side of /dev/pts/{pts}"
            ));
        }
        let named: Vec<(u32, String, bool)> = holders
            .iter()
            .map(|&pid| {
                procs
                    .exe(pid)
                    .map(|(name, trusted)| (pid, name, trusted))
                    .ok_or_else(|| format!("cannot read process {pid}, which holds /dev/pts/{pts}"))
            })
            .collect::<Result<_, _>>()?;
        if let Some((_, name, _)) = named.iter().find(|(_, _, trusted)| !trusted) {
            return Err(format!(
                "/dev/pts/{pts} is held by {name}, which is not a root-owned system binary"
            ));
        }
        if named
            .iter()
            .all(|(_, name, _)| RELAYS.contains(&name.as_str()))
        {
            let next: Vec<Option<Tty>> = named
                .iter()
                .map(|(pid, _, _)| procs.stdin_tty(*pid))
                .collect();
            match next.first() {
                Some(Some(first)) if next.iter().all(|t| t.as_ref() == Some(first)) => {
                    tty = first.clone();
                    continue;
                }
                _ => return Err(format!("cannot follow the relay holding /dev/pts/{pts}")),
            }
        }
        let emulator = named
            .iter()
            .map(|(pid, name, _)| {
                EMULATORS
                    .iter()
                    .find(|(known, _)| known == name)
                    .map(|&(_, x11_only)| (*pid, name, x11_only))
                    .ok_or_else(|| {
                        format!(
                            "/dev/pts/{pts} is held by {name}, which is not a known desktop terminal emulator; multiplexers, remote shells, editors and programs of the user's own are refused"
                        )
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut x11 = false;
        for (pid, _, x11_only) in &emulator {
            x11 |= *x11_only
                || procs
                    .x_client(*pid)
                    .ok_or_else(|| format!("cannot read the environment of process {pid}"))?;
        }
        return Ok(Terminal {
            name: emulator[0].1.clone(),
            x11,
        });
    }
    Err(format!(
        "more than {MAX_HOPS} relays stand before the terminal"
    ))
}

/// Whether an environment makes a GUI program an X client.
#[must_use]
pub fn x_environment(env: &HashMap<String, String>) -> bool {
    let get = |k: &str| env.get(k).map(String::as_str).unwrap_or_default();
    get("GDK_BACKEND").split(',').next() == Some("x11")
        || get("QT_QPA_PLATFORM").starts_with("xcb")
        || get("WINIT_UNIX_BACKEND") == "x11"
        || (get("WAYLAND_DISPLAY").is_empty() && !get("DISPLAY").is_empty())
}

/// [`Procs`] read from `/proc`, which a privileged collector can read for every process.
pub struct ProcTable {
    masters: HashMap<u32, Vec<u32>>,
}

impl ProcTable {
    /// Scans every process's descriptors for pseudo-terminal masters.
    #[must_use]
    pub fn read() -> Self {
        let mut masters: HashMap<u32, Vec<u32>> = HashMap::new();
        let Ok(procs) = std::fs::read_dir("/proc") else {
            return Self { masters };
        };
        for entry in procs.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<u32>().ok())
            else {
                continue;
            };
            let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
                continue;
            };
            for fd in fds.flatten() {
                let Ok(link) = std::fs::read_link(fd.path()) else {
                    continue;
                };
                if link != Path::new("/dev/ptmx") && link != Path::new("/dev/pts/ptmx") {
                    continue;
                }
                let info = std::fs::read_to_string(format!(
                    "/proc/{pid}/fdinfo/{}",
                    fd.file_name().to_string_lossy()
                ))
                .unwrap_or_default();
                if let Some(index) = tty_index(&info) {
                    masters.entry(index).or_default().push(pid);
                }
            }
        }
        for holders in masters.values_mut() {
            holders.sort_unstable();
            holders.dedup();
        }
        Self { masters }
    }
}

/// The `tty-index` of a pseudo-terminal master's `fdinfo`.
#[must_use]
pub fn tty_index(fdinfo: &str) -> Option<u32> {
    fdinfo
        .lines()
        .find_map(|l| l.strip_prefix("tty-index:"))
        .and_then(|v| v.trim().parse().ok())
}

/// Whether `path` is a root-owned file in a root-owned directory, neither writable by a
/// group or other user.
fn root_owned(path: &Path) -> bool {
    let sealed =
        |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.uid() == 0 && m.mode() & 0o022 == 0);
    sealed(path) && path.parent().is_some_and(sealed)
}

impl Procs for ProcTable {
    fn holders(&self, pts: u32) -> Vec<u32> {
        self.masters.get(&pts).cloned().unwrap_or_default()
    }

    fn exe(&self, pid: u32) -> Option<(String, bool)> {
        let exe: PathBuf = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
        let name = exe.file_name()?.to_string_lossy().into_owned();
        Some((name, root_owned(&exe)))
    }

    fn stdin_tty(&self, pid: u32) -> Option<Tty> {
        std::fs::read_link(format!("/proc/{pid}/fd/0"))
            .ok()
            .map(|l| Tty::from_link(&l))
    }

    fn x_client(&self, pid: u32) -> Option<bool> {
        let raw = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
        let env = raw
            .split(|&b| b == 0)
            .filter_map(|kv| {
                let kv = std::str::from_utf8(kv).ok()?;
                let (k, v) = kv.split_once('=')?;
                Some((k.to_owned(), v.to_owned()))
            })
            .collect();
        Some(x_environment(&env))
    }
}

/// This process's terminal: standard input and output must both be it.
///
/// # Errors
/// Fails when they differ or cannot be read.
pub fn own_tty() -> Result<Tty, String> {
    let read = |fd: u32| {
        std::fs::read_link(format!("/proc/self/fd/{fd}"))
            .map(|l| Tty::from_link(&l))
            .map_err(|e| format!("cannot read descriptor {fd}: {e}"))
    };
    let (input, output) = (read(0)?, read(1)?);
    if input == output {
        Ok(input)
    } else {
        Err("standard input and output are not the same terminal".into())
    }
}

/// The type of this process's login session from systemd-logind (`x11`, `wayland`, `tty`),
/// `None` when there is no session or it cannot be read.
#[must_use]
pub fn session_type() -> Option<String> {
    let id = std::fs::read_to_string("/proc/self/sessionid").ok()?;
    let id = id.trim();
    if id.is_empty() || id == "4294967295" {
        return None;
    }
    session_type_of(&std::fs::read_to_string(format!("/run/systemd/sessions/{id}")).ok()?)
}

/// The `TYPE=` of a logind session file.
#[must_use]
pub fn session_type_of(file: &str) -> Option<String> {
    file.lines()
        .find_map(|l| l.strip_prefix("TYPE="))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        masters: HashMap<u32, Vec<u32>>,
        exes: HashMap<u32, (&'static str, bool)>,
        stdin: HashMap<u32, Tty>,
        x: HashMap<u32, bool>,
    }

    impl Fake {
        fn holds(mut self, pid: u32, name: &'static str, pts: u32) -> Self {
            self.masters.entry(pts).or_default().push(pid);
            self.exes.insert(pid, (name, true));
            self
        }
        fn untrusted(mut self, pid: u32) -> Self {
            self.exes.get_mut(&pid).unwrap().1 = false;
            self
        }
        fn input(mut self, pid: u32, tty: Tty) -> Self {
            self.stdin.insert(pid, tty);
            self
        }
        fn x(mut self, pid: u32, x: bool) -> Self {
            self.x.insert(pid, x);
            self
        }
    }

    impl Procs for Fake {
        fn holders(&self, pts: u32) -> Vec<u32> {
            self.masters.get(&pts).cloned().unwrap_or_default()
        }
        fn exe(&self, pid: u32) -> Option<(String, bool)> {
            self.exes.get(&pid).map(|(n, t)| ((*n).to_owned(), *t))
        }
        fn stdin_tty(&self, pid: u32) -> Option<Tty> {
            self.stdin.get(&pid).cloned()
        }
        fn x_client(&self, pid: u32) -> Option<bool> {
            self.x.get(&pid).copied()
        }
    }

    #[test]
    fn peer_terminal_should_admit_a_plain_emulator_behind_sudo() {
        // foot holds pts/3; sudo (use_pty) holds pts/7 and reads pts/3.
        let procs = Fake::default()
            .holds(100, "foot", 3)
            .x(100, false)
            .holds(200, "sudo", 7)
            .input(200, Tty::Pts(3));
        assert_eq!(
            judge(&Tty::Pts(7), &procs),
            Ok(Terminal {
                name: "foot".into(),
                x11: false
            })
        );
        assert!(judge(&Tty::Pts(3), &procs).is_ok(), "without use_pty");
    }

    #[test]
    fn peer_terminal_should_admit_the_console() {
        assert!(judge(&Tty::Console(2), &Fake::default()).is_ok());
    }

    #[test]
    fn peer_terminal_should_refuse_multiplexers_and_relays_it_cannot_vouch_for() {
        for name in [
            "tmux",
            "screen",
            "zellij",
            "abduco",
            "dtach",
            "sshd",
            "sshd-session",
            "script",
            "code",
            "kitty",
            "wezterm-gui",
            "conmon",
            "containerd-shim",
        ] {
            let procs = Fake::default().holds(100, name, 3).x(100, false);
            let err = judge(&Tty::Pts(3), &procs).unwrap_err();
            assert!(err.contains(name), "{name}: {err}");
        }
    }

    #[test]
    fn peer_terminal_should_refuse_ssh_localhost_inside_tmux() {
        // tmux holds pts/3 (the user's shell), ssh runs in it, sshd holds pts/9 for the
        // remote shell, in which sudo holds pts/12 for the collector.
        let procs = Fake::default()
            .holds(1, "tmux", 3)
            .holds(2, "sshd-session", 9)
            .input(2, Tty::Other("socket:[42]".into()))
            .holds(3, "sudo", 12)
            .input(3, Tty::Pts(9));
        let err = judge(&Tty::Pts(12), &procs).unwrap_err();
        assert!(err.contains("sshd-session"), "{err}");
    }

    #[test]
    fn peer_terminal_should_refuse_a_relay_running_under_a_multiplexer() {
        let procs = Fake::default()
            .holds(1, "zellij", 3)
            .holds(2, "run0", 7)
            .input(2, Tty::Pts(3));
        assert!(judge(&Tty::Pts(7), &procs).unwrap_err().contains("zellij"));
    }

    #[test]
    fn peer_terminal_should_refuse_a_user_installed_emulator() {
        // A copy of tmux named foot in the user's tree is not a root-owned binary.
        let procs = Fake::default()
            .holds(100, "foot", 3)
            .untrusted(100)
            .x(100, false);
        assert!(
            judge(&Tty::Pts(3), &procs)
                .unwrap_err()
                .contains("root-owned")
        );
    }

    #[test]
    fn peer_terminal_should_refuse_a_master_shared_with_anything_else() {
        let procs = Fake::default()
            .holds(100, "foot", 3)
            .x(100, false)
            .holds(101, "dtach", 3);
        assert!(judge(&Tty::Pts(3), &procs).unwrap_err().contains("dtach"));
    }

    #[test]
    fn peer_terminal_should_fail_closed() {
        assert!(judge(&Tty::Pts(3), &Fake::default()).is_err(), "no holder");
        assert!(
            judge(&Tty::Other("pipe:[1]".into()), &Fake::default()).is_err(),
            "not a terminal"
        );
        let unreadable_env = Fake::default().holds(100, "foot", 3);
        assert!(judge(&Tty::Pts(3), &unreadable_env).is_err());
        let lost_relay = Fake::default().holds(1, "sudo", 7);
        assert!(judge(&Tty::Pts(7), &lost_relay).is_err());
        let mut looping = Fake::default().holds(1, "sudo", 7).input(1, Tty::Pts(7));
        looping.exes.insert(1, ("sudo", true));
        assert!(judge(&Tty::Pts(7), &looping).is_err(), "a relay loop ends");
    }

    #[test]
    fn peer_terminal_should_tell_an_x_client() {
        let xterm = Fake::default().holds(1, "xterm", 3).x(1, false);
        assert!(judge(&Tty::Pts(3), &xterm).unwrap().x11, "always X");
        let gtk_on_x = Fake::default()
            .holds(1, "gnome-terminal-server", 3)
            .x(1, true);
        assert!(judge(&Tty::Pts(3), &gtk_on_x).unwrap().x11);
        let env = |pairs: &[(&str, &str)]| {
            pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect::<HashMap<_, _>>()
        };
        assert!(x_environment(&env(&[("DISPLAY", ":0")])));
        assert!(x_environment(&env(&[
            ("WAYLAND_DISPLAY", "wayland-0"),
            ("GDK_BACKEND", "x11")
        ])));
        assert!(x_environment(&env(&[
            ("WAYLAND_DISPLAY", "w"),
            ("QT_QPA_PLATFORM", "xcb")
        ])));
        assert!(!x_environment(&env(&[
            ("WAYLAND_DISPLAY", "w"),
            ("DISPLAY", ":0")
        ])));
        assert!(!x_environment(&env(&[
            ("WAYLAND_DISPLAY", "w"),
            ("GDK_BACKEND", "wayland,x11")
        ])));
    }

    #[test]
    fn peer_terminal_should_parse_links_fdinfo_and_sessions() {
        assert_eq!(Tty::from_link(Path::new("/dev/pts/12")), Tty::Pts(12));
        assert_eq!(Tty::from_link(Path::new("/dev/tty3")), Tty::Console(3));
        assert!(matches!(
            Tty::from_link(Path::new("/dev/ttyS0")),
            Tty::Other(_)
        ));
        assert!(matches!(
            Tty::from_link(Path::new("pipe:[9]")),
            Tty::Other(_)
        ));
        assert_eq!(
            tty_index("pos:\t0\nflags:\t02\nmnt_id:\t9\nino:\t1\ntty-index:\t7\n"),
            Some(7)
        );
        assert_eq!(tty_index("pos:\t0\n"), None);
        assert_eq!(
            session_type_of("UID=1000\nTYPE=x11\nCLASS=user\n").as_deref(),
            Some("x11")
        );
        assert_eq!(session_type_of("UID=1000\n"), None);
    }

    #[test]
    fn peer_terminal_should_read_this_host_s_table() {
        // Unprivileged it sees the user's own processes; it must not fail on the rest.
        let table = ProcTable::read();
        let _ = table.holders(0);
        assert!(table.exe(std::process::id()).is_some());
    }
}

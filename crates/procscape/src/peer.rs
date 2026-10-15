//! The viewer's side of a privileged collector's restricted peer (ADR-402 decision 3).
//!
//! - [`adopt`] takes the socket pair a collector started this viewer with
//!   (`--collector-fd`), marked close-on-exec at once.
//! - [`DevGate`] keeps the dev socket closed for a privileged link: a viewer started with
//!   `--collector-fd` never opens it, and one about to send a fallback code closes all of it
//!   first, or refuses to send the code.
//! - [`verify_server`] checks, before the viewer asks for a code, that the socket it
//!   reached is served by a privileged collector and not by an impostor.
//! - [`x11`] tells whether the session lets other clients read this window and its input,
//!   where the viewer refuses to send a code and warns on any privileged link.
//! - [`prompt_code`] asks the operator for the code on this viewer's terminal.

use std::{
    io::{self, BufRead, IsTerminal, Write},
    os::unix::net::UnixStream,
    sync::Mutex,
};

use procscape_protocol::{CODE_LEN, local_socket};

/// Takes descriptor `fd`, the socket pair the collector started this viewer with, marking it
/// close-on-exec so nothing the viewer starts inherits it. Called once, right after the
/// viewer makes itself non-dumpable and reads its arguments.
///
/// # Errors
/// Fails unless `fd` is above standard error and open on a socket.
pub fn adopt(fd: i32) -> Result<UnixStream, String> {
    if fd < 3 {
        return Err(format!("--collector-fd {fd} is a standard stream"));
    }
    // Checked through /proc before taking ownership, so a closed or non-socket descriptor
    // is refused without ever being owned.
    let target = std::fs::read_link(format!("/proc/self/fd/{fd}"))
        .map_err(|e| format!("--collector-fd {fd}: {e}"))?;
    if !target.to_string_lossy().starts_with("socket:") {
        return Err(format!("--collector-fd {fd} is not a socket"));
    }
    let owned = take(fd);
    rustix::io::fcntl_setfd(&owned, rustix::io::FdFlags::CLOEXEC)
        .map_err(|e| format!("--collector-fd {fd}: {e}"))?;
    Ok(UnixStream::from(owned))
}

/// Owns descriptor `fd`.
#[allow(unsafe_code)]
fn take(fd: i32) -> std::os::fd::OwnedFd {
    use std::os::fd::FromRawFd;
    // SAFETY: `fd` was handed to this process by the collector that started it, which put
    // the socket pair's end there and nothing else; [`adopt`] checked it is open on a
    // socket. This runs once, among main's first statements, before the viewer starts any
    // thread or opens anything, so no other owner of `fd` exists in this process, and the
    // returned `OwnedFd` is the only one.
    unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) }
}

/// What closes the dev socket and everything it accepted.
pub type Closer = Box<dyn FnOnce() -> io::Result<()> + Send>;

/// Whether the viewer's dev socket may be open. Closing is one way: once closed, nothing
/// opens it again for the life of the viewer.
pub struct DevGate(Mutex<Gate>);

enum Gate {
    /// The socket may open; holds what closes it once it has.
    Open(Option<Closer>),
    /// Closed for good.
    Closed,
}

impl DevGate {
    /// A gate the dev socket may open through.
    #[must_use]
    pub fn open() -> Self {
        Self(Mutex::new(Gate::Open(None)))
    }

    /// A gate already closed: a viewer started by a privileged collector never opens its dev
    /// socket.
    #[must_use]
    pub fn closed() -> Self {
        Self(Mutex::new(Gate::Closed))
    }

    /// Opens the dev socket with `open`, unless the gate is closed; holds the gate while
    /// `open` runs, so a close waits for it. Returns whether it opened.
    ///
    /// # Errors
    /// Whatever `open` fails with.
    #[cfg(any(feature = "dev", test))]
    pub fn open_with(&self, open: impl FnOnce() -> io::Result<Closer>) -> io::Result<bool> {
        let mut state = self
            .0
            .lock()
            .map_err(|_| io::Error::other("dev gate poisoned"))?;
        match &mut *state {
            Gate::Closed => Ok(false),
            Gate::Open(closer) => {
                *closer = Some(open()?);
                Ok(true)
            }
        }
    }

    /// Closes the gate, and the dev socket if it is open.
    ///
    /// # Errors
    /// Fails if any step of closing the socket fails; the gate stays closed regardless, and
    /// the caller must not link to a privileged collector.
    pub fn close(&self) -> io::Result<()> {
        let mut state = self
            .0
            .lock()
            .map_err(|_| io::Error::other("dev gate poisoned"))?;
        match std::mem::replace(&mut *state, Gate::Closed) {
            Gate::Open(Some(closer)) => closer(),
            Gate::Open(None) | Gate::Closed => Ok(()),
        }
    }
}

/// `CAP_SYS_PTRACE`'s bit in a status file's capability masks.
const CAP_SYS_PTRACE: u64 = 1 << 19;

/// What the viewer read about the process serving a socket.
pub struct Server<'a> {
    /// The socket's `SO_PEERCRED`: pid, uid and gid.
    pub cred: (u32, u32, u32),
    /// The pid the server's `Hello` named.
    pub hello_pid: u32,
    /// This viewer's uid.
    pub own_uid: u32,
    /// `/proc/<pid>/status`.
    pub status: &'a str,
}

fn status_ids(status: &str, name: &str) -> Option<Vec<u32>> {
    status
        .lines()
        .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))?
        .split_whitespace()
        .map(|v| v.parse().ok())
        .collect()
}

/// Whether `server` is a privileged collector (ADR-402 decision 3 (b)), checked before the
/// viewer asks the operator for a code:
/// - its `SO_PEERCRED` pid is the pid its `Hello` named;
/// - its `SO_PEERCRED` uid is this viewer's (the `setpriv` launch) or 0 (the `sudo` launch),
///   and all four of its uids now are that uid and all four gids one gid;
/// - it holds `CAP_SYS_PTRACE` in its effective set;
/// - when it runs as this viewer's uid, it also holds `CAP_SYS_PTRACE` in its ambient set,
///   as the `setpriv` launch grants it. A program that listened as the user and then
///   borrowed capabilities by exec'ing a setuid or file-capability binary has an empty
///   ambient set: the kernel clears it on such an exec. A uid of 0 needs no such proof: an
///   unprivileged program cannot listen as root.
///
/// The record asked for `/proc/<pid>/exe` to be a root-owned `procscape-collector`. That
/// link is closed to an unprivileged viewer for every non-dumpable process, the genuine
/// collector included, so the check cannot be made. The process name, which any program
/// can set, carries no weight and is not checked.
///
/// # Errors
/// A message naming the first check that failed.
pub fn check_server(server: &Server<'_>) -> Result<(), String> {
    let (pid, uid, _) = server.cred;
    if pid != server.hello_pid {
        return Err(format!(
            "the socket is served by pid {pid}, but its Hello names pid {}",
            server.hello_pid
        ));
    }
    if uid != server.own_uid && uid != 0 {
        return Err(format!("the socket is served by uid {uid}"));
    }
    let uids = status_ids(server.status, "Uid").ok_or("the server's status does not parse")?;
    let gids = status_ids(server.status, "Gid").ok_or("the server's status does not parse")?;
    if uids.len() != 4 || uids.iter().any(|&u| u != uid) {
        return Err(format!(
            "the server listened as uid {uid} but now runs with uids {uids:?}"
        ));
    }
    if gids.len() != 4 || gids.iter().any(|&g| g != gids[0]) {
        return Err(format!("the server runs with mixed gids {gids:?}"));
    }
    let caps = |name: &str| {
        server
            .status
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))
            .and_then(|v| u64::from_str_radix(v.trim(), 16).ok())
            .ok_or("the server's status does not parse")
    };
    if caps("CapEff")? & CAP_SYS_PTRACE == 0 {
        return Err("the server holds no CAP_SYS_PTRACE: it is not a privileged collector".into());
    }
    if uid != 0 && caps("CapAmb")? & CAP_SYS_PTRACE == 0 {
        return Err(
            "the server holds CAP_SYS_PTRACE but not as an ambient capability, as a program that borrowed it through a setuid or file-capability exec would".into(),
        );
    }
    Ok(())
}

/// Reads what [`check_server`] judges about the process serving `stream`, and judges it.
///
/// # Errors
/// A message naming why the server is refused.
pub fn verify_server(stream: &UnixStream, hello_pid: u32) -> Result<(), String> {
    let cred = local_socket::peer_cred(stream).ok_or("cannot read the socket's peer")?;
    let pid = cred.0;
    let status = std::fs::read_to_string(format!("/proc/{pid}/status"))
        .map_err(|e| format!("cannot read the server's status: {e}"))?;
    check_server(&Server {
        cred,
        hello_pid,
        own_uid: rustix::process::getuid().as_raw(),
        status: &status,
    })
}

/// Whether the viewer's window would be an X11 one, where any client can read keystrokes,
/// capture windows and inject input: an X11 session, or no Wayland display beside an X one.
#[must_use]
pub fn x11(var: impl Fn(&str) -> Option<String>) -> bool {
    let set = |k: &str| var(k).is_some_and(|v| !v.is_empty());
    var("XDG_SESSION_TYPE").is_some_and(|v| v == "x11")
        || var("WINIT_UNIX_BACKEND").is_some_and(|v| v == "x11")
        || (!set("WAYLAND_DISPLAY") && set("DISPLAY"))
}

/// Whether this viewer's session is X11, from its environment.
#[must_use]
pub fn x11_session() -> bool {
    x11(|k| std::env::var(k).ok())
}

/// The display system the viewer's window actually uses, as winit chose it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    /// An X server, `XWayland` included: any client can read this window and its input.
    X11,
    /// A Wayland compositor.
    Wayland,
    /// Offscreen, with no window.
    Headless,
    /// Something else.
    Other,
}

impl Backend {
    /// The backend a window's display handle names, from its `Debug` form
    /// (`Xlib(...)`, `Xcb(...)`, `Wayland(...)`), as Bevy does not re-export its type.
    #[must_use]
    pub fn of_display_handle(debug: &str) -> Self {
        if debug.starts_with("Xlib") || debug.starts_with("Xcb") {
            Self::X11
        } else if debug.starts_with("Wayland") {
            Self::Wayland
        } else {
            Self::Other
        }
    }
}

/// The pid tracing this process, from `/proc/self/status`; 0 when none.
///
/// # Errors
/// Fails when the status cannot be read or has no `TracerPid`.
pub fn tracer() -> Result<u32, String> {
    let status = std::fs::read_to_string("/proc/self/status").map_err(|e| e.to_string())?;
    tracer_of(&status).ok_or_else(|| "this process's status has no TracerPid".into())
}

/// The `TracerPid` of a status file.
#[must_use]
pub fn tracer_of(status: &str) -> Option<u32> {
    status
        .lines()
        .find_map(|l| l.strip_prefix("TracerPid:"))
        .and_then(|v| v.trim().parse().ok())
}

/// The code's alphabet, as the collector prints it.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The code as typed, normalized: case and separators ignored, and O, I and L read as the
/// digits they are mistaken for. `None` unless it is eight symbols of the alphabet.
#[must_use]
pub fn parse_code(typed: &str) -> Option<[u8; CODE_LEN]> {
    let symbols: Vec<u8> = typed
        .bytes()
        .filter(|b| !matches!(b, b' ' | b'-' | b'\t' | b'\r' | b'\n'))
        .map(|b| match b.to_ascii_uppercase() {
            b'O' => b'0',
            b'I' | b'L' => b'1',
            other => other,
        })
        .collect();
    let code: [u8; CODE_LEN] = symbols.try_into().ok()?;
    code.iter().all(|c| ALPHABET.contains(c)).then_some(code)
}

/// Asks the operator for the code on this viewer's terminal, with echo off so it does not
/// stay on the screen.
///
/// # Errors
/// Fails when standard input is not a terminal or the read fails.
pub fn prompt_code(collector_pid: u32, note: &str) -> Result<[u8; CODE_LEN], String> {
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        return Err(
            "the privileged collector needs a code, and this viewer has no terminal to ask for it on; start the viewer from a terminal, or start the collector with --viewer".into(),
        );
    }
    let mut err = std::io::stderr();
    let _ = write!(
        err,
        "procscape: the privileged collector (pid {collector_pid}) admits one viewer by code.{note}\nType `code` in the collector's terminal, then enter the code here: "
    );
    let _ = err.flush();
    let saved = rustix::termios::tcgetattr(&stdin).ok();
    if let Some(mut quiet) = saved.clone() {
        quiet.local_modes.remove(rustix::termios::LocalModes::ECHO);
        let _ = rustix::termios::tcsetattr(&stdin, rustix::termios::OptionalActions::Now, &quiet);
    }
    let mut line = String::new();
    let read = stdin.lock().read_line(&mut line);
    if let Some(saved) = saved {
        let _ = rustix::termios::tcsetattr(&stdin, rustix::termios::OptionalActions::Now, &saved);
    }
    let _ = writeln!(err);
    read.map_err(|e| e.to_string())?;
    let code = parse_code(&line);
    line.clear();
    code.ok_or_else(|| "that is not a code: eight letters and digits".into())
}

#[cfg(test)]
mod tests;

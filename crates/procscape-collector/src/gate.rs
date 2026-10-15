//! The fallback code that admits one viewer to a privileged collector started without
//! `--viewer` (ADR-402 decision 3 (b)).
//!
//! Nothing is admitted until the operator types `code` on the collector's terminal. The
//! collector then prints one code: 8 characters from a 32-symbol alphabet (40 bits) drawn
//! from `getrandom`, good for 60 s and for one admission, and never written to a file or a
//! log. One viewer is admitted at a time. At most two unadmitted connections are held at
//! once, each closed after 10 s without a correct code or after three wrong ones; ten wrong
//! codes in all stop admission until the collector restarts.
//!
//! A program of the user that can drive the collector's terminal could type `code` and
//! read the reply, so the fallback is refused unless the terminal is one only the operator
//! types into ([`crate::terminal`]): the process holding its other side, past any privilege
//! relay, must be a known desktop terminal emulator, and neither it nor the login session may
//! be X11. That is best effort: such a terminal still exposes its text to other programs of
//! the user (ADR-402, Revisions); `--viewer` prints no code.
//! Known multiplexers anywhere in the collector's ancestry are refused as well.

use std::{
    io::{self, BufRead, IsTerminal, Write},
    sync::Mutex,
    time::{Duration, Instant},
};

use procscape_protocol::{CODE_LEN, Refusal};

/// The code's alphabet: Crockford's base 32, without I, L, O and U.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The fallback's limits; [`Limits::RECORD`] holds the values ADR-402 decides.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// How long an issued code stays good.
    pub expiry: Duration,
    /// How long an unadmitted connection may take to present a correct code.
    pub pre_code: Duration,
    /// Unadmitted connections held at once.
    pub unadmitted: usize,
    /// Wrong codes one connection may present.
    pub per_connection: u8,
    /// Wrong codes in all before admission stops.
    pub total: u32,
}

impl Limits {
    /// ADR-402 decision 3 (b).
    pub const RECORD: Self = Self {
        expiry: Duration::from_mins(1),
        pre_code: Duration::from_secs(10),
        unadmitted: 2,
        per_connection: 3,
        total: 10,
    };
}

/// What a code presented to the gate does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Admitted: the code is spent and the connection is the one viewer.
    Admitted,
    /// Refused.
    Refused(Refusal),
}

/// A new connection's place at the gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Held; it may present a code.
    Held,
    /// Held only to be told that another viewer is admitted.
    Busy,
    /// Not held: the unadmitted slots are full, so it is closed at once.
    Full,
}

/// The admission state of a privileged collector's fallback socket.
#[derive(Debug)]
pub struct Gate {
    limits: Limits,
    code: Option<([u8; CODE_LEN], Instant)>,
    wrong: u32,
    admitted: bool,
    unadmitted: usize,
}

impl Gate {
    /// A gate with no code issued and no one admitted.
    #[must_use]
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            code: None,
            wrong: 0,
            admitted: false,
            unadmitted: 0,
        }
    }

    /// The limits this gate enforces.
    #[must_use]
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Whether ten wrong codes have stopped admission.
    #[must_use]
    pub fn stopped(&self) -> bool {
        self.wrong >= self.limits.total
    }

    /// Issues a fresh code at `now`, replacing any outstanding one.
    ///
    /// # Errors
    /// Fails when admission has stopped or `getrandom` fails.
    pub fn issue(&mut self, now: Instant) -> io::Result<[u8; CODE_LEN]> {
        if self.stopped() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "admission stopped after ten wrong codes; restart the collector",
            ));
        }
        let code = fresh_code()?;
        self.code = Some((code, now));
        Ok(code)
    }

    /// Takes a new connection's place at the gate.
    pub fn hold(&mut self) -> Hold {
        if self.unadmitted >= self.limits.unadmitted {
            return Hold::Full;
        }
        self.unadmitted += 1;
        if self.admitted {
            Hold::Busy
        } else {
            Hold::Held
        }
    }

    /// Gives back the place of a connection that was not admitted.
    pub fn release(&mut self) {
        self.unadmitted = self.unadmitted.saturating_sub(1);
    }

    /// The admitted viewer disconnected; another may be admitted.
    pub fn viewer_gone(&mut self) {
        self.admitted = false;
    }

    /// Checks a code presented at `now` by a held connection.
    pub fn present(&mut self, code: [u8; CODE_LEN], now: Instant) -> Verdict {
        if self.stopped() {
            return Verdict::Refused(Refusal::Stopped);
        }
        if self.admitted {
            return Verdict::Refused(Refusal::Busy);
        }
        let good = self.code.is_some_and(|(issued, at)| {
            now.saturating_duration_since(at) < self.limits.expiry && same(issued, code)
        });
        if good {
            self.code = None;
            self.admitted = true;
            self.release();
            return Verdict::Admitted;
        }
        self.wrong += 1;
        if self.stopped() {
            // An outstanding code is dead too: nothing can be admitted until a restart.
            self.code = None;
            eprintln!(
                "procscape-collector: ten wrong codes; admission stopped until the collector restarts"
            );
            return Verdict::Refused(Refusal::Stopped);
        }
        Verdict::Refused(Refusal::Wrong)
    }
}

/// Compares two codes without stopping at the first difference.
fn same(a: [u8; CODE_LEN], b: [u8; CODE_LEN]) -> bool {
    a.iter().zip(&b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Eight symbols of 5 bits each from 40 random bits.
fn fresh_code() -> io::Result<[u8; CODE_LEN]> {
    let mut bits = [0u8; 5];
    let mut filled = 0;
    // getrandom may return fewer bytes than asked for; every byte must be random.
    while filled < bits.len() {
        let got =
            rustix::rand::getrandom(&mut bits[filled..], rustix::rand::GetRandomFlags::empty())?;
        if got == 0 {
            return Err(io::Error::other("getrandom returned no bytes"));
        }
        filled += got;
    }
    Ok(encode(bits))
}

fn encode(bits: [u8; 5]) -> [u8; CODE_LEN] {
    let n = bits.iter().fold(0u64, |n, &b| (n << 8) | u64::from(b));
    std::array::from_fn(|i| ALPHABET[((n >> (35 - 5 * i)) & 31) as usize])
}

/// Terminals, multiplexers and editors through which another program of the user can type
/// into the collector's terminal and read it back: tmux, screen, `WezTerm` (GUI and mux
/// server), kitty, zellij, abduco, dtach and VS Code. Matched against an ancestor's
/// executable name and its `comm`, which the kernel cuts to 15 bytes; screen's executable is
/// often versioned (`screen-4.9.1`). A second line of defence: [`refusal`] also walks the
/// terminal itself, which catches these behind relays and anything not named here.
#[must_use]
pub fn multiplexer(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower == "tmux" || lower.starts_with("tmux:") {
        Some("tmux")
    } else if lower == "screen" || lower.starts_with("screen-") {
        Some("screen")
    } else if lower == "wezterm-gui" {
        Some("wezterm-gui")
    } else if lower == "wezterm-mux-server" || lower == "wezterm-mux-ser" {
        Some("wezterm-mux-server")
    } else if lower == "kitty" {
        Some("kitty")
    } else if lower == "zellij" {
        Some("zellij")
    } else if lower == "abduco" {
        Some("abduco")
    } else if lower == "dtach" {
        Some("dtach")
    } else if matches!(lower.as_str(), "code" | "code-oss" | "codium") {
        Some("VS Code")
    } else {
        None
    }
}

/// The first multiplexer among the names of this process's ancestors.
#[must_use]
pub fn multiplexer_among<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<&'static str> {
    names.into_iter().find_map(multiplexer)
}

/// The parent pid from a `/proc/PID/stat` line, read after the command name's last `)`.
fn parent_of(stat: &str) -> Option<u32> {
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(1)?.parse().ok()
}

/// The `comm` and executable name of every ancestor of this process, nearest first, read
/// from `/proc` (not from `TMUX` or `STY`, which `sudo` drops).
///
/// # Errors
/// Fails if an ancestor's `stat` cannot be read; the caller refuses the fallback then.
pub fn ancestry() -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    let mut pid = parent_of(&std::fs::read_to_string("/proc/self/stat")?)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "unreadable stat"))?;
    // Bounded by pid_max in principle; 4,096 levels is far past any real ancestry.
    for _ in 0..4096 {
        if pid == 0 {
            return Ok(names);
        }
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))?;
        if let Ok(comm) = std::fs::read_to_string(format!("/proc/{pid}/comm")) {
            names.push(comm.trim_end_matches('\n').to_owned());
        }
        if let Ok(exe) = std::fs::read_link(format!("/proc/{pid}/exe"))
            && let Some(name) = exe.file_name()
        {
            names.push(name.to_string_lossy().into_owned());
        }
        pid = parent_of(&stat)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "unreadable stat"))?;
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "ancestry deeper than 4,096",
    ))
}

/// Why the fallback must be refused in this process's terminal, if it must: standard input
/// and output are not one terminal; a known multiplexer is among its ancestors; the
/// terminal's other side is held by anything but a known desktop terminal emulator, past privilege
/// relays; or the terminal or the login session is X11.
#[must_use]
pub fn refusal() -> Option<String> {
    let advice = "start the collector with --viewer <absolute path to the installed viewer>, which prints no code";
    why_not().map(|why| format!("{why}; {advice}"))
}

fn why_not() -> Option<String> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Some(
            "the code is printed on a terminal, and standard input or output is not one".into(),
        );
    }
    match ancestry() {
        Err(e) => return Some(format!("cannot read this process's ancestry ({e})")),
        Ok(names) => {
            if let Some(m) = multiplexer_among(names.iter().map(String::as_str)) {
                return Some(format!(
                    "running under {m}, which lets other programs type into this terminal and read it"
                ));
            }
        }
    }
    let own = match crate::terminal::own_tty() {
        Ok(own) => own,
        Err(e) => return Some(e),
    };
    let terminal = match crate::terminal::judge(&own, &crate::terminal::ProcTable::read()) {
        Ok(terminal) => terminal,
        Err(e) => return Some(e),
    };
    if terminal.x11 {
        return Some(format!(
            "{} is an X client, and under X11 any client can read what is typed into it",
            terminal.name
        ));
    }
    if crate::terminal::session_type().as_deref() == Some("x11") {
        return Some(
            "the login session is X11, where any client can read keystrokes and windows".into(),
        );
    }
    None
}

/// Reads the operator's commands from standard input: `code` prints a fresh code to the
/// terminal (never to the log on standard error). Runs until standard input closes.
pub fn serve_terminal(gate: &Mutex<Gate>) {
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { return };
        match line.trim() {
            "" => {}
            "code" => {
                // The ancestry is read again: a terminal the collector now sits under
                // after reparenting is caught as well as one at startup.
                if let Some(why) = refusal() {
                    eprintln!("procscape-collector: no code: {why}");
                    continue;
                }
                let issued = gate.lock().map_err(|_| io::Error::other("gate poisoned"));
                match issued.and_then(|mut g| g.issue(Instant::now())) {
                    Ok(code) => {
                        let mut out = std::io::stdout().lock();
                        let _ = writeln!(
                            out,
                            "code {} (good for 60 s and one viewer)",
                            String::from_utf8_lossy(&code)
                        );
                        let _ = out.flush();
                    }
                    Err(e) => eprintln!("procscape-collector: no code: {e}"),
                }
            }
            other => eprintln!(
                "procscape-collector: unknown command {other:?}; type `code` for a viewer's code"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits::RECORD;

    #[test]
    fn peer_code_should_draw_eight_symbols_from_the_alphabet() {
        let a = fresh_code().unwrap();
        let b = fresh_code().unwrap();
        assert!(a.iter().chain(&b).all(|c| ALPHABET.contains(c)));
        assert_ne!(a, b, "40 random bits do not repeat");
        assert_eq!(encode([0; 5]), *b"00000000");
        assert_eq!(encode([0xff; 5]), *b"ZZZZZZZZ");
        assert_eq!(encode([0x08, 0x86, 0x42, 0x98, 0xe8]), *b"12345678");
    }

    #[test]
    fn peer_code_should_admit_nothing_before_one_is_asked_for() {
        let mut gate = Gate::new(LIMITS);
        assert_eq!(gate.hold(), Hold::Held);
        assert_eq!(
            gate.present(*b"00000000", Instant::now()),
            Verdict::Refused(Refusal::Wrong)
        );
    }

    #[test]
    fn peer_code_should_admit_once_then_be_spent() {
        let mut gate = Gate::new(LIMITS);
        let now = Instant::now();
        let code = gate.issue(now).unwrap();
        assert_eq!(gate.hold(), Hold::Held);
        assert_eq!(gate.present(code, now), Verdict::Admitted);
        assert_eq!(gate.hold(), Hold::Busy, "one viewer at a time");
        assert_eq!(gate.present(code, now), Verdict::Refused(Refusal::Busy));
        gate.release();
        gate.viewer_gone();
        assert_eq!(gate.hold(), Hold::Held);
        assert_eq!(
            gate.present(code, now),
            Verdict::Refused(Refusal::Wrong),
            "a spent code admits no one"
        );
    }

    #[test]
    fn peer_code_should_expire_after_a_minute() {
        let mut gate = Gate::new(LIMITS);
        let issued = Instant::now();
        let code = gate.issue(issued).unwrap();
        gate.hold();
        assert_eq!(
            gate.present(code, issued + Duration::from_mins(1)),
            Verdict::Refused(Refusal::Wrong)
        );
        let code = gate.issue(issued).unwrap();
        assert_eq!(
            gate.present(code, issued + Duration::from_secs(59)),
            Verdict::Admitted
        );
    }

    #[test]
    fn peer_code_should_replace_an_outstanding_code() {
        let mut gate = Gate::new(LIMITS);
        let now = Instant::now();
        let old = gate.issue(now).unwrap();
        let new = gate.issue(now).unwrap();
        gate.hold();
        assert_eq!(gate.present(old, now), Verdict::Refused(Refusal::Wrong));
        assert_eq!(gate.present(new, now), Verdict::Admitted);
    }

    #[test]
    fn peer_code_should_hold_at_most_two_unadmitted() {
        let mut gate = Gate::new(LIMITS);
        assert_eq!(gate.hold(), Hold::Held);
        assert_eq!(gate.hold(), Hold::Held);
        assert_eq!(gate.hold(), Hold::Full, "overflow is closed at once");
        gate.release();
        assert_eq!(gate.hold(), Hold::Held);
    }

    #[test]
    fn peer_code_should_stop_admission_after_ten_wrong_codes() {
        let mut gate = Gate::new(LIMITS);
        let now = Instant::now();
        let code = gate.issue(now).unwrap();
        gate.hold();
        for _ in 0..9 {
            assert_eq!(
                gate.present(*b"WRONGWRN", now),
                Verdict::Refused(Refusal::Wrong)
            );
        }
        assert_eq!(
            gate.present(*b"WRONGWRN", now),
            Verdict::Refused(Refusal::Stopped)
        );
        assert!(gate.stopped());
        assert_eq!(
            gate.present(code, now),
            Verdict::Refused(Refusal::Stopped),
            "the outstanding code no longer admits"
        );
        assert!(gate.issue(now).is_err(), "no new code until a restart");
    }

    #[test]
    fn peer_code_should_refuse_under_a_multiplexer() {
        for name in [
            "tmux",
            "tmux: server",
            "screen",
            "SCREEN",
            "screen-4.9.1",
            "wezterm-gui",
            "wezterm-mux-server",
            "wezterm-mux-ser",
            "kitty",
        ] {
            assert!(multiplexer(name).is_some(), "{name}");
        }
        for name in ["zellij", "abduco", "dtach", "code", "code-oss", "codium"] {
            assert!(multiplexer(name).is_some(), "{name}");
        }
        for name in [
            "bash",
            "zsh",
            "sudo",
            "konsole",
            "alacritty",
            "foot",
            "gnome-terminal-",
            "kitty-helper",
            "tmuxinator",
            "codex",
        ] {
            assert!(multiplexer(name).is_none(), "{name}");
        }
        assert_eq!(
            multiplexer_among(["sudo", "zsh", "tmux: server", "systemd"]),
            Some("tmux")
        );
        assert_eq!(multiplexer_among(["sudo", "zsh", "foot", "systemd"]), None);
    }

    #[test]
    fn peer_code_should_read_the_parent_past_a_name_with_parentheses() {
        assert_eq!(parent_of("42 (a) b) S 7 42 42 0"), Some(7));
        assert_eq!(parent_of("1 (systemd) S 0 1 1 0"), Some(0));
        assert_eq!(parent_of("garbage"), None);
    }

    #[test]
    fn peer_code_should_walk_this_test_run_s_ancestry() {
        let names = ancestry().unwrap();
        assert!(!names.is_empty());
    }
}

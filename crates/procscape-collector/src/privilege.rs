//! Whether this run is privileged (ADR-402 decision 1), read from `/proc/self/status`.
//!
//! Privileged means any capability in the permitted or effective set, or any of the four
//! uids or four gids equal to 0. A status that cannot be read or parsed counts as
//! privileged: the rule fails closed, so a parsing bug serves the restricted peer, never an
//! open socket.

/// The fields of a `/proc/PID/status` file this module and the launch read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// Real, effective, saved and filesystem uids.
    pub uids: [u32; 4],
    /// Real, effective, saved and filesystem gids.
    pub gids: [u32; 4],
    /// Supplementary groups.
    pub groups: Vec<u32>,
    /// `CapInh`, `CapPrm`, `CapEff` and `CapAmb`, in that order.
    pub caps: [u64; 4],
    /// `NoNewPrivs`.
    pub no_new_privs: bool,
}

impl Status {
    /// Parses a status file; `None` unless every field above is present and well formed.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let field = |name: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
                .map(str::trim)
        };
        let ids = |name: &str| -> Option<[u32; 4]> {
            let v: Vec<u32> = field(name)?
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            v.try_into().ok()
        };
        let cap = |name: &str| u64::from_str_radix(field(name)?, 16).ok();
        Some(Self {
            uids: ids("Uid")?,
            gids: ids("Gid")?,
            groups: field("Groups")?
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?,
            caps: [
                cap("CapInh")?,
                cap("CapPrm")?,
                cap("CapEff")?,
                cap("CapAmb")?,
            ],
            no_new_privs: match field("NoNewPrivs")? {
                "0" => false,
                "1" => true,
                _ => return None,
            },
        })
    }

    /// Whether any capability is permitted or effective, or any uid or gid is 0.
    #[must_use]
    pub fn privileged(&self) -> bool {
        self.caps[1] != 0 || self.caps[2] != 0 || self.uids.contains(&0) || self.gids.contains(&0)
    }

    /// Whether every capability set is empty, inheritable and ambient included.
    #[must_use]
    pub fn no_capabilities(&self) -> bool {
        self.caps == [0; 4]
    }
}

/// Whether a run with this status text is privileged; `None` (unreadable) and anything that
/// does not parse count as privileged.
#[must_use]
pub fn privileged(status: Option<&str>) -> bool {
    status
        .and_then(Status::parse)
        .is_none_or(|s| s.privileged())
}

/// Whether this process is privileged, read once at startup.
#[must_use]
pub fn detect() -> bool {
    privileged(std::fs::read_to_string("/proc/self/status").ok().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    /// A status as an unprivileged user's shell has it, with `edit` applied to one line.
    fn status(edit: &[(&str, &str)]) -> String {
        let mut fields = [
            ("Name", "procscape-coll"),
            ("Uid", "1000\t1000\t1000\t1000"),
            ("Gid", "1000\t1000\t1000\t1000"),
            ("Groups", "10 1000"),
            ("NoNewPrivs", "0"),
            ("CapInh", "0000000000000000"),
            ("CapPrm", "0000000000000000"),
            ("CapEff", "0000000000000000"),
            ("CapBnd", "000001ffffffffff"),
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

    #[test]
    fn peer_detection_should_find_an_unprivileged_run() {
        let text = status(&[]);
        assert!(!privileged(Some(&text)));
        let parsed = Status::parse(&text).unwrap();
        assert_eq!(parsed.groups, [10, 1000]);
        assert!(parsed.no_capabilities());
    }

    #[test]
    fn peer_detection_should_count_any_capability_or_root_id() {
        for edit in [
            // cap_sys_ptrace and cap_dac_read_search, the setpriv launch.
            ("CapPrm", "0000000000080004"),
            ("CapEff", "0000000000080004"),
            // cap_bpf or cap_perfmon alone count as much.
            ("CapEff", "0000008000000000"),
            ("CapPrm", "0000004000000000"),
            ("Uid", "1000\t0\t1000\t1000"),
            ("Uid", "1000\t1000\t0\t1000"),
            ("Uid", "1000\t1000\t1000\t0"),
            ("Uid", "0\t0\t0\t0"),
            ("Gid", "1000\t1000\t0\t1000"),
        ] {
            assert!(privileged(Some(&status(&[edit]))), "{edit:?}");
        }
    }

    #[test]
    fn peer_detection_should_ignore_the_bounding_set_and_inheritable_alone() {
        // Every process has a full bounding set; an inheritable or ambient capability
        // without a permitted one grants nothing.
        assert!(!privileged(Some(&status(&[(
            "CapInh",
            "0000000000080000"
        )]))));
    }

    #[test]
    fn peer_detection_should_fail_closed() {
        assert!(privileged(None));
        assert!(privileged(Some("")));
        for edit in [
            ("Uid", "1000\t1000\t1000"),
            ("Uid", "1000 1000 1000 x"),
            ("Gid", ""),
            ("CapEff", "zz"),
            ("CapPrm", ""),
            ("NoNewPrivs", "2"),
            ("Groups", "10 x"),
        ] {
            assert!(privileged(Some(&status(&[edit]))), "{edit:?}");
        }
        let missing: String = status(&[])
            .lines()
            .filter(|l| !l.starts_with("CapEff"))
            .fold(String::new(), |mut out, l| {
                let _ = writeln!(out, "{l}");
                out
            });
        assert!(privileged(Some(&missing)));
    }

    #[test]
    fn peer_detection_should_read_this_test_run() {
        let text = std::fs::read_to_string("/proc/self/status").unwrap();
        let parsed = Status::parse(&text).expect("this kernel's status parses");
        assert_eq!(detect(), parsed.privileged());
    }
}

//! Reads one process from `/proc` (SPEC §3.2, landscape tier).
//!
//! A read is kept only if the process's start time is the same before and after it, so a
//! PID reused mid-read never mixes two processes.

use std::{
    fs::File,
    hash::{BuildHasher, RandomState},
    io::{self, Read},
    os::unix::fs::MetadataExt,
};

use procscape_protocol::{ProcessId, ProcessInfo, ProcessStats};

/// Fields parsed from `/proc/PID/stat`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stat {
    /// Process identity.
    pub id: ProcessId,
    /// `comm`.
    pub name: String,
    /// Parent pid.
    pub ppid: u32,
    /// Fast-changing figures; `rss_bytes` is filled from pages by the caller.
    pub stats: ProcessStats,
    /// Resident pages.
    pub rss_pages: u64,
}

/// Parses `/proc/PID/stat`. `comm` sits in parentheses and may itself contain them.
pub fn parse_stat(pid: u32, text: &[u8]) -> Option<Stat> {
    let open = text.iter().position(|&b| b == b'(')?;
    let close = text.iter().rposition(|&b| b == b')')?;
    let name = String::from_utf8_lossy(text.get(open + 1..close)?).into_owned();
    let rest = std::str::from_utf8(text.get(close + 2..)?).ok()?;
    // Fields after comm, numbered from 3 (state) as in proc(5).
    let fields: Vec<&str> = rest.split_ascii_whitespace().collect();
    let field = |n: usize| fields.get(n - 3).copied();
    let num = |n: usize| field(n).and_then(|f| f.parse::<u64>().ok());
    Some(Stat {
        id: ProcessId {
            pid,
            start_ticks: num(22)?,
        },
        name,
        ppid: u32::try_from(num(4)?).ok()?,
        stats: ProcessStats {
            state: *field(3)?.as_bytes().first()?,
            threads: u32::try_from(num(20)?).ok()?,
            rss_bytes: 0,
            minor_faults: num(10)?,
            major_faults: num(12)?,
        },
        rss_pages: num(24)?,
    })
}

/// Who a process runs as, in the terms the kernel uses to decide whether another process
/// may read its map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    /// Real, effective, saved and filesystem uids.
    pub uids: [u32; 4],
    /// Real, effective, saved and filesystem gids.
    pub gids: [u32; 4],
    /// Owner of `/proc/PID/status`: the effective uid, or root while the process is not
    /// dumpable (a setuid, setgid or file-capability exec, or `PR_SET_DUMPABLE`, until its
    /// next exec).
    pub owner: u32,
}

impl Identity {
    /// Whether the user `uid` with group `gid` could read this process's map without
    /// privilege: every uid and gid is theirs and the process is dumpable.
    pub fn is_wholly(&self, uid: u32, gid: u32) -> bool {
        self.owner == uid
            && self.uids.iter().all(|&u| u == uid)
            && self.gids.iter().all(|&g| g == gid)
    }
}

/// The four ids on the `key` line (`Uid:` or `Gid:`) of `/proc/PID/status`.
fn parse_ids(text: &str, key: &str) -> Option<[u32; 4]> {
    let line = text.lines().find_map(|l| l.strip_prefix(key))?;
    let mut ids = line.split_ascii_whitespace().map(str::parse::<u32>);
    let mut out = [0; 4];
    for id in &mut out {
        *id = ids.next()?.ok()?;
    }
    Some(out)
}

/// Every uid and gid from `/proc/PID/status`, with `owner` as given.
pub fn parse_identity(status: &[u8], owner: u32) -> Option<Identity> {
    let text = std::str::from_utf8(status).ok()?;
    Some(Identity {
        uids: parse_ids(text, "Uid:")?,
        gids: parse_ids(text, "Gid:")?,
        owner,
    })
}

/// Splits `/proc/PID/cmdline` on NUL bytes.
pub fn parse_cmdline(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|&b| b == 0)
        .filter(|arg| !arg.is_empty())
        .map(|arg| String::from_utf8_lossy(arg).into_owned())
        .collect()
}

/// What happened to a process's map on this read.
#[derive(Debug)]
pub enum MapsRead {
    /// Same raw bytes as last time, by hash.
    Same,
    /// New raw bytes to parse.
    Changed {
        /// Hash of `raw`.
        hash: u64,
        /// The raw `maps` text.
        raw: Vec<u8>,
    },
    /// No map (kernel thread).
    Empty,
    /// The map could not be read.
    Unreadable(String),
}

/// One process as read this tick; `info.parent` is resolved later against all reads.
#[derive(Debug)]
pub struct Observed {
    /// Facts, with `parent` unset and uids as read (see `identity`).
    pub info: ProcessInfo,
    /// The identity read after `maps`, or before it if that read failed; if neither worked,
    /// the last known uids should be kept.
    pub identity: Option<Identity>,
    /// Whether the identity read after `maps` matches the one read before it. When they
    /// differ, the process changed identity mid-read (a setuid exec, or it became
    /// non-dumpable), and the map read between must be treated as another user's (SPEC §2).
    pub identity_stable: bool,
    /// Parent pid, to resolve into an identity.
    pub ppid: u32,
    /// Figures.
    pub stats: ProcessStats,
    /// Map outcome.
    pub maps: MapsRead,
}

/// Largest `stat`, `status` or `cmdline` read; another user's process controls their size.
const MAX_SMALL_FILE: usize = 64 << 10;
/// Largest `maps` read: about 120k regions. A bigger map is reported unreadable, not cut.
pub const MAX_MAPS_BYTES: usize = 16 << 20;
/// Appended to a command line cut at [`MAX_SMALL_FILE`].
pub const TRUNCATED: &str = "[truncated]";

/// The identity to record from the reads before and after `maps`, and whether they agree.
/// The later read is the newer truth when it differs; any failed read counts as a change, so
/// a map read across it is hidden (fails closed).
fn judge_identity(before: Option<Identity>, after: Option<Identity>) -> (Option<Identity>, bool) {
    (after.or(before), before.is_some() && after == before)
}

/// Reusable buffers for one reader thread.
#[derive(Default)]
pub struct Buffers {
    stat: Vec<u8>,
    status: Vec<u8>,
    cmdline: Vec<u8>,
    maps: Vec<u8>,
}

/// Reads at most `limit` bytes into `buf`; returns whether the file was longer.
fn read_into(path: &str, buf: &mut Vec<u8>, limit: usize) -> io::Result<bool> {
    read_file(File::open(path)?, buf, limit)
}

/// [`read_into`] for a file already open.
fn read_file(file: File, buf: &mut Vec<u8>, limit: usize) -> io::Result<bool> {
    buf.clear();
    file.take(limit as u64 + 1).read_to_end(buf)?;
    let longer = buf.len() > limit;
    buf.truncate(limit);
    Ok(longer)
}

/// Reads `pid`'s identity from its `status` file and that file's owner. The kernel reports
/// root as the owner of a non-dumpable process's files, though not of its `/proc/PID`
/// directory, which always shows the effective uid.
fn read_identity(pid: u32, buf: &mut Vec<u8>) -> Option<Identity> {
    let file = File::open(format!("/proc/{pid}/status")).ok()?;
    let owner = file.metadata().ok()?.uid();
    read_file(file, buf, MAX_SMALL_FILE).ok()?;
    parse_identity(buf, owner)
}

/// Reads one process. `previous_hash` is the hash of its map at the last read, if any, made
/// with `hasher`, whose keys are random per run so no process can aim for a collision.
/// Returns `None` when the process vanished or its pid was reused during the read.
pub fn read_process(
    pid: u32,
    page_size: u64,
    hasher: &RandomState,
    previous_hash: impl Fn(ProcessId) -> Option<u64>,
    buf: &mut Buffers,
) -> Option<Observed> {
    let stat_path = format!("/proc/{pid}/stat");
    if read_into(&stat_path, &mut buf.stat, MAX_SMALL_FILE).ok()? {
        return None;
    }
    let stat = parse_stat(pid, &buf.stat)?;

    let identity = read_identity(pid, &mut buf.status);
    let cmdline = read_into(
        &format!("/proc/{pid}/cmdline"),
        &mut buf.cmdline,
        MAX_SMALL_FILE,
    )
    .map(|longer| {
        let mut args = parse_cmdline(&buf.cmdline);
        if longer {
            args.push(TRUNCATED.to_owned());
        }
        args
    })
    .unwrap_or_default();

    let maps = match read_into(&format!("/proc/{pid}/maps"), &mut buf.maps, MAX_MAPS_BYTES) {
        Ok(true) => MapsRead::Unreadable(format!("map larger than {} MiB", MAX_MAPS_BYTES >> 20)),
        Ok(false) if buf.maps.is_empty() => MapsRead::Empty,
        Ok(false) => {
            let h = hasher.hash_one(buf.maps.as_slice());
            if previous_hash(stat.id) == Some(h) {
                MapsRead::Same
            } else {
                MapsRead::Changed {
                    hash: h,
                    raw: buf.maps.clone(),
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => MapsRead::Unreadable(e.to_string()),
    };

    // Same identity after the map read, or the map read between may belong to another user.
    let identity_after = read_identity(pid, &mut buf.status);
    // Same start time after all the reads, or this was a different process.
    read_into(&stat_path, &mut buf.stat, MAX_SMALL_FILE).ok()?;
    if parse_stat(pid, &buf.stat)?.id != stat.id {
        return None;
    }
    let (identity, identity_stable) = judge_identity(identity, identity_after);
    let [uid, euid, ..] = identity.map_or([u32::MAX; 4], |i| i.uids);

    Some(Observed {
        info: ProcessInfo {
            id: stat.id,
            parent: None,
            name: stat.name,
            cmdline,
            uid,
            euid,
        },
        identity,
        identity_stable,
        ppid: stat.ppid,
        stats: ProcessStats {
            rss_bytes: stat.rss_pages * page_size,
            ..stat.stats
        },
        maps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &[u8] = b"4242 (tmux: server (1)) S 1 4242 4242 0 -1 4194560 6011 0 3 0 \
        112 64 0 0 20 0 2 0 123456 26484736 1234 18446744073709551615 1 1 0 0 0 0 0 \
        3670016 134433283 0 0 0 17 5 0 0 0 0 0 0 0 0 0 0 0 0 0\n";

    #[test]
    fn should_parse_stat_with_parentheses_in_the_name() {
        let stat = parse_stat(4242, STAT).unwrap();
        assert_eq!(stat.name, "tmux: server (1)");
        assert_eq!(
            stat.id,
            ProcessId {
                pid: 4242,
                start_ticks: 123_456
            }
        );
        assert_eq!(stat.ppid, 1);
        assert_eq!(stat.stats.state, b'S');
        assert_eq!(stat.stats.threads, 2);
        assert_eq!(
            (stat.stats.minor_faults, stat.stats.major_faults),
            (6011, 3)
        );
        assert_eq!(stat.rss_pages, 1234);
    }

    #[test]
    fn should_reject_truncated_stat() {
        assert!(parse_stat(1, b"1 (init) S 0 1").is_none());
        assert!(parse_stat(1, b"").is_none());
    }

    #[test]
    fn should_parse_every_uid_and_gid() {
        let status = b"Name:\tsudo\nUmask:\t0022\nUid:\t1000\t0\t0\t0\nGid:\t1000\t5\t5\t5\n";
        assert_eq!(
            parse_identity(status, 0),
            Some(Identity {
                uids: [1000, 0, 0, 0],
                gids: [1000, 5, 5, 5],
                owner: 0
            })
        );
        assert_eq!(parse_identity(b"Name:\tx\nUid:\t1\t1\t1\t1\n", 1), None);
        assert_eq!(parse_identity(b"Uid:\t1\t1\nGid:\t1\t1\t1\t1\n", 1), None);
    }

    #[test]
    fn should_count_a_process_as_wholly_a_users_only_when_every_id_and_its_owner_are() {
        let own = Identity {
            uids: [1000; 4],
            gids: [100; 4],
            owner: 1000,
        };
        assert!(own.is_wholly(1000, 100));
        let setgid = Identity {
            gids: [100, 5, 5, 5],
            ..own
        };
        assert!(!setgid.is_wholly(1000, 100), "a setgid exec");
        let saved = Identity {
            uids: [1000, 1000, 0, 1000],
            ..own
        };
        assert!(!saved.is_wholly(1000, 100), "a saved uid kept by setuid");
        let undumpable = Identity { owner: 0, ..own };
        assert!(
            !undumpable.is_wholly(1000, 100),
            "file capabilities or PR_SET_DUMPABLE"
        );
        assert!(!own.is_wholly(1000, 101), "another group");
    }

    #[test]
    fn should_split_cmdline_on_nul() {
        assert_eq!(parse_cmdline(b"zsh\0-l\0"), vec!["zsh", "-l"]);
        assert!(parse_cmdline(b"").is_empty());
    }

    #[test]
    fn should_cap_reads_and_report_the_overflow() {
        let path = std::env::temp_dir().join(format!("procscape-cap-{}", std::process::id()));
        std::fs::write(&path, vec![b'x'; 100]).unwrap();
        let mut buf = Vec::new();
        let path = path.to_str().unwrap();
        assert!(read_into(path, &mut buf, 64).unwrap());
        assert_eq!(buf.len(), 64);
        assert!(!read_into(path, &mut buf, 100).unwrap());
        assert_eq!(buf.len(), 100);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn should_read_this_process_with_a_stable_identity() {
        let pid = std::process::id();
        let mut buf = Buffers::default();
        let hasher = RandomState::new();
        let first = read_process(pid, 4096, &hasher, |_| None, &mut buf).unwrap();
        assert_eq!(first.info.id.pid, pid);
        let MapsRead::Changed { hash, .. } = first.maps else {
            panic!("expected a fresh map, got {:?}", first.maps);
        };
        assert!(first.stats.rss_bytes > 0);
        // Re-reading with the previous hash reports the map unchanged, unless it really moved.
        let again = read_process(pid, 4096, &hasher, |_| Some(hash), &mut buf).unwrap();
        assert_eq!(again.info.id, first.info.id);
    }

    #[test]
    fn should_judge_identity_stable_only_when_both_reads_agree() {
        let mine = Identity {
            uids: [1000; 4],
            gids: [1000; 4],
            owner: 1000,
        };
        let own = Some(mine);
        let undumpable = Some(Identity { owner: 0, ..mine });
        assert_eq!(judge_identity(own, own), (own, true));
        assert_eq!(
            judge_identity(own, undumpable),
            (undumpable, false),
            "the later read wins"
        );
        assert_eq!(
            judge_identity(own, None),
            (own, false),
            "a failed read fails closed"
        );
        assert_eq!(judge_identity(None, own), (own, false));
        assert_eq!(judge_identity(None, None), (None, false));
    }

    /// Set in the child process of [`should_see_a_non_dumpable_process_owned_by_root`].
    const NON_DUMPABLE_CHILD: &str = "PROCSCAPE_TEST_NON_DUMPABLE_CHILD";

    /// The child half of the next test: marks its process non-dumpable and waits to be
    /// killed. Does nothing when run directly.
    #[test]
    #[ignore = "run only as the child of should_see_a_non_dumpable_process_owned_by_root"]
    fn non_dumpable_child() {
        if std::env::var_os(NON_DUMPABLE_CHILD).is_some() {
            rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable)
                .unwrap();
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    }

    #[test]
    fn should_see_a_non_dumpable_process_owned_by_root() {
        let uid = rustix::process::getuid().as_raw();
        let gid = rustix::process::getgid().as_raw();
        let mut buf = Vec::new();
        let me = read_identity(std::process::id(), &mut buf).unwrap();
        assert!(
            me.is_wholly(uid, gid),
            "this test process is wholly ours: {me:?}"
        );

        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "procfs::tests::non_dumpable_child", "--ignored"])
            .env(NON_DUMPABLE_CHILD, "1")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        // The child marks itself shortly after it starts; give it a few seconds.
        let shielded = (0..100).find_map(|_| {
            let identity = read_identity(pid, &mut buf)?;
            if identity.owner == uid {
                std::thread::sleep(std::time::Duration::from_millis(50));
                None
            } else {
                Some(identity)
            }
        });
        child.kill().unwrap();
        child.wait().unwrap();
        let shielded = shielded.expect("the child's status file changes owner");
        assert_eq!(shielded.uids, [uid; 4], "its uids are unchanged");
        assert!(!shielded.is_wholly(uid, gid));
    }
}

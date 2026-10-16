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

use crate::fds::{self, Budget, FdCounts, FdRead};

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
    /// A kernel thread (`PF_KTHREAD` in field 9), which holds no descriptors.
    pub kernel_thread: bool,
    /// Addresses an exec always replaces: the stack's start (field 28), the heap's start, the
    /// argument area's bounds and the environment's start (fields 47 to 50); zero where
    /// hidden.
    /// Two reads that agree on them saw no exec between them, even one that changed
    /// identity and changed it back.
    pub exec: [u64; 5],
}

/// `PF_KTHREAD` in `stat`'s flags.
const PF_KTHREAD: u64 = 0x0020_0000;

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
            processor: u32::try_from(num(39)?).ok()?,
        },
        rss_pages: num(24)?,
        kernel_thread: num(9)? & PF_KTHREAD != 0,
        exec: [28, 47, 48, 49, 50].map(|n| num(n).unwrap_or(0)),
    })
}

/// Who a process runs as, in the terms the kernel uses to decide whether another process
/// may read its map (ptrace access mode checking, ptrace(2)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    /// Real, effective, saved and filesystem uids.
    pub uids: [u32; 4],
    /// Real, effective, saved and filesystem gids.
    pub gids: [u32; 4],
    /// Permitted capabilities (`CapPrm:`).
    pub capabilities: u64,
    /// Owner of `/proc/PID/status`: the effective uid, or root of the process's user
    /// namespace while it is not dumpable. A setuid, setgid or file-capability exec, or a
    /// change of credentials, makes a process non-dumpable until its next exec or
    /// `PR_SET_DUMPABLE`.
    pub owner: u32,
    /// Inode of the process's user namespace, or zero when it could not be read.
    pub user_ns: u64,
}

/// The user the collector serves, as the kernel would judge that user's own reads: its
/// processes hold no capabilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reader {
    /// The collector's uid.
    pub uid: u32,
    /// The collector's gid.
    pub gid: u32,
    /// Inode of the collector's user namespace.
    pub user_ns: u64,
}

impl Reader {
    /// The collector's own user, group and user namespace.
    pub fn current() -> Self {
        Self {
            uid: rustix::process::getuid().as_raw(),
            gid: rustix::process::getgid().as_raw(),
            user_ns: std::fs::metadata("/proc/self/ns/user").map_or(0, |m| m.ino()),
        }
    }
}

impl Identity {
    /// Whether `reader`'s processes could read this process's map without privilege: every
    /// uid and gid is theirs (the filesystem ids too, which is stricter than the kernel),
    /// it holds no capabilities, it is dumpable, and it shares their user namespace. A
    /// namespace the user created would also be readable; it is treated as another user's
    /// all the same.
    pub fn is_wholly(&self, reader: Reader) -> bool {
        self.owner == reader.uid
            && self.uids.iter().all(|&u| u == reader.uid)
            && self.gids.iter().all(|&g| g == reader.gid)
            && self.capabilities == 0
            && self.user_ns == reader.user_ns
            && reader.user_ns != 0
    }
}

/// The text after `key` on its line of `/proc/PID/status`. Only that line is decoded, so a
/// command name that is not UTF-8 cannot hide the ids.
fn status_field<'a>(status: &'a [u8], key: &[u8]) -> Option<&'a str> {
    let line = status
        .split(|&b| b == b'\n')
        .find_map(|l| l.strip_prefix(key))?;
    std::str::from_utf8(line).ok().map(str::trim)
}

/// The four ids on the `key` line (`Uid:` or `Gid:`) of `/proc/PID/status`.
fn parse_ids(status: &[u8], key: &[u8]) -> Option<[u32; 4]> {
    let mut ids = status_field(status, key)?
        .split_ascii_whitespace()
        .map(str::parse::<u32>);
    let mut out = [0; 4];
    for id in &mut out {
        *id = ids.next()?.ok()?;
    }
    Some(out)
}

/// Every uid and gid and the permitted capabilities from `/proc/PID/status`, with `owner`
/// and `user_ns` as given.
pub fn parse_identity(status: &[u8], owner: u32, user_ns: u64) -> Option<Identity> {
    Some(Identity {
        uids: parse_ids(status, b"Uid:")?,
        gids: parse_ids(status, b"Gid:")?,
        capabilities: u64::from_str_radix(status_field(status, b"CapPrm:")?, 16).ok()?,
        owner,
        user_ns,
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
    /// differ, or the process exec'd in between, it may have changed identity mid-read (a
    /// setuid exec, or it became non-dumpable), and the map read between must be treated as
    /// another user's (SPEC §2).
    pub identity_stable: bool,
    /// Parent pid, to resolve into an identity.
    pub ppid: u32,
    /// Figures.
    pub stats: ProcessStats,
    /// Map outcome.
    pub maps: MapsRead,
    /// Descriptors, on a relations scan's tick only.
    pub fds: Option<(FdRead, FdCounts)>,
    /// The addresses an exec replaces, as `stat` gave them; a change means descriptors
    /// read before it belong to another program.
    pub exec: [u64; 5],
}

/// A relations scan in progress, shared by the reader threads (ADR-200 decision 6).
pub struct Scan<'a> {
    /// Descriptors left in this scan.
    pub budget: &'a Budget,
    /// Most descriptors read per process.
    pub per_process: usize,
    /// Under `--conceal`, the user: a process not wholly theirs by its identity read
    /// before the descriptors is not read, so it spends none of the budget.
    pub only_own: Option<Reader>,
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
pub fn read_file(file: File, buf: &mut Vec<u8>, limit: usize) -> io::Result<bool> {
    buf.clear();
    file.take((limit as u64).saturating_add(1))
        .read_to_end(buf)?;
    let longer = buf.len() > limit;
    buf.truncate(limit);
    Ok(longer)
}

/// Reads `pid`'s identity from its `status` file, that file's owner and its user
/// namespace. The kernel reports root of the process's user namespace as the owner of a
/// non-dumpable process's files,
/// though not of its `/proc/PID` directory, which always shows the effective uid.
fn read_identity(pid: u32, buf: &mut Vec<u8>) -> Option<Identity> {
    // Unreadable without privilege once the process is not dumpable; zero matches no reader.
    let user_ns = std::fs::metadata(format!("/proc/{pid}/ns/user")).map_or(0, |m| m.ino());
    let file = File::open(format!("/proc/{pid}/status")).ok()?;
    let owner = file.metadata().ok()?.uid();
    read_file(file, buf, MAX_SMALL_FILE).ok()?;
    parse_identity(buf, owner, user_ns)
}

/// Whether two reads of a process's `stat` saw the same process without an exec between
/// them: `None` when it is another process (the pid was reused), else whether no exec
/// came between.
fn same_process(before: &Stat, after: &Stat) -> Option<bool> {
    (before.id == after.id).then_some(before.exec == after.exec)
}

/// Reads one process. `previous_hash` is the hash of its map at the last read, if any, made
/// with `hasher`, whose keys are random per run so no process can aim for a collision.
/// During a relations `scan` its descriptors are read too, between the same two `stat`
/// reads, so a reused pid discards them with everything else. Returns `None` when the
/// process vanished or its pid was reused during the read.
pub fn read_process(
    pid: u32,
    page_size: u64,
    hasher: &RandomState,
    previous_hash: impl Fn(ProcessId) -> Option<u64>,
    scan: Option<&Scan<'_>>,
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

    let fds = scan.map(|scan| {
        let hidden = scan
            .only_own
            .is_some_and(|reader| !identity.is_some_and(|i| i.is_wholly(reader)));
        if hidden {
            (FdRead::Withheld, FdCounts::default())
        } else {
            fds::read_descriptors(pid, stat.kernel_thread, scan.per_process, scan.budget)
        }
    });

    // Same identity after the map read, or the map read between may belong to another user.
    let identity_after = read_identity(pid, &mut buf.status);
    // Same start time after all the reads, or this was a different process; and no exec
    // between, or the map may be another program's under another identity.
    read_into(&stat_path, &mut buf.stat, MAX_SMALL_FILE).ok()?;
    let no_exec = same_process(&stat, &parse_stat(pid, &buf.stat)?)?;
    let (identity, agreed) = judge_identity(identity, identity_after);
    let identity_stable = agreed && no_exec;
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
        fds,
        exec: stat.exec,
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
        assert_eq!(stat.stats.processor, 5, "field 39, the CPU it last ran on");
        assert!(!stat.kernel_thread);
        assert_eq!(stat.exec, [0; 5], "hidden fields read as zero");
    }

    /// `stat` with the exec-replaced fields (28 and 47 to 50) set from `exec`.
    fn stat_with(exec: [u64; 5]) -> Stat {
        let mut fields: Vec<String> = (3..=52).map(|_| "0".to_owned()).collect();
        fields[22 - 3] = "77".into();
        for (n, v) in [28, 47, 48, 49, 50].into_iter().zip(exec) {
            fields[n - 3] = v.to_string();
        }
        let text = format!("9 (x) {}\n", fields.join(" "));
        parse_stat(9, text.as_bytes()).unwrap()
    }

    #[test]
    fn should_tell_an_exec_between_two_stat_reads() {
        let before = stat_with([0x7ffd_0000, 0x5600_0000, 1, 2, 3]);
        assert_eq!(before.exec, [0x7ffd_0000, 0x5600_0000, 1, 2, 3]);
        assert_eq!(same_process(&before, &before), Some(true));
        let execed = stat_with([0x7ffe_0000, 0x5601_0000, 1, 2, 3]);
        assert_eq!(
            same_process(&before, &execed),
            Some(false),
            "an exec between"
        );
        let reused = Stat {
            id: ProcessId {
                pid: 9,
                start_ticks: 78,
            },
            ..before.clone()
        };
        assert_eq!(same_process(&before, &reused), None, "another process");
    }

    #[test]
    fn should_tell_a_kernel_thread_by_its_flags() {
        let kthread = b"2 (kthreadd) S 0 0 0 0 -1 2129984 0 0 0 0 0 0 0 0 20 0 1 0 1 0 0 \
            18446744073709551615 0 0 0 0 0 0 0 2147483647 0 0 0 0 17 3 0 0 0 0 0 0 0 0 0 0 0 0 0\n";
        assert!(parse_stat(2, kthread).unwrap().kernel_thread);
    }

    #[test]
    fn should_reject_truncated_stat() {
        assert!(parse_stat(1, b"1 (init) S 0 1").is_none());
        assert!(parse_stat(1, b"").is_none());
    }

    const STATUS: &[u8] = b"Name:\tsudo\nUmask:\t0022\nUid:\t1000\t0\t0\t0\n\
        Gid:\t1000\t5\t5\t5\nCapInh:\t0000000000000000\nCapPrm:\t0000000800000000\n";

    #[test]
    fn should_parse_every_uid_gid_and_permitted_capability() {
        assert_eq!(
            parse_identity(STATUS, 0, 7),
            Some(Identity {
                uids: [1000, 0, 0, 0],
                gids: [1000, 5, 5, 5],
                capabilities: 0x8_0000_0000,
                owner: 0,
                user_ns: 7,
            })
        );
        assert_eq!(parse_identity(b"Name:\tx\nUid:\t1\t1\t1\t1\n", 1, 7), None);
        assert_eq!(
            parse_identity(b"Uid:\t1\t1\nGid:\t1\t1\t1\t1\nCapPrm:\t0\n", 1, 7),
            None
        );
        assert_eq!(
            parse_identity(b"Uid:\t1\t1\t1\t1\nGid:\t1\t1\t1\t1\n", 1, 7),
            None,
            "no capability line"
        );
    }

    #[test]
    fn should_read_the_ids_past_a_name_that_is_not_utf8() {
        let mut status = b"Name:\tab\xff\\ncd\n".to_vec();
        status.extend_from_slice(&STATUS[b"Name:\tsudo\n".len()..]);
        assert_eq!(parse_identity(&status, 0, 7).unwrap().uids, [1000, 0, 0, 0]);
    }

    const READER: Reader = Reader {
        uid: 1000,
        gid: 100,
        user_ns: 7,
    };

    #[test]
    fn should_count_a_process_as_wholly_a_users_only_when_the_kernel_would_let_them_read_it() {
        let own = Identity {
            uids: [1000; 4],
            gids: [100; 4],
            capabilities: 0,
            owner: 1000,
            user_ns: 7,
        };
        assert!(own.is_wholly(READER));
        let shielded = [
            (
                "a setgid exec",
                Identity {
                    gids: [100, 5, 5, 5],
                    ..own
                },
            ),
            (
                "a saved uid kept by setuid",
                Identity {
                    uids: [1000, 1000, 0, 1000],
                    ..own
                },
            ),
            ("not dumpable", Identity { owner: 0, ..own }),
            (
                "ambient capabilities",
                Identity {
                    capabilities: 1 << 35,
                    ..own
                },
            ),
            ("another user namespace", Identity { user_ns: 8, ..own }),
        ];
        for (what, identity) in shielded {
            assert!(!identity.is_wholly(READER), "{what}");
        }
        assert!(
            !own.is_wholly(Reader { gid: 101, ..READER }),
            "another group"
        );
        assert!(
            !own.is_wholly(Reader {
                user_ns: 0,
                ..READER
            }),
            "the collector's own namespace unknown"
        );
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

    /// Under `--conceal`, a process not wholly the user's is not read and spends none of
    /// the budget; the user's own is read.
    #[test]
    fn should_not_read_another_users_descriptors_under_conceal() {
        let pid = std::process::id();
        let hasher = RandomState::new();
        let mut buf = Buffers::default();
        let me = Reader::current();
        if me.uid == 0 {
            eprintln!("skipped: as root, this process holds capabilities and is never ours");
            return;
        }
        let someone_else = Reader {
            uid: me.uid.wrapping_add(1),
            ..me
        };
        let budget = Budget::new(1_000_000);
        let scan = |reader| Scan {
            budget: &budget,
            per_process: 16_384,
            only_own: Some(reader),
        };
        let other = read_process(
            pid,
            4096,
            &hasher,
            |_| None,
            Some(&scan(someone_else)),
            &mut buf,
        )
        .unwrap();
        assert!(matches!(other.fds, Some((FdRead::Withheld, _))));
        assert_eq!(budget.left(), 1_000_000, "nothing spent");
        let own = read_process(pid, 4096, &hasher, |_| None, Some(&scan(me)), &mut buf).unwrap();
        assert!(matches!(own.fds, Some((FdRead::Read(_), _))));
        assert!(budget.left() < 1_000_000);
    }

    #[test]
    fn should_read_this_process_with_a_stable_identity() {
        let pid = std::process::id();
        let mut buf = Buffers::default();
        let hasher = RandomState::new();
        let first = read_process(pid, 4096, &hasher, |_| None, None, &mut buf).unwrap();
        assert_eq!(first.info.id.pid, pid);
        let MapsRead::Changed { hash, .. } = first.maps else {
            panic!("expected a fresh map, got {:?}", first.maps);
        };
        assert!(first.stats.rss_bytes > 0);
        // Re-reading with the previous hash reports the map unchanged, unless it really moved.
        let again = read_process(pid, 4096, &hasher, |_| Some(hash), None, &mut buf).unwrap();
        assert_eq!(again.info.id, first.info.id);
    }

    #[test]
    fn should_judge_identity_stable_only_when_both_reads_agree() {
        let mine = Identity {
            uids: [1000; 4],
            gids: [1000; 4],
            capabilities: 0,
            owner: 1000,
            user_ns: 7,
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
        let reader = Reader::current();
        let uid = reader.uid;
        if uid == 0 {
            eprintln!("skipped: as root, a non-dumpable process's owner is our own uid");
            return;
        }
        let mut buf = Vec::new();
        let me = read_identity(std::process::id(), &mut buf).unwrap();
        assert!(
            me.is_wholly(reader),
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
        assert!(!shielded.is_wholly(reader));
    }

    /// Against the running kernel: every process judged wholly this user's must be one this
    /// unprivileged test can read the map of. The collector, privileged, reads every
    /// process's user namespace; this test cannot read a shielded one, which would reject
    /// it before any other check, so an unreadable namespace is taken as ours to let the
    /// other checks answer. Processes that change or exit meanwhile are skipped.
    #[test]
    fn should_judge_no_process_ours_that_the_kernel_keeps_from_us() {
        let reader = Reader::current();
        if reader.uid == 0 {
            eprintln!("skipped: as root, this process holds capabilities and is never ours");
            return;
        }
        let as_collector = |i: Option<Identity>| {
            i.map(|i| Identity {
                user_ns: if i.user_ns == 0 {
                    reader.user_ns
                } else {
                    i.user_ns
                },
                ..i
            })
        };
        let mut buf = Vec::new();
        let (mut ours, mut wrong) = (0, Vec::new());
        for entry in std::fs::read_dir("/proc").unwrap().flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<u32>().ok())
            else {
                continue;
            };
            let Some(before) = as_collector(read_identity(pid, &mut buf)) else {
                continue;
            };
            if !before.is_wholly(reader) {
                continue;
            }
            let readable = File::open(format!("/proc/{pid}/maps"))
                .and_then(|mut f| f.read(&mut [0; 1]))
                .is_ok();
            let after = as_collector(read_identity(pid, &mut buf));
            if after != Some(before) {
                continue;
            }
            ours += 1;
            if !readable {
                wrong.push(pid);
            }
        }
        assert!(ours > 0, "this test's own process is ours");
        assert!(wrong.is_empty(), "judged ours but unreadable: {wrong:?}");
    }
}

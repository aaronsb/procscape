//! Reads a process's descriptor table for its sockets and pipe ends (ADR-200 decision 1).
//!
//! Each `/proc/PID/fd/N` link is read with `readlink`, which makes no call into the file's
//! filesystem. The kernel names a socket `socket:[N]` and an anonymous pipe `pipe:[N]`,
//! and it gives every file with a path an absolute one, starting with `/`; a file named
//! `socket:[1]` therefore reads as `/its/dir/socket:[1]` and cannot pass for a socket. A
//! named FIFO is a link with a path, and only the text cannot tell it from a file, so every
//! link with an absolute path is followed by `statx` for type and inode, with
//! `AT_STATX_DONT_SYNC` so a network or FUSE filesystem answers from the inode the kernel
//! holds; those that are not FIFOs are then passed over. A path is never kept. A FIFO's
//! `fdinfo` gives its access mode, which says whether the end reads or writes.
//!
//! The same `statx` asks for the descriptor's mount id (`STATX_MNT_ID`), at no measured
//! cost, and a regular file is counted against its mount (ADR-203 decision 6): the mount
//! names its filesystem exactly, where `st_dev` names a btrfs subvolume instead.
//!
//! Following every link by `stat` waited on the filesystem: on this host one process's
//! descriptors on an sftp FUSE mount took up to 4.9 s each. `AT_STATX_DONT_SYNC` avoids that
//! for FUSE, but an NFS, CIFS or 9p mount that revalidates anyway can still block the
//! `statx` of one of its paths; narrowing which paths are followed, with a watchdog, is
//! GH #60.

use std::{
    ffi::{CStr, CString},
    fs::File,
    io::Read,
    os::unix::fs::MetadataExt,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, StatxFlags};

/// Most descriptors read per process, about twelve times the most seen (ADR-200 decision 6).
pub const MAX_FDS_PER_PROCESS: usize = 16_384;
/// Most descriptors read per scan across all processes.
pub const MAX_FDS_PER_SCAN: usize = 262_144;
/// Most bytes read from one `fdinfo` file; `flags` is on its second line.
const MAX_FDINFO: u64 = 4096;
/// The device an anonymous pipe is keyed by, which no named FIFO's device can be: every
/// anonymous pipe lives on the one pipefs, so its inode alone names it.
pub const ANON_PIPE_DEV: u64 = u64::MAX;

/// A pipe or FIFO, by device and inode.
pub type FifoId = (u64, u64);

/// A process's hold on one pipe or FIFO, its descriptors merged.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FifoEnd {
    /// The object.
    pub object: FifoId,
    /// Some descriptor reads from it.
    pub reads: bool,
    /// Some descriptor writes to it.
    pub writes: bool,
}

/// What a scan found in one process's descriptor table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Descriptors {
    /// Socket inodes, sorted and distinct.
    pub sockets: Vec<u64>,
    /// Pipe ends, one per object, sorted by object.
    pub fifos: Vec<FifoEnd>,
    /// More descriptors than [`MAX_FDS_PER_PROCESS`]; the rest were left out.
    pub cut: bool,
    /// Inode of the process's network namespace, or `None` when it could not be read.
    pub netns: Option<u64>,
    /// Regular files open, counted by mount id, sorted by mount id (ADR-203).
    pub files: Vec<(u64, u32)>,
    /// Regular files whose mount id the kernel did not report.
    pub files_unplaced: u32,
}

impl Descriptors {
    /// How many objects it holds, the size it adds to pairing's input.
    pub fn len(&self) -> usize {
        self.sockets.len() + self.fifos.len()
    }
}

/// The outcome of reading one process's descriptors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FdRead {
    /// Read, perhaps cut.
    Read(Descriptors),
    /// A kernel thread, which holds no descriptors.
    KernelThread,
    /// The table could not be listed.
    Unreadable,
    /// Past the scan's budget; the last scan's descriptors stand.
    Skipped,
    /// Not read: under `--conceal`, another user's process, whose descriptors pairing
    /// would not see.
    Withheld,
}

/// Figures from one read, for `--dump` and `-v`.
#[derive(Clone, Copy, Debug, Default)]
pub struct FdCounts {
    /// Descriptor links read.
    pub descriptors: usize,
    /// Links with a path followed by `statx`.
    pub followed: usize,
    /// `fdinfo` files read.
    pub fdinfo: usize,
    /// Sockets refused for an inode past `u32::MAX`, which the unix dump cannot name.
    pub refused: usize,
    /// Regular files counted by mount (ADR-203).
    pub files: usize,
    /// Time spent, nanoseconds.
    pub nanos: u64,
}

/// Descriptors left to read in this scan, shared by the reader threads.
pub struct Budget(AtomicUsize);

impl Budget {
    /// A budget of `n` descriptors.
    pub fn new(n: usize) -> Self {
        Self(AtomicUsize::new(n))
    }

    /// Descriptors left.
    pub fn left(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }

    /// Takes `n` descriptors if that many are left. A process refused empties the budget,
    /// so every process after it waits for the next scan as well and the scan stops at
    /// one place.
    pub fn take(&self, n: usize) -> bool {
        let before = self
            .0
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                Some(left.saturating_sub(n))
            })
            .unwrap_or(0);
        before >= n
    }
}

/// What a descriptor link's text says it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Link {
    /// `socket:[N]`.
    Socket(u64),
    /// `pipe:[N]`, an anonymous pipe.
    Pipe(u64),
    /// An absolute path: a file, a directory, a device or a named FIFO.
    Path,
    /// Anything else the kernel names: `anon_inode:...`, `net:[N]` and the like.
    Other,
}

/// The number between `prefix[` and `]`, the whole text.
fn bracketed(text: &[u8], prefix: &[u8]) -> Option<u64> {
    let digits = text.strip_prefix(prefix)?.strip_suffix(b"]")?;
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// Classifies a descriptor link's text without touching any filesystem.
pub fn classify_link(text: &[u8]) -> Link {
    if text.first() == Some(&b'/') {
        Link::Path
    } else if let Some(inode) = bracketed(text, b"socket:[") {
        Link::Socket(inode)
    } else if let Some(inode) = bracketed(text, b"pipe:[") {
        Link::Pipe(inode)
    } else {
        Link::Other
    }
}

/// The access mode in `fdinfo` text, as (reads, writes); `None` if there is no `flags`
/// line or its mode is not one of read, write or both.
pub fn parse_fdinfo_access(text: &[u8]) -> Option<(bool, bool)> {
    let line = text
        .split(|&b| b == b'\n')
        .find_map(|l| l.strip_prefix(b"flags:"))?;
    let flags = u32::from_str_radix(std::str::from_utf8(line).ok()?.trim(), 8).ok()?;
    match flags & 0o3 {
        0 => Some((true, false)),
        1 => Some((false, true)),
        2 => Some((true, true)),
        _ => None,
    }
}

/// Folds a process's FIFO descriptors into one end per object.
fn merge_fifos(mut fifos: Vec<FifoEnd>) -> Vec<FifoEnd> {
    fifos.sort_unstable_by_key(|f| f.object);
    fifos.dedup_by(|next, kept| {
        let same = next.object == kept.object;
        if same {
            kept.reads |= next.reads;
            kept.writes |= next.writes;
        }
        same
    });
    fifos
}

/// Mount ids, one per regular file, counted: sorted by mount id.
fn count_by_mount(mut mounts: Vec<u64>) -> Vec<(u64, u32)> {
    mounts.sort_unstable();
    let mut counted: Vec<(u64, u32)> = Vec::new();
    for id in mounts {
        match counted.last_mut() {
            Some((last, n)) if *last == id => *n = n.saturating_add(1),
            _ => counted.push((id, 1)),
        }
    }
    counted
}

/// The inode of `pid`'s network namespace.
pub fn read_netns(pid: u32) -> Option<u64> {
    std::fs::metadata(format!("/proc/{pid}/ns/net"))
        .ok()
        .map(|m| m.ino())
}

/// Reads `pid`'s sockets and pipe ends, at most `per_process` descriptors, if `budget`
/// still has them.
pub fn read_descriptors(
    pid: u32,
    kernel_thread: bool,
    per_process: usize,
    budget: &Budget,
) -> (FdRead, FdCounts) {
    let started = Instant::now();
    let mut counts = FdCounts::default();
    let read = if kernel_thread {
        FdRead::KernelThread
    } else {
        read_table(pid, per_process, budget, &mut counts)
    };
    counts.nanos = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
    (read, counts)
}

fn open_dir(path: &str) -> Option<rustix::fd::OwnedFd> {
    rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .ok()
}

/// A FIFO end's access mode from its `fdinfo`, the directory opened on first use.
fn fifo_access(
    pid: u32,
    fdinfo: &std::cell::OnceCell<Option<rustix::fd::OwnedFd>>,
    name: &CStr,
    text: &mut Vec<u8>,
) -> Option<(bool, bool)> {
    let dir = fdinfo
        .get_or_init(|| open_dir(&format!("/proc/{pid}/fdinfo")))
        .as_ref()?;
    let fd = rustix::fs::openat(dir, name, OFlags::RDONLY | OFlags::CLOEXEC, Mode::empty()).ok()?;
    text.clear();
    File::from(fd).take(MAX_FDINFO).read_to_end(text).ok()?;
    parse_fdinfo_access(text)
}

fn read_table(pid: u32, per_process: usize, budget: &Budget, counts: &mut FdCounts) -> FdRead {
    // Nothing is listed once the scan's budget is spent, and a listing never runs past
    // what the budget could still grant.
    let left = budget.left();
    if left == 0 {
        return FdRead::Skipped;
    }
    let Some(dir) = open_dir(&format!("/proc/{pid}/fd")) else {
        return FdRead::Unreadable;
    };
    let Ok(listing) = Dir::read_from(&dir) else {
        return FdRead::Unreadable;
    };
    let mut names: Vec<CString> = listing
        .map_while(Result::ok)
        .map(|e| e.file_name().to_owned())
        .filter(|n| n.as_bytes() != b"." && n.as_bytes() != b"..")
        .take(per_process.min(left).saturating_add(1))
        .collect();
    let cut = names.len() > per_process;
    names.truncate(per_process);
    if !budget.take(names.len()) {
        return FdRead::Skipped;
    }
    let mut sockets = Vec::new();
    let mut fifos = Vec::new();
    let mut files: Vec<u64> = Vec::new();
    let mut files_unplaced = 0u32;
    let fdinfo = std::cell::OnceCell::new();
    let mut text = Vec::new();
    let mut link = Vec::new();
    for name in &names {
        // Closed since it was listed: nothing to keep.
        let Ok(target) = rustix::fs::readlinkat(&dir, name.as_c_str(), std::mem::take(&mut link))
        else {
            continue;
        };
        counts.descriptors += 1;
        let object = match classify_link(target.as_bytes()) {
            Link::Socket(inode) if inode > u64::from(u32::MAX) => {
                counts.refused += 1;
                None
            }
            Link::Socket(inode) => {
                sockets.push(inode);
                None
            }
            Link::Pipe(inode) => Some((ANON_PIPE_DEV, inode)),
            Link::Path => {
                counts.followed += 1;
                let st = rustix::fs::statx(
                    &dir,
                    name.as_c_str(),
                    AtFlags::STATX_DONT_SYNC,
                    StatxFlags::TYPE | StatxFlags::INO | StatxFlags::MNT_ID,
                )
                .ok();
                match st.map(|st| (FileType::from_raw_mode(st.stx_mode.into()), st)) {
                    Some((FileType::Fifo, st)) => {
                        let dev = u64::from(st.stx_dev_major) << 32 | u64::from(st.stx_dev_minor);
                        Some((dev, st.stx_ino))
                    }
                    Some((FileType::RegularFile, st)) => {
                        counts.files += 1;
                        if StatxFlags::from_bits_retain(st.stx_mask).contains(StatxFlags::MNT_ID) {
                            files.push(st.stx_mnt_id);
                        } else {
                            files_unplaced += 1;
                        }
                        None
                    }
                    _ => None,
                }
            }
            Link::Other => None,
        };
        link = target.into_bytes();
        if let Some(object) = object {
            counts.fdinfo += 1;
            if let Some((reads, writes)) = fifo_access(pid, &fdinfo, name, &mut text) {
                fifos.push(FifoEnd {
                    object,
                    reads,
                    writes,
                });
            }
        }
    }
    sockets.sort_unstable();
    sockets.dedup();
    FdRead::Read(Descriptors {
        sockets,
        fifos: merge_fifos(fifos),
        cut,
        netns: read_netns(pid),
        files: count_by_mount(files),
        files_unplaced,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_read_the_access_mode_from_fdinfo() {
        let fdinfo = |flags: &str| format!("pos:\t0\nflags:\t{flags}\nmnt_id:\t15\nino:\t9\n");
        assert_eq!(
            parse_fdinfo_access(fdinfo("02000000").as_bytes()),
            Some((true, false))
        );
        assert_eq!(
            parse_fdinfo_access(fdinfo("02000001").as_bytes()),
            Some((false, true))
        );
        assert_eq!(
            parse_fdinfo_access(fdinfo("0104002").as_bytes()),
            Some((true, true))
        );
        assert_eq!(parse_fdinfo_access(fdinfo("03").as_bytes()), None);
    }

    #[test]
    fn should_refuse_truncated_and_malformed_fdinfo() {
        let good = b"pos:\t0\nflags:\t02000001\nmnt_id:\t15\n";
        for n in 0..good.len() {
            // Cut before the flags' last digit, the mode reads as it stands or not at all.
            let _ = parse_fdinfo_access(&good[..n]);
        }
        assert_eq!(
            parse_fdinfo_access(&good[..13]),
            None,
            "flags: with no digits"
        );
        for bad in [
            &b"flags:\t9\n"[..],
            b"flags:\t-1\n",
            b"flags:\t0x1\n",
            b"flags:\t77777777777777777777777\n",
            b"flags:\t\xff\n",
            b"pos:\t0\n",
            b"",
        ] {
            assert_eq!(parse_fdinfo_access(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn should_classify_links_by_the_kernels_own_names_only() {
        assert_eq!(classify_link(b"socket:[123]"), Link::Socket(123));
        assert_eq!(classify_link(b"pipe:[77]"), Link::Pipe(77));
        assert_eq!(classify_link(b"/dev/null"), Link::Path);
        assert_eq!(
            classify_link(b"/tmp/socket:[1]"),
            Link::Path,
            "a file so named"
        );
        assert_eq!(classify_link(b"/memfd:x (deleted)"), Link::Path);
        for other in [
            &b"anon_inode:[eventfd]"[..],
            b"anon_inode:inotify",
            b"net:[4026531840]",
            b"socket:[]",
            b"socket:[12",
            b"socket:[1]x",
            b"socket:[-1]",
            b"socket:[+1]",
            b"socket:[99999999999999999999999]",
            b"pipe:[ 1]",
            b"",
            b"\xff",
        ] {
            assert_eq!(classify_link(other), Link::Other, "{other:?}");
        }
    }

    #[test]
    fn should_not_take_a_file_named_like_a_socket_for_one() {
        let dir = std::env::temp_dir().join(format!("procscape-forge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let forged = dir.join("socket:[1]");
        let file = File::create(&forged).unwrap();
        let link = std::fs::read_link(format!(
            "/proc/self/fd/{}",
            std::os::fd::AsRawFd::as_raw_fd(&file)
        ))
        .unwrap();
        assert!(link.as_os_str().as_encoded_bytes().starts_with(b"/"));
        assert_eq!(
            classify_link(link.as_os_str().as_encoded_bytes()),
            Link::Path
        );
        let budget = Budget::new(usize::MAX);
        let (FdRead::Read(d), _) =
            read_descriptors(std::process::id(), false, MAX_FDS_PER_PROCESS, &budget)
        else {
            panic!("readable");
        };
        assert!(!d.sockets.contains(&1), "the forged name is no socket");
        drop(file);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn should_count_this_processs_regular_files_by_their_mount() {
        let dir = std::env::temp_dir().join(format!("procscape-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let budget = Budget::new(usize::MAX);
        let opened: Vec<File> = (0..3)
            .map(|i| File::create(dir.join(format!("f{i}"))).unwrap())
            .collect();
        let mnt = rustix::fs::statx(rustix::fs::CWD, &dir, AtFlags::empty(), StatxFlags::MNT_ID)
            .unwrap()
            .stx_mnt_id;
        let (FdRead::Read(after), counts) =
            read_descriptors(std::process::id(), false, MAX_FDS_PER_PROCESS, &budget)
        else {
            panic!("readable");
        };
        // Other tests open files in this process at the same time, in other directories.
        assert!(after.files.iter().any(|&(id, n)| id == mnt && n >= 3));
        assert!(counts.files >= 3);
        assert!(
            after.files.windows(2).all(|w| w[0].0 < w[1].0),
            "sorted, distinct"
        );
        drop(opened);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn should_count_mount_ids_once_each() {
        assert_eq!(
            count_by_mount(vec![7, 3, 7, 7, 1]),
            [(1, 1), (3, 1), (7, 3)]
        );
        assert!(count_by_mount(Vec::new()).is_empty());
    }

    #[test]
    fn should_merge_a_processs_descriptors_on_one_pipe() {
        let end = |object, reads, writes| FifoEnd {
            object: (0, object),
            reads,
            writes,
        };
        let merged = merge_fifos(vec![
            end(7, true, false),
            end(3, false, true),
            end(7, false, true),
        ]);
        assert_eq!(merged, [end(3, false, true), end(7, true, true)]);
    }

    #[test]
    fn should_stop_a_scan_at_the_first_process_past_its_budget() {
        let budget = Budget::new(10);
        assert!(budget.take(4));
        assert!(budget.take(4));
        assert!(!budget.take(4), "only 2 left");
        assert!(!budget.take(1), "the scan stopped at the refused process");
        assert!(budget.take(0));
    }

    #[test]
    fn should_cut_a_table_past_the_per_process_limit() {
        // This test process holds stdin, stdout, stderr and more; a limit of 2 cuts it.
        let budget = Budget::new(usize::MAX);
        let (read, counts) = read_descriptors(std::process::id(), false, 2, &budget);
        let FdRead::Read(descriptors) = read else {
            panic!("this process's descriptors are readable: {read:?}");
        };
        assert!(descriptors.cut);
        assert!(counts.descriptors <= 2);
        assert!(descriptors.netns.is_some());
    }

    #[test]
    fn should_skip_a_process_past_the_scan_budget_without_listing_it() {
        let budget = Budget::new(0);
        let (read, counts) = read_descriptors(std::process::id(), false, 100, &budget);
        assert_eq!(read, FdRead::Skipped);
        assert_eq!(counts.descriptors, 0);
        // A budget smaller than the table refuses it after listing at most one more.
        let budget = Budget::new(2);
        let (read, _) = read_descriptors(std::process::id(), false, 100, &budget);
        assert_eq!(read, FdRead::Skipped);
        assert_eq!(budget.left(), 0);
    }

    #[test]
    fn should_find_both_ends_of_a_pipe_and_a_socket_pair_in_this_process() {
        let (reader, writer) = std::io::pipe().unwrap();
        let (a, _b) = std::os::unix::net::UnixStream::pair().unwrap();
        let pipe = rustix::fs::fstat(&reader).unwrap().st_ino;
        let socket = rustix::fs::fstat(&a).unwrap().st_ino;
        let budget = Budget::new(usize::MAX);
        let (FdRead::Read(d), _) =
            read_descriptors(std::process::id(), false, MAX_FDS_PER_PROCESS, &budget)
        else {
            panic!("readable");
        };
        assert!(d.sockets.contains(&socket));
        let end = d
            .fifos
            .iter()
            .find(|f| f.object == (ANON_PIPE_DEV, pipe))
            .expect("the pipe, keyed as an anonymous one");
        assert!(end.reads && end.writes, "this process holds both ends");
        drop((reader, writer));
    }

    #[test]
    fn should_key_a_named_fifo_by_its_device_and_inode() {
        let dir = std::env::temp_dir().join(format!("procscape-fifo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("fifo");
        rustix::fs::mknodat(
            rustix::fs::CWD,
            &path,
            FileType::Fifo,
            Mode::from_raw_mode(0o600),
            0,
        )
        .unwrap();
        // Read and write, so opening it does not wait for a peer.
        let fifo = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        let st =
            rustix::fs::statx(rustix::fs::CWD, &path, AtFlags::empty(), StatxFlags::INO).unwrap();
        let dev = u64::from(st.stx_dev_major) << 32 | u64::from(st.stx_dev_minor);
        let budget = Budget::new(usize::MAX);
        let (FdRead::Read(d), _) =
            read_descriptors(std::process::id(), false, MAX_FDS_PER_PROCESS, &budget)
        else {
            panic!("readable");
        };
        let end = d.fifos.iter().find(|f| f.object == (dev, st.stx_ino));
        assert!(end.is_some_and(|e| e.reads && e.writes), "{:?}", d.fifos);
        drop(fifo);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

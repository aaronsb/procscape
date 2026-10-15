//! Reads a process's descriptor table for its sockets and pipe ends (ADR-200 decision 1).
//!
//! Each `/proc/PID/fd/N` link is followed by `stat`, which gives the object's type and
//! identity; the link's text is never parsed and no path is kept. A FIFO's `fdinfo` gives
//! its access mode, which says whether the end reads or writes.
//!
//! The `stat` is a `statx` for type and inode only, with `AT_STATX_DONT_SYNC`: a descriptor
//! on a network or FUSE filesystem is then answered from the inode the kernel holds, not by
//! the filesystem. Without it, one process's descriptors on a slow sftp mount took seconds
//! each to follow, and a hung or hostile FUSE server could stall the scan for good.

use std::{
    fs::File,
    io::Read,
    os::unix::fs::MetadataExt,
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

use rustix::fs::{AtFlags, FileType, StatxFlags};

/// Most descriptors read per process, about twelve times the most seen (ADR-200 decision 6).
pub const MAX_FDS_PER_PROCESS: usize = 16_384;
/// Most descriptors read per scan across all processes.
pub const MAX_FDS_PER_SCAN: usize = 262_144;
/// Most bytes read from one `fdinfo` file; `flags` is on its second line.
const MAX_FDINFO: u64 = 4096;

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
}

/// Figures from one read, for `--dump` and `-v`.
#[derive(Clone, Copy, Debug, Default)]
pub struct FdCounts {
    /// Descriptors followed.
    pub descriptors: usize,
    /// `fdinfo` files read.
    pub fdinfo: usize,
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

fn read_table(pid: u32, per_process: usize, budget: &Budget, counts: &mut FdCounts) -> FdRead {
    let dir = format!("/proc/{pid}/fd");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return FdRead::Unreadable;
    };
    let mut names: Vec<_> = entries
        .flatten()
        .map(|e| e.file_name())
        .take(per_process.saturating_add(1))
        .collect();
    let cut = names.len() > per_process;
    names.truncate(per_process);
    if !budget.take(names.len()) {
        return FdRead::Skipped;
    }
    let mut sockets = Vec::new();
    let mut fifos = Vec::new();
    let mut path = String::new();
    let mut text = Vec::new();
    for name in &names {
        let Some(name) = name.to_str() else { continue };
        path.clear();
        path.push_str(&dir);
        path.push('/');
        path.push_str(name);
        // Closed since it was listed, or its link not followable: nothing to keep.
        let Ok(st) = rustix::fs::statx(
            rustix::fs::CWD,
            path.as_str(),
            AtFlags::STATX_DONT_SYNC,
            StatxFlags::TYPE | StatxFlags::INO,
        ) else {
            continue;
        };
        counts.descriptors += 1;
        let kind = FileType::from_raw_mode(st.stx_mode.into());
        if kind == FileType::Socket {
            sockets.push(st.stx_ino);
        } else if kind == FileType::Fifo {
            counts.fdinfo += 1;
            text.clear();
            let access = File::open(format!("/proc/{pid}/fdinfo/{name}"))
                .and_then(|f| f.take(MAX_FDINFO).read_to_end(&mut text))
                .ok()
                .and_then(|_| parse_fdinfo_access(&text));
            if let Some((reads, writes)) = access {
                let dev = u64::from(st.stx_dev_major) << 32 | u64::from(st.stx_dev_minor);
                fifos.push(FifoEnd {
                    object: (dev, st.stx_ino),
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
    fn should_skip_a_process_past_the_scan_budget() {
        let budget = Budget::new(0);
        let (read, _) = read_descriptors(std::process::id(), false, 100, &budget);
        assert_eq!(read, FdRead::Skipped);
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
            .find(|f| f.object.1 == pipe)
            .expect("the pipe");
        assert!(end.reads && end.writes, "this process holds both ends");
        drop((reader, writer));
    }
}

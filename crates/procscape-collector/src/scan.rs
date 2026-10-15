//! The once-per-scan parts of reading relations (ADR-200 decisions 2 and 6): how often to
//! scan, where a scan cut short resumes, each network namespace's tables, and the figures
//! `--dump` and `-v` report.

use std::{collections::BTreeMap, fmt, fs::File, time::Instant};

use procscape_protocol::{Ends, Relation, RelationKind};
use rustix::fs::{AtFlags, Mode, OFlags, StatxFlags};

use crate::{
    fds::{FdCounts, FdRead},
    nettables::{self, NsTables},
    procfs,
};

/// Most bytes read from one `/proc/PID/net` table, as for maps; a longer table is read to
/// its last whole row within the limit and its namespace marked cut.
pub const MAX_TABLE_BYTES: usize = procfs::MAX_MAPS_BYTES;
/// Most table bytes a scan reads across every namespace: twice one table's limit, and
/// about 130 times the 242 KB measured for 18 namespaces with privilege.
pub const MAX_TABLE_BYTES_PER_SCAN: usize = 2 * MAX_TABLE_BYTES;
/// Most network namespaces a scan reads tables for: about seven times the 18 measured
/// with privilege. Each costs about 2 ms; the processes of the rest are unplaced.
pub const MAX_NAMESPACES: usize = 128;

/// Relations are scanned on every k-th tick: `relations_interval` over `interval`, rounded
/// up, at least 1. A quotient within a millionth of a whole number counts as that number,
/// so 3 s over 0.2 s is 15, not 16.
pub fn scan_every(relations_interval: f64, interval: f64) -> u32 {
    let ticks = relations_interval / interval;
    if !ticks.is_finite() || ticks <= 1.0 {
        return 1;
    }
    let near = ticks.round();
    let k = if (ticks - near).abs() < 1e-6 {
        near
    } else {
        ticks.ceil()
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // k is in 1..=u32::MAX
    let k = k.min(f64::from(u32::MAX)) as u32;
    k.max(1)
}

/// Sorts `pids` into the order a scan reads them: from `resume` up, then the rest, so a
/// scan cut short by its budget starts the next one where it stopped.
pub fn scan_order(pids: &mut [u32], resume: u32) {
    pids.sort_unstable_by_key(|&p| (p < resume, p));
}

/// Where the next scan starts: the first process in this scan's order that its budget
/// skipped, or the start when none was.
pub fn resume_from(skipped: impl IntoIterator<Item = u32>, resume: u32) -> u32 {
    skipped
        .into_iter()
        .min_by_key(|&p| (p < resume, p))
        .unwrap_or(0)
}

/// Figures from reading every namespace's tables.
#[derive(Clone, Copy, Debug, Default)]
pub struct TableStats {
    /// Namespaces whose tables were read.
    pub namespaces: usize,
    /// Of those, namespaces with a table cut at a limit.
    pub cut: usize,
    /// Namespaces no process's tables could be read for, or past [`MAX_NAMESPACES`].
    pub unread: usize,
    /// Tables read.
    pub files: usize,
    /// Bytes read.
    pub bytes: usize,
    /// Rows parsed.
    pub rows: usize,
}

/// The inode of the network namespace of the process `dir` is the `/proc` directory of.
fn netns_of(dir: &rustix::fd::OwnedFd) -> Option<u64> {
    rustix::fs::statx(dir, "ns/net", AtFlags::empty(), StatxFlags::INO)
        .ok()
        .map(|st| st.stx_ino)
}

/// Reads `name` under `dir` into `buf`, at most `limit` bytes; a longer table is cut at
/// its last whole row. Returns whether it was cut, or `None` if it could not be read.
fn read_table(
    dir: &rustix::fd::OwnedFd,
    name: &str,
    buf: &mut Vec<u8>,
    limit: usize,
) -> Option<bool> {
    let fd = rustix::fs::openat(
        dir,
        format!("net/{name}"),
        OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .ok()?;
    let longer = procfs::read_file(File::from(fd), buf, limit).ok()?;
    if longer {
        let whole = buf.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        buf.truncate(whole);
    }
    Some(longer)
}

/// Reads the four tables of namespace `netns` from `pid`, through its `/proc` directory,
/// checking before and after that the directory still belongs to a process of that
/// namespace: an exited pid fails to open, a reused pid is a new directory.
fn read_namespace(
    netns: u64,
    pid: u32,
    buf: &mut Vec<u8>,
    budget: &mut usize,
    stats: &mut TableStats,
) -> Option<NsTables> {
    let dir = rustix::fs::open(
        format!("/proc/{pid}"),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .ok()?;
    if netns_of(&dir) != Some(netns) {
        return None;
    }
    let mut tables = NsTables {
        netns,
        ..NsTables::default()
    };
    let (mut files, mut bytes, mut any) = (0, 0, false);
    for (proto, name) in nettables::TABLES {
        let limit = MAX_TABLE_BYTES.min(*budget);
        if limit == 0 {
            tables.cut = true;
            break;
        }
        let Some(cut) = read_table(&dir, name, buf, limit) else {
            continue;
        };
        any = true;
        tables.cut |= cut;
        files += 1;
        bytes += buf.len();
        *budget -= buf.len();
        tables.rows.extend(nettables::parse_table(proto, buf));
    }
    if !any || netns_of(&dir) != Some(netns) {
        return None;
    }
    stats.files += files;
    stats.bytes += bytes;
    Some(tables)
}

/// Reads each network namespace's four tables once, from the first of its processes
/// whose tables can be read: the namespaces with the most processes first, at most
/// [`MAX_NAMESPACES`] of them and [`MAX_TABLE_BYTES_PER_SCAN`] bytes in all.
pub fn read_tables(namespaces: &BTreeMap<u64, Vec<u32>>) -> (Vec<NsTables>, TableStats) {
    let mut order: Vec<(&u64, &Vec<u32>)> = namespaces.iter().collect();
    order.sort_by_key(|(ns, pids)| (std::cmp::Reverse(pids.len()), **ns));
    let mut stats = TableStats::default();
    let mut budget = MAX_TABLE_BYTES_PER_SCAN;
    let mut buf = Vec::new();
    let mut out = Vec::new();
    for (&netns, pids) in order {
        let read = (out.len() < MAX_NAMESPACES)
            .then(|| {
                pids.iter()
                    .find_map(|&pid| read_namespace(netns, pid, &mut buf, &mut budget, &mut stats))
            })
            .flatten();
        let Some(tables) = read else {
            stats.unread += 1;
            continue;
        };
        stats.namespaces += 1;
        stats.cut += usize::from(tables.cut);
        stats.rows += tables.rows.len();
        out.push(tables);
    }
    (out, stats)
}

/// Milliseconds since `since`.
pub fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e3
}

/// What a relations scan read and found, for `--dump` and `-v`.
#[derive(Clone, Debug, Default)]
pub struct ScanReport {
    /// Reader time spent listing and following descriptors, summed over threads, ms.
    pub fd_ms: f64,
    /// Descriptor links read.
    pub descriptors: usize,
    /// Links with a path followed by `statx`.
    pub followed: usize,
    /// `fdinfo` files read.
    pub fdinfo: usize,
    /// Sockets refused for an inode past `u32::MAX`.
    pub refused: usize,
    /// Processes whose descriptors were read whole.
    pub read: usize,
    /// Processes cut at the per-process limit.
    pub cut: usize,
    /// Processes whose descriptor table could not be read.
    pub unreadable: usize,
    /// Processes left for the next scan by the per-scan budget.
    pub skipped: usize,
    /// Kernel threads, which hold none.
    pub kernel_threads: usize,
    /// Processes read whose network namespace could not be.
    pub netns_unreadable: usize,
    /// Processes whose stored descriptors were dropped: too old a set past the cap on
    /// stored descriptors, or read under an identity the process no longer has.
    pub dropped: usize,
    /// Time for the `sock_diag` dump, ms.
    pub unix_ms: f64,
    /// Unix sockets in the dump.
    pub unix_sockets: usize,
    /// Why the dump failed, if it did.
    pub unix_error: Option<String>,
    /// The dump held more sockets than are read.
    pub unix_cut: bool,
    /// Time reading the namespaces' tables, ms.
    pub tables_ms: f64,
    /// What reading the tables found.
    pub tables: TableStats,
    /// Time pairing, from the readings to the relation table, ms.
    pub pair_ms: f64,
    /// Operations pairing spent.
    pub pair_ops: u64,
    /// Pairing ran out of operations; the last scan's relations and ends stand.
    pub pair_cut: bool,
    /// The most relations one process had of each kind, before the caps.
    pub busiest: [usize; 4],
    /// Relations the caps left out.
    pub left_out: usize,
    /// The cap on relations in all was reached.
    pub relations_cut: bool,
    /// Relations sent, by kind, in [`RelationKind::ALL`] order.
    pub relations: [usize; 4],
    /// Relations marked candidate.
    pub candidates: usize,
    /// Terminal counts summed over processes.
    pub ends: Ends,
    /// Listening ports sent, summed over processes, those left out included.
    pub ports: usize,
}

impl ScanReport {
    /// Notes one process's descriptor read.
    pub fn note(&mut self, read: &FdRead, counts: &FdCounts) {
        #[allow(clippy::cast_precision_loss)] // display only
        let ms = counts.nanos as f64 / 1e6;
        self.fd_ms += ms;
        self.descriptors += counts.descriptors;
        self.followed += counts.followed;
        self.fdinfo += counts.fdinfo;
        self.refused += counts.refused;
        match read {
            FdRead::Read(d) => {
                self.read += usize::from(!d.cut);
                self.cut += usize::from(d.cut);
                self.netns_unreadable += usize::from(d.netns.is_none());
            }
            FdRead::KernelThread => self.kernel_threads += 1,
            FdRead::Unreadable => self.unreadable += 1,
            FdRead::Skipped => self.skipped += 1,
        }
    }

    /// One line for `-v`.
    pub fn summary(&self) -> String {
        format!(
            "relations scan: {} relations ({} candidate) · {} descriptors · {} unreadable, {} skipped · {} pairing ops{} · {:.1} ms",
            self.relations.iter().sum::<usize>(),
            self.candidates,
            self.descriptors,
            self.unreadable,
            self.skipped,
            self.pair_ops,
            if self.pair_cut { " (cut)" } else { "" },
            self.total_ms()
        )
    }

    /// Counts the relations and sums the ends that went out.
    pub fn tally<'a>(
        &mut self,
        relations: impl Iterator<Item = &'a Relation>,
        ends: impl Iterator<Item = &'a Ends>,
    ) {
        for r in relations {
            let kind = RelationKind::ALL.iter().position(|k| *k == r.kind);
            self.relations[kind.unwrap_or(0)] += 1;
            self.candidates += usize::from(r.candidate);
        }
        let t = &mut self.ends;
        for e in ends {
            t.listening.unix += e.listening.unix;
            t.listening.inet += e.listening.inet;
            t.off_host += e.off_host;
            t.unpaired.unix += e.unpaired.unix;
            t.unpaired.pipe += e.unpaired.pipe;
            t.unpaired.inet += e.unpaired.inet;
            t.unplaced += e.unplaced;
            t.relations_left += e.relations_left;
            self.ports += e.ports.len() + e.ports_left as usize;
        }
    }

    /// The reader time from listing descriptors through pairing, ms.
    pub fn total_ms(&self) -> f64 {
        self.fd_ms + self.unix_ms + self.tables_ms + self.pair_ms
    }
}

impl fmt::Display for ScanReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kinds: Vec<String> = RelationKind::ALL
            .iter()
            .zip(self.relations)
            .map(|(k, n)| format!("{} {n}", k.label()))
            .collect();
        let busiest: Vec<String> = RelationKind::ALL
            .iter()
            .zip(self.busiest)
            .map(|(k, n)| format!("{} {n}", k.label()))
            .collect();
        let e = &self.ends;
        writeln!(
            f,
            "relations: {} ({} candidate) · {}",
            self.relations.iter().sum::<usize>(),
            self.candidates,
            kinds.join(" · ")
        )?;
        writeln!(
            f,
            "  busiest process per kind: {} · left out by the caps {}{}",
            busiest.join(" · "),
            self.left_out,
            if self.relations_cut {
                " (total cap reached)"
            } else {
                ""
            }
        )?;
        writeln!(
            f,
            "  terminals: listening unix {} inet {} ({} ports) · off-host {} · unpaired unix {} pipe {} inet {} · unplaced {}",
            e.listening.unix,
            e.listening.inet,
            self.ports,
            e.off_host,
            e.unpaired.unix,
            e.unpaired.pipe,
            e.unpaired.inet,
            e.unplaced
        )?;
        writeln!(
            f,
            "  descriptors: {} processes read, {} cut, {} unreadable, {} skipped, {} kernel threads, {} dropped · {} links, {} followed, {} fdinfo, {} refused · netns unreadable {}",
            self.read,
            self.cut,
            self.unreadable,
            self.skipped,
            self.kernel_threads,
            self.dropped,
            self.descriptors,
            self.followed,
            self.fdinfo,
            self.refused,
            self.netns_unreadable
        )?;
        let cut = if self.unix_cut { ", cut" } else { "" };
        let unix = self.unix_error.as_ref().map_or_else(
            || format!("{} sockets{cut}", self.unix_sockets),
            |e| format!("failed: {e}"),
        );
        writeln!(
            f,
            "  unix dump: {unix} · tables: {} namespaces ({} cut, {} unread), {} files, {} KiB, {} rows",
            self.tables.namespaces,
            self.tables.cut,
            self.tables.unread,
            self.tables.files,
            self.tables.bytes >> 10,
            self.tables.rows
        )?;
        write!(
            f,
            "  time: descriptors {:.1} ms (reader time) · unix dump {:.1} ms · tables {:.1} ms · pairing {:.1} ms, {} ops{} · total {:.1} ms",
            self.fd_ms,
            self.unix_ms,
            self.tables_ms,
            self.pair_ms,
            self.pair_ops,
            if self.pair_cut {
                " (cut: last relations kept)"
            } else {
                ""
            },
            self.total_ms()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_scan_every_kth_tick_rounding_seconds_up_to_whole_ticks() {
        assert_eq!(scan_every(3.0, 1.0), 3, "the defaults");
        assert_eq!(scan_every(3.0, 0.2), 15, "not 16 from 15.000000000000002");
        assert_eq!(scan_every(3.0, 2.0), 2, "1.5 rounds up");
        assert_eq!(scan_every(1.0, 1.0), 1);
        assert_eq!(scan_every(0.5, 1.0), 1, "at or below the tick: every tick");
        assert_eq!(scan_every(0.0, 1.0), 1);
        assert_eq!(scan_every(3.1, 1.0), 4);
        assert_eq!(scan_every(f64::INFINITY, 1.0), 1);
        assert_eq!(scan_every(1e12, 0.1), u32::MAX);
    }

    #[test]
    fn should_resume_a_cut_scan_where_it_stopped() {
        let mut pids = vec![9, 1, 30, 4, 12];
        scan_order(&mut pids, 10);
        assert_eq!(pids, [12, 30, 1, 4, 9]);
        assert_eq!(resume_from([30, 1, 4], 10), 30);
        assert_eq!(resume_from([4, 9], 10), 4, "wrapped round");
        assert_eq!(resume_from([], 10), 0, "nothing skipped: start over");
    }

    fn my_netns() -> u64 {
        crate::fds::read_netns(std::process::id()).unwrap()
    }

    #[test]
    fn should_read_this_namespaces_tables_once() {
        let me = std::process::id();
        let namespaces = BTreeMap::from([(my_netns(), vec![u32::MAX, me])]);
        let (tables, stats) = read_tables(&namespaces);
        assert_eq!(tables.len(), 1);
        assert_eq!(stats.namespaces, 1);
        assert!(stats.files >= 1, "the first pid is gone; the second reads");
        assert!(!tables[0].cut);
    }

    #[test]
    fn should_not_read_a_namespace_through_a_process_of_another() {
        let namespaces = BTreeMap::from([(my_netns() ^ 1, vec![std::process::id()])]);
        let (tables, stats) = read_tables(&namespaces);
        assert!(tables.is_empty(), "this process is in another namespace");
        assert_eq!(stats.unread, 1);
    }

    #[test]
    fn should_cut_a_table_at_its_last_whole_row() {
        let me = std::process::id();
        let dir = rustix::fs::open(
            format!("/proc/{me}"),
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .unwrap();
        let mut buf = Vec::new();
        let whole = read_table(&dir, "tcp", &mut buf, usize::MAX).unwrap();
        assert!(!whole);
        let full = buf.clone();
        let first_row = full.iter().position(|&b| b == b'\n').unwrap() + 1;
        let cut = read_table(&dir, "tcp", &mut buf, first_row + 5).unwrap();
        assert!(cut, "longer than the limit");
        assert_eq!(buf, full[..first_row], "only whole rows are kept");
    }
}

//! The once-per-scan parts of reading relations (ADR-200 decisions 2 and 6): how often to
//! scan, where a scan cut short resumes, each network namespace's tables, and the figures
//! `--dump` and `-v` report.

use std::{
    collections::{BTreeMap, HashMap},
    fmt,
    time::Instant,
};

use procscape_protocol::{Delta, Ends, ProcessId, Relation, RelationKey, RelationKind};

use crate::{
    fds::{FdCounts, FdRead},
    nettables::{self, Row},
    procfs,
};

/// Most bytes read from one `/proc/PID/net` table, as for maps; a longer table is dropped.
pub const MAX_TABLE_BYTES: usize = procfs::MAX_MAPS_BYTES;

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
    /// Namespaces read.
    pub namespaces: usize,
    /// Tables read.
    pub files: usize,
    /// Bytes read.
    pub bytes: usize,
    /// Rows parsed.
    pub rows: usize,
    /// Tables that could not be read or were over [`MAX_TABLE_BYTES`].
    pub failures: usize,
}

/// Reads the four tables of each network namespace once, from the first of its processes
/// whose tables can be read. Returns one list of rows per namespace.
pub fn read_tables(namespaces: &BTreeMap<u64, Vec<u32>>) -> (Vec<Vec<Row>>, TableStats) {
    let mut stats = TableStats::default();
    let mut buf = Vec::new();
    let mut out = Vec::with_capacity(namespaces.len());
    for pids in namespaces.values() {
        let mut read = None;
        for &pid in pids {
            let mut rows = Vec::new();
            let mut failures = 0;
            let mut any = false;
            for (proto, name) in nettables::TABLES {
                match procfs::read_into(
                    &format!("/proc/{pid}/net/{name}"),
                    &mut buf,
                    MAX_TABLE_BYTES,
                ) {
                    Ok(false) => {
                        any = true;
                        stats.files += 1;
                        stats.bytes += buf.len();
                        rows.extend(nettables::parse_table(proto, &buf));
                    }
                    Ok(true) => {
                        any = true;
                        failures += 1;
                    }
                    Err(_) => failures += 1,
                }
            }
            if any {
                stats.failures += failures;
                read = Some(rows);
                break;
            }
        }
        if let Some(rows) = read {
            stats.namespaces += 1;
            stats.rows += rows.len();
            out.push(rows);
        } else {
            stats.failures += nettables::TABLES.len();
        }
    }
    (out, stats)
}

/// Milliseconds since `since`.
pub fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e3
}

/// The relations and ends as last sent (ADR-200 decision 8). A scan replaces them; between
/// scans they change only by removal, so every relation always joins two processes the
/// viewer holds.
#[derive(Debug, Default)]
pub struct Table {
    relations: HashMap<RelationKey, Relation>,
    /// Only ends with something to say; any other process's are the default.
    ends: HashMap<ProcessId, Ends>,
}

impl Table {
    /// Ends every relation of a process that is `gone` (exited) or `withheld` (under
    /// `--conceal`, no longer the user's own), in this tick's delta. A gone process's ends
    /// go with it unsent; a withheld one's are cleared.
    pub fn remove(
        &mut self,
        gone: impl Fn(ProcessId) -> bool,
        withheld: impl Fn(ProcessId) -> bool,
        delta: &mut Delta,
    ) {
        let off = |p| gone(p) || withheld(p);
        self.relations.retain(|key, _| {
            let ended = off(key.a) || off(key.b);
            if ended {
                delta.relations_ended.push(*key);
            }
            !ended
        });
        self.ends.retain(|&id, _| {
            if gone(id) {
                return false;
            }
            let cleared = withheld(id);
            if cleared {
                delta.ends.push((id, Ends::default()));
            }
            !cleared
        });
        delta.relations_ended.sort_unstable();
    }

    /// A process started since the last scan: its descriptors are not yet read.
    pub fn started(&mut self, id: ProcessId, delta: &mut Delta) {
        let ends = Ends::not_yet_read();
        delta.ends.push((id, ends.clone()));
        self.ends.insert(id, ends);
    }

    /// Replaces the table with a scan's findings, sending what changed: relations new or
    /// changed, the keys of those that ended, and each process's ends that differ.
    pub fn replace(
        &mut self,
        relations: HashMap<RelationKey, Relation>,
        ends: impl IntoIterator<Item = (ProcessId, Ends)>,
        delta: &mut Delta,
    ) {
        for (key, r) in &relations {
            if self.relations.get(key) != Some(r) {
                delta.relations.push(*r);
            }
        }
        let ended = self.relations.keys().filter(|k| !relations.contains_key(k));
        delta.relations_ended.extend(ended);
        self.relations = relations;
        for (id, new) in ends {
            let old = self.ends.get(&id);
            if old.map_or(!new.is_empty(), |old| *old != new) {
                delta.ends.push((id, new.clone()));
            }
            if new.is_empty() {
                self.ends.remove(&id);
            } else {
                self.ends.insert(id, new);
            }
        }
        delta.relations.sort_unstable_by_key(Relation::key);
        delta.relations_ended.sort_unstable();
        delta.ends.sort_unstable_by_key(|(id, _)| *id);
    }

    /// Every relation, sorted by key.
    pub fn relations(&self) -> Vec<Relation> {
        let mut out: Vec<Relation> = self.relations.values().copied().collect();
        out.sort_unstable_by_key(Relation::key);
        out
    }

    /// Every process's ends that say something, sorted by identity.
    pub fn ends(&self) -> Vec<(ProcessId, Ends)> {
        let mut out: Vec<(ProcessId, Ends)> =
            self.ends.iter().map(|(id, e)| (*id, e.clone())).collect();
        out.sort_unstable_by_key(|(id, _)| *id);
        out
    }

    /// The ends sent for `id`.
    pub fn ends_of(&self, id: ProcessId) -> Ends {
        self.ends.get(&id).cloned().unwrap_or_default()
    }
}

/// What a relations scan read and found, for `--dump` and `-v`.
#[derive(Clone, Debug, Default)]
pub struct ScanReport {
    /// Reader time spent listing and following descriptors, summed over threads, ms.
    pub fd_ms: f64,
    /// Descriptors followed.
    pub descriptors: usize,
    /// `fdinfo` files read.
    pub fdinfo: usize,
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
    /// Relations by kind, in [`RelationKind::ALL`] order.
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
        self.fdinfo += counts.fdinfo;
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
            "relations scan: {} relations ({} candidate) · {} descriptors · {} unreadable, {} skipped · {:.1} ms",
            self.relations.iter().sum::<usize>(),
            self.candidates,
            self.descriptors,
            self.unreadable,
            self.skipped,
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
            "  descriptors: {} processes read, {} cut, {} unreadable, {} skipped, {} kernel threads · {} followed, {} fdinfo · netns unreadable {}",
            self.read,
            self.cut,
            self.unreadable,
            self.skipped,
            self.kernel_threads,
            self.descriptors,
            self.fdinfo,
            self.netns_unreadable
        )?;
        let cut = if self.unix_cut { ", cut" } else { "" };
        let unix = self.unix_error.as_ref().map_or_else(
            || format!("{} sockets{cut}", self.unix_sockets),
            |e| format!("failed: {e}"),
        );
        writeln!(
            f,
            "  unix dump: {unix} · tables: {} namespaces, {} files, {} KiB, {} rows, {} failures",
            self.tables.namespaces,
            self.tables.files,
            self.tables.bytes >> 10,
            self.tables.rows,
            self.tables.failures
        )?;
        write!(
            f,
            "  time: descriptors {:.1} ms (reader time) · unix dump {:.1} ms · tables {:.1} ms · pairing {:.1} ms · total {:.1} ms",
            self.fd_ms,
            self.unix_ms,
            self.tables_ms,
            self.pair_ms,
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

    fn id(n: u32) -> ProcessId {
        ProcessId {
            pid: n,
            start_ticks: u64::from(n),
        }
    }

    fn relation(a: u32, b: u32, kind: RelationKind, count: u32) -> Relation {
        Relation {
            a: id(a),
            b: id(b),
            kind,
            count,
            candidate: false,
        }
    }

    fn table(relations: &[Relation], ends: &[(u32, Ends)]) -> Table {
        let mut table = Table::default();
        table.replace(
            relations.iter().map(|r| (r.key(), *r)).collect(),
            ends.iter().map(|(n, e)| (id(*n), e.clone())),
            &mut Delta::empty(0, 0),
        );
        table
    }

    fn listening(n: u32) -> Ends {
        Ends {
            listening: procscape_protocol::Listening { unix: n, inet: 0 },
            ..Ends::default()
        }
    }

    #[test]
    fn should_end_an_exited_processs_relations_in_the_tick_it_exits() {
        let unix = relation(1, 2, RelationKind::Unix, 1);
        let pipe = relation(3, 1, RelationKind::Pipe, 1);
        let kept = relation(3, 4, RelationKind::Pipe, 1);
        let mut table = table(&[unix, pipe, kept], &[(1, listening(1)), (3, listening(2))]);
        let mut delta = Delta::empty(0, 0);
        table.remove(|p| p == id(1), |_| false, &mut delta);
        assert_eq!(delta.relations_ended, {
            let mut keys = vec![unix.key(), pipe.key()];
            keys.sort_unstable();
            keys
        });
        assert!(delta.ends.is_empty(), "an exited process's ends go unsent");
        assert_eq!(table.relations(), [kept]);
        assert_eq!(table.ends(), [(id(3), listening(2))]);
    }

    #[test]
    fn should_withhold_a_process_that_stops_being_the_users_own_at_once() {
        let unix = relation(1, 2, RelationKind::Unix, 1);
        let mut table = table(&[unix], &[(2, listening(1))]);
        let mut delta = Delta::empty(0, 0);
        table.remove(|_| false, |p| p == id(2), &mut delta);
        assert_eq!(delta.relations_ended, [unix.key()]);
        assert_eq!(
            delta.ends,
            [(id(2), Ends::default())],
            "its ends are cleared"
        );
        assert!(table.relations().is_empty() && table.ends().is_empty());
    }

    #[test]
    fn should_send_only_what_a_scan_changed() {
        let same = relation(1, 2, RelationKind::Unix, 1);
        let growing = relation(1, 3, RelationKind::Unix, 1);
        let ending = relation(2, 3, RelationKind::Shared, 1);
        let mut table = table(
            &[same, growing, ending],
            &[(1, listening(1)), (2, listening(1))],
        );
        let grown = Relation {
            count: 2,
            ..growing
        };
        let fresh = relation(4, 1, RelationKind::Pipe, 1);
        let relations = [same, grown, fresh].map(|r| (r.key(), r)).into();
        let mut delta = Delta::empty(0, 0);
        table.replace(
            relations,
            [
                (id(1), listening(1)),
                (id(2), Ends::default()),
                (id(3), Ends::not_yet_read()),
            ],
            &mut delta,
        );
        let mut changed = vec![grown, fresh];
        changed.sort_unstable_by_key(Relation::key);
        assert_eq!(delta.relations, changed);
        assert_eq!(delta.relations_ended, [ending.key()]);
        assert_eq!(
            delta.ends,
            [(id(2), Ends::default()), (id(3), Ends::not_yet_read())]
        );
        assert_eq!(table.ends().len(), 2, "an empty one is dropped");
    }

    #[test]
    fn should_say_a_started_process_is_not_yet_read() {
        let mut table = Table::default();
        let mut delta = Delta::empty(0, 0);
        table.started(id(7), &mut delta);
        assert_eq!(delta.ends, [(id(7), Ends::not_yet_read())]);
        assert_eq!(
            table.ends_of(id(7)).fds,
            procscape_protocol::FdState::NotYetRead
        );
    }

    #[test]
    fn should_read_this_namespaces_tables_once() {
        let me = std::process::id();
        let namespaces = BTreeMap::from([(1, vec![u32::MAX, me])]);
        let (tables, stats) = read_tables(&namespaces);
        assert_eq!(tables.len(), 1);
        assert_eq!(stats.namespaces, 1);
        assert!(stats.files >= 1, "the first pid is gone; the second reads");
    }
}

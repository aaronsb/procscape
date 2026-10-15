//! The relations scan as a tick runs it (ADR-200 decisions 6 to 10): what each process's
//! descriptors were found to be, the bound on what pairing consumes, removal between
//! scans, and the scan that replaces the relation table.

use std::{collections::BTreeMap, time::Instant};

use procscape_protocol::{Delta, Ends, FdState, ProcessId, Relation};

use super::{Entry, State};
use crate::{
    fds::{self, FdCounts, FdRead},
    nettables::NsTables,
    procfs::Identity,
    relations::{self, Holdings},
    scan::{self, ScanReport},
    sockdiag::{self, UnixSocket},
};

/// How much a relations scan reads, and keeps, at most (ADR-200 decision 6).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Most descriptors per process.
    pub fds_per_process: usize,
    /// Most descriptors per scan across all processes.
    pub fds_per_scan: usize,
    /// Most sockets and pipe ends kept between scans, across processes: what pairing reads,
    /// whatever skipped processes still hold from earlier scans.
    pub stored: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            fds_per_process: fds::MAX_FDS_PER_PROCESS,
            fds_per_scan: fds::MAX_FDS_PER_SCAN,
            stored: fds::MAX_FDS_PER_SCAN,
        }
    }
}

/// What a scan reads once: the unix sockets and each network namespace's tables.
#[derive(Debug, Default)]
pub struct Sources {
    /// The unix sockets of the collector's namespace.
    pub unix: Vec<UnixSocket>,
    /// The tables of every namespace read.
    pub tables: Vec<NsTables>,
}

impl Sources {
    /// Dumps the unix sockets and reads the tables of `namespaces`, each a namespace's
    /// processes, timing both into `report`.
    pub fn live(namespaces: &BTreeMap<u64, Vec<u32>>, report: &mut ScanReport) -> Self {
        let t = Instant::now();
        let unix = sockdiag::dump_unix().unwrap_or_else(|e| {
            report.unix_error = Some(e.to_string());
            sockdiag::UnixDump::default()
        });
        report.unix_ms = scan::ms(t);
        report.unix_sockets = unix.sockets.len();
        report.unix_cut = unix.cut;
        let t = Instant::now();
        let (tables, stats) = scan::read_tables(namespaces);
        (report.tables_ms, report.tables) = (scan::ms(t), stats);
        Self {
            unix: unix.sockets,
            tables,
        }
    }
}

impl Entry {
    /// Takes this tick's identity and descriptor read. Descriptors read under another
    /// identity, or before an exec, are another program's: unless this tick reads them
    /// afresh they are dropped, and the process waits for the next scan. Returns whether
    /// they were.
    pub(super) fn track(
        &mut self,
        own: bool,
        identity: Option<Identity>,
        exec: [u64; 5],
        fds: Option<(FdRead, FdCounts)>,
        scan: u64,
    ) -> bool {
        let fresh = matches!(&fds, Some((read, _)) if *read != FdRead::Skipped);
        let changed = (self.own, self.identity, self.exec) != (own, identity, exec);
        let dropped = changed && !fresh && self.descriptors.is_some();
        if dropped {
            (self.descriptors, self.fds) = (None, FdState::NotYetRead);
        }
        (self.own, self.identity, self.exec) = (own, identity, exec);
        if let Some((read, _)) = fds {
            self.take_fds(read, scan);
        }
        dropped
    }

    /// Keeps what scan `scan` read of the descriptors; a process the scan's budget skipped
    /// keeps its last ones.
    fn take_fds(&mut self, read: FdRead, scan: u64) {
        match read {
            FdRead::Read(d) => {
                self.fds = if d.cut { FdState::Cut } else { FdState::Read };
                self.descriptors = Some(d);
                self.fds_scan = scan;
            }
            FdRead::KernelThread => (self.fds, self.descriptors) = (FdState::Read, None),
            FdRead::Unreadable => (self.fds, self.descriptors) = (FdState::Unreadable, None),
            FdRead::Skipped => {}
        }
    }
}

impl State {
    /// Relations as last sent, sorted by key.
    pub fn relations(&self) -> Vec<Relation> {
        self.table.relations()
    }

    /// The ends last sent for `id`.
    pub fn ends_of(&self, id: ProcessId) -> Ends {
        self.table.ends_of(id)
    }

    /// An exit, or under --conceal a process no longer the user's own, ends its relations
    /// in this tick, scan or not (ADR-200 decision 8).
    pub(super) fn end_relations(&mut self, delta: &mut Delta) {
        let (entries, conceal) = (&self.entries, self.conceal);
        self.table.remove(
            |id| !entries.contains_key(&id),
            |id| conceal && entries.get(&id).is_some_and(|e| !e.own),
            delta,
        );
    }

    /// Keeps the descriptors stored across processes within [`Limits::stored`], dropping
    /// the oldest sets first; their processes are then not yet read. A scan reads at most
    /// its budget afresh, so only sets older than this scan are dropped.
    fn bound_stored(&mut self) {
        let mut stored: Vec<(u64, ProcessId, usize)> = self
            .entries
            .iter()
            .filter_map(|(id, e)| Some((e.fds_scan, *id, e.descriptors.as_ref()?.len())))
            .collect();
        let mut total: usize = stored.iter().map(|s| s.2).sum();
        if total <= self.limits.stored {
            return;
        }
        stored.sort_unstable();
        for (_, id, len) in stored {
            if total <= self.limits.stored {
                break;
            }
            if let Some(e) = self.entries.get_mut(&id) {
                (e.descriptors, e.fds) = (None, FdState::NotYetRead);
                self.dropped += 1;
            }
            total -= len;
        }
    }

    /// Pairs what this scan read into relations and terminals and sends what changed
    /// (ADR-200 decisions 2 to 10). A pass that runs out of operations keeps the last
    /// relations and ends.
    pub(super) fn scan_relations(
        &mut self,
        report: &mut ScanReport,
        delta: &mut Delta,
        sources: impl FnOnce(&BTreeMap<u64, Vec<u32>>, &mut ScanReport) -> Sources,
    ) {
        self.bound_stored();
        report.dropped = std::mem::take(&mut self.dropped);
        let conceal = self.conceal;
        // Under --conceal only the user's own processes are visible to pairing, and only
        // their namespaces are read (decision 10).
        let visible = |e: &Entry| !conceal || e.own;
        let mut namespaces: BTreeMap<u64, Vec<u32>> = BTreeMap::new();
        for (id, e) in &self.entries {
            if let Some(ns) = e.descriptors.as_ref().and_then(|d| d.netns)
                && visible(e)
            {
                namespaces.entry(ns).or_default().push(id.pid);
            }
        }
        let sources = sources(&namespaces, report);

        let t = Instant::now();
        let holdings: Vec<Holdings<'_>> = self
            .entries
            .iter()
            .map(|(id, e)| {
                Holdings {
                    id: *id,
                    descriptors: e.descriptors.as_ref(),
                    shared: &e.shared,
                }
                .visible(visible(e))
            })
            .collect();
        let mut paired = relations::pair(&holdings, &sources.unix, &sources.tables, self.caps);
        report.pair_ops = paired.ops;
        report.pair_cut = paired.cut;
        report.busiest = paired.busiest;
        report.left_out = paired.left_out;
        report.relations_cut = paired.relations_cut;
        if !paired.cut {
            let entries = &self.entries;
            if conceal {
                relations::conceal(&mut paired, |id| entries.get(&id).is_some_and(|e| e.own));
            }
            let ends: Vec<(ProcessId, Ends)> = entries
                .iter()
                .map(|(&id, e)| {
                    // Another user's process carries no ends under --conceal (decision 10).
                    if conceal && !e.own {
                        return (id, Ends::default());
                    }
                    let mut ends = paired.ends.remove(&id).unwrap_or_default();
                    ends.fds = e.fds;
                    (id, ends)
                })
                .collect();
            self.table.replace(paired.relations, ends, delta);
        }
        report.pair_ms = scan::ms(t);
        report.tally(
            self.table.relations().iter(),
            self.table.ends().iter().map(|(_, e)| e),
        );
    }
}

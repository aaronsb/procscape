//! The collector's view of the system, advanced one tick at a time into deltas (SPEC §3.3).

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    hash::RandomState,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use procscape_protocol::{
    Delta, Ends, FdState, MapChange, MapState, ProcessId, ProcessInfo, ProcessRecord, ProcessStats,
    Regions, Relation, Snapshot,
};

use crate::{
    fds::{self, Budget, Descriptors, FdRead},
    maps::{MapsError, PathTable, conceal, parse_maps},
    procfs::{self, Buffers, MapsRead, Observed, Reader, Scan},
    relations::{self, Holdings, SharedMap},
    scan::{self, ScanReport, Table},
    sockdiag::{self, UnixDump},
};

/// One known process.
struct Entry {
    info: ProcessInfo,
    stats: ProcessStats,
    maps: MapState,
    maps_hash: Option<u64>,
    /// Torn reads in a row; see [`TORN_LIMIT`].
    torn_streak: u8,
    /// The stored map's addresses are concealed (ADR-400).
    concealed: bool,
    /// Sockets and pipe ends as the last scan to read them found them (ADR-200).
    descriptors: Option<Descriptors>,
    /// Whether those descriptors were read.
    fds: FdState,
    /// Shared mappings that may join processes, rebuilt whenever the map is parsed.
    shared: Vec<SharedMap>,
    /// Wholly this user's by ADR-401's test, read stably on the last tick.
    own: bool,
}

impl Entry {
    /// Keeps what a scan read of the descriptors; a process the scan's budget skipped
    /// keeps its last ones.
    fn take_fds(&mut self, read: FdRead) {
        match read {
            FdRead::Read(d) => {
                self.fds = if d.cut { FdState::Cut } else { FdState::Read };
                self.descriptors = Some(d);
            }
            FdRead::KernelThread => (self.fds, self.descriptors) = (FdState::Read, None),
            FdRead::Unreadable => (self.fds, self.descriptors) = (FdState::Unreadable, None),
            FdRead::Skipped => {}
        }
    }
}

/// What one read of a map says.
struct MapRead {
    /// The new map, when it changed.
    maps: Option<MapState>,
    /// The hash to remember, when it changed: `Some(None)` forgets it.
    #[allow(clippy::option_option)] // the three cases are keep, forget and remember
    new_hash: Option<Option<u64>>,
    /// The read tore.
    torn: bool,
    /// The shared mappings that may join processes, when the map was parsed anew.
    shared: Option<Vec<SharedMap>>,
}

/// How much a relations scan reads (ADR-200 decision 6).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Most descriptors per process.
    pub fds_per_process: usize,
    /// Most descriptors per scan across all processes.
    pub fds_per_scan: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            fds_per_process: fds::MAX_FDS_PER_PROCESS,
            fds_per_scan: fds::MAX_FDS_PER_SCAN,
        }
    }
}

/// Torn reads in a row after which the map is reported unreadable rather than kept: a map
/// that tears on every read must not stand stale forever (SPEC §3: never silently).
const TORN_LIMIT: u8 = 3;
/// The reason sent then. It names no address, since the map may be another user's.
const TORN_REASON: &str = "the map changed during every read";

/// How long the last tick took and what it found, for logs and `--dump`.
#[derive(Clone, Debug, Default)]
pub struct TickReport {
    /// Wall time spent reading `/proc`, milliseconds.
    pub read_ms: f64,
    /// Wall time spent parsing changed maps and building the delta, milliseconds.
    pub apply_ms: f64,
    /// Processes seen.
    pub processes: usize,
    /// Maps re-parsed because their raw bytes changed.
    pub maps_parsed: usize,
    /// The relations scan, on a tick that ran one.
    pub scan: Option<ScanReport>,
}

/// The path table is compacted once it holds more entries than this and twice as many
/// as it held after the last compaction.
const COMPACT_FLOOR: usize = 4096;

/// Everything the collector knows, plus the sequence number of that state.
pub struct State {
    entries: HashMap<ProcessId, Entry>,
    paths: PathTable,
    /// Table size that triggers the next compaction.
    compact_at: usize,
    /// Set when the last tick compacted the table; viewers then need a snapshot, not a delta.
    compacted: bool,
    hasher: RandomState,
    /// Conceal other users' maps (ADR-400); otherwise every map keeps its absolute addresses.
    conceal: bool,
    /// The user the collector serves; processes they could not read are other users'.
    reader: Reader,
    seq: u64,
    threads: usize,
    page_size: u64,
    /// Relations and ends as last sent.
    table: Table,
    /// Relations are scanned on every this many ticks, counted from the first.
    scan_every: u32,
    /// Ticks so far.
    ticks: u64,
    /// Where the next scan starts reading, after a scan its budget cut short.
    resume: u32,
    /// What a scan reads at most.
    limits: Limits,
    /// Figures from the last tick.
    pub report: TickReport,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn list_pids() -> Vec<u32> {
    std::fs::read_dir("/proc")
        .map(|dir| {
            dir.flatten()
                .filter_map(|e| e.file_name().to_str()?.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

impl State {
    /// An empty state that reads `/proc` with `threads` reader threads, concealing other
    /// users' maps when `conceal` is set.
    pub fn new(threads: usize, conceal: bool) -> Self {
        Self {
            entries: HashMap::new(),
            paths: PathTable::default(),
            compact_at: COMPACT_FLOOR,
            compacted: false,
            hasher: RandomState::new(),
            conceal,
            reader: Reader::current(),
            seq: 0,
            threads: threads.max(1),
            page_size: rustix::param::page_size() as u64,
            table: Table::default(),
            scan_every: 1,
            ticks: 0,
            resume: 0,
            limits: Limits::default(),
            report: TickReport::default(),
        }
    }

    /// Scans relations on every `k`-th tick, the first included (at least 1).
    pub fn scan_every(mut self, k: u32) -> Self {
        self.scan_every = k.max(1);
        self
    }

    /// Sequence number of the current state.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// Whether the last tick compacted the path table, so its delta's path ids are stale and
    /// every viewer needs a snapshot instead.
    pub fn compacted(&self) -> bool {
        self.compacted
    }

    /// Number of distinct paths seen so far.
    pub fn path_count(&self) -> usize {
        self.paths.len()
    }

    /// The path for a region's path id.
    pub fn path(&self, id: procscape_protocol::PathId) -> &str {
        self.paths.get(id)
    }

    /// Reads every process in parallel; maps whose raw bytes are unchanged are not copied.
    /// During a relations `scan`, descriptors are read too, starting where the last scan
    /// stopped.
    fn read_all(&self, scan: Option<&Scan<'_>>) -> Vec<Observed> {
        let mut pids = list_pids();
        scan::scan_order(&mut pids, self.resume);
        let next = AtomicUsize::new(0);
        let previous = |id: ProcessId| self.entries.get(&id).and_then(|e| e.maps_hash);
        thread::scope(|scope| {
            let workers: Vec<_> = (0..self.threads)
                .map(|_| {
                    scope.spawn(|| {
                        let mut buf = Buffers::default();
                        let mut found = Vec::new();
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(&pid) = pids.get(i) else { break };
                            if let Some(o) = procfs::read_process(
                                pid,
                                self.page_size,
                                &self.hasher,
                                previous,
                                scan,
                                &mut buf,
                            ) {
                                found.push(o);
                            }
                        }
                        found
                    })
                })
                .collect();
            workers
                .into_iter()
                .flat_map(|w| w.join().unwrap_or_default())
                .collect()
        })
    }

    /// Reads `/proc` and returns the changes since the previous tick as a delta. Every
    /// `scan_every`-th tick also scans relations.
    pub fn tick(&mut self) -> Delta {
        let started = Instant::now();
        let scanning = self.ticks.is_multiple_of(u64::from(self.scan_every));
        self.ticks += 1;
        let budget = Budget::new(self.limits.fds_per_scan);
        let scan = Scan {
            budget: &budget,
            per_process: self.limits.fds_per_process,
        };
        let observed = self.read_all(scanning.then_some(&scan));
        let read_done = Instant::now();

        let by_pid: HashMap<u32, ProcessId> = observed
            .iter()
            .map(|o| (o.info.id.pid, o.info.id))
            .collect();
        let base = self.seq;
        let mut delta = Delta::empty(base, now_ms());
        let mut seen = HashSet::with_capacity(observed.len());
        let mut maps_parsed = 0;
        let mut report = scanning.then(ScanReport::default);
        let mut skipped = Vec::new();
        for o in observed {
            seen.insert(o.info.id);
            if let (Some(report), Some((read, counts))) = (report.as_mut(), &o.fds) {
                report.note(read, counts);
                if *read == FdRead::Skipped {
                    skipped.push(o.info.id.pid);
                }
            }
            let parent = by_pid.get(&o.ppid).copied();
            maps_parsed += usize::from(self.absorb(o, parent, scanning, &mut delta));
        }

        self.entries.retain(|id, _| {
            let alive = seen.contains(id);
            if !alive {
                delta.exited.push(*id);
            }
            alive
        });
        // An exit, or under --conceal a process no longer the user's own, ends its relations
        // in this tick, scan or not (ADR-200 decision 8).
        let (entries, conceal) = (&self.entries, self.conceal);
        self.table.remove(
            |id| !entries.contains_key(&id),
            |id| conceal && entries.get(&id).is_some_and(|e| !e.own),
            &mut delta,
        );
        if let Some(report) = report.as_mut() {
            self.resume = scan::resume_from(skipped, self.resume);
            self.scan_relations(report, &mut delta);
        }
        delta.new_paths = self.paths.take_new();
        self.seq = delta.seq;
        self.compacted = self.paths.len() > self.compact_at;
        if self.compacted {
            let regions = self.entries.values_mut().flat_map(|e| match &mut e.maps {
                MapState::Regions(r) => r.0.iter_mut(),
                _ => [].iter_mut(),
            });
            self.paths = self.paths.compacted(regions);
            self.compact_at = (self.paths.len() * 2).max(COMPACT_FLOOR);
        }
        self.report = TickReport {
            read_ms: (read_done - started).as_secs_f64() * 1e3,
            apply_ms: read_done.elapsed().as_secs_f64() * 1e3,
            processes: self.entries.len(),
            maps_parsed,
            scan: report,
        };
        delta
    }

    /// Pairs what this scan read into relations and terminals and sends what changed
    /// (ADR-200 decisions 2 to 10).
    fn scan_relations(&mut self, report: &mut ScanReport, delta: &mut Delta) {
        let t = Instant::now();
        let unix = sockdiag::dump_unix().unwrap_or_else(|e| {
            report.unix_error = Some(e.to_string());
            UnixDump::default()
        });
        report.unix_ms = scan::ms(t);
        report.unix_sockets = unix.sockets.len();
        report.unix_cut = unix.cut;

        let t = Instant::now();
        let mut namespaces: BTreeMap<u64, Vec<u32>> = BTreeMap::new();
        for (id, e) in &self.entries {
            if let Some(ns) = e.descriptors.as_ref().and_then(|d| d.netns) {
                namespaces.entry(ns).or_default().push(id.pid);
            }
        }
        let (tables, stats) = scan::read_tables(&namespaces);
        (report.tables_ms, report.tables) = (scan::ms(t), stats);

        let t = Instant::now();
        let holdings: Vec<Holdings<'_>> = self
            .entries
            .iter()
            .map(|(id, e)| Holdings {
                id: *id,
                descriptors: e.descriptors.as_ref(),
                shared: &e.shared,
            })
            .collect();
        let mut paired = relations::pair(&holdings, &unix.sockets, &tables);
        let entries = &self.entries;
        let own = |id: ProcessId| entries.get(&id).is_some_and(|e| e.own);
        if self.conceal {
            relations::conceal(&mut paired, own);
        }
        let conceal = self.conceal;
        let ends = entries.iter().map(|(&id, e)| {
            // Another user's process carries no ends under --conceal (decision 10).
            if conceal && !e.own {
                return (id, Ends::default());
            }
            let mut ends = paired.ends.remove(&id).unwrap_or_default();
            ends.fds = e.fds;
            (id, ends)
        });
        let ends: Vec<(ProcessId, Ends)> = ends.collect();
        self.table.replace(paired.relations, ends, delta);
        report.pair_ms = scan::ms(t);
        report.tally(
            self.table.relations().iter(),
            self.table.ends().iter().map(|(_, e)| e),
        );
    }

    /// Relations as last sent, sorted by key.
    pub fn relations(&self) -> Vec<Relation> {
        self.table.relations()
    }

    /// The ends last sent for `id`.
    pub fn ends_of(&self, id: ProcessId) -> Ends {
        self.table.ends_of(id)
    }

    /// Torn reads in a row for `id`, counting this one when `torn`.
    fn torn_streak(&self, id: ProcessId, torn: bool) -> u8 {
        if torn {
            self.entries
                .get(&id)
                .map_or(0, |e| e.torn_streak)
                .saturating_add(1)
        } else {
            0
        }
    }

    /// What one read of a map says, its regions parsed and, when `hide`, concealed.
    fn read_map(&mut self, read: MapsRead, hide: bool) -> MapRead {
        let (maps, new_hash, torn) = match read {
            MapsRead::Same => (None, None, false),
            MapsRead::Changed { hash, raw } => match parse_maps(&raw, &mut self.paths) {
                Ok(mut regions) => {
                    let paths = &self.paths;
                    let shared = relations::shared_maps(&regions, |p| paths.get(p));
                    if hide {
                        conceal(&mut regions);
                    }
                    return MapRead {
                        maps: Some(MapState::Regions(Regions(regions))),
                        new_hash: Some(Some(hash)),
                        torn: false,
                        shared: Some(shared),
                    };
                }
                // A torn read says nothing about the map: keep the last one and the hash
                // that produced it. Changed bytes next tick are parsed again.
                Err(MapsError::Torn(_)) => (None, None, true),
                Err(MapsError::Malformed(e)) => {
                    (Some(MapState::Unreadable(e)), Some(Some(hash)), false)
                }
            },
            MapsRead::Empty => (Some(MapState::Empty), Some(None), false),
            MapsRead::Unreadable(e) => (Some(MapState::Unreadable(e)), Some(None), false),
        };
        MapRead {
            maps,
            new_hash,
            torn,
            shared: None,
        }
    }

    /// Folds one observed process into the state and records what changed in `delta`.
    /// Returns whether its map was re-parsed. Off a `scanning` tick, a new process's
    /// descriptors are not yet read.
    fn absorb(
        &mut self,
        o: Observed,
        parent: Option<ProcessId>,
        scanning: bool,
        delta: &mut Delta,
    ) -> bool {
        let id = o.info.id;
        let mut info = o.info;
        info.parent = parent.filter(|p| *p != id);
        if o.identity.is_none()
            && let Some(known) = self.entries.get(&id)
        {
            (info.uid, info.euid) = (known.info.uid, known.info.euid);
        }
        let parsed = matches!(o.maps, MapsRead::Changed { .. });
        // Under `--conceal`, a map this user could not read without privilege, or one read
        // while the process changed identity, travels concealed (SPEC §2, ADR-400, ADR-401).
        let own = o.identity_stable && o.identity.is_some_and(|i| i.is_wholly(self.reader));
        let hide = self.conceal && !own;
        let MapRead {
            mut maps,
            mut new_hash,
            torn,
            mut shared,
        } = self.read_map(o.maps, hide);
        let torn_streak = self.torn_streak(id, torn);
        if torn_streak >= TORN_LIMIT {
            maps = Some(MapState::Unreadable(TORN_REASON.to_owned()));
            // Forget the hash, so the next good read is parsed even if its bytes match the
            // last good map's.
            new_hash = Some(None);
        }

        // Whether a freshly read map was concealed.
        let fresh_concealed = hide && matches!(maps, Some(MapState::Regions(_)));
        // A map that is gone, unreadable or replaced takes its shared mappings with it.
        if maps.is_some() && shared.is_none() {
            shared = Some(Vec::new());
        }

        let Some(entry) = self.entries.get_mut(&id) else {
            let maps = maps.unwrap_or(MapState::Empty);
            delta.added.push(ProcessRecord {
                info: info.clone(),
                stats: o.stats,
                maps: maps.clone(),
            });
            let mut entry = Entry {
                info,
                stats: o.stats,
                maps,
                maps_hash: new_hash.flatten(),
                torn_streak,
                concealed: fresh_concealed,
                descriptors: None,
                fds: FdState::NotYetRead,
                shared: shared.unwrap_or_default(),
                own,
            };
            if let Some((read, _)) = o.fds {
                entry.take_fds(read);
            }
            // Started between scans: sent whole, with no relations and its descriptors not
            // yet read (another user's under --conceal carries no ends at all).
            if !scanning && !hide {
                self.table.started(id, delta);
            }
            self.entries.insert(id, entry);
            return parsed;
        };
        entry.own = own;
        if let Some((read, _)) = o.fds {
            entry.take_fds(read);
        }
        if let Some(shared) = shared {
            entry.shared = shared;
        }
        if entry.info != info {
            delta.info.push(info.clone());
            entry.info = info;
        }
        if entry.stats != o.stats {
            delta.stats.push((id, o.stats));
            entry.stats = o.stats;
        }
        let mut concealed = if maps.is_some() {
            fresh_concealed
        } else {
            entry.concealed
        };
        if maps.is_none() {
            if hide && !entry.concealed {
                // The map's bytes are unchanged but it must now be hidden: the process is
                // now one this user could not read (a setuid exec, lost dumpability, gained
                // capabilities), or changed identity mid-read.
                // Conceal the stored map at once rather than keep sending its absolute
                // addresses until it next changes.
                if let MapState::Regions(Regions(regions)) = &entry.maps {
                    let mut regions = regions.clone();
                    conceal(&mut regions);
                    maps = Some(MapState::Regions(Regions(regions)));
                    concealed = true;
                }
            } else if !hide && entry.concealed {
                // Back to this user: parse again next tick for absolute addresses.
                new_hash = Some(None);
            }
        }
        if let Some(maps) = maps
            && maps != entry.maps
        {
            delta
                .maps
                .push((id, MapChange::between(&entry.maps, &maps)));
            entry.maps = maps;
        }
        if let Some(hash) = new_hash {
            entry.maps_hash = hash;
        }
        entry.torn_streak = torn_streak;
        entry.concealed = concealed;
        parsed
    }

    /// The whole current state.
    pub fn snapshot(&self) -> Snapshot {
        let mut processes: Vec<ProcessRecord> = self
            .entries
            .values()
            .map(|e| ProcessRecord {
                info: e.info.clone(),
                stats: e.stats,
                maps: e.maps.clone(),
            })
            .collect();
        processes.sort_unstable_by_key(|p| p.info.id);
        Snapshot {
            seq: self.seq,
            captured_at_ms: now_ms(),
            paths: self.paths.all().to_vec(),
            processes,
            relations: self.table.relations(),
            ends: self.table.ends(),
        }
    }
}

#[cfg(test)]
mod tests {
    use procscape_protocol::RelationKind;

    use super::*;
    use crate::procfs::Identity;

    #[test]
    fn should_see_this_process_and_then_report_only_changes() {
        let mut state = State::new(2, false);
        let first = state.tick();
        let me = std::process::id();
        let mine = first
            .added
            .iter()
            .find(|p| p.info.id.pid == me)
            .expect("this process");
        // Other test threads map memory meanwhile, so a read can tear; a torn read leaves the
        // map as it was (empty for a newcomer) and the next tick reads it again.
        assert!(matches!(mine.maps, MapState::Regions(_) | MapState::Empty));
        assert_eq!((first.base, first.seq), (0, 1));
        assert!(!first.new_paths.is_empty());

        let second = state.tick();
        assert_eq!((second.base, second.seq), (1, 2));
        assert!(
            second.added.iter().all(|p| p.info.id.pid != me),
            "a known process is not re-added"
        );
        assert!(
            second.added.len() < first.added.len() / 2,
            "most processes are already known"
        );
        let mapped = (0..10).any(|_| {
            let found = state
                .snapshot()
                .processes
                .into_iter()
                .any(|p| p.info.id.pid == me && matches!(p.maps, MapState::Regions(_)));
            if !found {
                state.tick();
            }
            found
        });
        assert!(mapped, "this process's map is read within a few ticks");
    }

    #[test]
    fn should_snapshot_every_known_process_with_parents_resolved() {
        let mut state = State::new(2, false);
        state.tick();
        let snap = state.snapshot();
        assert_eq!(snap.seq, 1);
        let me = snap
            .processes
            .iter()
            .find(|p| p.info.id.pid == std::process::id())
            .unwrap();
        let parent = me.info.parent.expect("the test runner's parent is visible");
        assert!(snap.processes.iter().any(|p| p.info.id == parent));
    }

    const GOOD: &[u8] = b"7f0000001000-7f0000002000 r--p 00000000 00:00 0\n";
    const TORN: &[u8] = b"\
7f0000002000-7f0000004000 rw-p 00000000 00:00 0
7f0000001000-7f0000003000 rw-p 00000000 00:00 0
";

    /// A process wholly `reader`'s.
    fn identity(reader: Reader) -> Identity {
        Identity {
            uids: [reader.uid; 4],
            gids: [reader.gid; 4],
            capabilities: 0,
            owner: reader.uid,
            user_ns: reader.user_ns,
        }
    }

    fn observed(raw: &[u8], hash: u64) -> Observed {
        Observed {
            info: ProcessInfo {
                id: ProcessId {
                    pid: 4242,
                    start_ticks: 7,
                },
                parent: None,
                name: "busy".into(),
                cmdline: Vec::new(),
                uid: 0,
                euid: 0,
            },
            identity: Some(identity(Reader {
                uid: 0,
                gid: 0,
                user_ns: 1,
            })),
            identity_stable: true,
            ppid: 0,
            stats: ProcessStats::default(),
            maps: MapsRead::Changed {
                hash,
                raw: raw.to_vec(),
            },
            fds: None,
        }
    }

    fn empty_delta() -> Delta {
        Delta::empty(0, 0)
    }

    #[test]
    fn should_keep_the_last_map_through_torn_reads_until_the_tearing_lasts() {
        let mut state = State::new(1, false);
        let id = observed(GOOD, 1).info.id;
        let absorb = |state: &mut State, raw: &[u8], hash: u64| {
            let mut delta = empty_delta();
            state.absorb(observed(raw, hash), None, true, &mut delta);
            delta
        };
        let first = absorb(&mut state, GOOD, 1);
        assert!(matches!(first.added[0].maps, MapState::Regions(_)));

        // Torn reads below the limit change nothing and send nothing.
        for hash in 2..=u64::from(TORN_LIMIT) {
            let delta = absorb(&mut state, TORN, hash);
            assert!(delta.maps.is_empty(), "a torn read sends no change");
            assert!(matches!(state.entries[&id].maps, MapState::Regions(_)));
            assert_eq!(
                state.entries[&id].maps_hash,
                Some(1),
                "the good map's hash stays"
            );
        }
        // One more and the map is reported unreadable, with no address in the reason.
        let delta = absorb(&mut state, TORN, 99);
        assert_eq!(delta.maps.len(), 1);
        assert_eq!(
            state.entries[&id].maps,
            MapState::Unreadable(TORN_REASON.into())
        );
        // A good read, even of the very bytes seen before, brings the map back.
        let delta = absorb(&mut state, GOOD, 1);
        assert_eq!(delta.maps.len(), 1);
        assert!(matches!(state.entries[&id].maps, MapState::Regions(_)));
        assert_eq!(state.entries[&id].torn_streak, 0);
    }

    /// Two regions with a gap between them, so a plain shift and a concealed map differ.
    const GAPPED: &[u8] = b"\
7f0000001000-7f0000002000 r--p 00000000 00:00 0
7f0000005000-7f0000006000 rw-p 00000000 00:00 0
";
    const GAPPED_ABSOLUTE: [(u64, u64); 2] = [
        (0x7f00_0000_1000, 0x7f00_0000_2000),
        (0x7f00_0000_5000, 0x7f00_0000_6000),
    ];
    const GAPPED_CONCEALED: [(u64, u64); 2] = [(0, 0x1000), (0x2000, 0x3000)];

    /// The stored map's region spans; empty without regions.
    fn spans(state: &State, id: ProcessId) -> Vec<(u64, u64)> {
        match &state.entries[&id].maps {
            MapState::Regions(Regions(r)) => r.iter().map(|r| (r.start, r.end)).collect(),
            _ => Vec::new(),
        }
    }

    /// The `GAPPED` process with effective uid `euid`, its identity read stably.
    fn gapped(state: &State, maps: MapsRead, euid: u32) -> Observed {
        let mut own = identity(state.reader);
        (own.uids[1], own.owner) = (euid, euid);
        as_identity(maps, own)
    }

    /// The `GAPPED` process running as `identity`, read stably.
    fn as_identity(maps: MapsRead, identity: Identity) -> Observed {
        let mut o = observed(GAPPED, 1);
        (o.info.uid, o.info.euid) = (identity.uids[0], identity.uids[1]);
        (o.identity, o.maps) = (Some(identity), maps);
        o
    }

    fn changed() -> MapsRead {
        MapsRead::Changed {
            hash: 1,
            raw: GAPPED.to_vec(),
        }
    }

    #[test]
    fn should_send_another_users_map_raw_by_default() {
        let mut state = State::new(1, false);
        let other = gapped(&state, changed(), state.reader.uid.wrapping_add(1));
        let id = other.info.id;
        state.absorb(other, None, true, &mut empty_delta());
        assert_eq!(spans(&state, id), GAPPED_ABSOLUTE);
    }

    #[test]
    fn should_conceal_a_known_map_when_its_process_becomes_another_users() {
        let mut state = State::new(1, true);
        let me = state.reader.uid;
        let first = gapped(&state, changed(), me);
        let id = first.info.id;
        state.absorb(first, None, true, &mut empty_delta());
        assert_eq!(spans(&state, id), GAPPED_ABSOLUTE, "own map is absolute");

        // A setuid exec: same map bytes, a new effective user.
        let setuid = gapped(&state, MapsRead::Same, me.wrapping_add(1));
        let mut delta = empty_delta();
        state.absorb(setuid, None, true, &mut delta);
        assert_eq!(delta.maps.len(), 1, "the concealed map is sent");
        assert_eq!(spans(&state, id), GAPPED_CONCEALED);
    }

    #[test]
    fn should_read_absolute_addresses_again_when_a_process_returns_to_this_user() {
        let mut state = State::new(1, true);
        let me = state.reader.uid;
        let other = gapped(&state, changed(), me.wrapping_add(1));
        let id = other.info.id;
        state.absorb(other, None, true, &mut empty_delta());
        assert_eq!(spans(&state, id), GAPPED_CONCEALED);

        // Back to this user with unchanged bytes: the stored map stays concealed, and its
        // hash is forgotten so the next read is parsed again.
        state.absorb(
            gapped(&state, MapsRead::Same, me),
            None,
            true,
            &mut empty_delta(),
        );
        assert_eq!(spans(&state, id), GAPPED_CONCEALED);
        assert!(state.entries[&id].concealed);
        assert_eq!(state.entries[&id].maps_hash, None);

        state.absorb(
            gapped(&state, changed(), me),
            None,
            true,
            &mut empty_delta(),
        );
        assert_eq!(spans(&state, id), GAPPED_ABSOLUTE);
        assert!(!state.entries[&id].concealed);
    }

    #[test]
    fn should_conceal_a_map_read_while_the_process_changed_identity() {
        let mut state = State::new(1, true);
        let mut torn_identity = gapped(&state, changed(), state.reader.uid);
        torn_identity.identity_stable = false;
        let id = torn_identity.info.id;
        state.absorb(torn_identity, None, true, &mut empty_delta());
        assert_eq!(spans(&state, id), GAPPED_CONCEALED);
    }

    #[test]
    fn should_conceal_a_same_user_process_the_kernel_shields() {
        let mut state = State::new(1, true);
        if state.reader.uid == 0 {
            eprintln!("skipped: as root, uid 0 stands for another user here");
            return;
        }
        let own = identity(state.reader);
        let shielded = [
            (
                "setgid",
                Identity {
                    gids: [state.reader.gid, 5, 5, 5],
                    ..own
                },
            ),
            (
                "a saved uid",
                Identity {
                    uids: [state.reader.uid, state.reader.uid, 0, state.reader.uid],
                    ..own
                },
            ),
            ("not dumpable", Identity { owner: 0, ..own }),
            (
                "holding capabilities",
                Identity {
                    capabilities: 1 << 35,
                    ..own
                },
            ),
            (
                "in another user namespace",
                Identity {
                    user_ns: own.user_ns.wrapping_add(1),
                    ..own
                },
            ),
        ];
        for (pid, (what, identity)) in (1..).zip(shielded) {
            let mut o = as_identity(changed(), identity);
            o.info.id.pid = pid;
            state.absorb(o, None, true, &mut empty_delta());
            let id = ProcessId {
                pid,
                start_ticks: 7,
            };
            assert_eq!(spans(&state, id), GAPPED_CONCEALED, "{what}");
        }
        let o = as_identity(changed(), own);
        let id = o.info.id;
        state.absorb(o, None, true, &mut empty_delta());
        assert_eq!(spans(&state, id), GAPPED_ABSOLUTE, "wholly this user's");
    }

    #[test]
    fn should_mark_a_process_started_between_scans_not_yet_read() {
        let mut state = State::new(1, false);
        let mut delta = empty_delta();
        state.absorb(observed(GOOD, 1), None, false, &mut delta);
        let id = observed(GOOD, 1).info.id;
        assert_eq!(delta.ends, [(id, Ends::not_yet_read())]);
        assert_eq!(state.snapshot().ends, [(id, Ends::not_yet_read())]);

        // On a scan tick the scan itself reads it; nothing is sent ahead of it.
        let mut state = State::new(1, false);
        let mut delta = empty_delta();
        state.absorb(observed(GOOD, 1), None, true, &mut delta);
        assert!(delta.ends.is_empty());
    }

    #[test]
    fn should_keep_a_skipped_process_for_the_next_scan_and_resume_there() {
        let me = std::process::id();
        let mut state = State::new(2, false);
        // No budget: every process with a descriptor is skipped.
        state.limits.fds_per_scan = 0;
        state.tick();
        let scan = state.report.scan.clone().expect("the first tick scans");
        assert!(scan.skipped > 0);
        assert_ne!(state.resume, 0, "the next scan starts at the first skipped");
        let mine = |state: &State| {
            state
                .entries
                .iter()
                .find(|(id, _)| id.pid == me)
                .map(|(_, e)| (e.fds, e.descriptors.is_some()))
        };
        assert_eq!(mine(&state), Some((FdState::NotYetRead, false)));

        state.limits = Limits {
            fds_per_process: 2,
            ..Limits::default()
        };
        state.tick();
        assert_eq!(mine(&state), Some((FdState::Cut, true)), "cut at 2");
        assert_eq!(
            state.resume, 0,
            "nothing skipped: the next scan starts over"
        );

        state.limits.fds_per_scan = 0;
        state.tick();
        assert_eq!(
            mine(&state),
            Some((FdState::Cut, true)),
            "a skipped process keeps its last descriptors"
        );
    }

    #[test]
    fn should_scan_relations_on_every_kth_tick_only() {
        let mut state = State::new(2, false).scan_every(3);
        let scanned: Vec<bool> = (0..4)
            .map(|_| {
                state.tick();
                state.report.scan.is_some()
            })
            .collect();
        assert_eq!(scanned, [true, false, false, true]);
    }

    /// Kills its children when dropped, so a failed assertion leaves no `sleep` behind.
    struct Children(Vec<std::process::Child>);

    impl Drop for Children {
        fn drop(&mut self) {
            for child in &mut self.0 {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    /// `sleep 600 | cat`, with a unix socket pair joining the two as well: sleep's stdin
    /// and cat's stdout. Read unprivileged, the scan finds both relations.
    #[test]
    fn should_find_the_pipe_and_unix_relations_between_two_children() {
        use std::{
            os::{fd::OwnedFd, unix::net::UnixStream},
            process::{Command, Stdio},
        };
        let (ours, theirs) = UnixStream::pair().unwrap();
        let mut sleep = Command::new("sleep")
            .arg("600")
            .stdin(Stdio::from(OwnedFd::from(ours)))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pipe = sleep.stdout.take().unwrap();
        let mut children = Children(vec![sleep]);
        let cat = Command::new("cat")
            .stdin(Stdio::from(pipe))
            .stdout(Stdio::from(OwnedFd::from(theirs)))
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let (sleep_pid, cat_pid) = (children.0[0].id(), cat.id());
        children.0.push(cat);

        let mut state = State::new(2, false);
        state.tick();
        let relations = state.relations();
        let between = |kind| {
            relations
                .iter()
                .find(|r| r.kind == kind && [r.a.pid, r.b.pid].contains(&cat_pid))
                .copied()
        };
        let pipe = between(RelationKind::Pipe).expect("the pipe");
        assert_eq!(
            (pipe.a.pid, pipe.b.pid),
            (sleep_pid, cat_pid),
            "writer first"
        );
        assert_eq!((pipe.count, pipe.candidate), (1, false));

        let scan = state.report.scan.clone().unwrap();
        if let Some(e) = scan.unix_error {
            eprintln!("skipped the unix relation: sock_diag unavailable here: {e}");
            return;
        }
        let unix = between(RelationKind::Unix).expect("the socket pair");
        let mut ends = [unix.a.pid, unix.b.pid];
        ends.sort_unstable();
        let mut expected = [sleep_pid, cat_pid];
        expected.sort_unstable();
        assert_eq!(ends, expected);
        assert_eq!(unix.count, 1);
        assert!(unix.a < unix.b, "the lower identity first");
    }
}

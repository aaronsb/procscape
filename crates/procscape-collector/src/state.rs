//! The collector's view of the system, advanced one tick at a time into deltas (SPEC §3.3).
//!
//! This module reads `/proc` and folds each process into the state; [`relations`] runs
//! the relations scan that rides every k-th tick (ADR-200).

mod relations;
#[cfg(test)]
mod tests;

use std::{
    collections::{HashMap, HashSet},
    hash::RandomState,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use procscape_protocol::{
    Bridge, Delta, FdState, Firmware, MapChange, MapState, ProcessId, ProcessInfo, ProcessRecord,
    ProcessStats, Regions, Snapshot,
};

pub use self::relations::{Limits, Sources};
use crate::{
    cpus::Cpus,
    endpoint_table::EndpointTable,
    fds::{Budget, Descriptors, FdRead},
    maps::{MapsError, PathTable, conceal, parse_maps},
    procfs::{self, Buffers, Identity, MapsRead, Observed, Reader, Scan},
    relation_table::{self, Table},
    relations::{Caps, SharedMap, shared_maps},
    scan::{self, ScanReport},
    storage::{FileCounts, StorageReport, StorageState, UsagePolicy},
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
    /// The scan that read them.
    fds_scan: u64,
    /// Shared mappings that may join processes, rebuilt whenever the map is parsed.
    shared: Vec<SharedMap>,
    /// Wholly this user's by ADR-401's test, read stably on the last tick.
    own: bool,
    /// The identity read on the last tick.
    identity: Option<Identity>,
    /// The addresses an exec replaces, as the last tick's `stat` gave them.
    exec: [u64; 5],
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
    /// Wall time spent reading and parsing `/proc/stat`, microseconds.
    pub cpus_us: f64,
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
    /// Conceal other users' maps (ADR-400) and relations (ADR-200); otherwise every map
    /// keeps its absolute addresses and every relation is sent.
    conceal: bool,
    /// The user the collector serves; processes they could not read are other users'.
    reader: Reader,
    seq: u64,
    threads: usize,
    page_size: u64,
    /// Relations and ends as last sent.
    table: Table,
    /// The endpoints the ends name, as last sent (ADR-202 decision 2).
    endpoints: EndpointTable,
    /// The bridges as last sent, by index (ADR-202 decision 3).
    bridges: Vec<Bridge>,
    /// Relations are scanned on every this many ticks, counted from the first.
    scan_every: u32,
    /// Ticks so far.
    ticks: u64,
    /// Scans so far, this tick's included once it scans.
    scans: u64,
    /// Where the next scan starts reading, after a scan its budget cut short.
    resume: u32,
    /// What a scan reads at most.
    limits: Limits,
    /// What pairing may do and send at most.
    caps: Caps,
    /// Processes whose stored descriptors were dropped since the last scan, for its report.
    dropped: usize,
    /// Processes whose ends the next scan must produce, or else send as not yet read:
    /// those started or become the user's own on a scan tick, and those whose stored
    /// descriptors were dropped.
    unread: HashSet<ProcessId>,
    /// Disks, filesystems, swap and each process's file links (ADR-203).
    storage: StorageState,
    /// The machine's CPUs, their topology read at the first live tick (ADR-305 §8).
    cpus: Option<Cpus>,
    /// The host's firmware, read once at start and sent in every snapshot (ADR-305 §11).
    firmware: Firmware,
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
    /// users' maps and relations when `conceal` is set.
    pub fn new(threads: usize, conceal: bool) -> Self {
        let reader = Reader::current();
        let privileged = crate::privilege::detect();
        // Privileged, the user whose own FUSE mounts have their own budget is the one the
        // run serves.
        let own_uid = if privileged {
            crate::launch::invoking_user().map_or(reader.uid, |u| u.uid)
        } else {
            reader.uid
        };
        Self {
            entries: HashMap::new(),
            paths: PathTable::default(),
            compact_at: COMPACT_FLOOR,
            compacted: false,
            hasher: RandomState::new(),
            conceal,
            reader,
            seq: 0,
            threads: threads.max(1),
            page_size: rustix::param::page_size() as u64,
            table: Table::default(),
            endpoints: EndpointTable::default(),
            bridges: Vec::new(),
            scan_every: 1,
            ticks: 0,
            scans: 0,
            resume: 0,
            limits: Limits::default(),
            caps: Caps::default(),
            dropped: 0,
            unread: HashSet::new(),
            storage: StorageState::new(own_uid, UsagePolicy::for_run(conceal, privileged)),
            cpus: None,
            firmware: Firmware::default(),
            report: TickReport::default(),
        }
    }

    /// Sends `firmware` in every snapshot.
    pub fn firmware(mut self, firmware: Firmware) -> Self {
        self.firmware = firmware;
        self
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

    /// The pids of the processes that were wholly the user's own on the last tick.
    fn own_pids(&self) -> HashSet<u32> {
        self.entries
            .iter()
            .filter(|(_, e)| e.own)
            .map(|(id, _)| id.pid)
            .collect()
    }

    /// Reads every process in parallel; maps whose raw bytes are unchanged are not copied.
    /// During a relations `scan`, descriptors are read too, starting where the last scan
    /// stopped.
    fn read_all(&self, scan: Option<&Scan<'_>>) -> Vec<Observed> {
        let mut pids = list_pids();
        let own = self.own_pids();
        scan::scan_order(&mut pids, self.resume, |p| own.contains(&p));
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
        let budget = Budget::new(self.limits.fds_per_scan);
        let scan = Scan {
            budget: &budget,
            per_process: self.limits.fds_per_process,
            only_own: self.conceal.then_some(self.reader),
        };
        let observed = self.read_all(scanning.then_some(&scan));
        let mut delta = self.advance(observed, scanning, scan::ms(started), Sources::live);
        let (moved, micros) = self.cpus.get_or_insert_with(Cpus::read).sample();
        delta.cpu_busy = moved;
        self.report.cpus_us = micros;
        self.storage_tick(scanning, &mut delta);
        delta
    }

    /// Adds this tick's storage to `delta`: each disk's I/O totals every tick, and on a
    /// scan tick the devices, filesystems, swap areas and each process's file links. Under
    /// --conceal only the user's own processes carry file links (ADR-203 decision 9).
    fn storage_tick(&mut self, scanning: bool, delta: &mut Delta) {
        delta.storage = self.storage.tick(scanning);
        let conceal = self.conceal;
        let processes = self.entries.iter().map(|(id, e)| {
            let counts = e.descriptors.as_ref().map(|d| FileCounts {
                by_mount: &d.files,
                unplaced: d.files_unplaced,
            });
            (*id, counts, !conceal || e.own)
        });
        delta.files = self.storage.files(processes, scanning);
    }

    /// What the last tick's storage reads cost and found.
    pub fn storage_report(&self) -> &StorageReport {
        &self.storage.report
    }

    /// The collector's mount table as last read, for `--dump`.
    pub fn mount_table(&self) -> &crate::storage::mountinfo::MountTable {
        self.storage.table()
    }

    /// Folds one tick's reads into the state and returns the delta. On a `scanning` tick
    /// the relations scan reads the unix dump and the namespaces' tables from `sources`.
    fn advance(
        &mut self,
        observed: Vec<Observed>,
        scanning: bool,
        read_ms: f64,
        sources: impl FnOnce(&scan::Namespaces, &mut ScanReport) -> Sources,
    ) -> Delta {
        let started = Instant::now();
        self.ticks += 1;
        self.scans += u64::from(scanning);
        let by_pid: HashMap<u32, ProcessId> = observed
            .iter()
            .map(|o| (o.info.id.pid, o.info.id))
            .collect();
        let mut delta = Delta::empty(self.seq, now_ms());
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
        self.end_relations(&mut delta);
        if let Some(report) = report.as_mut() {
            let own = self.own_pids();
            self.resume = scan::resume_from(skipped, self.resume, |p| own.contains(&p));
            self.scan_relations(report, &mut delta, sources);
        }
        // An endpoint leaves in the tick the last ends naming it go (ADR-202 decision 2).
        self.endpoints.prune(self.table.each_ends(), &mut delta);
        relation_table::seal(&mut delta);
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
            read_ms,
            apply_ms: scan::ms(started),
            processes: self.entries.len(),
            maps_parsed,
            scan: report,
            cpus_us: 0.0,
        };
        delta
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

    /// What one read of `id`'s map says, its regions parsed and, when `hide`, concealed,
    /// and how many torn reads in a row it makes. A map that tears too often is reported
    /// unreadable; one that is gone, unreadable or replaced takes its shared mappings
    /// with it.
    fn read_map(&mut self, id: ProcessId, read: MapsRead, hide: bool) -> (MapRead, u8) {
        let mut map = self.parse_map(read, hide);
        let torn_streak = self.torn_streak(id, map.torn);
        if torn_streak >= TORN_LIMIT {
            map.maps = Some(MapState::Unreadable(TORN_REASON.to_owned()));
            // Forget the hash, so the next good read is parsed even if its bytes match the
            // last good map's.
            map.new_hash = Some(None);
        }
        if map.maps.is_some() && map.shared.is_none() {
            map.shared = Some(Vec::new());
        }
        (map, torn_streak)
    }

    /// Parses one read of a map and, when `hide`, conceals it.
    fn parse_map(&mut self, read: MapsRead, hide: bool) -> MapRead {
        let (maps, new_hash, torn) = match read {
            MapsRead::Same => (None, None, false),
            MapsRead::Changed { hash, raw } => match parse_maps(&raw, &mut self.paths) {
                Ok(mut regions) => {
                    let paths = &self.paths;
                    let shared = shared_maps(&regions, |p| paths.get(p));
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

    /// Notes what a process's ends owe after this tick's read: dropped descriptors wait
    /// for a scan to count them again. Under --conceal, a process that becomes the user's
    /// own between scans says its descriptors are not yet read until the next scan reads
    /// them; one that becomes so on a scan tick is left to that scan.
    fn note_unread(
        &mut self,
        id: ProcessId,
        dropped: bool,
        became_own: bool,
        scanning: bool,
        delta: &mut Delta,
    ) {
        if dropped {
            self.dropped += 1;
            self.unread.insert(id);
        }
        if self.conceal && became_own {
            if scanning {
                self.unread.insert(id);
            } else {
                self.table.started(id, delta);
            }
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
        let (
            MapRead {
                mut maps,
                mut new_hash,
                shared,
                ..
            },
            torn_streak,
        ) = self.read_map(id, o.maps, hide);
        // Whether a freshly read map was concealed.
        let fresh_concealed = hide && matches!(maps, Some(MapState::Regions(_)));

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
                fds_scan: self.scans,
                shared: shared.unwrap_or_default(),
                own,
                identity: o.identity,
                exec: o.exec,
            };
            entry.track(own, o.identity, o.exec, o.fds, self.scans);
            // Started between scans: sent whole, with no relations and its descriptors not
            // yet read (another user's under --conceal carries no ends at all). Started on a
            // scan tick: the scan sends its ends, or says they are not yet read.
            if !scanning && !hide {
                self.table.started(id, delta);
            } else if !hide {
                self.unread.insert(id);
            }
            self.entries.insert(id, entry);
            return parsed;
        };
        let became_own = own && !entry.own;
        let dropped = entry.track(own, o.identity, o.exec, o.fds, self.scans);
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
        self.note_unread(id, dropped, became_own, scanning, delta);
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
        let (storage, files) = self.storage.snapshot();
        Snapshot {
            seq: self.seq,
            captured_at_ms: now_ms(),
            paths: self.paths.all().to_vec(),
            processes,
            relations: self.table.relations(),
            ends: self.table.ends(),
            storage,
            files,
            endpoints: self.endpoints.endpoints(),
            bridges: self.bridges.clone(),
            cpus: self
                .cpus
                .as_ref()
                .map_or_else(Vec::new, |c| c.all().to_vec()),
            firmware: self.firmware.clone(),
        }
    }
}

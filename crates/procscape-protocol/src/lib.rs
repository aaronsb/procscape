//! Wire types, framing, user-private sockets and the region classifier shared by `procscape-collector` and the
//! `procscape` viewer (SPEC §3).
//!
//! Frames are a little-endian `u32` length followed by a `postcard` payload ([`framing`]).
//! The collector sends [`ServerFrame`]s; the viewer sends [`ClientFrame`]s.

#![forbid(unsafe_code)]

pub mod classify;
pub mod firmware;
pub mod framing;
pub mod local_socket;
mod regions;
mod relations;
pub mod sky;
mod storage;

use serde::{Deserialize, Serialize};

pub use firmware::{DeviceFirmware, Efi, Firmware, SystemFirmware};
pub use regions::{Perms, Region, Regions, decode_dev, encode_dev};
pub use relations::{
    Ends, FdState, Listening, MAX_ENDS_BYTES, MAX_PORTS, MAX_RELATION_BYTES, Port, PortProto,
    PortScope, Relation, RelationKey, RelationKind, Unpaired,
};
pub use sky::{
    Bridge, BridgedCount, Endpoint, EndpointCount, EndpointKey, Role, Subnet, Transport,
};
pub use storage::{
    BlockDevice, DiskIo, DiskKind, FileLinks, Filesystem, FsKind, Fuse, MAX_FILE_LINKS, MAX_MOUNTS,
    Partition, ProcessFiles, Storage, StorageChange, SwapArea, SwapKind, Usage,
};

/// Protocol version carried in [`ServerFrame::Hello`]; bumped on any incompatible change.
pub const PROTOCOL_VERSION: u32 = 9;

/// Who may receive a collector's view (ADR-402). Every connection learns it from
/// [`ServerFrame::Hello`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum PeerRule {
    /// An unprivileged collector: any process of its user may connect, and it serves only
    /// what that user could read anyway.
    Open,
    /// A privileged collector serving the viewer it started over a socket pair.
    Launched,
    /// A privileged collector's filesystem socket: nothing past `Hello` is sent until the
    /// connection presents the code the operator asked the collector for
    /// ([`ClientFrame::Code`]).
    CodeRequired,
}

/// Characters in a fallback code (ADR-402 decision 3 (b)).
pub const CODE_LEN: usize = 8;

/// Why a code did not admit a connection (ADR-402 decision 3 (b)).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// The code is wrong, expired or already used, or none was issued.
    Wrong,
    /// Another viewer is admitted; one is served at a time.
    Busy,
    /// Ten wrong codes have stopped admission until the collector restarts.
    Stopped,
}

/// A process identity. PID reuse yields a new identity because the start time differs.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ProcessId {
    /// Process id.
    pub pid: u32,
    /// Start time in clock ticks since boot (`/proc/PID/stat` field 22).
    pub start_ticks: u64,
}

/// Index into the per-connection path table. Zero means the region has no path.
#[derive(
    Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default,
)]
pub struct PathId(pub u32);

impl PathId {
    /// The id of a region with no path.
    pub const NONE: Self = Self(0);
}

/// The slow-changing facts about a process; they change on `exec` or reparenting.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ProcessInfo {
    /// Identity of this process.
    pub id: ProcessId,
    /// Identity of the parent, when it is still running and readable.
    pub parent: Option<ProcessId>,
    /// `comm` name.
    pub name: String,
    /// Command-line arguments; empty for kernel threads.
    pub cmdline: Vec<String>,
    /// Real user id.
    pub uid: u32,
    /// Effective user id.
    pub euid: u32,
}

/// The fast-changing figures about a process, sent only when they move.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ProcessStats {
    /// Scheduler state letter from `stat` (`R`, `S`, `D`, ...).
    pub state: u8,
    /// Number of threads.
    pub threads: u32,
    /// Resident set size in bytes.
    pub rss_bytes: u64,
    /// Minor page faults since start.
    pub minor_faults: u64,
    /// Major page faults since start.
    pub major_faults: u64,
    /// The CPU the process's main thread last ran on (`stat` field 39, ADR-305 §8).
    pub processor: u32,
}

/// Most CPUs a collector reports: the kernel's own ceiling (`NR_CPUS` at most 8192).
pub const MAX_CPUS: usize = 8192;

/// One logical CPU of the machine (ADR-305 §8): its place in the topology, read once when
/// the collector starts, and its busy share, read every tick.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cpu {
    /// Its number, as `stat` field 39 names it.
    pub number: u32,
    /// Its core, named by the lowest-numbered CPU on it: its SMT siblings share this.
    pub core: u32,
    /// Its package (`physical_package_id`).
    pub package: u32,
    /// The part of the last tick it spent other than idle or waiting for I/O, in whole
    /// percent; the first tick's covers the time since boot.
    pub busy: u8,
}

/// The memory map of a process as the collector last read it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum MapState {
    /// No map: kernel threads, or a process that exited mid-read.
    Empty,
    /// The map could not be read; the reason is shown instead of silently dropping it.
    Unreadable(String),
    /// Regions sorted by start address.
    Regions(Regions),
}

/// How a process's map changed. Most changes touch a few regions in the middle of a long
/// map, so the collector sends only what differs between an unchanged front and back.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum MapChange {
    /// The whole new state.
    Replace(MapState),
    /// Keep the first `keep_front` and last `keep_back` regions; replace the rest with `middle`.
    Splice {
        /// Unchanged regions at the start.
        keep_front: u32,
        /// Unchanged regions at the end.
        keep_back: u32,
        /// The regions between them.
        middle: Regions,
    },
}

impl MapChange {
    /// The smallest change that turns `old` into `new`.
    #[must_use]
    pub fn between(old: &MapState, new: &MapState) -> Self {
        let (MapState::Regions(old), MapState::Regions(new)) = (old, new) else {
            return Self::Replace(new.clone());
        };
        let (old, new) = (&old.0, &new.0);
        let front = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let back = old[front..]
            .iter()
            .rev()
            .zip(new[front..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        match (u32::try_from(front), u32::try_from(back)) {
            (Ok(keep_front), Ok(keep_back)) => Self::Splice {
                keep_front,
                keep_back,
                middle: Regions(new[front..new.len() - back].to_vec()),
            },
            _ => Self::Replace(MapState::Regions(Regions(new.clone()))),
        }
    }

    /// Applies this change to `current`.
    ///
    /// # Errors
    /// Fails if a splice does not fit the current map; the viewer then resyncs.
    pub fn apply(self, current: &mut MapState) -> Result<(), &'static str> {
        match self {
            Self::Replace(state) => *current = state,
            Self::Splice {
                keep_front,
                keep_back,
                middle,
            } => {
                let MapState::Regions(Regions(regions)) = current else {
                    return Err("splice onto a map without regions");
                };
                let (front, back) = (keep_front as usize, keep_back as usize);
                if front + back > regions.len() {
                    return Err("splice keeps more regions than the map has");
                }
                regions.splice(front..regions.len() - back, middle.0);
            }
        }
        Ok(())
    }
}

/// A whole process: in a snapshot, and in a delta for a process that appeared.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ProcessRecord {
    /// Slow-changing facts.
    pub info: ProcessInfo,
    /// Fast-changing figures.
    pub stats: ProcessStats,
    /// Memory map.
    pub maps: MapState,
}

/// The full state, sent on connect and on every resync.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Snapshot {
    /// Sequence number of this state.
    pub seq: u64,
    /// Capture time, Unix milliseconds.
    pub captured_at_ms: u64,
    /// Path table; entry `i` is [`PathId`] `i + 1`. Restarts with every snapshot.
    pub paths: Vec<String>,
    /// Every process.
    pub processes: Vec<ProcessRecord>,
    /// Relations as they stand, sorted by key; both ends of each are in `processes`.
    pub relations: Vec<Relation>,
    /// The [`Ends`] of every process that has something to say (a terminal, or descriptors
    /// not fully read), sorted by identity; any other process's are [`Ends::default`].
    pub ends: Vec<(ProcessId, Ends)>,
    /// Block devices, filesystems with their usage, swap areas and I/O totals (ADR-203).
    pub storage: Storage,
    /// The [`FileLinks`] of every process that has open regular files, sorted by identity.
    pub files: ProcessFiles,
    /// The endpoint table whole, sorted by id; every id an [`Ends`] names is in it
    /// (ADR-202 decision 2).
    pub endpoints: Vec<Endpoint>,
    /// Every bridge on the host, sorted by index (ADR-202 decision 3).
    pub bridges: Vec<Bridge>,
    /// The machine's online CPUs, by number.
    pub cpus: Vec<Cpu>,
    /// The host's firmware, read once at the collector's start (ADR-305 §11); no delta
    /// changes it.
    pub firmware: Firmware,
}

/// Changes since `base`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Delta {
    /// Sequence number of the state after this delta.
    pub seq: u64,
    /// Sequence number this delta applies to; a viewer at any other sequence must resync.
    pub base: u64,
    /// Capture time, Unix milliseconds.
    pub captured_at_ms: u64,
    /// Paths appended to the table, continuing its numbering.
    pub new_paths: Vec<String>,
    /// Processes that appeared.
    pub added: Vec<ProcessRecord>,
    /// Existing processes whose facts changed.
    pub info: Vec<ProcessInfo>,
    /// Existing processes whose figures moved.
    pub stats: Vec<(ProcessId, ProcessStats)>,
    /// Existing processes whose map changed.
    pub maps: Vec<(ProcessId, MapChange)>,
    /// Processes that exited.
    pub exited: Vec<ProcessId>,
    /// Relations that are new or whose count or candidate flag changed. Applied after the
    /// processes, so both ends are present.
    pub relations: Vec<Relation>,
    /// Keys of relations that ended, those of exited processes included.
    pub relations_ended: Vec<RelationKey>,
    /// Processes whose [`Ends`] changed, each sent whole.
    pub ends: Vec<(ProcessId, Ends)>,
    /// How storage changed (ADR-203).
    pub storage: StorageChange,
    /// Processes whose [`FileLinks`] changed, each sent whole: on scan ticks, and on any
    /// tick for a process whose counts may no longer go out (one `--conceal` now hides).
    /// An empty one says the process holds no regular files, or none that may be sent.
    pub files: ProcessFiles,
    /// Endpoints entered in the table, applied before `ends`, so every id an [`Ends`]
    /// names is held.
    pub endpoints: Vec<Endpoint>,
    /// Ids of endpoints that left the table: no connection uses them.
    pub endpoints_ended: Vec<u32>,
    /// Bridges that appeared or changed, each sent whole.
    pub bridges: Vec<Bridge>,
    /// Indexes of bridges that are gone.
    pub bridges_ended: Vec<u32>,
    /// CPUs whose busy share moved, by number, with the new share.
    pub cpu_busy: Vec<(u32, u8)>,
}

impl Delta {
    /// A delta from `base` to `base + 1` that changes nothing yet.
    #[must_use]
    pub fn empty(base: u64, captured_at_ms: u64) -> Self {
        Self {
            seq: base + 1,
            base,
            captured_at_ms,
            new_paths: Vec::new(),
            added: Vec::new(),
            info: Vec::new(),
            stats: Vec::new(),
            maps: Vec::new(),
            exited: Vec::new(),
            relations: Vec::new(),
            relations_ended: Vec::new(),
            ends: Vec::new(),
            storage: StorageChange::default(),
            files: Vec::new(),
            endpoints: Vec::new(),
            endpoints_ended: Vec::new(),
            bridges: Vec::new(),
            bridges_ended: Vec::new(),
            cpu_busy: Vec::new(),
        }
    }
}

/// Per-region figures from `smaps` for the focused process, in the order of its map.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RegionUsage {
    /// Resident bytes.
    pub rss: u64,
    /// Proportional set size in bytes.
    pub pss: u64,
    /// Swapped-out bytes.
    pub swap: u64,
    /// Anonymous bytes.
    pub anonymous: u64,
}

/// Focus-tier detail for the selected process (SPEC §3.2).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct FocusDetail {
    /// The focused process.
    pub id: ProcessId,
    /// One entry per region of the map the viewer holds at `seq`.
    pub usage: Vec<RegionUsage>,
    /// Sequence of the map these figures align with.
    pub seq: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(starts: &[u64]) -> MapState {
        MapState::Regions(Regions(
            starts
                .iter()
                .map(|&s| Region {
                    start: s * 0x1000,
                    end: s * 0x1000 + 0x800,
                    perms: Perms(Perms::READ),
                    offset: 0,
                    dev: 0,
                    inode: 0,
                    path: PathId::NONE,
                })
                .collect(),
        ))
    }

    #[test]
    fn should_splice_only_the_changed_middle() {
        let (old, new) = (map(&[1, 2, 3, 4, 5]), map(&[1, 2, 9, 10, 4, 5]));
        let change = MapChange::between(&old, &new);
        let MapChange::Splice {
            keep_front,
            keep_back,
            ref middle,
        } = change
        else {
            panic!("expected a splice, got {change:?}");
        };
        assert_eq!((keep_front, keep_back, middle.0.len()), (2, 2, 2));
        let mut current = old;
        change.apply(&mut current).unwrap();
        assert_eq!(current, new);
    }

    #[test]
    fn should_handle_growth_shrinkage_and_identity() {
        for (old, new) in [
            (map(&[1, 2]), map(&[1, 2, 3])),
            (map(&[1, 2, 3]), map(&[2])),
            (map(&[1, 2, 3]), map(&[1, 2, 3])),
            (map(&[]), map(&[7])),
        ] {
            let mut current = old.clone();
            MapChange::between(&old, &new).apply(&mut current).unwrap();
            assert_eq!(current, new);
        }
    }

    #[test]
    fn should_replace_when_either_side_has_no_regions() {
        let change = MapChange::between(&MapState::Empty, &map(&[1]));
        assert_eq!(change, MapChange::Replace(map(&[1])));
    }

    fn id(pid: u32) -> ProcessId {
        ProcessId {
            pid,
            start_ticks: u64::from(pid) * 10,
        }
    }

    fn sample_relations() -> (Vec<Relation>, Vec<(ProcessId, Ends)>) {
        let relations = vec![
            Relation {
                a: id(2),
                b: id(1),
                kind: RelationKind::Pipe,
                count: 2,
                candidate: false,
            },
            Relation {
                a: id(1),
                b: id(3),
                kind: RelationKind::Inet,
                count: 1,
                candidate: true,
            },
        ];
        let mut ends = Ends {
            listening: Listening { unix: 1, inet: 2 },
            off_host: 3,
            unpaired: Unpaired {
                unix: 4,
                pipe: 5,
                inet: 6,
            },
            unplaced: 7,
            fds: FdState::Cut,
            ..Ends::default()
        };
        ends.set_ports(
            vec![Port {
                proto: PortProto::Tcp6,
                port: 22,
                scope: PortScope::Any,
            }],
            MAX_PORTS,
        );
        ends.relations_left = 8;
        ends.tables_cut = true;
        ends.endpoints = vec![EndpointCount { id: 3, count: 2 }];
        ends.endpoints_left = 1;
        ends.bridged = vec![BridgedCount {
            bridge: 4,
            count: 5,
        }];
        (
            relations,
            vec![(id(1), ends), (id(4), Ends::not_yet_read())],
        )
    }

    fn sample_sky() -> (Vec<Endpoint>, Vec<Bridge>) {
        use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
        let endpoints = vec![
            Endpoint {
                id: 3,
                key: EndpointKey {
                    role: Role::Service,
                    transport: Transport::Tcp,
                    addr: IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7)),
                    port: 443,
                },
            },
            Endpoint {
                id: 9,
                key: EndpointKey {
                    role: Role::Client,
                    transport: Transport::Udp,
                    addr: IpAddr::V6(Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1)),
                    port: 22,
                },
            },
        ];
        let bridges = vec![Bridge {
            index: 4,
            name: "docker0".into(),
            subnets: vec![Subnet {
                addr: IpAddr::V4(Ipv4Addr::new(172, 17, 0, 0)),
                prefix: 16,
            }],
            up: false,
        }];
        (endpoints, bridges)
    }

    fn round_trip(frame: &ServerFrame) -> ServerFrame {
        let mut out = Vec::new();
        framing::write_frame(&mut out, frame, &mut Vec::new()).unwrap();
        framing::read_frame(&mut out.as_slice(), &mut Vec::new(), framing::MAX_FRAME).unwrap()
    }

    #[test]
    fn should_round_trip_a_snapshot_with_relations_ends_and_firmware() {
        let (relations, ends) = sample_relations();
        let frame = ServerFrame::Snapshot(Snapshot {
            seq: 9,
            captured_at_ms: 1,
            paths: vec!["/usr/bin/zsh".into()],
            processes: Vec::new(),
            relations,
            ends,
            storage: storage::tests::sample(),
            files: vec![(id(1), FileLinks::from_counts([(0x10301, 3)], 2))],
            endpoints: sample_sky().0,
            bridges: sample_sky().1,
            cpus: vec![Cpu {
                number: 3,
                core: 1,
                package: 0,
                busy: 42,
            }],
            firmware: Firmware {
                system: Some(SystemFirmware {
                    vendor: "American Megatrends International, LLC.".into(),
                    version: "2.A91".into(),
                    date: "09/09/2025".into(),
                    board: "MAG X870E TOMAHAWK WIFI (MS-7E59)".into(),
                }),
                efi: Efi::Variables(123),
                tpm: Some(2),
                microcode: vec!["0xb404035".into()],
                gpus: vec![DeviceFirmware {
                    name: "card1".into(),
                    version: "113-D70201-810009".into(),
                }],
                disks: vec![DeviceFirmware {
                    name: "nvme0".into(),
                    version: "0B2QNXH7".into(),
                }],
            },
        });
        assert_eq!(round_trip(&frame), frame);
    }

    #[test]
    fn should_round_trip_a_delta_with_relation_changes_and_endings() {
        let (relations, ends) = sample_relations();
        let mut delta = Delta::empty(4, 2);
        delta.relations_ended = vec![relations[0].key()];
        delta.relations = relations;
        delta.ends = ends;
        delta.exited = vec![id(9)];
        delta.storage = StorageChange::between(&Storage::default(), &storage::tests::sample());
        delta.files = vec![(id(1), FileLinks::default())];
        (delta.endpoints, delta.bridges) = sample_sky();
        delta.endpoints_ended = vec![1, 2];
        delta.bridges_ended = vec![7];
        delta.cpu_busy = vec![(3, 17)];
        let frame = ServerFrame::Delta(delta);
        assert_eq!(round_trip(&frame), frame);
    }

    #[test]
    fn should_key_a_relation_by_its_ends_and_kind() {
        let (relations, _) = sample_relations();
        let key = relations[0].key();
        assert_eq!((key.a, key.b, key.kind), (id(2), id(1), RelationKind::Pipe));
    }

    #[test]
    fn should_refuse_a_splice_that_does_not_fit() {
        let change = MapChange::Splice {
            keep_front: 3,
            keep_back: 3,
            middle: Regions::default(),
        };
        assert!(change.apply(&mut map(&[1, 2])).is_err());
        let change = MapChange::Splice {
            keep_front: 0,
            keep_back: 0,
            middle: Regions::default(),
        };
        assert!(change.apply(&mut MapState::Empty).is_err());
    }
}

/// Frames from collector to viewer. `Hello` stays the first variant in every version.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum ServerFrame {
    /// First frame on every connection.
    Hello {
        /// [`PROTOCOL_VERSION`] of the collector.
        version: u32,
        /// Collector process id.
        collector_pid: u32,
        /// Whether other users' maps carry absolute addresses; false under `--conceal`, when
        /// their first region starts at zero and only consecutive pieces of one file mapping touch (SPEC §2,
        /// ADR-400).
        raw_addresses: bool,
        /// Who may receive this collector's view.
        peer: PeerRule,
        /// Whether the collector runs privileged (ADR-402 decision 1): any process can be
        /// read, root's included.
        privileged: bool,
    },
    /// Full state.
    Snapshot(Snapshot),
    /// Changes since a base sequence.
    Delta(Delta),
    /// Focus-tier figures.
    Focus(FocusDetail),
    /// The answer to [`ClientFrame::Code`]. When `ok`, the snapshot follows.
    Admitted {
        /// Whether the code admitted this connection.
        ok: bool,
        /// Wrong codes this connection may still present before it is closed.
        attempts_left: u8,
        /// Why it was refused; `None` when `ok`.
        refusal: Option<Refusal>,
    },
}

/// Frames from viewer to collector.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClientFrame {
    /// Send a fresh snapshot.
    Resync,
    /// Read `smaps` for this process about once a second, or stop with `None`.
    Focus(Option<ProcessId>),
    /// The fallback code for a collector whose `Hello` said [`PeerRule::CodeRequired`].
    Code([u8; CODE_LEN]),
    /// The launched viewer is non-dumpable and untraced, and may have the view
    /// ([`PeerRule::Launched`]); the collector sends nothing past `Hello` before it.
    Ready,
}

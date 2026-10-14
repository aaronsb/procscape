//! Wire types, framing, user-private sockets and the region classifier shared by `procscape-collector` and the
//! `procscape` viewer (SPEC §3).
//!
//! Frames are a little-endian `u32` length followed by a `postcard` payload ([`framing`]).
//! The collector sends [`ServerFrame`]s; the viewer sends [`ClientFrame`]s.

pub mod classify;
pub mod framing;
pub mod local_socket;
mod regions;

use serde::{Deserialize, Serialize};

pub use regions::{Perms, Region, Regions, decode_dev, encode_dev};

/// Protocol version carried in [`ServerFrame::Hello`]; bumped on any incompatible change.
pub const PROTOCOL_VERSION: u32 = 1;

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

/// Everything about a process except its memory map.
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

/// A process and its map, as carried in a snapshot.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ProcessRecord {
    /// Process fields.
    pub info: ProcessInfo,
    /// Memory map.
    pub maps: MapState,
}

/// A process that appeared or changed since the base sequence.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ProcessUpdate {
    /// Current process fields.
    pub info: ProcessInfo,
    /// The whole new map when it changed (always present for a process new to the viewer).
    pub maps: Option<MapState>,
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
    /// Processes that appeared or changed.
    pub updated: Vec<ProcessUpdate>,
    /// Processes that exited.
    pub exited: Vec<ProcessId>,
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

/// Frames from collector to viewer. `Hello` stays the first variant in every version.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum ServerFrame {
    /// First frame on every connection.
    Hello {
        /// [`PROTOCOL_VERSION`] of the collector.
        version: u32,
        /// Collector process id.
        collector_pid: u32,
    },
    /// Full state.
    Snapshot(Snapshot),
    /// Changes since a base sequence.
    Delta(Delta),
    /// Focus-tier figures.
    Focus(FocusDetail),
}

/// Frames from viewer to collector.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClientFrame {
    /// Send a fresh snapshot.
    Resync,
    /// Read `smaps` for this process about once a second, or stop with `None`.
    Focus(Option<ProcessId>),
}

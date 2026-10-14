//! The link to `procscape-collector` (SPEC §3.3) and the floor plan it feeds (SPEC §5).
//!
//! A background thread connects to the collector socket, checks the protocol version, and
//! mirrors its state from a snapshot and the deltas that follow. It asks for a resync when
//! a delta's base is not the current sequence or a map splice does not fit. The same thread
//! keeps the [`Placement`]: a full layout on a connection's first snapshot and on Rearrange,
//! and between those, exited processes leave and newcomers join their own groups. Each
//! applied frame becomes [`FeedEvent`]s for the tower system; the main thread never decodes
//! protocol data or lays anything out. When the collector is unreachable the thread retries.

use std::{
    collections::{HashMap, HashSet},
    io::{self, BufReader},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

use bevy::prelude::*;
use procscape_layout::{Node, Placement};
use procscape_protocol::{
    ClientFrame, Delta, MapState, PROTOCOL_VERSION, PathId, ProcessId, ProcessRecord, ServerFrame,
    Snapshot,
    classify::{Role, classify},
    framing::{self, MAX_FRAME},
    local_socket,
};

use crate::{
    category,
    towers::{FOOTPRINT, FeedEvent, NOMINAL_HEIGHT, TowerSpec},
};

/// How long to wait before reconnecting.
const RETRY: Duration = Duration::from_secs(2);

/// What the viewer knows about the collector, for the status line and the dev socket.
#[derive(Clone, Debug, Default)]
pub enum LinkStatus {
    /// Not yet tried.
    #[default]
    Starting,
    /// Connected and current at `seq`.
    Live {
        /// Collector process id.
        collector_pid: u32,
        /// Sequence of the applied state.
        seq: u64,
        /// Processes mirrored.
        processes: usize,
        /// Processes placed outside their own block since the last full layout.
        outside: usize,
    },
    /// Not connected; retrying.
    Down(String),
}

/// Requests from the main thread to the link thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkCommand {
    /// Lay everything out afresh.
    Rearrange,
}

/// Shared link status, and the way to ask the link for a Rearrange.
#[derive(Resource, Clone)]
pub struct Link {
    /// Latest status.
    pub status: Arc<Mutex<LinkStatus>>,
    /// Commands to the link thread; ignored when there is none (the demo).
    pub commands: Sender<LinkCommand>,
}

/// The collector's state as mirrored here, and where each process stands.
#[derive(Default)]
struct Mirror {
    seq: u64,
    paths: Vec<String>,
    processes: HashMap<ProcessId, ProcessRecord>,
    /// Median process size at the last full layout; the volume rule's `ref` (SPEC §7).
    reference: f64,
    placement: Placement,
}

impl Mirror {
    fn path(&self, id: PathId) -> &str {
        id.0.checked_sub(1)
            .and_then(|i| self.paths.get(i as usize))
            .map_or("", String::as_str)
    }

    /// Mapped bytes that hold memory: every region except guards.
    fn size(&self, record: &ProcessRecord) -> u64 {
        match &record.maps {
            MapState::Regions(regions) => regions
                .0
                .iter()
                .filter(|r| classify(r.perms, self.path(r.path), r.len()).role != Role::Guard)
                .map(procscape_protocol::Region::len)
                .sum(),
            _ => 0,
        }
    }

    /// How the layout sees a process.
    fn node(record: &ProcessRecord) -> Node {
        Node {
            id: record.info.id,
            parent: record.info.parent,
            name: record.info.name.clone(),
            category: category::of(&record.info.name),
            family: category::family(&record.info.name),
            peers: 0,
        }
    }

    /// The tower for one process: its spot, and its size under the volume rule (SPEC §7)
    /// applied to the whole process until towers are built from cards.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn spec(&mut self, id: ProcessId) -> Option<TowerSpec> {
        let record = self.processes.get(&id)?;
        let size = self.size(record);
        let node = Self::node(record);
        let (width, height) = if size == 0 || self.reference <= 0.0 {
            // Kernel threads and unreadable maps: one small solid block.
            (FOOTPRINT * 0.8, 2.0)
        } else {
            let v = (size as f64 / self.reference).powf(1.0 / 3.0);
            let m = v.powf(1.0 / 3.0).clamp(0.6, 3.0);
            let h = (f64::from(NOMINAL_HEIGHT) * v / (m * m)).clamp(0.5, 16.0);
            (FOOTPRINT * m as f32, h as f32)
        };
        Some(TowerSpec {
            id,
            category: node.category,
            width,
            height,
            at: self.placement.place(&node),
        })
    }

    fn calibrate(&mut self) {
        let mut sizes: Vec<u64> = self
            .processes
            .values()
            .map(|p| self.size(p))
            .filter(|&s| s > 0)
            .collect();
        sizes.sort_unstable();
        #[allow(clippy::cast_precision_loss)]
        let median = sizes.get(sizes.len() / 2).map_or(0.0, |&s| s as f64);
        self.reference = median;
    }

    /// Lays everything out afresh and returns every tower.
    fn relayout(&mut self) -> FeedEvent {
        self.calibrate();
        let nodes: Vec<Node> = self.processes.values().map(Self::node).collect();
        self.placement = Placement::full(&nodes);
        let mut ids: Vec<ProcessId> = self.processes.keys().copied().collect();
        ids.sort_unstable();
        FeedEvent::Reset(ids.into_iter().filter_map(|id| self.spec(id)).collect())
    }

    /// Places newcomers parents first: a parent always started before its children.
    fn settle(&mut self, mut added: Vec<ProcessId>) -> Vec<TowerSpec> {
        added.sort_unstable_by_key(|id| (id.start_ticks, id.pid));
        added.into_iter().filter_map(|id| self.spec(id)).collect()
    }

    /// Takes a resync snapshot without moving survivors: who left leaves, who arrived joins.
    fn adopt(&mut self, snapshot: Snapshot) -> (Vec<TowerSpec>, Vec<ProcessId>) {
        let fresh: HashMap<ProcessId, ProcessRecord> = snapshot
            .processes
            .into_iter()
            .map(|p| (p.info.id, p))
            .collect();
        let gone: Vec<ProcessId> = self
            .processes
            .keys()
            .filter(|id| !fresh.contains_key(id))
            .copied()
            .collect();
        for id in &gone {
            self.placement.remove(*id);
        }
        // Anything without a spot is new, including processes a failed delta added just
        // before this resync; they are placed parents first like any newcomer.
        let (survivors, added): (Vec<ProcessId>, Vec<ProcessId>) = fresh
            .keys()
            .copied()
            .partition(|&id| self.placement.spot(id).is_some());
        self.seq = snapshot.seq;
        self.paths = snapshot.paths;
        self.processes = fresh;
        let mut specs = self.settle(added);
        specs.extend(survivors.into_iter().filter_map(|id| self.spec(id)));
        (specs, gone)
    }
}

/// What applying a delta changed, for the tower feed.
struct Applied {
    /// Processes that appeared.
    added: Vec<ProcessId>,
    /// Existing processes whose tower may look different, each once.
    touched: HashSet<ProcessId>,
    /// Processes that exited.
    exited: Vec<ProcessId>,
    /// Every map splice fitted; when false the mirror is stale and must resync.
    fits: bool,
}

impl Mirror {
    /// Applies a delta whose base is this mirror's sequence; exited processes leave the
    /// placement, newcomers are placed by [`Mirror::settle`].
    fn apply(&mut self, delta: Delta) -> Applied {
        self.paths.extend(delta.new_paths);
        let mut added = Vec::new();
        for record in delta.added {
            added.push(record.info.id);
            self.processes.insert(record.info.id, record);
        }
        let mut touched = HashSet::new();
        for info in delta.info {
            if let Some(p) = self.processes.get_mut(&info.id) {
                touched.insert(info.id);
                p.info = info;
            }
        }
        for (id, stats) in delta.stats {
            if let Some(p) = self.processes.get_mut(&id) {
                p.stats = stats;
            }
        }
        let mut fits = true;
        for (id, change) in delta.maps {
            if let Some(p) = self.processes.get_mut(&id) {
                touched.insert(id);
                fits &= change.apply(&mut p.maps).is_ok();
            }
        }
        for id in &delta.exited {
            self.processes.remove(id);
            self.placement.remove(*id);
        }
        self.seq = delta.seq;
        Applied {
            added,
            touched,
            exited: delta.exited,
            fits,
        }
    }
}

/// Starts the link thread.
pub fn spawn(feed: Sender<FeedEvent>, link: Link, commands: Receiver<LinkCommand>) {
    let spawned = thread::Builder::new()
        .name("collector-link".into())
        .spawn(move || {
            loop {
                let reason = match stream(&feed, &link, &commands) {
                    Ok(()) => "collector closed the connection".to_owned(),
                    Err(e) => e.to_string(),
                };
                if let Ok(mut status) = link.status.lock() {
                    *status = LinkStatus::Down(reason);
                }
                thread::sleep(RETRY);
            }
        });
    if let Err(e) = spawned {
        error!("cannot start the collector link: {e}");
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

/// Sends feed events; `false` once the viewer has gone.
fn send_all(feed: &Sender<FeedEvent>, events: impl IntoIterator<Item = FeedEvent>) -> bool {
    events.into_iter().all(|event| match &event {
        FeedEvent::Upsert(v) if v.is_empty() => true,
        FeedEvent::Remove(v) if v.is_empty() => true,
        _ => feed.send(event).is_ok(),
    })
}

/// Connects once and mirrors until the connection ends.
fn stream(
    feed: &Sender<FeedEvent>,
    link: &Link,
    commands: &Receiver<LinkCommand>,
) -> io::Result<()> {
    let path = local_socket::default_path("PROCSCAPE_SOCKET", "collector.sock")?;
    let mut writer = local_socket::connect(&path)?;
    let mut reader = BufReader::new(writer.try_clone()?);
    let mut buf = Vec::new();
    let mut out = Vec::new();

    // Whether other users' addresses are absolute matters once the details panel shows them.
    let ServerFrame::Hello {
        version,
        collector_pid,
        raw_addresses: _,
    } = framing::read_frame(&mut reader, &mut buf, MAX_FRAME)?
    else {
        return Err(invalid("collector did not say hello"));
    };
    if version != PROTOCOL_VERSION {
        return Err(invalid(&format!(
            "collector speaks protocol {version}, this viewer {PROTOCOL_VERSION}"
        )));
    }

    let mut mirror = Mirror::default();
    let mut laid_out = false;
    let mut synced = false;
    loop {
        let frame: ServerFrame = framing::read_frame(&mut reader, &mut buf, MAX_FRAME)?;
        let alive = match frame {
            ServerFrame::Snapshot(snapshot) if !laid_out => {
                mirror.seq = snapshot.seq;
                mirror.paths = snapshot.paths;
                mirror.processes = snapshot
                    .processes
                    .into_iter()
                    .map(|p| (p.info.id, p))
                    .collect();
                laid_out = true;
                synced = true;
                send_all(feed, [mirror.relayout()])
            }
            ServerFrame::Snapshot(snapshot) => {
                synced = true;
                let (specs, gone) = mirror.adopt(snapshot);
                send_all(feed, [FeedEvent::Upsert(specs), FeedEvent::Remove(gone)])
            }
            ServerFrame::Delta(delta) if synced && delta.base == mirror.seq => {
                let applied = mirror.apply(delta);
                if applied.fits {
                    let mut specs = mirror.settle(applied.added);
                    specs.extend(applied.touched.iter().filter_map(|&id| mirror.spec(id)));
                    send_all(
                        feed,
                        [FeedEvent::Upsert(specs), FeedEvent::Remove(applied.exited)],
                    )
                } else {
                    synced = false;
                    framing::write_frame(&mut writer, &ClientFrame::Resync, &mut out)?;
                    send_all(feed, [FeedEvent::Remove(applied.exited)])
                }
            }
            ServerFrame::Delta(_) => {
                // Out of sequence: ask once, then ignore deltas until the snapshot arrives.
                if synced {
                    synced = false;
                    framing::write_frame(&mut writer, &ClientFrame::Resync, &mut out)?;
                }
                true
            }
            ServerFrame::Hello { .. } | ServerFrame::Focus(_) => true,
        };
        // Drain every queued press: several presses ask for one Rearrange.
        let rearrange = commands
            .try_iter()
            .filter(|&c| c == LinkCommand::Rearrange)
            .count()
            > 0
            && laid_out;
        if !alive || (rearrange && !send_all(feed, [mirror.relayout()])) {
            return Ok(());
        }
        if let Ok(mut status) = link.status.lock() {
            *status = LinkStatus::Live {
                collector_pid,
                seq: mirror.seq,
                processes: mirror.processes.len(),
                outside: mirror.placement.outside(),
            };
        }
    }
}

/// Shows the link status in the window title.
pub fn show_status(link: Res<Link>, mut windows: Query<&mut Window>, mut last: Local<String>) {
    let Ok(status) = link.status.lock().map(|s| s.clone()) else {
        return;
    };
    let title = match status {
        LinkStatus::Starting => "procscape".to_owned(),
        LinkStatus::Live {
            collector_pid,
            seq,
            processes,
            outside,
        } => format!(
            "procscape · {processes} processes · {outside} outside their block (R to rearrange) · seq {seq} · collector {collector_pid}"
        ),
        LinkStatus::Down(reason) => format!("procscape · collector unavailable: {reason}"),
    };
    if *last != title {
        for mut window in &mut windows {
            window.title.clone_from(&title);
        }
        *last = title;
    }
}

/// The feed channel for the tower system, wired to the collector or the demo field.
pub fn start(demo: bool) -> (Receiver<FeedEvent>, Link) {
    let (tx, rx) = mpsc::channel();
    let (commands, commands_rx) = mpsc::channel();
    let link = Link {
        status: Arc::default(),
        commands,
    };
    if demo {
        crate::demo::feed(&tx);
    } else {
        spawn(tx, link.clone(), commands_rx);
    }
    (rx, link)
}

/// Asks for a Rearrange when `R` is pressed.
pub fn rearrange_on_key(keys: Res<ButtonInput<KeyCode>>, link: Res<Link>) {
    if keys.just_pressed(KeyCode::KeyR) {
        let _ = link.commands.send(LinkCommand::Rearrange);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use procscape_protocol::{ProcessInfo, ProcessStats};

    fn pid(n: u32) -> ProcessId {
        ProcessId {
            pid: n,
            start_ticks: u64::from(n),
        }
    }

    fn record(n: u32, parent: Option<u32>, name: &str) -> ProcessRecord {
        ProcessRecord {
            info: ProcessInfo {
                id: pid(n),
                parent: parent.map(pid),
                name: name.to_owned(),
                cmdline: Vec::new(),
                uid: 1000,
                euid: 1000,
            },
            stats: ProcessStats::default(),
            maps: MapState::Empty,
        }
    }

    #[test]
    fn should_place_a_new_parent_and_child_from_a_resync_without_moving_survivors() {
        let mut mirror = Mirror::default();
        for r in [record(1, None, "systemd"), record(10, Some(1), "zsh")] {
            mirror.processes.insert(r.info.id, r);
        }
        mirror.relayout();
        let zsh = mirror.placement.spot(pid(10));

        // The resync brings a new shell and its child, listed child first.
        let (specs, gone) = mirror.adopt(Snapshot {
            seq: 5,
            captured_at_ms: 0,
            paths: Vec::new(),
            processes: vec![
                record(31, Some(30), "node"),
                record(30, Some(1), "bash"),
                record(1, None, "systemd"),
                record(10, Some(1), "zsh"),
            ],
        });
        assert!(gone.is_empty());
        assert_eq!(specs.len(), 4);
        assert_eq!(
            mirror.placement.spot(pid(10)),
            zsh,
            "a survivor never moves"
        );
        let child = mirror.placement.spot(pid(31)).unwrap();
        let parent = mirror.placement.spot(pid(30)).unwrap();
        assert!(
            child.at.y > parent.at.y,
            "the child stands behind its new parent"
        );
    }
}

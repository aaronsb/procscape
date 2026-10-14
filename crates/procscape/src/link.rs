//! The link to `procscape-collector` (SPEC §3.3).
//!
//! A background thread connects to the collector socket, checks the protocol version, and
//! mirrors its state from a snapshot and the deltas that follow. It asks for a resync when
//! a delta's base is not the current sequence or a map splice does not fit. Each applied
//! frame becomes [`FeedEvent`]s for the tower system; the main thread never decodes or
//! applies protocol data. When the collector is unreachable the thread retries.

use std::{
    collections::HashMap,
    io::{self, BufReader},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender},
    },
    thread,
    time::Duration,
};

use bevy::prelude::*;
use procscape_protocol::{
    ClientFrame, Delta, MapState, PROTOCOL_VERSION, PathId, ProcessId, ProcessRecord, ServerFrame,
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
    },
    /// Not connected; retrying.
    Down(String),
}

/// Shared link status.
#[derive(Resource, Clone, Default)]
pub struct Link(pub Arc<Mutex<LinkStatus>>);

/// The collector's state as mirrored here.
#[derive(Default)]
struct Mirror {
    seq: u64,
    paths: Vec<String>,
    processes: HashMap<ProcessId, ProcessRecord>,
    /// Median process size at the last snapshot; the volume rule's `ref` (SPEC §7).
    reference: f64,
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

    /// The tower for one process under the volume rule (SPEC §7), applied to the whole
    /// process until towers are built from cards.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn spec(&self, record: &ProcessRecord) -> TowerSpec {
        let category = category::of(&record.info.name);
        let size = self.size(record);
        let (width, height) = if size == 0 || self.reference <= 0.0 {
            // Kernel threads and unreadable maps: one small solid block.
            (FOOTPRINT * 0.8, 2.0)
        } else {
            let v = (size as f64 / self.reference).powf(1.0 / 3.0);
            let m = v.powf(1.0 / 3.0).clamp(0.6, 3.0);
            let h = (f64::from(NOMINAL_HEIGHT) * v / (m * m)).clamp(0.5, 16.0);
            (FOOTPRINT * m as f32, h as f32)
        };
        TowerSpec {
            id: record.info.id,
            category,
            width,
            height,
        }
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
}

/// What applying a delta changed, for the tower feed.
struct Applied {
    /// Processes whose tower may look different.
    touched: Vec<ProcessId>,
    /// Processes that exited.
    exited: Vec<ProcessId>,
    /// Every map splice fitted; when false the mirror is stale and must resync.
    fits: bool,
}

impl Mirror {
    /// Applies a delta whose base is this mirror's sequence.
    fn apply(&mut self, delta: Delta) -> Applied {
        self.paths.extend(delta.new_paths);
        let mut touched = Vec::new();
        for record in delta.added {
            touched.push(record.info.id);
            self.processes.insert(record.info.id, record);
        }
        for info in delta.info {
            if let Some(p) = self.processes.get_mut(&info.id) {
                touched.push(info.id);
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
                touched.push(id);
                fits &= change.apply(&mut p.maps).is_ok();
            }
        }
        for id in &delta.exited {
            self.processes.remove(id);
        }
        self.seq = delta.seq;
        Applied {
            touched,
            exited: delta.exited,
            fits,
        }
    }
}

/// Grid columns for `n` towers, making the floor roughly square.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn columns_for(n: usize) -> u32 {
    ((n as f32 * 13.0 / 9.6).sqrt().ceil() as u32).max(1)
}

/// Starts the link thread.
pub fn spawn(feed: Sender<FeedEvent>, link: Link) {
    let spawned = thread::Builder::new()
        .name("collector-link".into())
        .spawn(move || {
            loop {
                let reason = match stream(&feed, &link) {
                    Ok(()) => "collector closed the connection".to_owned(),
                    Err(e) => e.to_string(),
                };
                if let Ok(mut status) = link.0.lock() {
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

/// Connects once and mirrors until the connection ends.
fn stream(feed: &Sender<FeedEvent>, link: &Link) -> io::Result<()> {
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
    let mut synced = false;
    loop {
        let frame: ServerFrame = framing::read_frame(&mut reader, &mut buf, MAX_FRAME)?;
        match frame {
            ServerFrame::Snapshot(snapshot) => {
                mirror = Mirror {
                    seq: snapshot.seq,
                    paths: snapshot.paths,
                    processes: snapshot
                        .processes
                        .into_iter()
                        .map(|p| (p.info.id, p))
                        .collect(),
                    reference: 0.0,
                };
                mirror.calibrate();
                let mut towers: Vec<TowerSpec> =
                    mirror.processes.values().map(|p| mirror.spec(p)).collect();
                towers.sort_unstable_by_key(|t| t.id);
                let columns = columns_for(towers.len());
                if feed.send(FeedEvent::Reset { columns, towers }).is_err() {
                    return Ok(());
                }
                synced = true;
            }
            ServerFrame::Delta(delta) if synced && delta.base == mirror.seq => {
                let applied = mirror.apply(delta);
                if !applied.fits {
                    synced = false;
                    framing::write_frame(&mut writer, &ClientFrame::Resync, &mut out)?;
                    continue;
                }
                let upserts: Vec<TowerSpec> = applied
                    .touched
                    .iter()
                    .filter_map(|id| mirror.processes.get(id))
                    .map(|p| mirror.spec(p))
                    .collect();
                let sent = (upserts.is_empty() || feed.send(FeedEvent::Upsert(upserts)).is_ok())
                    && (applied.exited.is_empty()
                        || feed.send(FeedEvent::Remove(applied.exited)).is_ok());
                if !sent {
                    return Ok(());
                }
            }
            ServerFrame::Delta(_) => {
                // Out of sequence: ask once, then ignore deltas until the snapshot arrives.
                if synced {
                    synced = false;
                    framing::write_frame(&mut writer, &ClientFrame::Resync, &mut out)?;
                }
            }
            ServerFrame::Hello { .. } | ServerFrame::Focus(_) => {}
        }
        if let Ok(mut status) = link.0.lock() {
            *status = LinkStatus::Live {
                collector_pid,
                seq: mirror.seq,
                processes: mirror.processes.len(),
            };
        }
    }
}

/// Shows the link status in the window title.
pub fn show_status(link: Res<Link>, mut windows: Query<&mut Window>, mut last: Local<String>) {
    let Ok(status) = link.0.lock().map(|s| s.clone()) else {
        return;
    };
    let title = match status {
        LinkStatus::Starting => "procscape".to_owned(),
        LinkStatus::Live {
            collector_pid,
            seq,
            processes,
        } => format!("procscape · {processes} processes · seq {seq} · collector {collector_pid}"),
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
    let (tx, rx) = std::sync::mpsc::channel();
    let link = Link::default();
    if demo {
        crate::demo::feed(&tx);
    } else {
        spawn(tx, link.clone());
    }
    (rx, link)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_lay_out_a_roughly_square_floor() {
        let columns = columns_for(1040);
        let rows = 1040_u32.div_ceil(columns);
        let (w, d) = (columns as f32 * 9.6, rows as f32 * 13.0);
        assert!((w / d - 1.0).abs() < 0.1, "{w} x {d}");
        assert_eq!(columns_for(0), 1);
    }
}

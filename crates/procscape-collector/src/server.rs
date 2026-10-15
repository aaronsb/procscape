//! Serves viewers over the user-private socket (SPEC §2, §3.3).
//!
//! One thread owns the [`State`]. Each tick's delta is encoded once and shared by every
//! connected viewer. A viewer gets `Hello` and a snapshot on connect and a fresh snapshot
//! when it asks to resync. A viewer that falls a whole queue behind is disconnected; it
//! reconnects and starts again from a snapshot.

use std::{
    collections::{HashMap, HashSet},
    io::{self, BufReader, Write},
    os::unix::net::UnixStream,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

use procscape_protocol::{
    ClientFrame, PROTOCOL_VERSION, ServerFrame,
    framing::{self, MAX_CLIENT_FRAME},
    local_socket::{self, Bound},
};

use crate::state::State;

/// Frames queued per viewer before it counts as too slow.
const QUEUE: usize = 8;
/// Most viewers served at once.
const MAX_VIEWERS: usize = 8;
/// A write that blocks this long means the viewer stopped reading.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

type Frame = Arc<[u8]>;

enum Event {
    Connected(UnixStream),
    /// The viewer has requests waiting in its [`Pending`].
    Request(u64),
    Gone(u64),
}

/// A viewer's requests, merged so a flood costs one queued event, never memory.
#[derive(Default)]
struct Pending {
    signalled: bool,
    resync: bool,
    /// Whether a focus request arrived; `focus` then holds the latest one.
    focus_requested: bool,
    focus: Option<procscape_protocol::ProcessId>,
}

struct Viewer {
    queue: SyncSender<Frame>,
    pending: Arc<Mutex<Pending>>,
    focus: Option<procscape_protocol::ProcessId>,
    /// Kept to shut the socket down on eviction, which ends both of its threads.
    stream: UnixStream,
}

impl Drop for Viewer {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

/// Encodes once into a shared, immutable frame.
fn encode(frame: &ServerFrame, scratch: &mut Vec<u8>) -> io::Result<Frame> {
    framing::encode_frame(frame, scratch)?;
    Ok(scratch.as_slice().into())
}

/// Accepts connections from this user and forwards them to the state thread.
fn accept_loop(bound: &Bound, events: &Sender<Event>) {
    for stream in bound.listener.incoming() {
        match stream {
            Ok(stream) => {
                if local_socket::peer_is_current_user(&stream)
                    && events.send(Event::Connected(stream)).is_err()
                {
                    return;
                }
            }
            // Out of descriptors or similar: back off instead of spinning.
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// Reads requests from one viewer until it disconnects, merging them into `pending` and
/// signalling the state thread at most once until it has taken them.
fn read_loop(id: u64, stream: UnixStream, pending: &Mutex<Pending>, events: &Sender<Event>) {
    let mut reader = BufReader::new(stream);
    let mut buf = Vec::new();
    while let Ok(frame) = framing::read_frame(&mut reader, &mut buf, MAX_CLIENT_FRAME) {
        let Ok(mut p) = pending.lock() else { break };
        match frame {
            ClientFrame::Resync => p.resync = true,
            ClientFrame::Focus(target) => {
                p.focus_requested = true;
                p.focus = target;
            }
        }
        let signal = !p.signalled;
        p.signalled = true;
        drop(p);
        if signal && events.send(Event::Request(id)).is_err() {
            return;
        }
    }
    let _ = events.send(Event::Gone(id));
}

/// Writes queued frames to one viewer until the queue closes or the socket fails.
fn write_loop(mut stream: UnixStream, queue: &Receiver<Frame>) {
    while let Ok(frame) = queue.recv() {
        if stream.write_all(&frame).is_err() {
            return;
        }
    }
}

/// The collector's serving loop: one owner of the state, many viewers.
struct Server {
    state: State,
    viewers: HashMap<u64, Viewer>,
    next_id: u64,
    scratch: Vec<u8>,
    hello: Frame,
    /// The encoded snapshot of the current sequence, shared by connects and resyncs.
    snapshot: Option<(u64, Frame)>,
    events_tx: Sender<Event>,
    verbose: bool,
}

impl Server {
    fn snapshot(&mut self) -> io::Result<Frame> {
        let seq = self.state.seq();
        if let Some((cached, frame)) = &self.snapshot
            && *cached == seq
        {
            return Ok(Arc::clone(frame));
        }
        let frame = encode(
            &ServerFrame::Snapshot(self.state.snapshot()),
            &mut self.scratch,
        )?;
        self.snapshot = Some((seq, Arc::clone(&frame)));
        Ok(frame)
    }

    fn connect(&mut self, stream: UnixStream) -> io::Result<()> {
        if self.viewers.len() >= MAX_VIEWERS {
            return Ok(());
        }
        let id = self.next_id;
        self.next_id += 1;
        let (queue, rx) = mpsc::sync_channel(QUEUE);
        let _ = queue.try_send(Arc::clone(&self.hello));
        let _ = queue.try_send(self.snapshot()?);
        stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
        let reader = stream.try_clone()?;
        let writer = stream.try_clone()?;
        let events_tx = self.events_tx.clone();
        let pending = Arc::new(Mutex::new(Pending::default()));
        let reader_pending = Arc::clone(&pending);
        thread::Builder::new()
            .name(format!("viewer-{id}-read"))
            .spawn(move || read_loop(id, reader, &reader_pending, &events_tx))?;
        thread::Builder::new()
            .name(format!("viewer-{id}-write"))
            .spawn(move || write_loop(writer, &rx))?;
        self.viewers.insert(
            id,
            Viewer {
                queue,
                pending,
                focus: None,
                stream,
            },
        );
        if self.verbose {
            eprintln!("viewer {id} connected at seq {}", self.state.seq());
        }
        Ok(())
    }

    fn send(&mut self, id: u64, frame: &Frame) {
        if let Some(v) = self.viewers.get(&id)
            && v.queue.try_send(Arc::clone(frame)).is_err()
        {
            self.viewers.remove(&id);
        }
    }

    /// Takes a viewer's merged requests; returns whether it asked to resync.
    fn take_requests(&mut self, id: u64) -> bool {
        let Some(viewer) = self.viewers.get_mut(&id) else {
            return false;
        };
        let Ok(mut p) = viewer.pending.lock() else {
            return false;
        };
        let taken = std::mem::take(&mut *p);
        drop(p);
        // The focus tier arrives with milestone 7; until then a change of focus is noted only.
        if taken.focus_requested && taken.focus != viewer.focus {
            let target = taken.focus;
            viewer.focus = target;
            if self.verbose {
                eprintln!("viewer {id} focus {target:?} (focus tier not built yet)");
            }
        }
        taken.resync
    }

    fn tick(&mut self) -> io::Result<()> {
        let delta = self.state.tick();
        // A compacted path table renumbers paths, so every viewer starts again from a snapshot.
        let frame = if self.state.compacted() {
            if self.verbose {
                eprintln!("path table compacted to {} paths", self.state.path_count());
            }
            self.snapshot()?
        } else {
            encode(&ServerFrame::Delta(delta), &mut self.scratch)?
        };
        self.viewers
            .retain(|_, v| match v.queue.try_send(Arc::clone(&frame)) {
                Ok(()) => true,
                Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => false,
            });
        if self.verbose {
            let r = &self.state.report;
            if let Some(scan) = &r.scan {
                eprintln!("{}", scan.summary());
            }
            eprintln!(
                "seq {} · {} processes · read {:.0} ms · apply {:.1} ms · {} maps parsed · delta {} B · {} viewers",
                self.state.seq(),
                r.processes,
                r.read_ms,
                r.apply_ms,
                r.maps_parsed,
                frame.len(),
                self.viewers.len()
            );
        }
        Ok(())
    }
}

/// Logs a failure that should not stop the collector.
fn log_error(what: &str, result: io::Result<()>) {
    if let Err(e) = result {
        eprintln!("procscape-collector: {what}: {e}");
    }
}

/// Runs the collector: advance `state` every `interval` and serve viewers. Returns only if
/// the accept thread cannot start or exits.
///
/// # Errors
/// Fails if the accept thread cannot be started or the hello frame cannot be encoded.
pub fn run(
    bound: Bound,
    interval: Duration,
    state: State,
    conceal: bool,
    verbose: bool,
) -> io::Result<()> {
    let (events_tx, events) = mpsc::channel();
    {
        let events_tx = events_tx.clone();
        thread::Builder::new()
            .name("accept".into())
            .spawn(move || accept_loop(&bound, &events_tx))?;
    }
    let mut scratch = Vec::new();
    let hello = encode(
        &ServerFrame::Hello {
            version: PROTOCOL_VERSION,
            collector_pid: std::process::id(),
            raw_addresses: !conceal,
        },
        &mut scratch,
    )?;
    let mut server = Server {
        state,
        viewers: HashMap::new(),
        next_id: 0,
        scratch,
        hello,
        snapshot: None,
        events_tx,
        verbose,
    };

    server.state.tick();
    let mut next_tick = Instant::now() + interval;
    let mut resyncs = HashSet::new();
    loop {
        // The tick comes first once due, so a chatty viewer cannot postpone it.
        if Instant::now() >= next_tick {
            log_error("tick", server.tick());
            next_tick += interval;
            if next_tick < Instant::now() {
                next_tick = Instant::now() + interval;
            }
        }
        match events.recv_timeout(next_tick.saturating_duration_since(Instant::now())) {
            Ok(Event::Connected(stream)) => log_error("connect", server.connect(stream)),
            Ok(Event::Request(id)) => {
                if server.take_requests(id) {
                    resyncs.insert(id);
                }
            }
            Ok(Event::Gone(id)) => {
                server.viewers.remove(&id);
                if server.verbose {
                    eprintln!("viewer {id} disconnected");
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
        // Resyncs requested since the last pass share one encoded snapshot.
        if !resyncs.is_empty() {
            match server.snapshot() {
                Ok(frame) => {
                    for id in resyncs.drain() {
                        server.send(id, &frame);
                    }
                }
                Err(e) => {
                    resyncs.clear();
                    eprintln!("procscape-collector: snapshot: {e}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use procscape_protocol::framing::{MAX_FRAME, read_frame, write_frame};

    fn next(stream: &mut UnixStream, buf: &mut Vec<u8>) -> ServerFrame {
        read_frame(stream, buf, MAX_FRAME).unwrap()
    }

    /// Starts a collector on a private socket ticking every 200 ms. It scans relations on
    /// its first tick only: these tests time the serving loop, not the scan.
    fn start(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("procscape-server-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("collector.sock");
        let bound = local_socket::bind(&path).unwrap();
        thread::spawn(move || {
            run(
                bound,
                Duration::from_millis(200),
                State::new(2, false).scan_every(u32::MAX),
                false,
                false,
            )
        });
        (dir, path)
    }

    #[test]
    fn should_keep_ticking_while_a_viewer_floods_requests() {
        let (dir, path) = start("flood");
        let mut stream = local_socket::connect(&path).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut flood = stream.try_clone().unwrap();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flooding = Arc::clone(&stop);
        thread::spawn(move || {
            let mut buf = Vec::new();
            while !flooding.load(std::sync::atomic::Ordering::Relaxed) {
                if write_frame(&mut flood, &ClientFrame::Focus(None), &mut buf).is_err() {
                    return;
                }
            }
        });
        let mut buf = Vec::new();
        let started = Instant::now();
        let mut deltas = 0;
        while started.elapsed() < Duration::from_secs(2) {
            if matches!(next(&mut stream, &mut buf), ServerFrame::Delta(_)) {
                deltas += 1;
            }
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(
            deltas >= 6,
            "only {deltas} deltas in 2 s at a 200 ms interval"
        );
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn should_disconnect_a_viewer_that_stops_reading() {
        let (dir, path) = start("stall");
        let mut stream = local_socket::connect(&path).unwrap();
        // Read nothing while the queue fills, then drain: the stream must end.
        thread::sleep(Duration::from_secs(4));
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut sink = Vec::new();
        let drained = std::io::Read::read_to_end(&mut stream, &mut sink);
        assert!(drained.is_ok(), "expected end of stream, got {drained:?}");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn should_greet_snapshot_stream_deltas_and_resync() {
        let (dir, path) = start("protocol");
        let mut stream = local_socket::connect(&path).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut buf = Vec::new();

        let ServerFrame::Hello { version, .. } = next(&mut stream, &mut buf) else {
            panic!("first frame must be Hello");
        };
        assert_eq!(version, PROTOCOL_VERSION);
        let ServerFrame::Snapshot(snapshot) = next(&mut stream, &mut buf) else {
            panic!("second frame must be a snapshot");
        };
        assert!(
            snapshot
                .processes
                .iter()
                .any(|p| p.info.id.pid == std::process::id())
        );

        // Deltas chain from the snapshot's sequence.
        let mut seq = snapshot.seq;
        for _ in 0..2 {
            let ServerFrame::Delta(delta) = next(&mut stream, &mut buf) else {
                panic!("expected a delta");
            };
            assert_eq!(delta.base, seq);
            seq = delta.seq;
        }

        write_frame(&mut stream, &ClientFrame::Resync, &mut Vec::new()).unwrap();
        let resync = loop {
            match next(&mut stream, &mut buf) {
                ServerFrame::Snapshot(s) => break s,
                ServerFrame::Delta(d) => seq = d.seq,
                other => panic!("unexpected {other:?}"),
            }
        };
        assert_eq!(resync.seq, seq, "a resync snapshot is the current state");
        std::fs::remove_dir_all(dir).ok();
    }
}

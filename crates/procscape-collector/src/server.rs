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

    /// How long any one test may wait on the collector before it fails, so a loaded host
    /// slows these tests down without ever hanging them.
    const DEADLINE: Duration = Duration::from_mins(2);

    /// The collector's private directory, removed however the test ends.
    struct Dir(std::path::PathBuf);

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The next frame, failing once `deadline` passes.
    fn next(stream: &mut UnixStream, buf: &mut Vec<u8>, deadline: Instant) -> ServerFrame {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "the collector sent nothing before the deadline"
        );
        stream.set_read_timeout(Some(left)).unwrap();
        read_frame(stream, buf, MAX_FRAME).expect("a frame before the deadline")
    }

    /// Starts a collector on a private socket ticking every 200 ms. It scans relations on
    /// its first tick only: these tests exercise the serving loop, not the scan.
    fn start(name: &str) -> (Dir, std::path::PathBuf) {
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
        (Dir(dir), path)
    }

    /// Reads `stream` until it has seen deltas up to sequence `seq`, following any
    /// snapshot the collector sends (one follows a compaction of its path table).
    fn wait_for_seq(stream: &mut UnixStream, buf: &mut Vec<u8>, seq: u64, deadline: Instant) {
        loop {
            match next(stream, buf, deadline) {
                ServerFrame::Delta(d) if d.seq >= seq => return,
                ServerFrame::Snapshot(s) if s.seq >= seq => return,
                _ => {}
            }
        }
    }

    /// The sequence of the snapshot a new viewer starts from.
    fn connect_at(
        path: &std::path::Path,
        buf: &mut Vec<u8>,
        deadline: Instant,
    ) -> (UnixStream, u64) {
        let mut stream = local_socket::connect(path).unwrap();
        assert!(matches!(
            next(&mut stream, buf, deadline),
            ServerFrame::Hello { .. }
        ));
        let ServerFrame::Snapshot(snapshot) = next(&mut stream, buf, deadline) else {
            panic!("a snapshot follows hello");
        };
        (stream, snapshot.seq)
    }

    #[test]
    fn should_keep_ticking_while_a_viewer_floods_requests() {
        let deadline = Instant::now() + DEADLINE;
        let (_dir, path) = start("flood");
        let mut buf = Vec::new();
        let (mut stream, mut seq) = connect_at(&path, &mut buf, deadline);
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
        // Every tick the collector makes while the flood runs reaches this viewer as the
        // next delta: the flood postpones none of them, however slow the host.
        let mut deltas = 0;
        while deltas < 6 {
            match next(&mut stream, &mut buf, deadline) {
                ServerFrame::Delta(d) => {
                    assert_eq!(d.base, seq, "a tick was skipped or a delta lost");
                    (seq, deltas) = (d.seq, deltas + 1);
                }
                ServerFrame::Snapshot(s) => seq = s.seq,
                other => panic!("unexpected {other:?}"),
            }
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    #[test]
    fn should_disconnect_a_viewer_that_stops_reading() {
        let deadline = Instant::now() + DEADLINE;
        let (_dir, path) = start("stall");
        let mut buf = Vec::new();
        // This viewer reads nothing. A snapshot of the whole system fills the socket's
        // buffers, so its writer blocks and its queue fills one frame a tick.
        let mut stalled = local_socket::connect(&path).unwrap();
        // A second viewer counts the collector's ticks: once more have passed than the
        // queue holds, the stalled viewer has been evicted, however long that took.
        let (mut observer, seq) = connect_at(&path, &mut buf, deadline);
        wait_for_seq(&mut observer, &mut buf, seq + QUEUE as u64 + 2, deadline);
        // Drain: the stream must end.
        let mut chunk = vec![0; 1 << 16];
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "the stalled viewer was never disconnected");
            stalled.set_read_timeout(Some(left)).unwrap();
            match std::io::Read::read(&mut stalled, &mut chunk) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) => panic!("expected end of stream, got {e}"),
            }
        }
    }

    #[test]
    fn should_greet_snapshot_stream_deltas_and_resync() {
        let deadline = Instant::now() + DEADLINE;
        let (_dir, path) = start("protocol");
        let mut stream = local_socket::connect(&path).unwrap();
        let mut buf = Vec::new();

        let ServerFrame::Hello { version, .. } = next(&mut stream, &mut buf, deadline) else {
            panic!("first frame must be Hello");
        };
        assert_eq!(version, PROTOCOL_VERSION);
        let ServerFrame::Snapshot(snapshot) = next(&mut stream, &mut buf, deadline) else {
            panic!("second frame must be a snapshot");
        };
        assert!(
            snapshot
                .processes
                .iter()
                .any(|p| p.info.id.pid == std::process::id())
        );

        // Deltas chain from the snapshot's sequence; a snapshot the collector sends after
        // compacting its path table restarts the chain.
        let mut seq = snapshot.seq;
        let mut deltas = 0;
        while deltas < 2 {
            match next(&mut stream, &mut buf, deadline) {
                ServerFrame::Delta(delta) => {
                    assert_eq!(delta.base, seq);
                    (seq, deltas) = (delta.seq, deltas + 1);
                }
                ServerFrame::Snapshot(s) => seq = s.seq,
                other => panic!("unexpected {other:?}"),
            }
        }

        write_frame(&mut stream, &ClientFrame::Resync, &mut Vec::new()).unwrap();
        let resync = loop {
            match next(&mut stream, &mut buf, deadline) {
                ServerFrame::Snapshot(s) => break s,
                ServerFrame::Delta(d) => seq = d.seq,
                other => panic!("unexpected {other:?}"),
            }
        };
        assert_eq!(resync.seq, seq, "a resync snapshot is the current state");
    }
}

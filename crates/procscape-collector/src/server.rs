//! Serves viewers over the user-private socket (SPEC §2, §3.3).
//!
//! One thread owns the [`State`]. Each tick's delta is encoded once and shared by every
//! connected viewer. A viewer gets `Hello` and a snapshot on connect and a fresh snapshot
//! when it asks to resync. A viewer that falls a whole queue behind is disconnected; it
//! reconnects and starts again from a snapshot.
//!
//! Who is served follows the run's privilege (ADR-402, [`Peers`]). An unprivileged run serves
//! any process of its user that connects. A privileged run serves only its restricted peer:
//! the viewer it started over a socket pair, after which the collector returns once that
//! viewer is gone; or, started without one, the one connection that presents the code the
//! operator asked for ([`crate::gate`]). Until then a connection receives `Hello` and nothing
//! of the view.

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
    ClientFrame, PROTOCOL_VERSION, PeerRule, Refusal, ServerFrame,
    framing::{self, MAX_CLIENT_FRAME},
    local_socket::{self, Bound},
};

use crate::{
    gate::{Gate, Hold, Verdict},
    state::State,
};

/// Who the collector serves (ADR-402).
pub enum Peers {
    /// Unprivileged: any process of this user that connects to the socket.
    Open(Bound),
    /// Privileged: the viewer this collector started, at the other end of a socket pair.
    Launched(UnixStream),
    /// Privileged, started without `--viewer`: one connection of user `uid`, admitted by
    /// the code the operator asked for.
    Code {
        /// The socket.
        bound: Bound,
        /// The only user whose connections are held.
        uid: u32,
        /// The admission state the operator's terminal issues codes into.
        gate: Arc<Mutex<Gate>>,
    },
}

impl Peers {
    fn rule(&self) -> PeerRule {
        match self {
            Self::Open(_) => PeerRule::Open,
            Self::Launched(_) => PeerRule::Launched,
            Self::Code { .. } => PeerRule::CodeRequired,
        }
    }
}

/// Frames queued per viewer before it counts as too slow.
const QUEUE: usize = 8;
/// Most viewers served at once.
const MAX_VIEWERS: usize = 8;
/// A write that blocks this long means the viewer stopped reading.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

type Frame = Arc<[u8]>;

enum Event {
    /// A connection to greet with `Hello` and serve.
    Connected(UnixStream),
    /// A connection the gate admitted: it has had `Hello` and its `Admitted` answer.
    Admitted(UnixStream),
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
    /// The gate that admitted this viewer, told when it goes so another may be admitted.
    gate: Option<Arc<Mutex<Gate>>>,
}

impl Drop for Viewer {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
        if let Some(gate) = &self.gate
            && let Ok(mut gate) = gate.lock()
        {
            gate.viewer_gone();
        }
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

/// Accepts connections of user `uid` to a privileged collector's socket and holds each at
/// the gate on its own thread, until it is admitted or closed. A connection past the gate's
/// unadmitted slots is closed at once.
fn gated_accept_loop(
    bound: &Bound,
    uid: u32,
    gate: &Arc<Mutex<Gate>>,
    hello: &Frame,
    events: &Sender<Event>,
) {
    for stream in bound.listener.incoming() {
        let Ok(stream) = stream else {
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        if !local_socket::peer_is_user(&stream, uid) {
            continue;
        }
        let Ok(place) = gate.lock().map(|mut g| g.hold()) else {
            return;
        };
        if place == Hold::Full {
            continue;
        }
        let (shared, hello, events) = (Arc::clone(gate), Arc::clone(hello), events.clone());
        let spawned = thread::Builder::new()
            .name("gate".into())
            .spawn(move || admit(stream, place, &shared, &hello, &events));
        if spawned.is_err()
            && let Ok(mut g) = gate.lock()
        {
            g.release();
        }
    }
}

/// Holds one connection at the gate: sends `Hello`, then reads codes until one admits it,
/// a refusal ends it, or its time runs out. An admitted connection goes to the state thread;
/// any other is shut down and its place given back.
fn admit(
    stream: UnixStream,
    hold: Hold,
    gate: &Mutex<Gate>,
    hello: &Frame,
    events: &Sender<Event>,
) {
    if let Ok(true) = gate_loop(&stream, hold, gate, hello) {
        let _ = events.send(Event::Admitted(stream));
        return;
    }
    if let Ok(mut g) = gate.lock() {
        g.release();
    }
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

/// Whether the connection presented a code that admitted it.
fn gate_loop(
    stream: &UnixStream,
    hold: Hold,
    gate: &Mutex<Gate>,
    hello: &Frame,
) -> io::Result<bool> {
    let answer = |ok: bool, attempts_left: u8, refusal| {
        let mut buf = Vec::new();
        framing::write_frame(
            &mut &*stream,
            &ServerFrame::Admitted {
                ok,
                attempts_left,
                refusal,
            },
            &mut buf,
        )
    };
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    (&*stream).write_all(hello)?;
    if hold == Hold::Busy {
        answer(false, 0, Some(Refusal::Busy))?;
        return Ok(false);
    }
    let limits = gate
        .lock()
        .map_err(|_| io::Error::other("gate poisoned"))?
        .limits();
    let deadline = Instant::now() + limits.pre_code;
    let mut left = limits.per_connection;
    let mut buf = Vec::new();
    loop {
        let wait = deadline.saturating_duration_since(Instant::now());
        if wait.is_zero() {
            return Ok(false);
        }
        stream.set_read_timeout(Some(wait))?;
        // Unbuffered, so nothing the viewer sends after its code is taken from the reader
        // that serves it once admitted.
        let ClientFrame::Code(code) =
            framing::read_frame(&mut &*stream, &mut buf, MAX_CLIENT_FRAME)?
        else {
            return Ok(false);
        };
        let verdict = gate
            .lock()
            .map_err(|_| io::Error::other("gate poisoned"))?
            .present(code, Instant::now());
        match verdict {
            Verdict::Admitted => {
                stream.set_read_timeout(None)?;
                answer(true, left, None)?;
                return Ok(true);
            }
            Verdict::Refused(Refusal::Wrong) => {
                left = left.saturating_sub(1);
                answer(false, left, Some(Refusal::Wrong))?;
                if left == 0 {
                    return Ok(false);
                }
            }
            Verdict::Refused(refusal) => {
                answer(false, 0, Some(refusal))?;
                return Ok(false);
            }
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
            // Already admitted, or never asked to be: nothing to do.
            ClientFrame::Code(_) => {}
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
    /// The gate of a privileged collector started without `--viewer`.
    gate: Option<Arc<Mutex<Gate>>>,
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

    /// Serves a new viewer: `Hello` unless the gate already sent it, then a snapshot.
    fn connect(&mut self, stream: UnixStream, greeted: bool) -> io::Result<()> {
        if self.viewers.len() >= MAX_VIEWERS {
            return Ok(());
        }
        let id = self.next_id;
        self.next_id += 1;
        let (queue, rx) = mpsc::sync_channel(QUEUE);
        if !greeted {
            let _ = queue.try_send(Arc::clone(&self.hello));
        }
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
                gate: if greeted { self.gate.clone() } else { None },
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

/// Runs the collector: advance `state` every `interval` and serve `peers`. Returns once the
/// launched viewer is gone, or if the accept thread cannot start or exits.
///
/// # Errors
/// Fails if the accept thread cannot be started or the hello frame cannot be encoded.
pub fn run(
    peers: Peers,
    interval: Duration,
    state: State,
    conceal: bool,
    verbose: bool,
) -> io::Result<()> {
    let (events_tx, events) = mpsc::channel();
    let mut scratch = Vec::new();
    let hello = encode(
        &ServerFrame::Hello {
            version: PROTOCOL_VERSION,
            collector_pid: std::process::id(),
            raw_addresses: !conceal,
            peer: peers.rule(),
        },
        &mut scratch,
    )?;
    let launched = matches!(peers, Peers::Launched(_));
    let mut admitting = None;
    match peers {
        Peers::Open(bound) => {
            let events_tx = events_tx.clone();
            thread::Builder::new()
                .name("accept".into())
                .spawn(move || accept_loop(&bound, &events_tx))?;
        }
        Peers::Code { bound, uid, gate } => {
            admitting = Some(Arc::clone(&gate));
            let (events_tx, hello) = (events_tx.clone(), Arc::clone(&hello));
            thread::Builder::new()
                .name("accept".into())
                .spawn(move || gated_accept_loop(&bound, uid, &gate, &hello, &events_tx))?;
        }
        Peers::Launched(stream) => events_tx
            .send(Event::Connected(stream))
            .map_err(|_| io::Error::other("event channel closed"))?,
    }
    let mut server = Server {
        state,
        viewers: HashMap::new(),
        next_id: 0,
        scratch,
        hello,
        snapshot: None,
        events_tx,
        verbose,
        gate: admitting,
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
            Ok(Event::Connected(stream)) => log_error("connect", server.connect(stream, false)),
            Ok(Event::Admitted(stream)) => {
                if server.verbose {
                    eprintln!("a viewer presented the code and is admitted");
                }
                log_error("connect", server.connect(stream, true));
            }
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
        // The launched viewer cannot come back: once it is gone, so is the collector.
        if launched && server.viewers.is_empty() {
            return Ok(());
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
    use procscape_protocol::{
        Refusal,
        framing::{MAX_FRAME, read_frame, write_frame},
    };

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
                Peers::Open(bound),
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

    /// A privileged collector started without `--viewer`, admitting this test's user by
    /// code, with `limits` (ADR-402 decision 3 (b)).
    fn start_code(
        name: &str,
        limits: crate::gate::Limits,
    ) -> (Dir, std::path::PathBuf, Arc<Mutex<Gate>>) {
        let dir =
            std::env::temp_dir().join(format!("procscape-server-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("collector.sock");
        let bound = local_socket::bind(&path).unwrap();
        let gate = Arc::new(Mutex::new(Gate::new(limits)));
        let peers = Peers::Code {
            bound,
            uid: rustix::process::getuid().as_raw(),
            gate: Arc::clone(&gate),
        };
        thread::spawn(move || {
            run(
                peers,
                Duration::from_millis(200),
                State::new(2, false).scan_every(u32::MAX),
                false,
                false,
            )
        });
        (Dir(dir), path, gate)
    }

    /// The next frame within `wait`; `None` when none arrives or the stream ends.
    fn within(stream: &mut UnixStream, buf: &mut Vec<u8>, wait: Duration) -> Option<ServerFrame> {
        stream.set_read_timeout(Some(wait)).unwrap();
        read_frame(stream, buf, MAX_FRAME).ok()
    }

    /// Connects and reads the `Hello` of a code-admitted socket.
    fn connect_unadmitted(path: &std::path::Path, buf: &mut Vec<u8>) -> UnixStream {
        let mut stream = local_socket::connect(path).unwrap();
        let hello = within(&mut stream, buf, DEADLINE);
        assert!(
            matches!(
                hello,
                Some(ServerFrame::Hello {
                    peer: PeerRule::CodeRequired,
                    ..
                })
            ),
            "a privileged collector's socket says a code is required, got {hello:?}"
        );
        stream
    }

    fn present(stream: &mut UnixStream, code: [u8; procscape_protocol::CODE_LEN]) {
        write_frame(stream, &ClientFrame::Code(code), &mut Vec::new()).unwrap();
    }

    /// GH #81's done-when: a second program of the user is refused on a privileged run.
    /// Without a code, no connection gets anything past `Hello`; once one viewer is
    /// admitted, every other connection is refused, its code included.
    #[test]
    fn peer_should_refuse_a_second_same_uid_client_on_a_privileged_run() {
        let (_dir, path, gate) = start_code("second", crate::gate::Limits::RECORD);
        let mut buf = Vec::new();
        let mut viewer = connect_unadmitted(&path, &mut buf);
        let mut other = connect_unadmitted(&path, &mut buf);
        for stream in [&mut viewer, &mut other] {
            let frame = within(stream, &mut buf, Duration::from_secs(1));
            assert!(
                !matches!(
                    frame,
                    Some(ServerFrame::Snapshot(_) | ServerFrame::Delta(_))
                ),
                "a privileged collector served its view to a same-uid client that gave no code"
            );
        }

        let code = gate.lock().unwrap().issue(Instant::now()).unwrap();
        present(&mut viewer, code);
        assert!(matches!(
            within(&mut viewer, &mut buf, DEADLINE),
            Some(ServerFrame::Admitted {
                ok: true,
                refusal: None,
                ..
            })
        ));
        assert!(matches!(
            within(&mut viewer, &mut buf, DEADLINE),
            Some(ServerFrame::Snapshot(_))
        ));

        // The waiting program presents the same code: refused, another viewer is admitted.
        present(&mut other, code);
        assert!(matches!(
            within(&mut other, &mut buf, DEADLINE),
            Some(ServerFrame::Admitted {
                ok: false,
                refusal: Some(Refusal::Busy),
                ..
            })
        ));
        assert!(
            within(&mut other, &mut buf, DEADLINE).is_none(),
            "and closed"
        );

        // A program connecting now is told so at once, and gets nothing else.
        let mut third = connect_unadmitted(&path, &mut buf);
        assert!(matches!(
            within(&mut third, &mut buf, DEADLINE),
            Some(ServerFrame::Admitted {
                ok: false,
                refusal: Some(Refusal::Busy),
                ..
            })
        ));
        assert!(within(&mut third, &mut buf, DEADLINE).is_none());

        // The admitted viewer is served as usual.
        assert!(matches!(
            within(&mut viewer, &mut buf, DEADLINE),
            Some(ServerFrame::Delta(_) | ServerFrame::Snapshot(_))
        ));
    }

    #[test]
    fn peer_should_close_after_three_wrong_codes() {
        let (_dir, path, gate) = start_code("wrong", crate::gate::Limits::RECORD);
        let mut buf = Vec::new();
        let mut stream = connect_unadmitted(&path, &mut buf);
        let code = gate.lock().unwrap().issue(Instant::now()).unwrap();
        let mut wrong = code;
        wrong[0] = if code[0] == b'0' { b'1' } else { b'0' };
        for left in [2, 1, 0] {
            present(&mut stream, wrong);
            assert_eq!(
                within(&mut stream, &mut buf, DEADLINE),
                Some(ServerFrame::Admitted {
                    ok: false,
                    attempts_left: left,
                    refusal: Some(Refusal::Wrong),
                })
            );
        }
        assert!(within(&mut stream, &mut buf, DEADLINE).is_none(), "closed");
        // The good code still admits a fresh connection: three wrong ones do not spend it.
        let mut next = connect_unadmitted(&path, &mut buf);
        present(&mut next, code);
        assert!(matches!(
            within(&mut next, &mut buf, DEADLINE),
            Some(ServerFrame::Admitted { ok: true, .. })
        ));
    }

    #[test]
    fn peer_should_close_an_unadmitted_connection_after_its_timeout() {
        let limits = crate::gate::Limits {
            pre_code: Duration::from_millis(300),
            ..crate::gate::Limits::RECORD
        };
        let (_dir, path, _gate) = start_code("timeout", limits);
        let mut buf = Vec::new();
        let mut stream = connect_unadmitted(&path, &mut buf);
        let started = Instant::now();
        assert!(within(&mut stream, &mut buf, DEADLINE).is_none());
        assert!(
            started.elapsed() < DEADLINE,
            "closed by the collector, not by this test's wait"
        );
    }

    #[test]
    fn peer_should_close_connections_past_two_unadmitted_at_once() {
        let (_dir, path, gate) = start_code("overflow", crate::gate::Limits::RECORD);
        let mut buf = Vec::new();
        let first = connect_unadmitted(&path, &mut buf);
        let _second = connect_unadmitted(&path, &mut buf);
        let mut third = local_socket::connect(&path).unwrap();
        assert!(
            within(&mut third, &mut buf, DEADLINE).is_none(),
            "the third unadmitted connection is closed without a Hello"
        );
        // Once a slot frees, a connection is held again.
        drop(first);
        let deadline = Instant::now() + DEADLINE;
        let code = gate.lock().unwrap().issue(Instant::now()).unwrap();
        loop {
            assert!(Instant::now() < deadline, "no slot freed");
            let mut stream = local_socket::connect(&path).unwrap();
            if let Some(ServerFrame::Hello { .. }) = within(&mut stream, &mut buf, DEADLINE) {
                present(&mut stream, code);
                assert!(matches!(
                    within(&mut stream, &mut buf, DEADLINE),
                    Some(ServerFrame::Admitted { ok: true, .. })
                ));
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn peer_should_serve_the_launched_viewer_and_return_when_it_closes() {
        let deadline = Instant::now() + DEADLINE;
        let (ours, theirs) = UnixStream::pair().unwrap();
        let served = thread::spawn(move || {
            run(
                Peers::Launched(ours),
                Duration::from_millis(200),
                State::new(2, false).scan_every(u32::MAX),
                false,
                false,
            )
        });
        let mut viewer = theirs;
        let mut buf = Vec::new();
        assert!(matches!(
            next(&mut viewer, &mut buf, deadline),
            ServerFrame::Hello {
                peer: PeerRule::Launched,
                ..
            }
        ));
        assert!(matches!(
            next(&mut viewer, &mut buf, deadline),
            ServerFrame::Snapshot(_)
        ));
        drop(viewer);
        served.join().unwrap().unwrap();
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

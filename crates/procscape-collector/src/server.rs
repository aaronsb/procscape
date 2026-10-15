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
//! of the view. The launched viewer gets nothing past `Hello` either until it says it is
//! ready ([`ClientFrame::Ready`]), which it does only once it is non-dumpable and untraced.

use std::{
    collections::{HashMap, HashSet},
    io::{self, BufReader, Read, Write},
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

/// A viewer's requests, merged so a flood costs one queued event, never memory. Each flag is
/// one kind of request, set until taken.
#[allow(clippy::struct_excessive_bools)]
#[derive(Default)]
struct Pending {
    signalled: bool,
    resync: bool,
    /// The launched viewer said it is ready for the view.
    ready: bool,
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
    /// Whether the view may go to it: false for the launched viewer until it says it is
    /// ready, so nothing of the view reaches it while it may still be traced.
    ready: bool,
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

/// Reads from a connection with every read bounded by one deadline, so a connection that
/// trickles its frame byte by byte cannot outlast it.
struct Until<'a> {
    stream: &'a UnixStream,
    deadline: Instant,
}

impl Read for Until<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        (&*self.stream).read(buf)
    }
}

/// Whether the connection presented a code that admitted it, within the gate's time for a
/// connection, counted from its accept.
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
    let mut until = Until {
        stream,
        deadline: Instant::now() + limits.pre_code,
    };
    let mut left = limits.per_connection;
    let mut buf = Vec::new();
    loop {
        // Unbuffered, so nothing the viewer sends after its code is taken from the reader
        // that serves it once admitted.
        let ClientFrame::Code(code) = framing::read_frame(&mut until, &mut buf, MAX_CLIENT_FRAME)?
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
            ClientFrame::Ready => p.ready = true,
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
    /// Whether the one viewer is the launched one, which must say it is ready.
    launched: bool,
}

/// What a viewer's merged requests ask for.
struct Taken {
    resync: bool,
    /// The launched viewer became ready just now.
    ready: bool,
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

    /// Serves a new viewer: `Hello` unless the gate already sent it, then a snapshot, which
    /// the launched viewer gets only once it says it is ready. Returns whether it is served.
    fn connect(&mut self, stream: UnixStream, greeted: bool) -> io::Result<bool> {
        if self.viewers.len() >= MAX_VIEWERS {
            return Ok(false);
        }
        let id = self.next_id;
        self.next_id += 1;
        let (queue, rx) = mpsc::sync_channel(QUEUE);
        if !greeted {
            let _ = queue.try_send(Arc::clone(&self.hello));
        }
        let ready = !self.launched;
        if ready {
            let _ = queue.try_send(self.snapshot()?);
        }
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
                ready,
            },
        );
        if self.verbose {
            eprintln!("viewer {id} connected at seq {}", self.state.seq());
        }
        Ok(true)
    }

    /// Sends a frame of the view to a viewer that may have it.
    fn send(&mut self, id: u64, frame: &Frame) {
        if let Some(v) = self.viewers.get(&id)
            && v.ready
            && v.queue.try_send(Arc::clone(frame)).is_err()
        {
            self.viewers.remove(&id);
        }
    }

    /// Takes a viewer's merged requests.
    fn take_requests(&mut self, id: u64) -> Taken {
        let none = Taken {
            resync: false,
            ready: false,
        };
        let Some(viewer) = self.viewers.get_mut(&id) else {
            return none;
        };
        let Ok(mut p) = viewer.pending.lock() else {
            return none;
        };
        let taken = std::mem::take(&mut *p);
        drop(p);
        let became_ready = taken.ready && !viewer.ready;
        viewer.ready |= taken.ready;
        // The focus tier arrives with milestone 7; until then a change of focus is noted only.
        if taken.focus_requested && taken.focus != viewer.focus {
            let target = taken.focus;
            viewer.focus = target;
            if self.verbose {
                eprintln!("viewer {id} focus {target:?} (focus tier not built yet)");
            }
        }
        Taken {
            resync: taken.resync,
            ready: became_ready,
        }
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
        self.viewers.retain(|_, v| {
            !v.ready
                || match v.queue.try_send(Arc::clone(&frame)) {
                    Ok(()) => true,
                    Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => false,
                }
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

/// Serves a connection the gate admitted. One admitted but never served frees the gate, or
/// no other viewer could ever be admitted.
fn serve_admitted(server: &mut Server, stream: UnixStream) {
    if server.verbose {
        eprintln!("a viewer presented the code and is admitted");
    }
    let outcome = server.connect(stream, true);
    if !matches!(outcome, Ok(true))
        && let Some(gate) = &server.gate
        && let Ok(mut gate) = gate.lock()
    {
        gate.viewer_gone();
    }
    log_error("connect", outcome.map(drop));
}

/// Logs a failure that should not stop the collector.
fn log_error(what: &str, result: io::Result<()>) {
    if let Err(e) = result {
        eprintln!("procscape-collector: {what}: {e}");
    }
}

/// Runs the collector: advance `state` every `interval` and serve `peers`, telling each
/// whether the run is `privileged`. Returns once the launched viewer is gone, or if the
/// accept thread cannot start or exits.
///
/// # Errors
/// Fails if the accept thread cannot be started or the hello frame cannot be encoded.
pub fn run(
    peers: Peers,
    interval: Duration,
    state: State,
    (conceal, privileged): (bool, bool),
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
            privileged,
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
        launched,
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
            Ok(Event::Connected(stream)) => {
                log_error("connect", server.connect(stream, false).map(drop));
            }
            Ok(Event::Admitted(stream)) => serve_admitted(&mut server, stream),
            Ok(Event::Request(id)) => {
                let taken = server.take_requests(id);
                if taken.resync || taken.ready {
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
mod tests;

//! Tests of [`super`].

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
    let dir = std::env::temp_dir().join(format!("procscape-server-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("collector.sock");
    let bound = local_socket::bind(&path).unwrap();
    thread::spawn(move || {
        run(
            Peers::Open(bound),
            Duration::from_millis(200),
            State::new(2, false).scan_every(u32::MAX),
            (false, false),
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
fn connect_at(path: &std::path::Path, buf: &mut Vec<u8>, deadline: Instant) -> (UnixStream, u64) {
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
    let dir = std::env::temp_dir().join(format!("procscape-server-{name}-{}", std::process::id()));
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
            (false, true),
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
                privileged: true,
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
fn peer_should_close_a_connection_trickling_its_frame_at_its_deadline() {
    let limits = crate::gate::Limits {
        pre_code: Duration::from_millis(500),
        ..crate::gate::Limits::RECORD
    };
    let (_dir, path, _gate) = start_code("trickle", limits);
    let mut buf = Vec::new();
    let mut stream = connect_unadmitted(&path, &mut buf);
    let mut writer = stream.try_clone().unwrap();
    // A 1 KiB frame, one byte every 100 ms: each read would succeed well inside a
    // per-read timeout, so only a deadline for the whole connection ends it.
    thread::spawn(move || {
        let prefix = 1024u32.to_le_bytes();
        for byte in prefix.iter().chain(&[0u8; 1024]) {
            if std::io::Write::write_all(&mut writer, &[*byte]).is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    });
    let started = Instant::now();
    assert!(within(&mut stream, &mut buf, DEADLINE).is_none());
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "closed at the deadline, not after {:?}",
        started.elapsed()
    );
}

#[test]
fn peer_should_free_the_gate_when_an_admitted_viewer_is_not_served() {
    let gate = Arc::new(Mutex::new(Gate::new(crate::gate::Limits::RECORD)));
    let (tx, _rx) = mpsc::channel();
    let mut server = Server {
        state: State::new(1, false),
        viewers: HashMap::new(),
        next_id: 0,
        scratch: Vec::new(),
        hello: Arc::from(&b""[..]),
        snapshot: None,
        events_tx: tx,
        verbose: false,
        gate: Some(Arc::clone(&gate)),
        launched: false,
    };
    // Full: the admitted viewer cannot be served.
    for id in 0..MAX_VIEWERS as u64 {
        let (queue, _) = mpsc::sync_channel(1);
        let (stream, _) = UnixStream::pair().unwrap();
        server.viewers.insert(
            id,
            Viewer {
                queue,
                pending: Arc::default(),
                focus: None,
                stream,
                gate: None,
                ready: true,
            },
        );
    }
    let now = Instant::now();
    let code = gate.lock().unwrap().issue(now).unwrap();
    gate.lock().unwrap().hold();
    assert_eq!(
        gate.lock().unwrap().present(code, now),
        crate::gate::Verdict::Admitted
    );
    let (admitted, _) = UnixStream::pair().unwrap();
    serve_admitted(&mut server, admitted);
    assert_eq!(
        gate.lock().unwrap().hold(),
        Hold::Held,
        "the gate admits again"
    );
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
            (false, false),
            false,
        )
    });
    let mut viewer = theirs;
    let mut buf = Vec::new();
    assert!(matches!(
        next(&mut viewer, &mut buf, deadline),
        ServerFrame::Hello {
            peer: PeerRule::Launched,
            privileged: false,
            ..
        }
    ));
    // Nothing of the view, snapshot or delta, until the viewer says it is ready: several
    // ticks pass and nothing arrives.
    assert_eq!(within(&mut viewer, &mut buf, Duration::from_secs(1)), None);
    write_frame(&mut viewer, &ClientFrame::Ready, &mut Vec::new()).unwrap();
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

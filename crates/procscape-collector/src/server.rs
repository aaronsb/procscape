//! Serves viewers over the user-private socket (SPEC §2, §3.3).
//!
//! One thread owns the [`State`]. Each tick's delta is encoded once and shared by every
//! connected viewer. A viewer gets `Hello` and a snapshot on connect and a fresh snapshot
//! when it asks to resync. A viewer that falls a whole queue behind is disconnected; it
//! reconnects and starts again from a snapshot.

use std::{
    collections::HashMap,
    io::{self, BufReader, Write},
    os::unix::net::UnixStream,
    sync::{
        Arc,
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

type Frame = Arc<[u8]>;

enum Event {
    Connected(UnixStream),
    Request(u64, ClientFrame),
    Gone(u64),
}

struct Viewer {
    queue: SyncSender<Frame>,
}

fn encode(frame: &ServerFrame, scratch: &mut Vec<u8>) -> io::Result<Frame> {
    let mut out = Vec::new();
    framing::write_frame(&mut out, frame, scratch)?;
    Ok(out.into())
}

/// Accepts connections from this user and forwards them to the state thread.
fn accept_loop(bound: &Bound, events: &Sender<Event>) {
    for stream in bound.listener.incoming().flatten() {
        if local_socket::peer_is_current_user(&stream)
            && events.send(Event::Connected(stream)).is_err()
        {
            return;
        }
    }
}

/// Reads requests from one viewer until it disconnects.
fn read_loop(id: u64, stream: UnixStream, events: &Sender<Event>) {
    let mut reader = BufReader::new(stream);
    let mut buf = Vec::new();
    while let Ok(frame) = framing::read_frame(&mut reader, &mut buf, MAX_CLIENT_FRAME) {
        if events.send(Event::Request(id, frame)).is_err() {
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
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

/// Runs the collector: tick every `interval`, serve viewers, never return unless the
/// socket fails.
///
/// # Errors
/// Fails if the accept thread cannot be started.
pub fn run(bound: Bound, interval: Duration, threads: usize, verbose: bool) -> io::Result<()> {
    let (events_tx, events) = mpsc::channel();
    {
        let events_tx = events_tx.clone();
        thread::Builder::new()
            .name("accept".into())
            .spawn(move || accept_loop(&bound, &events_tx))?;
    }

    let mut state = State::new(threads);
    let mut viewers: HashMap<u64, Viewer> = HashMap::new();
    let mut next_id = 0;
    let mut scratch = Vec::new();
    let hello = encode(
        &ServerFrame::Hello {
            version: PROTOCOL_VERSION,
            collector_pid: std::process::id(),
        },
        &mut scratch,
    )?;

    state.tick();
    let mut next_tick = Instant::now() + interval;
    loop {
        match events.recv_timeout(next_tick.saturating_duration_since(Instant::now())) {
            Ok(Event::Connected(stream)) => {
                if viewers.len() >= MAX_VIEWERS {
                    continue;
                }
                let id = next_id;
                next_id += 1;
                let (queue, rx) = mpsc::sync_channel(QUEUE);
                let snapshot = encode(&ServerFrame::Snapshot(state.snapshot()), &mut scratch)?;
                let _ = queue.try_send(Arc::clone(&hello));
                let _ = queue.try_send(snapshot);
                let reader = stream.try_clone()?;
                let events_tx = events_tx.clone();
                thread::Builder::new()
                    .name(format!("viewer-{id}-read"))
                    .spawn(move || read_loop(id, reader, &events_tx))?;
                thread::Builder::new()
                    .name(format!("viewer-{id}-write"))
                    .spawn(move || write_loop(stream, &rx))?;
                viewers.insert(id, Viewer { queue });
                if verbose {
                    eprintln!("viewer {id} connected at seq {}", state.seq());
                }
            }
            Ok(Event::Request(id, ClientFrame::Resync)) => {
                let snapshot = encode(&ServerFrame::Snapshot(state.snapshot()), &mut scratch)?;
                if let Some(v) = viewers.get(&id)
                    && v.queue.try_send(snapshot).is_err()
                {
                    viewers.remove(&id);
                }
            }
            // The focus tier arrives with milestone 7; until then focus requests are noted only.
            Ok(Event::Request(id, ClientFrame::Focus(target))) => {
                if verbose {
                    eprintln!("viewer {id} focus {target:?} (focus tier not built yet)");
                }
            }
            Ok(Event::Gone(id)) => {
                viewers.remove(&id);
                if verbose {
                    eprintln!("viewer {id} disconnected");
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                let delta = state.tick();
                next_tick += interval;
                if next_tick < Instant::now() {
                    next_tick = Instant::now() + interval;
                }
                let frame = encode(&ServerFrame::Delta(delta), &mut scratch)?;
                viewers.retain(|_, v| match v.queue.try_send(Arc::clone(&frame)) {
                    Ok(()) => true,
                    Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) => false,
                });
                if verbose {
                    let r = state.report;
                    eprintln!(
                        "seq {} · {} processes · read {:.0} ms · apply {:.1} ms · {} maps parsed · delta {} B · {} viewers",
                        state.seq(),
                        r.processes,
                        r.read_ms,
                        r.apply_ms,
                        r.maps_parsed,
                        frame.len(),
                        viewers.len()
                    );
                }
            }
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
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

    #[test]
    fn should_greet_snapshot_stream_deltas_and_resync() {
        let dir =
            std::env::temp_dir().join(format!("procscape-server-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("collector.sock");
        let bound = local_socket::bind(&path).unwrap();
        thread::spawn(move || run(bound, Duration::from_millis(200), 2, false));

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

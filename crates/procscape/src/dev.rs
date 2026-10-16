//! Development control socket for scripted evaluation (cargo feature `dev`).
//!
//! The viewer listens on `$PROCSCAPE_DEV_SOCKET`, or `$XDG_RUNTIME_DIR/procscape/viewer-dev.sock`
//! when that is unset, through [`local_socket`]: a private `0700` directory, a `0600` socket under
//! an exclusive lock, and a uid check at both ends. There is no network listener.
//! Failing to set up the socket stops the viewer, so a script never drives some other viewer.
//!
//! Each request is one line of at most 4 KiB; each reply is one line of JSON.
//!
//! | Request | Reply |
//! |---|---|
//! | `ping` | `{"ok":true}` |
//! | `state` | pid, frame, fps, tower count, feed steps still queued (a pid selected while its tower is queued selects nothing: wait for `queued` to reach 0), entity count, collector link, camera orbit, selected pid, selected bus (its ends' pids, kind, tied point, whether it was chosen rather than met by a click on a shared stretch, and its panel's filter), the selected piece of firmware's name and each piece drawn with the centre of its top, the cores (CPUs drawn, core lines, the selected CPU), the last routing pass (relations given, routed, milliseconds, its latency from the change it answers, whether a pass is pending, passes run, passes skipped as unchanged, the longest main-thread frame routing took since the last `state`), what drawing terminals has cost (runs, obstacle bucketings, rows placed, stub meshes filled, end-pieces spawned, the last run's milliseconds), and the sky (the deck's height, endpoints drawn, and each cloud's key, squares and oldest square's centre) |
//! | `timings` or `timings reset` | the frame intervals since the viewer started or the last reset: frames, mean, median, 99th percentile and longest in milliseconds, how many took over 33 and over 100 ms, and the eight longest with their frame numbers; `reset` empties the record |
//! | `wait <frames>` | sent once that many more frames have run |
//! | `screenshot <absolute path>` | sent once the PNG is written; the path may contain spaces |
//! | `orbit <yaw> <pitch> <distance> [<x> <y> <z>]` | sets the camera; target optional |
//! | `fly <x> <y> <z> <yaw> <pitch>`, `fly on` or `fly off` | enters fly mode at that pose or from the current view (as `F` does), or returns to orbit; fly pitch is look elevation, negative looking down (the opposite sense to `orbit`'s) |
//! | `look <pid> [<distance>]` or `look storage [<distance>]` | points the camera at that process's tower, from 40 away by default, or at the middle of the storage stratum, from 80 |
//! | `select <pid> [listening\|unpaired\|unplaced\|beam]`, `select bus <pid> <pid> [unix\|pipe\|inet\|shared]`, `select disk <name>`, `select fs <mount point>`, `select firmware <system\|efi\|tpm\|microcode\|cardN\|nvmeN>`, `select core <cpu>`, `select endpoint <id>`, `select cloud <port\|ephemeral>` or `select none` | selects that process's tower, its terminal of that class or its beam, the bus between two processes tied at the middle of its route, the disk with that kernel or device-mapper name, the filesystem mounted there, that piece of firmware on bedrock, the core of that CPU, or an endpoint by its id in the table or a cloud by its key, opening its panel beside any other (ADR-309); or clears every selection; an error when no tower has that pid, no such terminal, beam, disk, filesystem, piece of firmware, core, endpoint or cloud is drawn or no such bus is routed |
//! | `click <x> <y>` | picks at that viewport point, in logical pixels, as a click there would, without a real click's egui and fly-mode checks |
//! | `sky [deck <height above the horizon>\|square <grid cells>]` | sets the sky deck's height above the horizon (above 0, at most 2,000) or a cloud square's side in floor-grid cells (1 to 8), laying the clouds out again at a new size, and replies with the scale in force; the defaults are ADR-304's 36 and one cell |
//! | `filter [<text>]` | narrows the bus panel's list to the buses whose text holds that text, ignoring case, or with none shows them all; a new bus selection clears it, so `wait` a frame after `select` or `click` first |
//! | `rearrange` | asks the collector link for a fresh layout |
//! | `trunks <n>` or `trunks off` | sets the bus trunk threshold, or turns trunks off |
//! | `bundling on` or `bundling off` | routes long buses along desire paths, or every bus in the fixed shape |
//! | `levels off`, `levels auto` or `levels on` | keeps buses on the tray plane humping where they cross, cruises them at flight levels only on busy floors (the default), or on every floor |
//! | `background on` or `background off` | routes off the main thread, or on it with the frame waiting, to compare frame times |
//! | `routes <absolute path>` | writes what routing is given (every tower's endpoint and every relation) as text, for measuring routing offline |
//! | `quit` | exits the viewer |
//!
//! A screenshot may be written anywhere this user can write; the socket admits only this user.
//!
//! A viewer serving a privileged collector never has the socket open (ADR-402 decision 3):
//! one started with `--collector-fd` never opens it, and one about to send a fallback code
//! closes it first through the link's [`crate::peer::DevGate`]. Closing stops the accept
//! thread, shuts down every connection already accepted, stops servicing queued requests
//! (a screenshot already asked for is not written), and removes the socket file; if any
//! step fails, the viewer does not link.

use std::{
    collections::HashMap,
    fmt::Write as _,
    io::{self, BufRead, BufReader, Read as _, Write as _},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use bevy::{
    diagnostic::{DiagnosticsStore, FrameCount, FrameTimeDiagnosticsPlugin},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use procscape_protocol::{
    ProcessId,
    local_socket::{self, Bound},
};

use crate::{
    ViewTarget,
    beams::DrawnBeams,
    buses::{self, BusStyle, Relations, RouteStats, RoutingJob, lines::BusLines},
    camera::{FLY_PITCH_LIMIT, FlyCamera, FlyRequest, OrbitCamera, apply_orbit},
    cores::{Cores, DrawnCores},
    firmware::{DrawnFirmware, Piece, SelectedFirmware},
    inspector::BusFilter,
    link::{Link, LinkCommand, LinkStatus},
    peer::{Closer, DevGate},
    routes::{self, Endpoint, Kind, Relation},
    select::{SelectRequest, Selected, SelectedBus, SelectedCore, SkyPick, bus_between},
    sky::{CloudKey, DrawnSky, SkyScale},
    storage::{DrawnStorage, SelectedStorage, StorageKey, StorageScene},
    terminals::{Class, DrawnTerminals, TerminalStats},
    towers::{Backlog, Tower},
};

/// Longest request line accepted, in bytes.
const MAX_LINE: usize = 4096;
/// Most connections served at once.
const MAX_CONNECTIONS: usize = 8;
/// An idle connection is closed after this long.
const IDLE_TIMEOUT: Duration = Duration::from_mins(5);
/// A request the viewer has not answered in this long gets an error reply.
const REPLY_TIMEOUT: Duration = Duration::from_mins(1);
/// How long closing waits for the accept thread to stop.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

/// Starts the control socket and services its requests once per frame.
pub struct DevControlPlugin;

impl Plugin for DevControlPlugin {
    fn build(&self, app: &mut App) {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        // The link's gate decides whether the socket may open, and holds it while it is; a
        // viewer without a link (none is built without one) gets a gate of its own.
        let gate = app.world().get_resource::<Link>().map_or_else(
            || Arc::new(DevGate::open()),
            |link| Arc::clone(&link.dev_gate),
        );
        let opened = gate.open_with(|| {
            let path = socket_path()?;
            let closer = serve(&path, tx, Arc::clone(&stop))?;
            info!("dev control socket at {}", path.display());
            Ok(closer)
        });
        // Held by the app, so the socket lives as long as it does; dropping the gate drops
        // the bound socket, which removes its file.
        app.insert_resource(HeldGate(gate));
        match opened {
            Ok(true) => {}
            Ok(false) => {
                stop.store(true, Ordering::SeqCst);
                info!("no dev control socket: this viewer serves a privileged collector");
            }
            Err(e) => {
                eprintln!("procscape: dev control socket unavailable: {e}");
                std::process::exit(2);
            }
        }
        app.insert_resource(Requests {
            queue: Mutex::new(rx),
            stop,
        })
        .init_resource::<PendingWaits>()
        .init_resource::<SkyScale>()
        .init_resource::<FrameTimes>()
        .add_systems(First, clock_frame)
        .add_systems(
            Update,
            (handle_requests, release_waits).chain().before(apply_orbit),
        );
    }
}

/// A request line and where its reply goes.
struct Request {
    line: String,
    reply: Sender<String>,
}

/// Requests from the socket's connections, and whether the socket was closed.
#[derive(Resource)]
struct Requests {
    queue: Mutex<Receiver<Request>>,
    /// Set when the socket is closed; nothing queued is answered after it.
    stop: Arc<AtomicBool>,
}

impl Requests {
    /// The requests to service now: none once the socket is closed, when anything still
    /// queued is dropped unanswered.
    fn take(&self) -> Vec<Request> {
        let Ok(queue) = self.queue.lock() else {
            return Vec::new();
        };
        let queued: Vec<Request> = queue.try_iter().collect();
        if self.stop.load(Ordering::SeqCst) {
            Vec::new()
        } else {
            queued
        }
    }
}

/// Each frame's interval since the one before it, by frame number, for `timings`: the time
/// from one frame's start to the next's, so whatever held the main thread is in it.
#[derive(Resource, Default)]
struct FrameTimes {
    last: Option<Instant>,
    intervals: Vec<(u32, f32)>,
}

impl FrameTimes {
    /// The reply to `timings`: the record, or with `reset`, empties it.
    fn answer(&mut self, args: &str) -> String {
        if args == "reset" {
            self.intervals.clear();
            return ok_reply();
        }
        self.json()
    }

    /// The record as one reply line.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn json(&self) -> String {
        let mut ms: Vec<f32> = self.intervals.iter().map(|&(_, ms)| ms).collect();
        ms.sort_by(f32::total_cmp);
        let at = |q: f32| {
            ms.get((ms.len().saturating_sub(1) as f32 * q).round() as usize)
                .copied()
                .unwrap_or(0.0)
        };
        let mean = ms.iter().sum::<f32>() / ms.len().max(1) as f32;
        let mut worst = self.intervals.clone();
        worst.sort_by(|a, b| b.1.total_cmp(&a.1));
        let worst: Vec<String> = worst
            .iter()
            .take(8)
            .map(|(frame, ms)| format!("[{frame},{ms:.1}]"))
            .collect();
        format!(
            r#"{{"ok":true,"frames":{},"mean":{mean:.2},"p50":{:.2},"p99":{:.2},"max":{:.1},"over33":{},"over100":{},"worst":[{}]}}"#,
            ms.len(),
            at(0.5),
            at(0.99),
            at(1.0),
            ms.iter().filter(|&&m| m > 33.0).count(),
            ms.iter().filter(|&&m| m > 100.0).count(),
            worst.join(","),
        )
    }
}

/// Records how long it has been since the last frame started.
fn clock_frame(mut times: ResMut<FrameTimes>, frame: Res<FrameCount>) {
    let now = Instant::now();
    if let Some(last) = times.last.replace(now) {
        times
            .intervals
            .push((frame.0, (now - last).as_secs_f32() * 1000.0));
    }
}

/// The gate the socket opened through, held for the app's life.
#[derive(Resource)]
struct HeldGate(#[allow(dead_code)] Arc<DevGate>);

/// Outstanding `wait` requests: start frame, frames to wait, reply.
#[derive(Resource, Default)]
struct PendingWaits(Vec<(u32, u32, Sender<String>)>);

fn socket_path() -> io::Result<PathBuf> {
    local_socket::default_path("PROCSCAPE_DEV_SOCKET", "viewer-dev.sock")
}

/// Connections accepted and not yet ended, kept so closing can shut each down.
type Accepted = Arc<Mutex<HashMap<u64, UnixStream>>>;

/// Binds the socket and starts the accept loop. Fails if another viewer holds the socket.
/// Returns what closes it all: see [`close`].
fn serve(path: &Path, tx: Sender<Request>, stop: Arc<AtomicBool>) -> io::Result<Closer> {
    let bound = local_socket::bind(path)?;
    let listener = bound.listener.try_clone()?;
    let live = Arc::new(AtomicUsize::new(0));
    let accepted: Accepted = Arc::default();
    let (accept_stop, accept_accepted) = (Arc::clone(&stop), Arc::clone(&accepted));
    let accept = thread::Builder::new()
        .name("dev-control".into())
        .spawn(move || {
            let mut next = 0u64;
            for stream in listener.incoming().flatten() {
                if accept_stop.load(Ordering::SeqCst) {
                    return;
                }
                if !local_socket::peer_is_current_user(&stream)
                    || live.load(Ordering::Acquire) >= MAX_CONNECTIONS
                {
                    continue;
                }
                let Ok(kept) = stream.try_clone() else {
                    continue;
                };
                let id = next;
                next += 1;
                if let Ok(mut all) = accept_accepted.lock() {
                    all.insert(id, kept);
                }
                live.fetch_add(1, Ordering::AcqRel);
                let tx = tx.clone();
                let conn_live = Arc::clone(&live);
                let (conn_stop, conn_accepted) =
                    (Arc::clone(&accept_stop), Arc::clone(&accept_accepted));
                let spawned = thread::Builder::new()
                    .name("dev-conn".into())
                    .spawn(move || {
                        connection(stream, &tx, &conn_stop);
                        if let Ok(mut all) = conn_accepted.lock() {
                            all.remove(&id);
                        }
                        conn_live.fetch_sub(1, Ordering::AcqRel);
                    });
                if spawned.is_err() {
                    live.fetch_sub(1, Ordering::AcqRel);
                    if let Ok(mut all) = accept_accepted.lock() {
                        all.remove(&id);
                    }
                }
            }
        })?;
    let path = path.to_path_buf();
    Ok(Box::new(move || {
        close(bound, &path, &stop, accept, &accepted)
    }))
}

/// Closes the dev socket entirely: marks it stopped, so no queued request is serviced and
/// no screenshot written; stops the accept thread, which drops its listener; shuts down
/// every connection already accepted; removes the socket file. Any step that fails is an
/// error, and the caller must not link to a privileged collector.
fn close(
    bound: Bound,
    path: &Path,
    stop: &AtomicBool,
    accept: thread::JoinHandle<()>,
    accepted: &Accepted,
) -> io::Result<()> {
    stop.store(true, Ordering::SeqCst);
    // Wakes the accept thread, which sees the stop and returns.
    let _ = UnixStream::connect(path);
    let deadline = Instant::now() + CLOSE_TIMEOUT;
    while !accept.is_finished() {
        if Instant::now() > deadline {
            return Err(io::Error::other(
                "the dev socket's accept thread did not stop",
            ));
        }
        thread::sleep(Duration::from_millis(5));
    }
    accept
        .join()
        .map_err(|_| io::Error::other("the dev socket's accept thread panicked"))?;
    let streams: Vec<UnixStream> = accepted
        .lock()
        .map_err(|_| io::Error::other("dev connections poisoned"))?
        .drain()
        .map(|(_, stream)| stream)
        .collect();
    for stream in streams {
        match stream.shutdown(std::net::Shutdown::Both) {
            Err(e) if e.kind() != io::ErrorKind::NotConnected => return Err(e),
            _ => {}
        }
    }
    drop(bound);
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(_) => Err(io::Error::other(format!(
            "{} is still present",
            path.display()
        ))),
    }
}

/// Serves one client: one request per line, one reply per line, in order, until the
/// socket is closed.
fn connection(stream: UnixStream, tx: &Sender<Request>, stop: &AtomicBool) {
    if stream.set_read_timeout(Some(IDLE_TIMEOUT)).is_err() {
        return;
    }
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = String::new();
        match reader
            .by_ref()
            .take(MAX_LINE as u64 + 1)
            .read_line(&mut line)
        {
            Ok(0) | Err(_) => return,
            Ok(n) if n > MAX_LINE => {
                let _ = writeln!(writer, "{}", error_reply("request line too long"));
                return;
            }
            Ok(_) => {}
        }
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        let request = Request {
            line: line.trim_end().to_owned(),
            reply: reply_tx,
        };
        if tx.send(request).is_err() {
            return;
        }
        let reply = reply_rx
            .recv_timeout(REPLY_TIMEOUT)
            .unwrap_or_else(|_| error_reply("viewer did not answer in time"));
        if writeln!(writer, "{reply}").is_err() {
            return;
        }
    }
}

fn ok_reply() -> String {
    r#"{"ok":true}"#.to_owned()
}

fn error_reply(message: &str) -> String {
    format!(r#"{{"ok":false,"error":{}}}"#, json_string(message))
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Sets how buses are drawn: the trunk threshold from `trunks <n>` or `trunks off`, or
/// desire paths from `bundling on` or `bundling off`, or flight levels from `levels off`,
/// `levels auto` or `levels on`.
fn set_style(verb: &str, args: &str, buses: &mut BusStyle) -> String {
    let style = &mut buses.0;
    match (verb, args) {
        ("bundling", "on" | "off") => {
            style.bundling = args == "on";
            ok_reply()
        }
        ("levels", _) => match routes::Levels::ALL.into_iter().find(|l| l.label() == args) {
            Some(levels) => {
                style.levels = levels;
                ok_reply()
            }
            None => error_reply("usage: levels off | auto | on"),
        },
        ("bundling", _) => error_reply("usage: bundling on | off"),
        _ => match parse_trunks(args) {
            Ok(at) => {
                style.trunk_at = at;
                ok_reply()
            }
            Err(e) => error_reply(&e),
        },
    }
}

/// What routing is given, one line each: `tower <pid> <start ticks> <x> <z> <floor> <half>
/// <top> <category>` and `relation <a pid> <a ticks> <b pid> <b ticks> <kind> <candidate>`,
/// the kind as its place in [`Kind::ALL`].
fn routes_text(ends: &HashMap<ProcessId, Endpoint>, relations: &[Relation]) -> String {
    let mut out = String::new();
    let mut ids: Vec<&ProcessId> = ends.keys().collect();
    ids.sort();
    for id in ids {
        let e = &ends[id];
        let _ = writeln!(
            out,
            "tower {} {} {} {} {} {} {} {}",
            id.pid, id.start_ticks, e.at.x, e.at.z, e.floor, e.half, e.top, e.category
        );
    }
    for r in relations {
        let kind = Kind::ALL.iter().position(|k| *k == r.kind).unwrap_or(0);
        let _ = writeln!(
            out,
            "relation {} {} {} {} {kind} {}",
            r.a.pid,
            r.a.start_ticks,
            r.b.pid,
            r.b.start_ticks,
            u8::from(r.candidate)
        );
    }
    out
}

/// Writes what routing is given to `path` (see [`routes_text`]).
fn write_routes(
    path: &str,
    towers: &Query<(&Tower, &Transform)>,
    relations: &[Relation],
) -> String {
    if !Path::new(path).is_absolute() {
        return error_reply("routes path must be absolute");
    }
    let ends = buses::endpoints(towers.iter().map(|(t, _)| t));
    match std::fs::write(path, routes_text(&ends, relations)) {
        Ok(()) => format!(
            r#"{{"ok":true,"path":{},"towers":{},"relations":{}}}"#,
            json_string(path),
            ends.len(),
            relations.len()
        ),
        Err(e) => error_reply(&format!("routes not written: {e}")),
    }
}

/// Routes off the main thread from `background on`, or on it, the frame waiting for each
/// pass, from `background off`.
fn set_background(args: &str, job: &mut RoutingJob) -> String {
    match args {
        "on" | "off" => {
            job.inline = args == "off";
            ok_reply()
        }
        _ => error_reply("usage: background on | off"),
    }
}

/// Parses `trunks <n>`, the bus trunk threshold, or `trunks off`.
fn parse_trunks(args: &str) -> Result<usize, String> {
    const USAGE: &str = "usage: trunks <n of 2 or more> | off";
    match args {
        "off" => Ok(usize::MAX),
        n => n
            .parse::<usize>()
            .ok()
            .filter(|&n| n >= 2)
            .ok_or_else(|| USAGE.to_owned()),
    }
}

/// Parses `<yaw> <pitch> <distance> [<x> <y> <z>]` onto `orbit`, refusing anything out of range.
fn parse_orbit(args: &str, current: OrbitCamera) -> Result<OrbitCamera, String> {
    const USAGE: &str = "usage: orbit <yaw> <pitch> <distance> [<x> <y> <z>]";
    let v: Vec<f32> = args
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| USAGE.to_owned())?;
    let mut orbit = current;
    match *v.as_slice() {
        [yaw, pitch, distance] => {
            (orbit.yaw, orbit.pitch, orbit.distance) = (yaw, pitch, distance);
        }
        [yaw, pitch, distance, x, y, z] => {
            (orbit.yaw, orbit.pitch, orbit.distance) = (yaw, pitch, distance);
            orbit.target = Vec3::new(x, y, z);
        }
        _ => return Err(USAGE.to_owned()),
    }
    if orbit.is_valid() {
        Ok(orbit)
    } else {
        Err("orbit values must be finite, with pitch and distance within the camera limits".into())
    }
}

/// Parses `<pid> [<distance>]` onto `orbit`: aimed a little above that process's tower.
fn parse_look(
    args: &str,
    towers: &Query<(&Tower, &Transform)>,
    current: OrbitCamera,
) -> Result<OrbitCamera, String> {
    const USAGE: &str = "usage: look <pid> [<distance>]";
    let mut words = args.split_whitespace();
    let pid: u32 = words
        .next()
        .and_then(|w| w.parse().ok())
        .ok_or_else(|| USAGE.to_owned())?;
    let distance = match words.next() {
        None => 40.0,
        Some(w) => w
            .parse::<f32>()
            .ok()
            .filter(|d| d.is_finite())
            .ok_or_else(|| USAGE.to_owned())?,
    };
    if words.next().is_some() {
        return Err(USAGE.to_owned());
    }
    let (_, at) = towers
        .iter()
        .find(|(tower, _)| tower.id.pid == pid)
        .ok_or_else(|| format!("no tower for pid {pid}"))?;
    let mut orbit = current;
    orbit.target = at.translation + Vec3::Y * 6.0;
    orbit.distance = distance;
    orbit.clamp_limits();
    Ok(orbit)
}

/// Parses ` [<distance>]` after `look storage` onto `orbit`: aimed at the middle of the
/// storage stratum from below the floor, as `B` aims it, from 80 away by default.
fn look_storage(
    args: &str,
    drawn: &DrawnStorage,
    current: OrbitCamera,
) -> Result<OrbitCamera, String> {
    let distance = match args.trim() {
        "" => 80.0,
        d => d
            .parse::<f32>()
            .ok()
            .filter(|d| d.is_finite())
            .ok_or_else(|| "usage: look storage [<distance>]".to_owned())?,
    };
    let bounds = drawn
        .0
        .bounds()
        .ok_or_else(|| "no storage drawn".to_owned())?;
    let mut orbit = crate::storage::looking_below(current, bounds);
    orbit.distance = distance;
    orbit.clamp_limits();
    Ok(orbit)
}

/// The camera as JSON: its mode and, in orbit, the orbit; in fly mode, the pose.
fn camera_json((o, t, fly): (&OrbitCamera, &Transform, Option<&FlyCamera>)) -> String {
    match fly {
        None => format!(
            r#"{{"mode":"orbit","yaw":{},"pitch":{},"distance":{},"target":[{},{},{}]}}"#,
            o.yaw, o.pitch, o.distance, o.target.x, o.target.y, o.target.z
        ),
        Some(f) => format!(
            r#"{{"mode":"fly","yaw":{},"pitch":{},"position":[{},{},{}]}}"#,
            f.yaw, f.pitch, t.translation.x, t.translation.y, t.translation.z
        ),
    }
}

/// The last routing pass and what drawing terminals has cost, as the `routing` and
/// `terminals` members of a JSON object.
fn drawing_json(r: &RouteStats, t: &TerminalStats) -> String {
    format!(
        r#""routing":{{"relations":{},"routed":{},"ms":{:.1},"latency_ms":{:.1},"pending":{},"passes":{},"skipped":{},"frame_ms_max":{:.1}}},"terminals":{{"runs":{},"obstacles":{},"rows":{},"meshes":{},"spawned":{},"ms":{:.1}}}"#,
        r.relations,
        r.routed,
        r.ms,
        r.latency_ms,
        r.pending,
        r.passes,
        r.skipped,
        r.frame_ms_max,
        t.runs,
        t.obstacles,
        t.rows,
        t.meshes,
        t.spawned,
        t.ms
    )
}

/// Most grid cells a cloud square may span through the dev socket.
const MAX_SQUARE_CELLS: u32 = 8;
/// Highest the sky deck may stand above the horizon through the dev socket.
const MAX_DECK: f32 = 2000.0;

/// Sets the sky's scale for comparing sizes: `deck <above horizon>` or `square <cells>`,
/// replying with the scale now in force.
fn set_sky(args: &str, scale: &mut ResMut<SkyScale>) -> String {
    const USAGE: &str = "usage: sky deck <height above the horizon> | sky square <grid cells>";
    let words: Vec<&str> = args.split_whitespace().collect();
    let set = match words[..] {
        ["deck", h] => h
            .parse::<f32>()
            .ok()
            .filter(|h| h.is_finite() && *h > 0.0 && *h <= MAX_DECK)
            .map(|h| scale.above_horizon = h),
        ["square", n] => n
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=MAX_SQUARE_CELLS).contains(n))
            .map(|n| scale.cells = n),
        [] => Some(()),
        _ => None,
    };
    match set {
        Some(()) => format!(
            r#"{{"ok":true,"deck_above_horizon":{},"square_cells":{}}}"#,
            scale.above_horizon, scale.cells
        ),
        None => error_reply(USAGE),
    }
}

/// The sky as JSON: the deck's height, how many endpoints are drawn, and each cloud's key,
/// squares and the centre of its oldest square, so a script can frame them.
fn sky_json(sky: &DrawnSky) -> String {
    let clouds: Vec<String> = sky
        .clouds
        .iter()
        .map(|c| {
            let at = c.anchor(sky.deck, sky.square);
            format!(
                r#"{{"key":{},"squares":{},"at":[{},{},{}]}}"#,
                json_string(&c.key.to_string()),
                c.squares.len(),
                at.x,
                at.y,
                at.z
            )
        })
        .collect();
    format!(
        r#"{{"deck":{},"endpoints":{},"clouds":[{}]}}"#,
        sky.deck,
        sky.endpoints.len(),
        clouds.join(",")
    )
}

/// The collector link's status as JSON.
fn link_json(link: &Link) -> String {
    match link.status.lock().map(|s| s.clone()) {
        Ok(LinkStatus::Live {
            collector_pid,
            seq,
            processes,
            outside,
            ..
        }) => format!(
            r#"{{"state":"live","collector_pid":{collector_pid},"seq":{seq},"processes":{processes},"outside":{outside}}}"#
        ),
        Ok(LinkStatus::Down(reason)) => {
            format!(r#"{{"state":"down","reason":{}}}"#, json_string(&reason))
        }
        Ok(LinkStatus::Starting) | Err(_) => r#"{"state":"starting"}"#.to_owned(),
    }
}

/// The selection as JSON: the selected process's pid, and the selected bus's ends' pids, kind
/// and tied point; each `null` when nothing of its kind is selected.
fn selection_json(selected: &Selected, bus: &SelectedBus, filter: &BusFilter) -> (String, String) {
    let process = selected
        .0
        .map_or_else(|| "null".to_owned(), |s| s.id.pid.to_string());
    let bus = bus.0.map_or_else(
        || "null".to_owned(),
        |s| {
            format!(
                r#"{{"a":{},"b":{},"kind":"{:?}","at":[{:.2},{:.2},{:.2}],"chosen":{},"filter":{}}}"#,
                s.key.a.pid,
                s.key.b.pid,
                s.key.kind,
                s.at.x,
                s.at.y,
                s.at.z,
                s.chosen,
                json_string(&filter.0)
            )
        },
    );
    (process, bus)
}

/// The firmware as JSON: the selected piece's name, `null` when none is, and the pieces drawn,
/// in row order, each by its name and the centre of its top.
fn firmware_json(selected: SelectedFirmware, drawn: &DrawnFirmware) -> String {
    let names: Vec<String> = drawn
        .0
        .iter()
        .map(|p| {
            let top = p.top();
            format!(
                r#"{{"name":{},"top":[{:.2},{:.2},{:.2}]}}"#,
                json_string(&p.piece.name()),
                top.x,
                top.y,
                top.z
            )
        })
        .collect();
    let selected = selected
        .0
        .map_or_else(|| "null".to_owned(), |p| json_string(&p.name()));
    format!(r#"{{"selected":{selected},"drawn":[{}]}}"#, names.join(","))
}

/// Sets the bus panel's filter to `text`, or empties it; an error with no bus selected.
fn set_filter(text: &str, bus: &SelectedBus, filter: &mut BusFilter) -> String {
    if bus.0.is_none() {
        return error_reply("no bus selected to filter");
    }
    text.clone_into(&mut filter.0);
    ok_reply()
}

/// Parses `<x> <y> <z> <yaw> <pitch>` into entering fly mode at that pose, `on` into
/// entering it from the current view, or `off`.
fn parse_fly(args: &str) -> Result<FlyRequest, String> {
    const USAGE: &str = "usage: fly <x> <y> <z> <yaw> <pitch> | fly on | fly off";
    match args {
        "on" => return Ok(FlyRequest::Enter(None)),
        "off" => return Ok(FlyRequest::Exit),
        _ => {}
    }
    let v: Vec<f32> = args
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| USAGE.to_owned())?;
    match *v.as_slice() {
        [x, y, z, yaw, pitch]
            if v.iter().all(|f| f.is_finite()) && pitch.abs() <= FLY_PITCH_LIMIT =>
        {
            Ok(FlyRequest::Enter(Some((
                Vec3::new(x, y, z),
                FlyCamera { yaw, pitch },
            ))))
        }
        _ => Err(USAGE.to_owned()),
    }
}

/// A `select` or `click` request as a [`SelectRequest`].
fn parse_select(verb: &str, args: &str) -> Result<SelectRequest, String> {
    if verb == "select" {
        let usage = || {
            "usage: select <pid> [listening|unpaired|unplaced|beam] \
             | select bus <pid> <pid> [unix|pipe|inet|shared] \
             | select firmware <system|efi|tpm|microcode|cardN|nvmeN> | select core <cpu> \
             | select endpoint <id> | select cloud <port|ephemeral> | select none"
                .to_owned()
        };
        let words: Vec<&str> = args.split_whitespace().collect();
        let pid = |w: &str| w.parse::<u32>().map_err(|_| usage());
        let kind = |w: &str| {
            Kind::ALL
                .into_iter()
                .find(|k| format!("{k:?}").eq_ignore_ascii_case(w))
                .ok_or_else(usage)
        };
        return match words[..] {
            ["none"] => Ok(SelectRequest::Clear),
            ["endpoint", id] => pid(id).map(|id| SelectRequest::Sky(SkyPick::Endpoint(id))),
            ["cloud", "ephemeral"] => Ok(SelectRequest::Sky(SkyPick::Cloud(CloudKey::Ephemeral))),
            ["cloud", port] => port
                .parse::<u16>()
                .map(|p| SelectRequest::Sky(SkyPick::Cloud(CloudKey::Port(p))))
                .map_err(|_| usage()),
            ["firmware", name] => Piece::named(name)
                .map(SelectRequest::Firmware)
                .ok_or_else(usage),
            ["bus", p, q] => Ok(SelectRequest::Bus(pid(p)?, pid(q)?, None)),
            ["bus", p, q, k] => Ok(SelectRequest::Bus(pid(p)?, pid(q)?, Some(kind(k)?))),
            ["core", n] => pid(n).map(SelectRequest::Core),
            [p] => pid(p).map(SelectRequest::Pid),
            [p, "beam"] => pid(p).map(SelectRequest::Beam),
            [p, class] => {
                let class = Class::ALL
                    .into_iter()
                    .find(|c| format!("{c:?}").eq_ignore_ascii_case(class))
                    .ok_or_else(usage)?;
                Ok(SelectRequest::Terminal(pid(p)?, class))
            }
            _ => Err(usage()),
        };
    }
    let usage = || "usage: click <x> <y>".to_owned();
    let xy: Vec<f32> = args
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| usage())?;
    match xy[..] {
        [x, y] if x.is_finite() && y.is_finite() => Ok(SelectRequest::At(Vec2::new(x, y))),
        _ => Err(usage()),
    }
}

/// `request` when what it names stands: a tower for its pid, the terminal, beam, piece of
/// firmware or core it asks for, or a bus routed between its pids.
fn present(
    request: SelectRequest,
    towers: &Query<(&Tower, &Transform)>,
    (drawn, beams, firmware, cores, sky): (
        &DrawnTerminals,
        &DrawnBeams,
        &DrawnFirmware,
        &DrawnCores,
        &DrawnSky,
    ),
    buses: &BusLines,
) -> Result<SelectRequest, String> {
    match request {
        SelectRequest::Pid(pid) if !towers.iter().any(|(t, _)| t.id.pid == pid) => {
            Err(format!("no tower for pid {pid}"))
        }
        SelectRequest::Terminal(pid, class)
            if !drawn.0.iter().any(|t| t.id.pid == pid && t.class == class) =>
        {
            Err(format!("no {} terminal drawn for pid {pid}", class.label()))
        }
        SelectRequest::Beam(pid) if !beams.0.iter().any(|b| b.id.pid == pid) => {
            Err(format!("no beam drawn for pid {pid}"))
        }
        SelectRequest::Bus(p, q, kind) if bus_between(&buses.0, p, q, kind).is_none() => {
            Err(format!("no bus routed between pids {p} and {q}"))
        }
        SelectRequest::Sky(SkyPick::Endpoint(id)) if sky.endpoint(id).is_none() => {
            Err(format!("no endpoint {id} drawn"))
        }
        SelectRequest::Sky(SkyPick::Cloud(key)) if sky.cloud(key).is_none() => {
            Err(format!("no cloud of {key} drawn"))
        }
        SelectRequest::Firmware(piece) if firmware.find(piece).is_none() => {
            Err(format!("no firmware {} drawn", piece.name()))
        }
        SelectRequest::Core(n) if cores.get(n).is_none() => {
            Err(format!("no core drawn for cpu {n}"))
        }
        _ => Ok(request),
    }
}

/// Encodes a captured frame as an 8-bit RGB image at `path`.
fn write_png(captured: &ScreenshotCaptured, path: &Path) -> Result<(), String> {
    let image = captured
        .image
        .clone()
        .try_into_dynamic()
        .map_err(|e| e.to_string())?;
    image.to_rgb8().save(path).map_err(|e| e.to_string())
}

/// Captures the view to `path` and replies once it is written, unless the socket has closed
/// by then: the frame may already show a privileged collector's view.
fn capture(
    commands: &mut Commands,
    target: &ViewTarget,
    path: PathBuf,
    reply: Sender<String>,
    stop: Arc<AtomicBool>,
) {
    commands.spawn(Screenshot(target.0.clone())).observe(
        move |captured: On<ScreenshotCaptured>| {
            if stop.load(Ordering::SeqCst) {
                return;
            }
            let _ = reply.send(match write_png(&captured, &path) {
                Ok(()) => format!(
                    r#"{{"ok":true,"path":{},"width":{},"height":{}}}"#,
                    json_string(&path.to_string_lossy()),
                    captured.width(),
                    captured.height(),
                ),
                Err(e) => error_reply(&format!("screenshot not written: {e}")),
            });
        },
    );
}

/// What the requests read of what is drawn: the last routing pass, what drawing terminals
/// cost, the terminals, beams and firmware as drawn, every bus's centreline, the storage
/// stratum, and the cores as drawn and fed with the selected one.
type Drawing<'w> = (
    ResMut<'w, RouteStats>,
    Res<'w, TerminalStats>,
    Res<'w, DrawnTerminals>,
    Res<'w, DrawnBeams>,
    Res<'w, DrawnFirmware>,
    Res<'w, BusLines>,
    Res<'w, DrawnStorage>,
    Res<'w, StorageScene>,
    (Res<'w, DrawnCores>, Res<'w, Cores>, Res<'w, SelectedCore>),
    Res<'w, DrawnSky>,
);

/// The disk or filesystem `select disk <name>` or `select fs <mount point>` names, while it
/// is drawn; `what` is `disk` or `fs`.
fn storage_named(
    what: &str,
    name: &str,
    scene: &StorageScene,
    drawn: &DrawnStorage,
) -> Result<SelectRequest, String> {
    let key = if what == "disk" {
        scene
            .storage
            .devices
            .iter()
            .find(|d| d.name == name || d.dm_name.as_deref() == Some(name))
            .map(|d| StorageKey::Disk(d.dev))
    } else {
        scene
            .storage
            .filesystems
            .iter()
            .find(|f| f.mounts.iter().any(|m| m == name))
            .map(|f| StorageKey::Fs(f.dev))
    };
    key.filter(|&k| drawn.0.find(k).is_some())
        .map(SelectRequest::Storage)
        .ok_or_else(|| format!("no {what} {name} drawn"))
}

/// The storage selection and the stratum as JSON: what is selected, how many objects are
/// drawn, and the middle of their boxes.
fn storage_json(selected: SelectedStorage, drawn: &DrawnStorage) -> String {
    let selected = match selected.0 {
        Some(StorageKey::Disk(dev)) => format!(r#""disk {dev}""#),
        Some(StorageKey::Fs(dev)) => format!(r#""fs {dev}""#),
        None => "null".to_owned(),
    };
    let centre = drawn.0.bounds().map_or_else(
        || "null".to_owned(),
        |(lo, hi)| {
            let c = (lo + hi) * 0.5;
            format!("[{:.1},{:.1},{:.1}]", c.x, c.y, c.z)
        },
    );
    format!(
        r#"{{"selected":{selected},"objects":{},"centre":{centre}}}"#,
        drawn.0.placed.len()
    )
}

/// The cores as JSON: CPUs drawn, core lines, and the selected CPU.
fn cores_json(drawn: &DrawnCores, cores: &Cores, selected: SelectedCore) -> String {
    format!(
        r#"{{"drawn":{},"lines":{},"selected":{}}}"#,
        drawn.0.len(),
        cores.lines.len(),
        selected
            .0
            .map_or_else(|| "null".to_owned(), |n| n.to_string())
    )
}

/// What the socket sets and reads beside the scene: the buses' style, the sky's scale, the
/// frame clock, the feed's backlog, and routing's relations and job (for `routes` and
/// `background`).
type Settings<'w> = (
    ResMut<'w, BusStyle>,
    ResMut<'w, SkyScale>,
    ResMut<'w, FrameTimes>,
    Res<'w, Backlog>,
    Res<'w, Relations>,
    ResMut<'w, RoutingJob>,
);

/// Every slot's selection, and the bus panel's filter.
type Selections<'w> = (
    Res<'w, Selected>,
    Res<'w, SelectedBus>,
    ResMut<'w, BusFilter>,
    Res<'w, SelectedFirmware>,
    Res<'w, SelectedStorage>,
);

#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // one arm per request
fn handle_requests(
    mut commands: Commands,
    requests: Res<Requests>,
    mut waits: ResMut<PendingWaits>,
    frame: Res<FrameCount>,
    diagnostics: Res<DiagnosticsStore>,
    target: Res<ViewTarget>,
    link: Res<Link>,
    mut cameras: Query<(&mut OrbitCamera, &Transform, Option<&FlyCamera>)>,
    towers: Query<(&Tower, &Transform)>,
    entities: Query<()>,
    mut exit: MessageWriter<AppExit>,
    mut fly: MessageWriter<FlyRequest>,
    mut select: MessageWriter<SelectRequest>,
    (selected, selected_bus, mut filter, selected_firmware, selected_storage): Selections,
    (mut buses, mut scale, mut times, backlog, relations, mut job): Settings,
    (
        mut routing,
        terminals,
        drawn,
        beams,
        firmware,
        lines,
        stratum,
        scene,
        (drawn_cores, cores, core),
        sky,
    ): Drawing,
) {
    if requests.stop.load(Ordering::SeqCst) {
        waits.0.clear();
    }
    for Request { line, reply } in requests.take() {
        let (verb, args) = line.split_once(' ').unwrap_or((&line, ""));
        let args = args.trim();
        let response = match (verb, args) {
            ("ping", "") => Some(ok_reply()),
            ("trunks" | "bundling" | "levels", args) => Some(set_style(verb, args, &mut buses)),
            ("background", args) => Some(set_background(args, &mut job)),
            ("routes", path) => Some(write_routes(path, &towers, &relations.0)),
            ("sky", args) => Some(set_sky(args, &mut scale)),
            ("timings", "" | "reset") => Some(times.answer(args)),
            ("state", "") => {
                let fps = diagnostics
                    .get(&FrameTimeDiagnosticsPlugin::FPS)
                    .and_then(bevy::diagnostic::Diagnostic::smoothed)
                    .unwrap_or(0.0);
                let camera = cameras
                    .single()
                    .map_or_else(|_| "null".to_owned(), camera_json);
                let (link, drawing) = (link_json(&link), drawing_json(&routing, &terminals));
                // Each `state` reports the longest routing frame since the one before.
                routing.frame_ms_max = 0.0;
                let (selected, bus) = selection_json(&selected, &selected_bus, &filter);
                let storage = storage_json(*selected_storage, &stratum);
                let firmware = firmware_json(*selected_firmware, &firmware);
                let (cores, sky) = (cores_json(&drawn_cores, &cores, *core), sky_json(&sky));
                Some(format!(
                    r#"{{"ok":true,"pid":{},"frame":{},"fps":{fps:.1},"towers":{},"queued":{},"entities":{},"link":{link},"camera":{camera},"selected":{selected},"bus":{bus},"firmware":{firmware},"cores":{cores},"storage":{storage},{drawing},"sky":{sky}}}"#,
                    std::process::id(),
                    frame.0,
                    towers.iter().count(),
                    backlog.len(),
                    entities.iter().count(),
                ))
            }
            ("wait", n) => match n.parse::<u32>() {
                Ok(n) => {
                    waits.0.push((frame.0, n, reply.clone()));
                    None
                }
                Err(e) => Some(error_reply(&format!("wait: {e}"))),
            },
            ("screenshot", path) if Path::new(path).is_absolute() => {
                capture(
                    &mut commands,
                    &target,
                    PathBuf::from(path),
                    reply.clone(),
                    Arc::clone(&requests.stop),
                );
                None
            }
            ("screenshot", _) => Some(error_reply("screenshot path must be absolute")),
            ("orbit" | "look", args) => Some(match cameras.single_mut() {
                Ok((_, _, Some(_))) => error_reply("flying; send `fly off` first"),
                Ok((mut orbit, _, None)) => match if verb == "orbit" {
                    parse_orbit(args, *orbit)
                } else if let Some(rest) = args.strip_prefix("storage") {
                    look_storage(rest, &stratum, *orbit)
                } else {
                    parse_look(args, &towers, *orbit)
                } {
                    Ok(next) => {
                        *orbit = next;
                        ok_reply()
                    }
                    Err(e) => error_reply(&e),
                },
                Err(_) => error_reply("no orbit camera"),
            }),
            ("fly", args) => Some(match parse_fly(args) {
                Ok(request) => {
                    fly.write(request);
                    ok_reply()
                }
                Err(e) => error_reply(&e),
            }),
            ("select", args) if args.starts_with("disk ") || args.starts_with("fs ") => {
                let (what, name) = args.split_once(' ').unwrap_or_default();
                Some(match storage_named(what, name.trim(), &scene, &stratum) {
                    Ok(request) => {
                        select.write(request);
                        ok_reply()
                    }
                    Err(e) => error_reply(&e),
                })
            }
            ("select" | "click", args) => Some(
                match parse_select(verb, args).and_then(|r| {
                    let drawn = (&*drawn, &*beams, &*firmware, &*drawn_cores, &*sky);
                    present(r, &towers, drawn, &lines)
                }) {
                    Ok(request) => {
                        select.write(request);
                        ok_reply()
                    }
                    Err(e) => error_reply(&e),
                },
            ),
            ("filter", text) => Some(set_filter(text, &selected_bus, &mut filter)),
            ("rearrange", "") => Some(if link.commands.send(LinkCommand::Rearrange).is_ok() {
                ok_reply()
            } else {
                error_reply("no collector link to rearrange")
            }),
            ("quit", "") => {
                exit.write(AppExit::Success);
                Some(ok_reply())
            }
            _ => Some(error_reply(&format!("unknown request: {line}"))),
        };
        if let Some(response) = response {
            let _ = reply.send(response);
        }
    }
}

fn release_waits(mut waits: ResMut<PendingWaits>, frame: Res<FrameCount>) {
    waits.0.retain(|(start, frames, reply)| {
        if frame.0.wrapping_sub(*start) >= *frames {
            let _ = reply.send(format!(r#"{{"ok":true,"frame":{}}}"#, frame.0));
            false
        } else {
            true
        }
    });
}

/// Sends one request to a running viewer and prints its reply.
pub fn client(request: &str) -> AppExit {
    let result = socket_path().and_then(|path| {
        let mut stream = local_socket::connect(&path)?;
        stream.set_read_timeout(Some(REPLY_TIMEOUT + Duration::from_secs(5)))?;
        writeln!(stream, "{request}")?;
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply)?;
        Ok(reply)
    });
    match result {
        Ok(reply) if reply.starts_with(r#"{"ok":true"#) => {
            print!("{reply}");
            AppExit::Success
        }
        Ok(reply) => {
            print!("{reply}");
            AppExit::error()
        }
        Err(e) => {
            eprintln!("cannot reach viewer: {e}");
            AppExit::error()
        }
    }
}

#[cfg(test)]
mod tests;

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
//! | `state` | pid, frame, fps, tower count, entity count, collector link, camera orbit, selected pid, the last routing pass (relations given, routed, milliseconds, passes run), and what drawing terminals has cost (runs, obstacle bucketings, rows placed, stub meshes filled, end-pieces spawned, the last run's milliseconds) |
//! | `wait <frames>` | sent once that many more frames have run |
//! | `screenshot <absolute path>` | sent once the PNG is written; the path may contain spaces |
//! | `orbit <yaw> <pitch> <distance> [<x> <y> <z>]` | sets the camera; target optional |
//! | `fly <x> <y> <z> <yaw> <pitch>`, `fly on` or `fly off` | enters fly mode at that pose or from the current view (as `F` does), or returns to orbit; fly pitch is look elevation, negative looking down (the opposite sense to `orbit`'s) |
//! | `look <pid> [<distance>]` | points the camera at that process's tower, from 40 away by default |
//! | `select <pid>` or `select none` | selects that process's tower, or clears the selection; an error when no tower has that pid |
//! | `click <x> <y>` | picks at that viewport point, in logical pixels, as a click there would, without a real click's egui and fly-mode checks |
//! | `rearrange` | asks the collector link for a fresh layout |
//! | `quit` | exits the viewer |
//!
//! A screenshot may be written anywhere this user can write; the socket admits only this user.

use std::{
    fmt::Write as _,
    io::{self, BufRead, BufReader, Read as _, Write as _},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

use bevy::{
    diagnostic::{DiagnosticsStore, FrameCount, FrameTimeDiagnosticsPlugin},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use procscape_protocol::local_socket::{self, Bound};

use crate::{
    ViewTarget,
    buses::{BusStyle, RouteStats},
    camera::{FLY_PITCH_LIMIT, FlyCamera, FlyRequest, OrbitCamera, apply_orbit},
    link::{Link, LinkCommand, LinkStatus},
    select::{SelectRequest, Selected},
    terminals::TerminalStats,
    towers::Tower,
};

/// Longest request line accepted, in bytes.
const MAX_LINE: usize = 4096;
/// Most connections served at once.
const MAX_CONNECTIONS: usize = 8;
/// An idle connection is closed after this long.
const IDLE_TIMEOUT: Duration = Duration::from_mins(5);
/// A request the viewer has not answered in this long gets an error reply.
const REPLY_TIMEOUT: Duration = Duration::from_mins(1);

/// Starts the control socket and services its requests once per frame.
pub struct DevControlPlugin;

impl Plugin for DevControlPlugin {
    fn build(&self, app: &mut App) {
        let (tx, rx) = mpsc::channel();
        let socket = socket_path().and_then(|path| serve(&path, tx));
        match socket {
            Ok(socket) => {
                info!("dev control socket at {}", socket.0.path().display());
                app.insert_resource(socket);
            }
            Err(e) => {
                eprintln!("procscape: dev control socket unavailable: {e}");
                std::process::exit(2);
            }
        }
        app.insert_resource(Requests(Mutex::new(rx)))
            .init_resource::<PendingWaits>()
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

#[derive(Resource)]
struct Requests(Mutex<Receiver<Request>>);

/// The bound socket; dropping it with the app removes the socket file.
#[derive(Resource)]
struct SocketFile(Bound);

/// Outstanding `wait` requests: start frame, frames to wait, reply.
#[derive(Resource, Default)]
struct PendingWaits(Vec<(u32, u32, Sender<String>)>);

fn socket_path() -> io::Result<PathBuf> {
    local_socket::default_path("PROCSCAPE_DEV_SOCKET", "viewer-dev.sock")
}

/// Binds the socket and starts the accept loop. Fails if another viewer holds the socket.
fn serve(path: &Path, tx: Sender<Request>) -> io::Result<SocketFile> {
    let bound = local_socket::bind(path)?;
    let listener = bound.listener.try_clone()?;
    let live = Arc::new(AtomicUsize::new(0));
    thread::Builder::new()
        .name("dev-control".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                if !local_socket::peer_is_current_user(&stream)
                    || live.load(Ordering::Acquire) >= MAX_CONNECTIONS
                {
                    continue;
                }
                live.fetch_add(1, Ordering::AcqRel);
                let tx = tx.clone();
                let conn_live = Arc::clone(&live);
                let spawned = thread::Builder::new()
                    .name("dev-conn".into())
                    .spawn(move || {
                        connection(stream, &tx);
                        conn_live.fetch_sub(1, Ordering::AcqRel);
                    });
                if spawned.is_err() {
                    live.fetch_sub(1, Ordering::AcqRel);
                }
            }
        })?;
    Ok(SocketFile(bound))
}

/// Serves one client: one request per line, one reply per line, in order.
fn connection(stream: UnixStream, tx: &Sender<Request>) {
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

/// Sets the bus trunk threshold from `trunks <n>` or `trunks off`.
fn set_trunks(args: &str, buses: &mut BusStyle) -> String {
    match parse_trunks(args) {
        Ok(at) => {
            buses.trunk_at = at;
            ok_reply()
        }
        Err(e) => error_reply(&e),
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
        r#""routing":{{"relations":{},"routed":{},"ms":{:.1},"passes":{}}},"terminals":{{"runs":{},"obstacles":{},"rows":{},"meshes":{},"spawned":{},"ms":{:.1}}}"#,
        r.relations,
        r.routed,
        r.ms,
        r.passes,
        t.runs,
        t.obstacles,
        t.rows,
        t.meshes,
        t.spawned,
        t.ms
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
        }) => format!(
            r#"{{"state":"live","collector_pid":{collector_pid},"seq":{seq},"processes":{processes},"outside":{outside}}}"#
        ),
        Ok(LinkStatus::Down(reason)) => {
            format!(r#"{{"state":"down","reason":{}}}"#, json_string(&reason))
        }
        Ok(LinkStatus::Starting) | Err(_) => r#"{"state":"starting"}"#.to_owned(),
    }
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
        return match args {
            "none" => Ok(SelectRequest::Clear),
            pid => pid
                .parse()
                .map(SelectRequest::Pid)
                .map_err(|_| "usage: select <pid> | select none".to_owned()),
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

/// Encodes a captured frame as an 8-bit RGB image at `path`.
fn write_png(captured: &ScreenshotCaptured, path: &Path) -> Result<(), String> {
    let image = captured
        .image
        .clone()
        .try_into_dynamic()
        .map_err(|e| e.to_string())?;
    image.to_rgb8().save(path).map_err(|e| e.to_string())
}

#[allow(clippy::too_many_arguments)]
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
    selected: Res<Selected>,
    mut buses: ResMut<BusStyle>,
    (routing, terminals): (Res<RouteStats>, Res<TerminalStats>),
) {
    let Ok(rx) = requests.0.lock() else { return };
    while let Ok(Request { line, reply }) = rx.try_recv() {
        let (verb, args) = line.split_once(' ').unwrap_or((&line, ""));
        let args = args.trim();
        let response = match (verb, args) {
            ("ping", "") => Some(ok_reply()),
            ("trunks", n) => Some(set_trunks(n, &mut buses)),
            ("state", "") => {
                let fps = diagnostics
                    .get(&FrameTimeDiagnosticsPlugin::FPS)
                    .and_then(bevy::diagnostic::Diagnostic::smoothed)
                    .unwrap_or(0.0);
                let camera = cameras
                    .single()
                    .map_or_else(|_| "null".to_owned(), camera_json);
                let (link, drawing) = (link_json(&link), drawing_json(&routing, &terminals));
                let selected = selected
                    .0
                    .map_or_else(|| "null".to_owned(), |s| s.id.pid.to_string());
                Some(format!(
                    r#"{{"ok":true,"pid":{},"frame":{},"fps":{fps:.1},"towers":{},"entities":{},"link":{link},"camera":{camera},"selected":{selected},{drawing}}}"#,
                    std::process::id(),
                    frame.0,
                    towers.iter().count(),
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
                let path = PathBuf::from(path);
                let reply = reply.clone();
                commands.spawn(Screenshot(target.0.clone())).observe(
                    move |captured: On<ScreenshotCaptured>| {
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
                None
            }
            ("screenshot", _) => Some(error_reply("screenshot path must be absolute")),
            ("orbit" | "look", args) => Some(match cameras.single_mut() {
                Ok((_, _, Some(_))) => error_reply("flying; send `fly off` first"),
                Ok((mut orbit, _, None)) => match if verb == "orbit" {
                    parse_orbit(args, *orbit)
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
            ("select" | "click", args) => Some(match parse_select(verb, args) {
                Ok(SelectRequest::Pid(pid)) if !towers.iter().any(|(t, _)| t.id.pid == pid) => {
                    error_reply(&format!("no tower for pid {pid}"))
                }
                Ok(request) => {
                    select.write(request);
                    ok_reply()
                }
                Err(e) => error_reply(&e),
            }),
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
mod tests {
    use super::{
        FlyRequest, OrbitCamera, SelectRequest, json_string, parse_fly, parse_orbit, parse_select,
    };
    use bevy::math::{Vec2, Vec3};

    const ORBIT: OrbitCamera = OrbitCamera {
        target: Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.5,
        distance: 100.0,
    };

    #[test]
    fn should_escape_quotes_backslashes_and_controls() {
        assert_eq!(json_string(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(json_string("line\nbreak"), r#""line\u000abreak""#);
    }

    #[test]
    fn should_pass_plain_text_through() {
        assert_eq!(json_string("/tmp/shot.png"), r#""/tmp/shot.png""#);
    }

    #[test]
    fn should_set_orbit_with_and_without_target() {
        let o = parse_orbit("1 0.7 160", ORBIT).unwrap();
        assert_eq!(
            (o.yaw, o.pitch, o.distance, o.target),
            (1.0, 0.7, 160.0, Vec3::ZERO)
        );
        let o = parse_orbit("1 0.7 160 -60 0 40", ORBIT).unwrap();
        assert_eq!(o.target, Vec3::new(-60.0, 0.0, 40.0));
    }

    #[test]
    fn should_refuse_non_finite_or_out_of_range_orbit() {
        for bad in [
            "NaN 0.5 100",
            "0 inf 100",
            "0 0.5 -1",
            "0 3 100",
            "0 0.5 100 1 2",
            "a b c",
            "",
        ] {
            assert!(
                parse_orbit(bad, ORBIT).is_err(),
                "{bad:?} should be refused"
            );
        }
    }

    #[test]
    fn should_parse_a_fly_pose_or_off_and_refuse_the_rest() {
        assert_eq!(parse_fly("off"), Ok(FlyRequest::Exit));
        assert_eq!(parse_fly("on"), Ok(FlyRequest::Enter(None)));
        assert!(matches!(
            parse_fly("1 2 3 0.5 -0.3"),
            Ok(FlyRequest::Enter(Some(_)))
        ));
        for bad in [
            "",
            "1 2 3",
            "1 2 3 0 2",
            "1 2 NaN 0 0",
            "a b c d e",
            "1 2 3 4 5 6",
        ] {
            assert!(parse_fly(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn should_parse_select_and_click_and_refuse_the_rest() {
        assert_eq!(parse_select("select", "42"), Ok(SelectRequest::Pid(42)));
        assert_eq!(parse_select("select", "none"), Ok(SelectRequest::Clear));
        assert_eq!(
            parse_select("click", "800 450.5"),
            Ok(SelectRequest::At(Vec2::new(800.0, 450.5)))
        );
        for (verb, bad) in [
            ("select", ""),
            ("select", "-1"),
            ("select", "1 2"),
            ("click", ""),
            ("click", "1"),
            ("click", "1 2 3"),
            ("click", "NaN 2"),
            ("click", "a b"),
        ] {
            assert!(
                parse_select(verb, bad).is_err(),
                "{verb} {bad:?} should be refused"
            );
        }
    }
}

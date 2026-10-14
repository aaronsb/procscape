//! Development control socket for scripted evaluation (cargo feature `dev`).
//!
//! The viewer listens on `$PROCSCAPE_DEV_SOCKET`, or `$XDG_RUNTIME_DIR/procscape/viewer-dev.sock`
//! when that is unset. The socket's directory must be a real directory owned by this user with
//! mode `0700`; the socket is `0600`, held under an exclusive lock, and accepts only peers with
//! this uid. The client checks the server's uid the same way. There is no network listener.
//! Failing to set up the socket stops the viewer, so a script never drives some other viewer.
//!
//! Each request is one line of at most 4 KiB; each reply is one line of JSON.
//!
//! | Request | Reply |
//! |---|---|
//! | `ping` | `{"ok":true}` |
//! | `state` | pid, frame, fps, tower count, entity count, camera orbit |
//! | `wait <frames>` | sent once that many more frames have run |
//! | `screenshot <absolute path>` | sent once the PNG is written; the path may contain spaces |
//! | `orbit <yaw> <pitch> <distance> [<x> <y> <z>]` | sets the camera; target optional |
//! | `quit` | exits the viewer |
//!
//! A screenshot may be written anywhere this user can write; the socket admits only this user.

use std::{
    env,
    fmt::Write as _,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read as _, Write as _},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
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

use crate::{
    ViewTarget,
    camera::{OrbitCamera, apply_orbit},
    scene::Tower,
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
                info!("dev control socket at {}", socket.path.display());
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

/// The bound socket and the lock that makes it ours. Dropping it removes the socket file.
#[derive(Resource)]
struct SocketFile {
    path: PathBuf,
    _lock: File,
}

impl Drop for SocketFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Outstanding `wait` requests: start frame, frames to wait, reply.
#[derive(Resource, Default)]
struct PendingWaits(Vec<(u32, u32, Sender<String>)>);

fn socket_path() -> io::Result<PathBuf> {
    if let Some(path) = env::var_os("PROCSCAPE_DEV_SOCKET") {
        return Ok(PathBuf::from(path));
    }
    let runtime = env::var_os("XDG_RUNTIME_DIR").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "neither PROCSCAPE_DEV_SOCKET nor XDG_RUNTIME_DIR is set",
        )
    })?;
    Ok(PathBuf::from(runtime)
        .join("procscape")
        .join("viewer-dev.sock"))
}

/// Creates `dir` if missing, then insists it is a real directory owned by `uid` with mode 0700.
fn private_dir(dir: &Path, uid: u32) -> io::Result<()> {
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let meta = fs::symlink_metadata(dir)?;
    if !meta.file_type().is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "{} must be a directory owned by uid {uid} with mode 0700",
                dir.display()
            ),
        ));
    }
    Ok(())
}

/// Locks, binds and starts the accept loop. Fails if another viewer holds the socket.
fn serve(path: &Path, tx: Sender<Request>) -> io::Result<SocketFile> {
    let uid = rustix::process::getuid();
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    private_dir(dir, uid.as_raw())?;

    let mut lock_path = path.as_os_str().to_owned();
    lock_path.push(".lock");
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(&lock_path)?;
    rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive).map_err(
        |_| {
            io::Error::new(
                io::ErrorKind::AddrInUse,
                format!("another viewer holds {}", path.display()),
            )
        },
    )?;

    // Holding the lock, anything left at the path is stale; remove it only if it is a socket.
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_socket() => fs::remove_file(path)?,
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} exists and is not a socket", path.display()),
            ));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;

    let live = Arc::new(AtomicUsize::new(0));
    thread::Builder::new()
        .name("dev-control".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let same_user = rustix::net::sockopt::socket_peercred(&stream)
                    .is_ok_and(|cred| cred.uid == uid);
                if !same_user || live.load(Ordering::Acquire) >= MAX_CONNECTIONS {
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
    Ok(SocketFile {
        path: path.to_path_buf(),
        _lock: lock,
    })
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
    mut cameras: Query<&mut OrbitCamera>,
    towers: Query<(), With<Tower>>,
    entities: Query<()>,
    mut exit: MessageWriter<AppExit>,
) {
    let Ok(rx) = requests.0.lock() else { return };
    while let Ok(Request { line, reply }) = rx.try_recv() {
        let (verb, args) = line.split_once(' ').unwrap_or((&line, ""));
        let args = args.trim();
        let response = match (verb, args) {
            ("ping", "") => Some(ok_reply()),
            ("state", "") => {
                let fps = diagnostics
                    .get(&FrameTimeDiagnosticsPlugin::FPS)
                    .and_then(bevy::diagnostic::Diagnostic::smoothed)
                    .unwrap_or(0.0);
                let camera = cameras.single().map_or_else(
                    |_| "null".to_owned(),
                    |o| {
                        format!(
                            r#"{{"yaw":{},"pitch":{},"distance":{},"target":[{},{},{}]}}"#,
                            o.yaw, o.pitch, o.distance, o.target.x, o.target.y, o.target.z
                        )
                    },
                );
                Some(format!(
                    r#"{{"ok":true,"pid":{},"frame":{},"fps":{fps:.1},"towers":{},"entities":{},"camera":{camera}}}"#,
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
            ("orbit", args) => Some(match cameras.single_mut() {
                Ok(mut orbit) => match parse_orbit(args, *orbit) {
                    Ok(next) => {
                        *orbit = next;
                        ok_reply()
                    }
                    Err(e) => error_reply(&e),
                },
                Err(_) => error_reply("no orbit camera"),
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
        let mut stream = UnixStream::connect(&path)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        let server = rustix::net::sockopt::socket_peercred(&stream)?;
        if server.uid != rustix::process::getuid() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is served by another user", path.display()),
            ));
        }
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
    use super::{OrbitCamera, json_string, parse_orbit};
    use bevy::math::Vec3;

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
}

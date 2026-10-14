//! Development control socket for scripted evaluation (cargo feature `dev`).
//!
//! The viewer listens on `$XDG_RUNTIME_DIR/procscape/viewer-dev.sock` (directory `0700`,
//! socket `0600`) and accepts only peers with its own uid. Each request is one line; each
//! reply is one line of JSON. There is no network listener.
//!
//! | Request | Reply |
//! |---|---|
//! | `ping` | `{"ok":true}` |
//! | `state` | frame, fps, tower count, entity count, camera orbit |
//! | `wait <frames>` | sent once that many more frames have run |
//! | `screenshot <absolute path>` | sent once the PNG is written |
//! | `orbit <yaw> <pitch> <distance> [<x> <y> <z>]` | sets the camera; target optional |
//! | `quit` | exits the viewer |

use std::{
    fmt::Write as _,
    fs,
    io::{BufRead, BufReader, Write as _},
    os::unix::{
        fs::{DirBuilderExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use bevy::{
    diagnostic::{DiagnosticsStore, FrameCount, FrameTimeDiagnosticsPlugin},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};

use crate::{ViewTarget, camera::OrbitCamera, scene::Tower};

/// Starts the control socket and services its requests once per frame.
pub struct DevControlPlugin;

impl Plugin for DevControlPlugin {
    fn build(&self, app: &mut App) {
        let (tx, rx) = mpsc::channel();
        match serve(&socket_path(), tx) {
            Ok(path) => {
                info!("dev control socket at {}", path.display());
                app.insert_resource(SocketFile(path));
            }
            Err(e) => error!("dev control socket unavailable: {e}"),
        }
        app.insert_resource(Requests(Mutex::new(rx)))
            .init_resource::<PendingWaits>()
            .add_systems(Update, (handle_requests, release_waits).chain());
    }
}

/// A parsed request and where its reply goes.
struct Request {
    line: String,
    reply: Sender<String>,
}

#[derive(Resource)]
struct Requests(Mutex<Receiver<Request>>);

/// Removes the socket file when the app (and with it this resource) is dropped.
#[derive(Resource)]
struct SocketFile(PathBuf);

impl Drop for SocketFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[derive(Resource, Default)]
struct PendingWaits(Vec<(u32, Sender<String>)>);

fn socket_path() -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(
        || {
            PathBuf::from(format!(
                "/tmp/procscape-{}",
                rustix::process::getuid().as_raw()
            ))
        },
        PathBuf::from,
    );
    runtime.join("procscape").join("viewer-dev.sock")
}

/// Binds the socket and spawns the accept loop. Fails if another viewer holds the socket.
fn serve(path: &Path, tx: Sender<Request>) -> std::io::Result<PathBuf> {
    let dir = path.parent().expect("socket path has a parent");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AddrInUse,
                format!("another viewer is listening on {}", path.display()),
            ));
        }
        fs::remove_file(path)?;
    }
    let listener = UnixListener::bind(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    let uid = rustix::process::getuid();
    thread::Builder::new()
        .name("dev-control".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let same_user = rustix::net::sockopt::socket_peercred(&stream)
                    .is_ok_and(|cred| cred.uid == uid);
                if !same_user {
                    continue;
                }
                let tx = tx.clone();
                let _ = thread::Builder::new()
                    .name("dev-conn".into())
                    .spawn(move || connection(stream, &tx));
            }
        })?;
    Ok(path.to_path_buf())
}

/// Serves one client: one request per line, one reply per line, in order.
fn connection(stream: UnixStream, tx: &Sender<Request>) {
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        let (reply_tx, reply_rx) = mpsc::channel();
        if tx
            .send(Request {
                line,
                reply: reply_tx,
            })
            .is_err()
        {
            return;
        }
        let Ok(reply) = reply_rx.recv() else { return };
        if writeln!(writer, "{reply}").is_err() {
            return;
        }
    }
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

fn parse_floats(words: &[&str]) -> Option<Vec<f32>> {
    words.iter().map(|w| w.parse().ok()).collect()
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
        let words: Vec<&str> = line.split_whitespace().collect();
        let response = match words.as_slice() {
            ["ping"] => Some(r#"{"ok":true}"#.to_string()),
            ["state"] => {
                let fps = diagnostics
                    .get(&FrameTimeDiagnosticsPlugin::FPS)
                    .and_then(bevy::diagnostic::Diagnostic::smoothed)
                    .unwrap_or(0.0);
                let camera = cameras.single().map_or_else(
                    |_| "null".to_string(),
                    |o| {
                        format!(
                            r#"{{"yaw":{},"pitch":{},"distance":{},"target":[{},{},{}]}}"#,
                            o.yaw, o.pitch, o.distance, o.target.x, o.target.y, o.target.z
                        )
                    },
                );
                Some(format!(
                    r#"{{"ok":true,"frame":{},"fps":{fps:.1},"towers":{},"entities":{},"camera":{camera}}}"#,
                    frame.0,
                    towers.iter().count(),
                    entities.iter().count(),
                ))
            }
            ["wait", n] => match n.parse::<u32>() {
                Ok(n) => {
                    waits.0.push((frame.0.wrapping_add(n), reply.clone()));
                    None
                }
                Err(e) => Some(error_reply(&format!("wait: {e}"))),
            },
            ["screenshot", path] => {
                let path = PathBuf::from(path);
                if path.is_absolute() {
                    let reply = reply.clone();
                    commands.spawn(Screenshot(target.0.clone())).observe(
                        move |captured: On<ScreenshotCaptured>| {
                            let (width, height) = (captured.width(), captured.height());
                            let mut save = save_to_disk(path.clone());
                            save(captured);
                            let _ = reply.send(if path.is_file() {
                                format!(
                                    r#"{{"ok":true,"path":{},"width":{width},"height":{height}}}"#,
                                    json_string(&path.to_string_lossy())
                                )
                            } else {
                                error_reply("screenshot was not written; see viewer log")
                            });
                        },
                    );
                    None
                } else {
                    Some(error_reply("screenshot path must be absolute"))
                }
            }
            ["orbit", rest @ ..] => match (parse_floats(rest), cameras.single_mut()) {
                (Some(v), Ok(mut orbit)) if v.len() == 3 || v.len() == 6 => {
                    orbit.yaw = v[0];
                    orbit.pitch = v[1];
                    orbit.distance = v[2];
                    if v.len() == 6 {
                        orbit.target = Vec3::new(v[3], v[4], v[5]);
                    }
                    Some(r#"{"ok":true}"#.to_string())
                }
                _ => Some(error_reply(
                    "usage: orbit <yaw> <pitch> <distance> [<x> <y> <z>]",
                )),
            },
            ["quit"] => {
                exit.write(AppExit::Success);
                Some(r#"{"ok":true}"#.to_string())
            }
            _ => Some(error_reply(&format!("unknown request: {line}"))),
        };
        if let Some(response) = response {
            let _ = reply.send(response);
        }
    }
}

fn release_waits(mut waits: ResMut<PendingWaits>, frame: Res<FrameCount>) {
    waits.0.retain(|(due, reply)| {
        if frame.0 >= *due {
            let _ = reply.send(format!(r#"{{"ok":true,"frame":{}}}"#, frame.0));
            false
        } else {
            true
        }
    });
}

/// Sends one request to a running viewer and prints its reply.
pub fn client(request: &str) -> AppExit {
    let path = socket_path();
    let result = (|| -> std::io::Result<String> {
        let mut stream = UnixStream::connect(&path)?;
        writeln!(stream, "{request}")?;
        let mut reply = String::new();
        BufReader::new(stream).read_line(&mut reply)?;
        Ok(reply)
    })();
    match result {
        Ok(reply) => {
            print!("{reply}");
            if reply.starts_with(r#"{"ok":true"#) {
                AppExit::Success
            } else {
                AppExit::error()
            }
        }
        Err(e) => {
            eprintln!("cannot reach viewer at {}: {e}", path.display());
            AppExit::error()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::json_string;

    #[test]
    fn should_escape_quotes_backslashes_and_controls() {
        assert_eq!(json_string(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(json_string("line\nbreak"), r#""line\u000abreak""#);
    }

    #[test]
    fn should_pass_plain_text_through() {
        assert_eq!(json_string("/tmp/shot.png"), r#""/tmp/shot.png""#);
    }
}

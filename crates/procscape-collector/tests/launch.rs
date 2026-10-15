//! `--viewer` end to end, unprivileged (ADR-402 decision 3 (a)).
//!
//! An unprivileged run drops to the ids it already holds, so the whole launch can run
//! here: the socket pair, the launch child, its read-back of its own status, the path
//! checks, the descriptor sweep and the exec. A root-owned system binary stands in for the
//! installed viewer, since this test cannot install one. What only a privileged run shows
//! (the drop from root, `SUDO_UID`) is covered by the unit tests' fixtures.

use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, Instant},
};

const COLLECTOR: &str = env!("CARGO_BIN_EXE_procscape-collector");

/// Runs the collector with `args`, failing the test if it runs past a minute.
fn run(args: &[&str]) -> Output {
    let mut child = Command::new(COLLECTOR)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_mins(1);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            panic!("the collector did not exit with its viewer");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

fn system_binary(name: &str) -> PathBuf {
    ["/usr/bin", "/bin"]
        .iter()
        .map(|d| Path::new(d).join(name))
        .find(|p| p.exists())
        .unwrap_or_else(|| panic!("no {name} on this host"))
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn peer_launch_should_exit_when_the_viewer_exits() {
    let viewer = system_binary("true");
    let out = run(&["--interval", "0.2", "--viewer", viewer.to_str().unwrap()]);
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn peer_launch_should_fail_when_the_viewer_fails() {
    let viewer = system_binary("false");
    let out = run(&["--interval", "0.2", "--viewer", viewer.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("the viewer exited"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn peer_launch_should_refuse_a_relative_path() {
    let out = run(&["--viewer", "procscape"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("absolute"), "{}", stderr(&out));
}

#[test]
fn peer_launch_should_refuse_a_viewer_the_user_can_write() {
    let dir = std::env::temp_dir().join(format!("procscape-launch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let viewer = dir.join("procscape");
    std::fs::copy(system_binary("true"), &viewer).unwrap();
    let out = run(&["--interval", "0.2", "--viewer", viewer.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("refused"), "{}", stderr(&out));

    // A root-owned binary reached through a link the user can write is resolved first, and
    // so judged by where it really lives.
    let link = dir.join("link");
    std::os::unix::fs::symlink(system_binary("true"), &link).unwrap();
    let out = run(&["--interval", "0.2", "--viewer", link.to_str().unwrap()]);
    assert!(out.status.success(), "{}", stderr(&out));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn peer_launch_should_bind_no_socket_file() {
    // The run is pointed at a private directory: a socket file there would be the
    // collector's, and none appears.
    let dir = std::env::temp_dir().join(format!("procscape-nosock-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let viewer = system_binary("true");
    let out = Command::new(COLLECTOR)
        .args(["--interval", "0.2", "--viewer", viewer.to_str().unwrap()])
        .env("PROCSCAPE_SOCKET", dir.join("collector.sock"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    std::fs::remove_dir_all(dir).unwrap();
}

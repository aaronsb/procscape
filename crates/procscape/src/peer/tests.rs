//! Tests of [`super`].

use std::{
    io,
    os::fd::IntoRawFd,
    os::unix::net::UnixStream,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use super::*;

/// A collector's status under `sudo`: every id 0, `CapEff` full, no ambient set.
const SUDO_STATUS: &str = "Name:\tprocscape-colle\nUid:\t0\t0\t0\t0\nGid:\t0\t0\t0\t0\nCapEff:\t000001ffffffffff\nCapAmb:\t0000000000000000\n";
/// A collector's status under `setpriv --reuid ... --ambient-caps`: the user's ids, ptrace
/// and read-search, effective and ambient.
const SETPRIV_STATUS: &str = "Name:\tprocscape-colle\nUid:\t1000\t1000\t1000\t1000\nGid:\t1000\t1000\t1000\t1000\nCapEff:\t0000000000080004\nCapAmb:\t0000000000080004\n";

fn server(cred: (u32, u32, u32), status: &str) -> Server<'_> {
    Server {
        cred,
        hello_pid: 4242,
        own_uid: 1000,
        status,
    }
}

#[test]
fn peer_viewer_should_accept_a_collector_under_sudo_or_setpriv() {
    check_server(&server((4242, 0, 0), SUDO_STATUS)).unwrap();
    check_server(&server((4242, 1000, 1000), SETPRIV_STATUS)).unwrap();
}

#[test]
fn peer_viewer_should_refuse_an_impostor_socket() {
    let refused = |s: Server<'_>, why: &str| {
        let err = check_server(&s).unwrap_err();
        assert!(err.contains(why), "{err}");
    };
    // A pid that is not the one Hello named.
    refused(server((4243, 0, 0), SUDO_STATUS), "names pid");
    // Another user.
    refused(server((4242, 1001, 1001), SETPRIV_STATUS), "uid 1001");
    // A program of the user, holding no capability.
    let plain = SETPRIV_STATUS.replace("0000000000080004", "0000000000000000");
    refused(server((4242, 1000, 1000), &plain), "CAP_SYS_PTRACE");
    // cap_dac_read_search alone is not enough.
    let no_ptrace = SETPRIV_STATUS.replace("0000000000080004", "0000000000000004");
    refused(server((4242, 1000, 1000), &no_ptrace), "CAP_SYS_PTRACE");
    // It listened as the user, then ran a setuid binary to borrow root's capabilities.
    let borrowed = "Name:\tprocscape-colle\nUid:\t1000\t0\t0\t0\nGid:\t1000\t1000\t1000\t1000\nCapEff:\t000001ffffffffff\n";
    refused(server((4242, 1000, 1000), borrowed), "now runs with uids");
    // ... or one that set every uid to root after listening as the user.
    refused(
        server((4242, 1000, 1000), SUDO_STATUS),
        "now runs with uids",
    );
    // A setgid binary.
    let setgid = SETPRIV_STATUS.replace("Gid:\t1000\t1000\t1000\t1000", "Gid:\t1000\t5\t5\t5");
    refused(server((4242, 1000, 1000), &setgid), "mixed gids");
    // It listened as the user, then exec'd a binary carrying file capability
    // cap_sys_ptrace: every id stays the user's and CapEff gains ptrace, but that exec
    // cleared the ambient set.
    let file_cap = SETPRIV_STATUS.replace("CapAmb:\t0000000000080004", "CapAmb:\t0000000000000000");
    refused(server((4242, 1000, 1000), &file_cap), "ambient");
    let no_amb = SETPRIV_STATUS.replace("CapAmb:\t0000000000080004\n", "");
    refused(server((4242, 1000, 1000), &no_amb), "does not parse");
    refused(server((4242, 0, 0), "garbage"), "does not parse");
}

#[test]
fn peer_viewer_should_refuse_this_test_run_as_a_server() {
    // A real server of this user: no capabilities, so refused before any code is asked for.
    let (a, _b) = UnixStream::pair().unwrap();
    let err = verify_server(&a, std::process::id()).unwrap_err();
    assert!(err.contains("CAP_SYS_PTRACE"), "{err}");
}

#[test]
fn peer_viewer_should_tell_an_x11_session() {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |k: &str| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| (*v).to_owned())
        }
    };
    assert!(x11(env(&[("DISPLAY", ":0")])));
    assert!(x11(env(&[
        ("XDG_SESSION_TYPE", "x11"),
        ("WAYLAND_DISPLAY", "wayland-0")
    ])));
    assert!(x11(env(&[
        ("WINIT_UNIX_BACKEND", "x11"),
        ("WAYLAND_DISPLAY", "wayland-0")
    ])));
    assert!(x11(env(&[("WAYLAND_DISPLAY", ""), ("DISPLAY", ":0")])));
    assert!(!x11(env(&[
        ("WAYLAND_DISPLAY", "wayland-0"),
        ("DISPLAY", ":0"),
        ("XDG_SESSION_TYPE", "wayland")
    ])));
    assert!(!x11(env(&[("WAYLAND_DISPLAY", "wayland-0")])));
    assert!(!x11(env(&[])), "headless");
}

#[test]
fn peer_viewer_should_tell_the_backend_winit_chose() {
    assert_eq!(
        Backend::of_display_handle("Xlib(XlibDisplayHandle { display: Some(0x1), screen: 0 })"),
        Backend::X11
    );
    assert_eq!(
        Backend::of_display_handle("Xcb(XcbDisplayHandle { connection: Some(0x1), screen: 0 })"),
        Backend::X11
    );
    assert_eq!(
        Backend::of_display_handle("Wayland(WaylandDisplayHandle { display: 0x1 })"),
        Backend::Wayland
    );
    assert_eq!(Backend::of_display_handle("Drm(..)"), Backend::Other);
}

#[test]
fn peer_viewer_should_read_its_tracer() {
    assert_eq!(tracer_of("Name:\tprocscape\nTracerPid:\t0\n"), Some(0));
    assert_eq!(tracer_of("TracerPid:\t4242\n"), Some(4242));
    assert_eq!(tracer_of("Name:\tprocscape\n"), None);
    assert_eq!(tracer(), Ok(0), "this test run is not traced");
}

#[test]
fn peer_viewer_should_read_a_typed_code() {
    assert_eq!(parse_code("7K3M-9QXZ\n"), Some(*b"7K3M9QXZ"));
    assert_eq!(parse_code("7k3m 9qxz"), Some(*b"7K3M9QXZ"));
    assert_eq!(parse_code("O1IL2345"), Some(*b"01112345"));
    assert_eq!(parse_code("7K3M9QX"), None, "too short");
    assert_eq!(parse_code("7K3M9QXZZ"), None, "too long");
    assert_eq!(parse_code("7K3M9QXU"), None, "U is not in the alphabet");
    assert_eq!(parse_code("7K3M9QX!"), None);
}

#[test]
fn peer_viewer_should_adopt_its_socket_pair_close_on_exec() {
    let (ours, theirs) = UnixStream::pair().unwrap();
    rustix::io::fcntl_setfd(&theirs, rustix::io::FdFlags::empty()).unwrap();
    let fd = theirs.into_raw_fd();
    let adopted = adopt(fd).unwrap();
    assert!(
        rustix::io::fcntl_getfd(&adopted)
            .unwrap()
            .contains(rustix::io::FdFlags::CLOEXEC)
    );
    // It is the pair's end: what one side writes, the other reads.
    io::Write::write_all(&mut &ours, b"x").unwrap();
    let mut byte = [0];
    io::Read::read_exact(&mut &adopted, &mut byte).unwrap();
    assert_eq!(&byte, b"x");
}

#[test]
fn peer_viewer_should_refuse_a_descriptor_that_is_not_a_socket() {
    assert!(adopt(0).is_err());
    assert!(adopt(2).is_err());
    assert!(adopt(i32::MAX).is_err(), "not open");
    let file = std::fs::File::open("/proc/self/status").unwrap();
    let fd = std::os::fd::AsRawFd::as_raw_fd(&file);
    let err = adopt(fd).unwrap_err();
    assert!(err.contains("not a socket"), "{err}");
}

#[test]
fn peer_viewer_should_keep_a_closed_dev_gate_closed() {
    let gate = DevGate::closed();
    let opened = gate.open_with(|| panic!("a closed gate opens nothing"));
    assert!(!opened.unwrap());
    gate.close().unwrap();
}

#[test]
fn peer_viewer_should_close_an_open_dev_socket_once_and_for_good() {
    let gate = DevGate::open();
    let closes = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&closes);
    assert!(
        gate.open_with(|| Ok(Box::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })))
        .unwrap()
    );
    gate.close().unwrap();
    gate.close().unwrap();
    assert_eq!(closes.load(Ordering::SeqCst), 1);
    assert!(!gate.open_with(|| panic!("closed for good")).unwrap());
}

#[test]
fn peer_viewer_should_report_a_failed_close() {
    let gate = DevGate::open();
    gate.open_with(|| Ok(Box::new(|| Err(io::Error::other("still listening")))))
        .unwrap();
    assert!(gate.close().is_err());
    assert!(
        !gate.open_with(|| panic!("closed even so")).unwrap(),
        "a failed close still leaves the gate closed"
    );
}

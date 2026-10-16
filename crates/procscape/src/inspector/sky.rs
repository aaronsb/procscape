//! The sky's panels (ADR-305 §4, ADR-307): an endpoint's and a cloud's.
//!
//! An endpoint's panel says what the kernel printed of it, its protocol, address and port, or
//! for a client the local port it reached, with the processes connected to it and their
//! connections, and when the viewer first saw it. A cloud's says its key, each square's
//! address block with the endpoints in it, and the endpoints and connections in all. Nothing
//! is named beyond what the collector read: no host name is looked up.

use bevy_egui::egui;
use procscape_protocol::{ProcessId, Role};

use crate::sky::{
    CloudKey, DrawnCloud, DrawnEndpoint,
    book::{HOLD_SECONDS, IDLE_SECONDS},
};

/// An endpoint panel's title.
#[must_use]
pub fn endpoint_title(e: &DrawnEndpoint) -> String {
    e.text.clone()
}

/// A cloud panel's title.
#[must_use]
pub fn cloud_title(key: CloudKey) -> String {
    format!("cloud · {key}")
}

/// A span of seconds, coarsely.
fn ago(seconds: f64) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let s = seconds.max(0.0) as u64;
    match s {
        0..60 => format!("{s} s ago"),
        60..3600 => format!("{} min ago", s / 60),
        _ => format!("{} h ago", s / 3600),
    }
}

/// An endpoint panel's rows, label and value, then its process rows, each a name with its
/// connections, then its notes. `name` gives a process's name while its tower stands.
#[must_use]
pub fn endpoint_text(
    e: &DrawnEndpoint,
    now: f64,
    name: impl Fn(ProcessId) -> Option<String>,
) -> (Vec<(&'static str, String)>, Vec<String>, Vec<String>) {
    let k = &e.key;
    let mut rows = vec![
        (
            "Role",
            match k.role {
                Role::Service => "service: a port processes here connected to".to_owned(),
                Role::Client => "client: connected to a port served here".to_owned(),
            },
        ),
        ("Protocol", k.transport.label().to_owned()),
        ("Address", k.addr.to_string()),
    ];
    rows.push(match k.role {
        Role::Service => ("Port", k.port.to_string()),
        Role::Client => (
            "Port reached",
            format!("{}/{}", k.transport.label(), k.port),
        ),
    });
    rows.push(("Connections", e.connections.to_string()));
    rows.push(("First seen", ago(now - e.since)));
    let holders = e
        .holders
        .iter()
        .map(|&(id, n)| {
            let who = name(id).unwrap_or_else(|| "process".to_owned());
            format!("{who} · {} ×{n}", id.pid)
        })
        .collect();
    let mut notes = Vec::new();
    if e.gone {
        notes.push(format!(
            "Gone from the last scan: it holds its vertex for {HOLD_SECONDS:.0} s."
        ));
    }
    if k.role == Role::Client {
        notes.push("A client's own port changes with every connection and is not kept.".to_owned());
    }
    notes.push("What the kernel printed; nothing is looked up about what serves it.".to_owned());
    (rows, holders, notes)
}

/// A cloud panel's rows, then one row per square: its block and its endpoints.
#[must_use]
pub fn cloud_text(c: &DrawnCloud) -> (Vec<(&'static str, String)>, Vec<String>, Vec<String>) {
    let rows = vec![
        ("Key", c.key.to_string()),
        ("Squares", c.squares.len().to_string()),
        ("Endpoints", c.endpoints().to_string()),
        ("Connections", c.connections.to_string()),
    ];
    let squares = c
        .squares
        .iter()
        .map(|s| match s.endpoints {
            0 => format!("{} · idle", s.block),
            n => format!("{} · {n}", s.block),
        })
        .collect();
    let notes = vec![format!(
        "A square stays while its block has endpoints and for {IDLE_SECONDS:.0} s after, and \
         never leaves when that would split the cloud; R lays the clouds out again."
    )];
    (rows, squares, notes)
}

/// Draws a panel's rows, a heading and its list, and its notes.
pub fn contents(
    ui: &mut egui::Ui,
    (rows, list, notes): (Vec<(&'static str, String)>, Vec<String>, Vec<String>),
    heading: &str,
) {
    egui::Grid::new("sky").num_columns(2).show(ui, |ui| {
        for (label, value) in rows {
            ui.weak(label);
            ui.label(value);
            ui.end_row();
        }
    });
    if !list.is_empty() {
        ui.separator();
        ui.weak(heading);
        for line in list {
            ui.label(line);
        }
    }
    for note in notes {
        ui.weak(note);
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};

    use bevy::math::{IVec2, Vec3};
    use procscape_protocol::{EndpointKey, Transport};

    use super::*;
    use crate::sky::{Block, DrawnSquare};

    fn id(pid: u32) -> ProcessId {
        ProcessId {
            pid,
            start_ticks: 1,
        }
    }

    #[test]
    fn should_tell_an_endpoint_by_what_the_kernel_printed_and_who_connects() {
        let key = EndpointKey {
            role: Role::Client,
            transport: Transport::Tcp,
            addr: IpAddr::V4(Ipv4Addr::new(198, 51, 100, 20)),
            port: 22,
        };
        let e = DrawnEndpoint {
            id: 4,
            key,
            cloud: CloudKey::Port(22),
            vertex: Vec3::ZERO,
            scale: 1.0,
            connections: 3,
            holders: vec![(id(900), 2), (id(901), 1)],
            text: key.label(),
            since: 10.0,
            gone: false,
        };
        let (rows, holders, notes) =
            endpoint_text(&e, 130.0, |p| (p.pid == 900).then(|| "sshd-session".into()));
        assert_eq!(endpoint_title(&e), "client 198.51.100.20 -> tcp/22");
        assert!(rows.contains(&("Address", "198.51.100.20".to_owned())));
        assert!(rows.contains(&("Port reached", "tcp/22".to_owned())));
        assert!(rows.contains(&("First seen", "2 min ago".to_owned())));
        assert_eq!(holders, ["sshd-session · 900 ×2", "process · 901 ×1"]);
        assert!(notes.iter().any(|n| n.contains("not kept")));
    }

    #[test]
    fn should_list_a_clouds_squares_by_block() {
        let block = Block::of(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7)));
        let c = DrawnCloud {
            key: CloudKey::Port(443),
            squares: vec![
                DrawnSquare {
                    cell: IVec2::ZERO,
                    block,
                    endpoints: 3,
                },
                DrawnSquare {
                    cell: IVec2::X,
                    block,
                    endpoints: 0,
                },
            ],
            connections: 9,
        };
        let (rows, squares, _) = cloud_text(&c);
        assert_eq!(cloud_title(c.key), "cloud · port 443");
        assert!(rows.contains(&("Endpoints", "3".to_owned())));
        assert_eq!(squares, ["203.0.113.0/24 · 3", "203.0.113.0/24 · idle"]);
    }
}

//! The demo's synthetic ends (ADR-303): a desktop's servers listening, peers out of sight,
//! sockets in a container's unread namespace and connections off the host, so every terminal
//! class and every state of reading descriptors shows without a collector.

use procscape_layout::Node;
use procscape_protocol::{
    Ends, FdState, Listening, Port, PortProto, PortScope, ProcessId, Unpaired,
};

/// A listening port.
fn port(proto: PortProto, port: u16, scope: PortScope) -> Port {
    Port { proto, port, scope }
}

/// Synthetic ends shaped like a desktop's, so every terminal class shows: servers listening,
/// peers out of sight, sockets in a container's unread namespace, and connections off the
/// host; and every state of reading descriptors.
#[allow(clippy::too_many_lines)] // a table of synthetic ends, one entry per process
pub(crate) fn ends(nodes: &[Node]) -> Vec<(ProcessId, Ends)> {
    use PortProto::{Tcp, Tcp6, Udp, Udp6};
    use PortScope::{Any, Loopback};
    let nth = |name: &str, k: usize| nodes.iter().filter(|n| n.name == name).nth(k).map(|n| n.id);
    let first = |name: &str| nth(name, 0);
    let listening = |unix, inet| Listening { unix, inet };
    let unpaired = |unix, pipe, inet| Unpaired { unix, pipe, inet };
    let mut out = vec![
        (
            first("sshd"),
            Ends {
                listening: listening(0, 2),
                ports: vec![port(Tcp, 22, Any), port(Tcp6, 22, Any)],
                ..Ends::default()
            },
        ),
        (
            first("NetworkManager"),
            Ends {
                listening: listening(1, 0),
                unpaired: unpaired(2, 0, 1),
                off_host: 3,
                ..Ends::default()
            },
        ),
        (
            // A resolver's client port in the ephemeral range is never named on a label.
            first("avahi-daemon"),
            Ends {
                listening: listening(0, 3),
                ports: vec![
                    port(Udp, 5353, Any),
                    port(Udp, 45_811, Any),
                    port(Udp6, 5353, Any),
                ],
                ..Ends::default()
            },
        ),
        (
            first("containerd"),
            Ends {
                listening: listening(2, 0),
                unplaced: 6,
                tables_cut: true,
                ..Ends::default()
            },
        ),
        (
            first("kwin_wayland"),
            Ends {
                listening: listening(3, 0),
                unpaired: unpaired(5, 0, 0),
                ..Ends::default()
            },
        ),
        (
            // The second shell's terminal and shell, whose pids the guide's shots use.
            nth("konsole", 1),
            Ends {
                unpaired: unpaired(0, 2, 0),
                ..Ends::default()
            },
        ),
        (
            nth("zsh", 1),
            Ends {
                unpaired: unpaired(0, 1, 0),
                ..Ends::default()
            },
        ),
        (
            first("code"),
            Ends {
                listening: listening(0, 6),
                ports: vec![
                    port(Tcp, 3000, Loopback),
                    port(Tcp, 5173, Loopback),
                    port(Tcp, 8080, Any),
                    port(Tcp6, 9229, Loopback),
                ],
                ports_left: 2,
                unpaired: unpaired(0, 1, 2),
                unplaced: 3,
                off_host: 12,
                relations_left: 4,
                fds: FdState::Cut,
                ..Ends::default()
            },
        ),
        (
            first("chrome"),
            Ends {
                unpaired: unpaired(1, 0, 0),
                off_host: 37,
                ..Ends::default()
            },
        ),
        (first("chrome/3"), Ends::not_yet_read()),
        (
            first("baloo_file"),
            Ends {
                fds: FdState::Unreadable,
                ..Ends::default()
            },
        ),
    ]
    .into_iter()
    .filter_map(|(id, ends)| Some((id?, ends)))
    .collect::<Vec<_>>();
    out.sort_unstable_by_key(|(id, _)| *id);
    out
}

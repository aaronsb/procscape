//! Relations between processes and the ends of sockets that form none (ADR-200, SPEC §3).
//!
//! A relation joins two processes by kind and stands for every kernel object of that kind
//! between them. A socket that forms no relation ends in a terminal, which travels as a
//! count in its process's [`Ends`]. No path, remote address or port, or inode travels: the
//! only port sent is a listening socket's own, with a scope in place of its address.

use serde::{Deserialize, Serialize};

use crate::ProcessId;

/// What joins two processes, in the order the viewer's trays lay buses (SPEC §9).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum RelationKind {
    /// A connected unix socket pair.
    Unix,
    /// A pipe or FIFO, from writer to reader.
    Pipe,
    /// A TCP or UDP socket pair on this host.
    Inet,
    /// Memory mapped shared, at least one holder writably.
    Shared,
}

impl RelationKind {
    /// Every kind, in tray order.
    pub const ALL: [Self; 4] = [Self::Unix, Self::Pipe, Self::Inet, Self::Shared];

    /// A short name for logs.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Unix => "unix",
            Self::Pipe => "pipe",
            Self::Inet => "inet",
            Self::Shared => "shared",
        }
    }
}

/// What identifies a relation: its two ends and its kind.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct RelationKey {
    /// First end: a pipe's writer, otherwise the lower identity.
    pub a: ProcessId,
    /// Second end.
    pub b: ProcessId,
    /// Kind.
    pub kind: RelationKind,
}

/// One relation per pair of processes and kind (ADR-200 decision 5).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Relation {
    /// First end: a pipe's writer, otherwise the lower identity.
    pub a: ProcessId,
    /// Second end.
    pub b: ProcessId,
    /// Kind.
    pub kind: RelationKind,
    /// How many kernel objects it stands for.
    pub count: u32,
    /// True only when every object behind it was inferred rather than confirmed.
    pub candidate: bool,
}

impl Relation {
    /// The relation's key.
    #[must_use]
    pub fn key(&self) -> RelationKey {
        RelationKey {
            a: self.a,
            b: self.b,
            kind: self.kind,
        }
    }
}

/// Listening sockets by kind.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Listening {
    /// Unix sockets in state `LISTEN`.
    pub unix: u32,
    /// TCP sockets in `LISTEN` and bound, unconnected UDP sockets.
    pub inet: u32,
}

/// Sockets and pipe ends whose other side no readable process holds, by kind.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Unpaired {
    /// Unix sockets.
    pub unix: u32,
    /// Pipe ends.
    pub pipe: u32,
    /// TCP and UDP sockets.
    pub inet: u32,
}

/// The table a listening socket's row came from.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum PortProto {
    /// `/proc/net/tcp`.
    Tcp,
    /// `/proc/net/tcp6`.
    Tcp6,
    /// `/proc/net/udp`.
    Udp,
    /// `/proc/net/udp6`.
    Udp6,
}

impl PortProto {
    /// The table's name, as in `tcp/22`.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Tcp6 => "tcp6",
            Self::Udp => "udp",
            Self::Udp6 => "udp6",
        }
    }
}

/// Where a listening socket listens, in place of its local address.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum PortScope {
    /// `127.0.0.0/8`, `::1` and their IPv4-mapped forms: this host only.
    Loopback,
    /// `0.0.0.0` or `::`: every address.
    Any,
    /// One other address.
    Specific,
}

impl PortScope {
    /// A short name for logs.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Loopback => "loopback",
            Self::Any => "any",
            Self::Specific => "specific",
        }
    }
}

/// One listening inet socket's protocol, port and scope.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Port {
    /// The table it came from.
    pub proto: PortProto,
    /// Its local port.
    pub port: u16,
    /// Where it listens.
    pub scope: PortScope,
}

/// Most ports one process's [`Ends`] carries; [`Ends::ports_left`] counts the rest.
pub const MAX_PORTS: usize = 64;

/// Whether a process's descriptors were read in the last relations scan.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FdState {
    /// Every descriptor was read.
    #[default]
    Read,
    /// More descriptors than the collector reads per process; the rest were left out.
    Cut,
    /// The descriptor table could not be read.
    Unreadable,
    /// The process started after the last scan.
    NotYetRead,
}

/// A process's sockets that form no relation, counted by terminal class (ADR-200
/// decision 9), and whether its descriptors were read. The default says nothing: no
/// terminal, descriptors read.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Ends {
    /// Listening sockets.
    pub listening: Listening,
    /// TCP and UDP sockets talking to another machine.
    pub off_host: u32,
    /// Sockets and pipe ends whose other side no readable process holds, or, under
    /// `--conceal`, whose relation was withheld.
    pub unpaired: Unpaired,
    /// Sockets of a process whose network namespace could not be read.
    pub unplaced: u32,
    /// Listening inet sockets, distinct, sorted by protocol, port and scope, at most
    /// [`MAX_PORTS`].
    pub ports: Vec<Port>,
    /// Distinct ports past [`MAX_PORTS`] that were left out.
    pub ports_left: u32,
    /// Whether the descriptors were read.
    pub fds: FdState,
}

impl Ends {
    /// Whether there is nothing to say: no terminal and every descriptor read.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Ends saying only that the descriptors were not read yet.
    #[must_use]
    pub fn not_yet_read() -> Self {
        Self {
            fds: FdState::NotYetRead,
            ..Self::default()
        }
    }

    /// Sets [`Ends::ports`] and [`Ends::ports_left`] from every listening port seen,
    /// duplicates included.
    pub fn set_ports(&mut self, mut ports: Vec<Port>) {
        ports.sort_unstable();
        ports.dedup();
        self.ports_left = u32::try_from(ports.len().saturating_sub(MAX_PORTS)).unwrap_or(u32::MAX);
        ports.truncate(MAX_PORTS);
        self.ports = ports;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_keep_the_lowest_64_distinct_ports_and_count_the_rest() {
        let mut ends = Ends::default();
        let mut ports: Vec<Port> = (0..100u16)
            .rev()
            .map(|n| Port {
                proto: PortProto::Udp,
                port: 40_000 + n,
                scope: PortScope::Any,
            })
            .collect();
        let ssh = Port {
            proto: PortProto::Tcp,
            port: 22,
            scope: PortScope::Any,
        };
        ports.extend([ssh, ssh]);
        ends.set_ports(ports);
        assert_eq!(ends.ports.len(), MAX_PORTS);
        assert_eq!(
            ends.ports[0], ssh,
            "tcp sorts ahead of a crowd of udp ports"
        );
        assert_eq!(ends.ports[1].port, 40_000);
        assert_eq!(ends.ports_left, 101 - 64);
    }

    #[test]
    fn should_say_nothing_by_default() {
        assert!(Ends::default().is_empty());
        assert!(!Ends::not_yet_read().is_empty());
    }
}

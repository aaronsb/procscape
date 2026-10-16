//! Relations between processes and the ends of sockets that form none (ADR-200, SPEC §3).
//!
//! A relation joins two processes by kind and stands for every kernel object of that kind
//! between them. A socket that forms no relation ends in a terminal, which travels as a
//! count in its process's [`Ends`]. No path or inode travels. The only local port sent is a
//! listening socket's own, with a scope in place of its address; the far ends of connections
//! off the host travel as ids into the endpoint table ([`crate::sky`], ADR-202).

use serde::{Deserialize, Serialize};

use crate::{
    ProcessId,
    sky::{BridgedCount, EndpointCount},
};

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

/// The most bytes one [`Relation`] encodes to: two identities at their widest, a kind, a
/// count and a flag.
pub const MAX_RELATION_BYTES: usize = 38;

/// The most bytes one process's [`Ends`] with its identity encodes to, at [`MAX_PORTS`]
/// ports, [`crate::sky::MAX_ENDPOINTS_PER_PROCESS`] endpoints and [`crate::sky::MAX_BRIDGES`] bridged counts.
pub const MAX_ENDS_BYTES: usize = 1700;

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
    /// No scan has read the descriptors since the process started or changed: it started,
    /// became the user's own, or had its stored descriptors dropped (after an exec, an
    /// identity change or the cap on what is stored), and no scan since produced its ends,
    /// as one cut short by its operation budget does not. Its other counts stand.
    NotYetRead,
}

/// A process's sockets that form no relation, counted by terminal class (ADR-200
/// decision 9), and whether its descriptors were read. The default says nothing: no
/// terminal, descriptors read.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Ends {
    /// Listening sockets.
    pub listening: Listening,
    /// TCP and UDP sockets talking to another machine: those counted in `endpoints`, and
    /// those past them in `endpoints_left`. Connections on a local bridge's network are in
    /// `bridged` instead (ADR-202 decision 2).
    pub off_host: u32,
    /// Sockets and pipe ends whose other side no readable process holds; under `--conceal`,
    /// none of the user's own processes. After a cut pass, for a process the last complete
    /// scan did not cover, the count comes from the pass over the user's own processes and
    /// may count a peer held by another user's process as unpaired.
    pub unpaired: Unpaired,
    /// Sockets the unix dump does not name, of a process whose network namespace could not
    /// be read or whose namespace's tables were not read.
    pub unplaced: u32,
    /// Listening inet sockets, distinct, sorted by protocol, port and scope, at most
    /// [`MAX_PORTS`].
    pub ports: Vec<Port>,
    /// Distinct ports left out: past [`MAX_PORTS`], or past the scan's cap on ports.
    pub ports_left: u32,
    /// Relations of this process left out: past the cap per process and kind, or past
    /// the scan's cap on relations.
    pub relations_left: u32,
    /// The endpoints its off-host connections reach, with its connections to each, ordered
    /// by count and then id, at most [`crate::sky::MAX_ENDPOINTS_PER_PROCESS`] (ADR-202 decision 2).
    pub endpoints: Vec<EndpointCount>,
    /// Distinct endpoints left out: past [`crate::sky::MAX_ENDPOINTS_PER_PROCESS`], or not entered
    /// because the endpoint table was full.
    pub endpoints_left: u32,
    /// Its connections per local bridge, by the bridge's index, at most [`crate::sky::MAX_BRIDGES`]
    /// (ADR-202 decision 3).
    pub bridged: Vec<BridgedCount>,
    /// The process's network namespace's TCP and UDP tables were cut at their limit, so
    /// its inet counts may be short.
    pub tables_cut: bool,
    /// The unpaired counts are the last complete scan's: a later pass ran out of
    /// operations, and the pass over the user's own processes that followed cannot see the
    /// other users' holdings those counts depend on.
    pub unpaired_stale: bool,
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
    /// duplicates included, keeping at most `room` of them (and never more than
    /// [`MAX_PORTS`]). Returns how many were kept.
    pub fn set_ports(&mut self, mut ports: Vec<Port>, room: usize) -> usize {
        ports.sort_unstable();
        ports.dedup();
        let keep = ports.len().min(room).min(MAX_PORTS);
        self.ports_left = u32::try_from(ports.len() - keep).unwrap_or(u32::MAX);
        ports.truncate(keep);
        self.ports = ports;
        keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sky::{MAX_BRIDGES, MAX_ENDPOINTS_PER_PROCESS};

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
        assert_eq!(ends.set_ports(ports.clone(), usize::MAX), MAX_PORTS);
        assert_eq!(ends.ports.len(), MAX_PORTS);
        assert_eq!(
            ends.ports[0], ssh,
            "tcp sorts ahead of a crowd of udp ports"
        );
        assert_eq!(ends.ports[1].port, 40_000);
        assert_eq!(ends.ports_left, 101 - 64);
        assert_eq!(ends.set_ports(ports, 3), 3, "the scan's room binds first");
        assert_eq!((ends.ports.len(), ends.ports_left), (3, 98));
    }

    /// Every field that travels, named. A new field fails to compile here until someone
    /// has checked it carries no path or inode (ADR-200 decision 10) and no remote address
    /// beyond ADR-202's endpoints, and added it.
    #[test]
    fn should_send_only_the_reviewed_fields() {
        let Relation {
            a: _,
            b: _,
            kind: _,
            count: _,
            candidate: _,
        } = Relation {
            a: crate::ProcessId {
                pid: 1,
                start_ticks: 1,
            },
            b: crate::ProcessId {
                pid: 2,
                start_ticks: 2,
            },
            kind: RelationKind::Unix,
            count: 1,
            candidate: false,
        };
        let RelationKey {
            a: _,
            b: _,
            kind: _,
        } = RelationKey {
            a: crate::ProcessId {
                pid: 1,
                start_ticks: 1,
            },
            b: crate::ProcessId {
                pid: 2,
                start_ticks: 2,
            },
            kind: RelationKind::Pipe,
        };
        let Ends {
            listening: Listening { unix: _, inet: _ },
            off_host: _,
            unpaired:
                Unpaired {
                    unix: _,
                    pipe: _,
                    inet: _,
                },
            unplaced: _,
            ports: _,
            ports_left: _,
            relations_left: _,
            endpoints: _,
            endpoints_left: _,
            bridged: _,
            tables_cut: _,
            unpaired_stale: _,
            fds: _,
        } = Ends::default();
        let Port {
            proto: _,
            port: _,
            scope: _,
        } = Port {
            proto: PortProto::Tcp,
            port: 22,
            scope: PortScope::Any,
        };
    }

    /// The largest a relation and a process's ends can encode to, so a snapshot's
    /// relations and ends stay bounded by the collector's caps (SPEC §2).
    #[test]
    fn should_bound_the_encoded_size_of_a_relation_and_of_ends() {
        let id = crate::ProcessId {
            pid: u32::MAX,
            start_ticks: u64::MAX,
        };
        let relation = Relation {
            a: id,
            b: id,
            kind: RelationKind::Shared,
            count: u32::MAX,
            candidate: true,
        };
        let size = |value: &dyn erased::Encode| value.len();
        assert!(size(&relation) <= MAX_RELATION_BYTES, "{}", size(&relation));
        let mut ends = Ends {
            listening: Listening {
                unix: u32::MAX,
                inet: u32::MAX,
            },
            off_host: u32::MAX,
            unpaired: Unpaired {
                unix: u32::MAX,
                pipe: u32::MAX,
                inet: u32::MAX,
            },
            unplaced: u32::MAX,
            relations_left: u32::MAX,
            tables_cut: true,
            unpaired_stale: true,
            fds: FdState::NotYetRead,
            ..Ends::default()
        };
        let ports = (0..u16::MAX)
            .map(|port| Port {
                proto: PortProto::Udp6,
                port,
                scope: PortScope::Specific,
            })
            .collect();
        ends.set_ports(ports, usize::MAX);
        ends.ports_left = u32::MAX;
        ends.endpoints = vec![
            EndpointCount {
                id: u32::MAX,
                count: u32::MAX,
            };
            MAX_ENDPOINTS_PER_PROCESS
        ];
        ends.endpoints_left = u32::MAX;
        ends.bridged = vec![
            BridgedCount {
                bridge: u32::MAX,
                count: u32::MAX,
            };
            MAX_BRIDGES
        ];
        assert!(
            size(&(id, ends.clone())) <= MAX_ENDS_BYTES,
            "{}",
            size(&(id, ends))
        );
    }

    /// Encodes any serializable value to its postcard length.
    mod erased {
        pub trait Encode {
            fn len(&self) -> usize;
        }
        impl<T: serde::Serialize> Encode for T {
            fn len(&self) -> usize {
                postcard::to_allocvec(self).unwrap().len()
            }
        }
    }

    #[test]
    fn should_say_nothing_by_default() {
        assert!(Ends::default().is_empty());
        assert!(!Ends::not_yet_read().is_empty());
    }
}

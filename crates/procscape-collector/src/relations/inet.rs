//! TCP and UDP pairing over each network namespace's tables (ADR-200 decision 3).
//!
//! The tables are indexed once per pass. Every lookup is then bounded: a connection tuple
//! or bound endpoint that more than [`MAX_SOCKETS_PER_TUPLE`] sockets share (sockets bound
//! with `SO_REUSEADDR` or `SO_REUSEPORT`) answers as one socket when the same processes
//! hold every one of them, a server's threads, and is ambiguous otherwise: it pairs with
//! nothing and its sockets count as unpaired. Either way one tuple never costs work
//! quadratic in its sockets.

use std::collections::{HashMap, HashSet};

use procscape_protocol::{Port, ProcessId, RelationKey, RelationKind};

use super::{Builder, object_keys};
use crate::nettables::{Addr, Endpoint, NsTables, Row};

/// Most sockets one tuple or bound endpoint may have and still pair socket by socket.
/// Past it, a crowd the same processes hold answers as one socket, and one spread across
/// processes is ambiguous.
pub const MAX_SOCKETS_PER_TUPLE: usize = 4;

/// (tcp, local, remote).
type Tuple = (bool, Endpoint, Endpoint);

/// The sockets sharing one tuple or bound endpoint: up to one past the limit, enough to
/// tell one, a few and too many apart, and whether the same processes hold them all.
#[derive(Clone, Debug, Default)]
struct Crowd<'h> {
    sockets: Vec<u64>,
    holders: Option<&'h [ProcessId]>,
    mixed: bool,
}

impl<'h> Crowd<'h> {
    fn add(&mut self, inode: u64, holders: &'h [ProcessId]) {
        if self.sockets.len() <= MAX_SOCKETS_PER_TUPLE {
            self.sockets.push(inode);
        }
        match self.holders {
            None => self.holders = Some(holders),
            Some(first) => self.mixed |= first != holders,
        }
    }

    /// The sockets to answer with, or `None` when the crowd is ambiguous. A crowd one set
    /// of processes holds collapses to its first socket.
    fn answer(&self) -> Option<&[u64]> {
        if self.sockets.len() <= MAX_SOCKETS_PER_TUPLE {
            Some(&self.sockets)
        } else if self.mixed {
            None
        } else {
            Some(&self.sockets[..1])
        }
    }
}

/// How a connected socket's other end was found.
enum Reverse {
    /// Sockets that answer it, none of them itself.
    Found {
        /// The sockets.
        others: Vec<u64>,
        /// The answer was inferred, not confirmed.
        candidate: bool,
    },
    /// Too many sockets share its tuple or its answer's: it pairs with nothing.
    Ambiguous,
    /// None on this host.
    None,
}

/// The tables of every namespace read, indexed for pairing.
struct InetIndex<'a> {
    /// Each socket's namespace and row, in table order; a socket seen twice keeps its first.
    rows: Vec<(usize, &'a Row)>,
    /// Per namespace: connection tuples to their sockets.
    tuples: Vec<HashMap<Tuple, Crowd<'a>>>,
    /// The same over every namespace, with the namespace of each, up to two.
    every: HashMap<Tuple, Vec<(usize, u64)>>,
    /// Per namespace: bound, unconnected UDP sockets by local endpoint.
    bound_udp: Vec<HashMap<Endpoint, Crowd<'a>>>,
    /// Per namespace: every non-wildcard local address of its rows, holderless ones too.
    local: Vec<HashSet<Addr>>,
    /// The same over every namespace read.
    local_all: HashSet<Addr>,
}

impl<'a> InetIndex<'a> {
    fn new(tables: &'a [NsTables], holders: &'a HashMap<u64, Vec<ProcessId>>) -> Self {
        let held = |inode: u64| holders.get(&inode).map_or(&[][..], Vec::as_slice);
        let mut index = Self {
            rows: Vec::new(),
            tuples: vec![HashMap::new(); tables.len()],
            every: HashMap::new(),
            bound_udp: vec![HashMap::new(); tables.len()],
            local: vec![HashSet::new(); tables.len()],
            local_all: HashSet::new(),
        };
        let mut seen = HashSet::new();
        for (ns, table) in tables.iter().enumerate() {
            for row in &table.rows {
                if !row.local.addr.is_wildcard() {
                    index.local[ns].insert(row.local.addr);
                    index.local_all.insert(row.local.addr);
                }
                if row.inode == 0 || !seen.insert(row.inode) {
                    continue;
                }
                index.rows.push((ns, row));
                if row.remote.is_unset() {
                    if !row.is_tcp() {
                        let crowd = index.bound_udp[ns].entry(row.local).or_default();
                        crowd.add(row.inode, held(row.inode));
                    }
                } else {
                    let tuple = (row.is_tcp(), row.local, row.remote);
                    let crowd = index.tuples[ns].entry(tuple).or_default();
                    crowd.add(row.inode, held(row.inode));
                    let every = index.every.entry(tuple).or_default();
                    if every.len() < 2 {
                        every.push((ns, row.inode));
                    }
                }
            }
        }
        index
    }

    /// The other end of the connected socket `row` in namespace `ns`.
    fn reverse(&self, ns: usize, row: &Row) -> Reverse {
        let own = (row.is_tcp(), row.local, row.remote);
        let tuple = (row.is_tcp(), row.remote, row.local);
        if self.tuples[ns]
            .get(&own)
            .is_some_and(|c| c.answer().is_none())
        {
            return Reverse::Ambiguous;
        }
        if let Some(exact) = self.tuples[ns].get(&tuple) {
            let Some(exact) = exact.answer() else {
                return Reverse::Ambiguous;
            };
            let others: Vec<u64> = exact.iter().copied().filter(|&i| i != row.inode).collect();
            if !others.is_empty() {
                return Reverse::Found {
                    others,
                    candidate: false,
                };
            }
        }
        // A client and a server on this host: the server bound to the client's remote
        // address, or to its family's wildcard on that port, or to `::`. Only a remote
        // address this namespace has, or loopback, can be such a server's.
        let local = row.remote.addr.is_loopback() || self.local[ns].contains(&row.remote.addr);
        if !row.is_tcp() && local {
            let wild = Endpoint {
                addr: row.remote.addr.wildcard(),
                ..row.remote
            };
            let any6 = Endpoint {
                addr: Addr::V6([0; 16]),
                ..row.remote
            };
            if let Some(server) = [row.remote, wild, any6]
                .iter()
                .find_map(|e| self.bound_udp[ns].get(e))
            {
                let Some(server) = server.answer() else {
                    return Reverse::Ambiguous;
                };
                return Reverse::Found {
                    others: server.to_vec(),
                    candidate: true,
                };
            }
        }
        // Across namespaces only an answer found once, off loopback, and still inferred:
        // address translation and overlapping private networks can fake one. Its own tuple
        // must be unique too, so the answer finds this socket back and no other.
        if !row.local.addr.is_loopback()
            && !row.remote.addr.is_loopback()
            && let Some(&[(other_ns, other)]) = self.every.get(&tuple).map(Vec::as_slice)
            && other_ns != ns
            && self.every.get(&own).is_some_and(|v| v.len() == 1)
        {
            return Reverse::Found {
                others: vec![other],
                candidate: true,
            };
        }
        Reverse::None
    }

    /// Whether `addr` is on this host: loopback, or some namespace's local address.
    fn on_host(&self, addr: Addr) -> bool {
        addr.is_loopback() || self.local_all.contains(&addr)
    }
}

impl Builder {
    /// Pairs the TCP and UDP sockets that `holders` (placed processes only) hold, and
    /// counts the rest as listening, unpaired or off-host.
    pub(super) fn inet(&mut self, tables: &[NsTables], holders: &HashMap<u64, Vec<ProcessId>>) {
        self.ops.spend(tables.iter().map(|t| t.rows.len()).sum());
        if self.ops.exhausted() {
            return;
        }
        let index = InetIndex::new(tables, holders);
        let held = |inode: &u64| holders.get(inode).filter(|h| !h.is_empty());
        // Pairs of sockets already linked, so a pair found from both ends counts once.
        let mut linked: HashSet<(u64, u64)> = HashSet::new();
        for &(ns, row) in &index.rows {
            if !self.ops.spend(1) {
                return;
            }
            let Some(here) = held(&row.inode) else {
                continue;
            };
            self.ops.spend(here.len());
            if row.is_listening() {
                for &p in here {
                    self.ends(p).listening.inet += 1;
                    self.ports.entry(p).or_default().push(Port {
                        proto: row.proto,
                        port: row.local.port,
                        scope: row.local.addr.scope(),
                    });
                }
                continue;
            }
            if row.remote.is_unset() {
                continue;
            }
            let answered = match index.reverse(ns, row) {
                Reverse::Found { others, candidate } => {
                    // One object per socket, however many of its answer's sockets one
                    // process holds (a server's SO_REUSEPORT threads).
                    let mut keys: Vec<RelationKey> = Vec::new();
                    let mut answered = false;
                    for other in others {
                        let Some(there) = held(&other) else { continue };
                        answered = true;
                        let pair = (row.inode.min(other), row.inode.max(other));
                        if linked.insert(pair) {
                            keys.extend(object_keys(
                                here,
                                there,
                                RelationKind::Inet,
                                &mut self.ops,
                            ));
                        }
                    }
                    keys.sort_unstable();
                    keys.dedup();
                    self.add(&keys, candidate);
                    answered
                }
                Reverse::Ambiguous | Reverse::None => false,
            };
            if !answered {
                let off_host = !index.on_host(row.remote.addr);
                for &p in here {
                    let ends = self.ends(p);
                    if off_host {
                        ends.off_host += 1;
                    } else {
                        ends.unpaired.inet += 1;
                    }
                }
            }
        }
    }
}

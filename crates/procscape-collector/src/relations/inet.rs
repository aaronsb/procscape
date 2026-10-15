//! TCP and UDP pairing over each network namespace's tables (ADR-200 decision 3).
//!
//! The tables are indexed once per pass. Every lookup is then bounded: a connection tuple
//! or bound endpoint that more than [`MAX_SOCKETS_PER_TUPLE`] sockets share (sockets bound
//! with `SO_REUSEADDR` or `SO_REUSEPORT`) is ambiguous and pairs with nothing, so its
//! sockets count as unpaired and one tuple never costs work quadratic in its sockets.

use std::collections::{HashMap, HashSet};

use procscape_protocol::{Port, ProcessId, RelationKey, RelationKind};

use super::{Builder, object_keys};
use crate::nettables::{Addr, Endpoint, NsTables, Row};

/// Most sockets one tuple or bound endpoint may have and still pair. A resolver or server
/// with up to four `SO_REUSEPORT` sockets on one address pairs; more is ambiguous.
pub const MAX_SOCKETS_PER_TUPLE: usize = 4;

/// (tcp, local, remote).
type Tuple = (bool, Endpoint, Endpoint);

/// Sockets sharing a key, kept only up to one past the limit: enough to tell one, a few
/// and too many apart.
fn push<K: std::hash::Hash + Eq, V>(map: &mut HashMap<K, Vec<V>>, key: K, value: V) {
    let list = map.entry(key).or_default();
    if list.len() <= MAX_SOCKETS_PER_TUPLE {
        list.push(value);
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
    tuples: Vec<HashMap<Tuple, Vec<u64>>>,
    /// The same over every namespace, with the namespace of each.
    every: HashMap<Tuple, Vec<(usize, u64)>>,
    /// Per namespace: bound, unconnected UDP sockets by local endpoint.
    bound_udp: Vec<HashMap<Endpoint, Vec<u64>>>,
    /// Per namespace: every non-wildcard local address of its rows, holderless ones too.
    local: Vec<HashSet<Addr>>,
    /// The same over every namespace read.
    local_all: HashSet<Addr>,
}

impl<'a> InetIndex<'a> {
    fn new(tables: &'a [NsTables]) -> Self {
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
                        push(&mut index.bound_udp[ns], row.local, row.inode);
                    }
                } else {
                    let tuple = (row.is_tcp(), row.local, row.remote);
                    push(&mut index.tuples[ns], tuple, row.inode);
                    push(&mut index.every, tuple, (ns, row.inode));
                }
            }
        }
        index
    }

    /// The other end of the connected socket `row` in namespace `ns`.
    fn reverse(&self, ns: usize, row: &Row) -> Reverse {
        let own = (row.is_tcp(), row.local, row.remote);
        let tuple = (row.is_tcp(), row.remote, row.local);
        let crowded = |list: &Vec<u64>| list.len() > MAX_SOCKETS_PER_TUPLE;
        if self.tuples[ns].get(&own).is_some_and(crowded) {
            return Reverse::Ambiguous;
        }
        if let Some(exact) = self.tuples[ns].get(&tuple) {
            if crowded(exact) {
                return Reverse::Ambiguous;
            }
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
                .find_map(|e| self.bound_udp[ns].get(e).filter(|s| !s.is_empty()))
            {
                if crowded(server) {
                    return Reverse::Ambiguous;
                }
                return Reverse::Found {
                    others: server.clone(),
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
        let index = InetIndex::new(tables);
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

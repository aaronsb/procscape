//! Pairs the kernel objects processes hold into relations, and counts the sockets that
//! form none as terminals (ADR-200 decisions 3, 4, 5, 9 and 10).
//!
//! Everything here works on what a scan already read, so it is pure and testable with
//! fixtures: each process's descriptors and shared mappings, the unix sockets from the
//! `sock_diag` dump, and each network namespace's TCP and UDP tables.

use std::collections::{HashMap, HashSet};

use procscape_protocol::{
    Ends, PathId, Port, ProcessId, Region, Relation, RelationKey, RelationKind,
};

use crate::{
    fds::{Descriptors, FifoId},
    nettables::{Addr, Endpoint, Row},
    sockdiag::UnixSocket,
};

/// Most pairs one object's holders form before it becomes a star (decision 4).
pub const MAX_PAIRS_PER_OBJECT: usize = 64;

/// A mapped object by device (encoded as regions carry it) and inode.
pub type SharedId = (u32, u64);

/// A process's shared mapping of one object, its mappings merged.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SharedMap {
    /// The object.
    pub object: SharedId,
    /// Some mapping of it is writable.
    pub writable: bool,
}

/// Whether a shared mapping of `path` can stand for one object between processes. A
/// device node other than `/dev/shm/` and `/dev/zero` (a shared anonymous mapping) stands
/// for many unrelated buffers, such as a GPU's render node.
fn pairable_path(path: &str) -> bool {
    !path.starts_with("/dev/") || path.starts_with("/dev/shm/") || path.starts_with("/dev/zero")
}

/// The shared mappings of a parsed map that may join processes, one per object.
pub fn shared_maps<'a>(regions: &[Region], path: impl Fn(PathId) -> &'a str) -> Vec<SharedMap> {
    let mut maps: Vec<SharedMap> = regions
        .iter()
        .filter(|r| r.perms.shared() && r.inode != 0 && pairable_path(path(r.path)))
        .map(|r| SharedMap {
            object: (r.dev, r.inode),
            writable: r.perms.write(),
        })
        .collect();
    maps.sort_unstable_by_key(|m| m.object);
    maps.dedup_by(|next, kept| {
        let same = next.object == kept.object;
        kept.writable |= same && next.writable;
        same
    });
    maps
}

/// What one process holds, as the last scan read it.
#[derive(Clone, Copy, Debug)]
pub struct Holdings<'a> {
    /// The process.
    pub id: ProcessId,
    /// Its sockets and pipe ends; `None` when they were never read or are unreadable.
    pub descriptors: Option<&'a Descriptors>,
    /// Its shared mappings.
    pub shared: &'a [SharedMap],
}

/// Relations and the terminal counts of every process with any.
#[derive(Debug, Default)]
pub struct Paired {
    /// One relation per key.
    pub relations: HashMap<RelationKey, Relation>,
    /// Terminal counts and ports; a process with none is absent. `fds` is left at its
    /// default for the caller to set.
    pub ends: HashMap<ProcessId, Ends>,
}

/// The key for a relation of `kind` between `a` and `b`: a pipe keeps its writer first,
/// every other kind puts the lower identity first. `None` for a process and itself.
fn key(a: ProcessId, b: ProcessId, kind: RelationKind) -> Option<RelationKey> {
    if a == b {
        return None;
    }
    let (a, b) = if kind == RelationKind::Pipe || a < b {
        (a, b)
    } else {
        (b, a)
    };
    Some(RelationKey { a, b, kind })
}

/// The holder that started first, other than `not`.
fn earliest(side: &[ProcessId], not: ProcessId) -> Option<ProcessId> {
    side.iter()
        .copied()
        .filter(|&p| p != not)
        .min_by_key(|p| (p.start_ticks, p.pid))
}

/// The relation keys one object makes between its holders on side `a` and side `b`
/// (decision 4): every holder of one side with every holder of the other while that
/// makes at most [`MAX_PAIRS_PER_OBJECT`] pairs, else a star, each holder joined to the
/// earliest-started holder of the other side.
fn object_keys(a: &[ProcessId], b: &[ProcessId], kind: RelationKind) -> HashSet<RelationKey> {
    let both = a.iter().filter(|p| b.contains(p)).count();
    let pairs = (a.len() * b.len()).saturating_sub(both);
    let mut keys = HashSet::new();
    if pairs <= MAX_PAIRS_PER_OBJECT {
        for &x in a {
            keys.extend(b.iter().filter_map(|&y| key(x, y, kind)));
        }
    } else {
        for &x in a {
            keys.extend(earliest(b, x).and_then(|y| key(x, y, kind)));
        }
        for &y in b {
            keys.extend(earliest(a, y).and_then(|x| key(x, y, kind)));
        }
    }
    keys
}

/// How a connected inet socket's other end was found.
enum Reverse {
    /// Sockets that answer it.
    Found {
        /// The sockets.
        others: Vec<u64>,
        /// The answer was inferred, not confirmed.
        candidate: bool,
        /// Each of them finds this socket back the same way.
        mutual: bool,
    },
    /// None on this host.
    None,
}

/// The tables of every namespace read, indexed for pairing.
struct InetIndex<'a> {
    /// Each socket's row and the namespace it came from; the first row seen wins.
    rows: HashMap<u64, (usize, &'a Row)>,
    /// Per namespace: (tcp, local, remote) to the sockets with that tuple.
    tuples: Vec<HashMap<(bool, Endpoint, Endpoint), Vec<u64>>>,
    /// The same over every namespace, with the namespace of each.
    every: HashMap<(bool, Endpoint, Endpoint), Vec<(usize, u64)>>,
    /// Per namespace: bound, unconnected UDP sockets by local endpoint.
    bound_udp: Vec<HashMap<Endpoint, Vec<u64>>>,
    /// Every non-wildcard local address of every row, sockets no process holds included.
    local: HashSet<Addr>,
}

impl<'a> InetIndex<'a> {
    fn new(tables: &'a [Vec<Row>]) -> Self {
        let mut index = Self {
            rows: HashMap::new(),
            tuples: vec![HashMap::new(); tables.len()],
            every: HashMap::new(),
            bound_udp: vec![HashMap::new(); tables.len()],
            local: HashSet::new(),
        };
        for (ns, rows) in tables.iter().enumerate() {
            for row in rows {
                if !row.local.addr.is_wildcard() {
                    index.local.insert(row.local.addr);
                }
                if row.inode == 0 {
                    continue;
                }
                index.rows.entry(row.inode).or_insert((ns, row));
                if row.remote.is_unset() {
                    if !row.is_tcp() {
                        index.bound_udp[ns]
                            .entry(row.local)
                            .or_default()
                            .push(row.inode);
                    }
                } else {
                    let tuple = (row.is_tcp(), row.local, row.remote);
                    index.tuples[ns].entry(tuple).or_default().push(row.inode);
                    index.every.entry(tuple).or_default().push((ns, row.inode));
                }
            }
        }
        index
    }

    /// The other end of the connected socket `inode` in namespace `ns` (decision 3).
    fn reverse(&self, ns: usize, row: &Row) -> Reverse {
        let tuple = (row.is_tcp(), row.remote, row.local);
        let exact: Vec<u64> = self.tuples[ns]
            .get(&tuple)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&i| i != row.inode)
            .collect();
        if !exact.is_empty() {
            return Reverse::Found {
                others: exact,
                candidate: false,
                mutual: true,
            };
        }
        if !row.is_tcp() {
            // A client and a local server: the server bound to the client's remote
            // address, or to its family's wildcard on that port, or to `::`.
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
                return Reverse::Found {
                    others: server.clone(),
                    candidate: true,
                    mutual: false,
                };
            }
        }
        // Across namespaces only an answer found once, off loopback, and still inferred:
        // address translation and overlapping private networks can fake one. Its own tuple
        // must be unique too, so the answer finds this socket back and no other.
        let own = (row.is_tcp(), row.local, row.remote);
        if !row.local.addr.is_loopback()
            && !row.remote.addr.is_loopback()
            && let Some(&[(other_ns, other)]) = self.every.get(&tuple).map(Vec::as_slice)
            && other_ns != ns
            && self.every.get(&own).is_some_and(|v| v.len() == 1)
        {
            return Reverse::Found {
                others: vec![other],
                candidate: true,
                mutual: true,
            };
        }
        Reverse::None
    }

    /// Whether `addr` is on this host: loopback, or some namespace's local address.
    fn on_host(&self, addr: Addr) -> bool {
        addr.is_loopback() || self.local.contains(&addr)
    }
}

/// Accumulates relations and terminal counts.
#[derive(Default)]
struct Builder {
    paired: Paired,
    ports: HashMap<ProcessId, Vec<Port>>,
}

impl Builder {
    fn ends(&mut self, id: ProcessId) -> &mut Ends {
        self.paired.ends.entry(id).or_default()
    }

    /// Adds one object to each of `keys`; a relation stays a candidate only while every
    /// object behind it is.
    fn add(&mut self, keys: HashSet<RelationKey>, candidate: bool) {
        for key in keys {
            self.paired
                .relations
                .entry(key)
                .and_modify(|r| {
                    r.count = r.count.saturating_add(1);
                    r.candidate &= candidate;
                })
                .or_insert(Relation {
                    a: key.a,
                    b: key.b,
                    kind: key.kind,
                    count: 1,
                    candidate,
                });
        }
    }

    fn unix(&mut self, unix: &[UnixSocket], holders: &HashMap<u64, Vec<ProcessId>>) {
        let dumped: HashMap<u64, &UnixSocket> = unix.iter().map(|s| (s.inode, s)).collect();
        for socket in unix {
            let Some(here) = holders.get(&socket.inode) else {
                continue;
            };
            if socket.listening {
                for &p in here {
                    self.ends(p).listening.unix += 1;
                }
            }
            let Some(peer) = socket.peer else { continue };
            match holders.get(&peer) {
                None => {
                    for &p in here {
                        self.ends(p).unpaired.unix += 1;
                    }
                }
                Some(there) => {
                    // Each connection once: from its lower inode when both ends are in the
                    // dump and name each other.
                    let mutual = dumped
                        .get(&peer)
                        .is_some_and(|p| p.peer == Some(socket.inode));
                    if !mutual || socket.inode < peer {
                        self.add(object_keys(here, there, RelationKind::Unix), false);
                    }
                }
            }
        }
    }

    fn pipes(&mut self, fifos: &HashMap<FifoId, (Vec<ProcessId>, Vec<ProcessId>)>) {
        for (writers, readers) in fifos.values() {
            if !writers.is_empty() && !readers.is_empty() {
                self.add(object_keys(writers, readers, RelationKind::Pipe), false);
            }
            // An end whose other side no readable process holds, the holder included.
            let lone = writers.iter().filter(|_| readers.is_empty());
            for &p in lone.chain(readers.iter().filter(|_| writers.is_empty())) {
                self.ends(p).unpaired.pipe += 1;
            }
        }
    }

    fn inet(&mut self, index: &InetIndex<'_>, holders: &HashMap<u64, Vec<ProcessId>>) {
        let held = |inode: &u64| holders.get(inode).is_some_and(|h| !h.is_empty());
        for (&inode, &(ns, row)) in &index.rows {
            let Some(here) = holders.get(&inode) else {
                continue;
            };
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
                Reverse::Found {
                    others,
                    candidate,
                    mutual,
                } => {
                    for other in others.iter().filter(|&o| held(o)) {
                        // A mutual answer finds this socket back: link it once, from the
                        // lower inode. A server found for a client never finds the client.
                        if !mutual || inode < *other {
                            let keys = object_keys(here, &holders[other], RelationKind::Inet);
                            self.add(keys, candidate);
                        }
                    }
                    others.iter().any(held)
                }
                Reverse::None => false,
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

    fn shared(&mut self, objects: &HashMap<SharedId, Vec<(ProcessId, bool)>>) {
        for holders in objects.values() {
            // A star around the earliest-started writer: n - 1 relations, never n(n - 1)/2.
            let Some(centre) = holders
                .iter()
                .filter(|h| h.1)
                .map(|h| h.0)
                .min_by_key(|p| (p.start_ticks, p.pid))
            else {
                continue;
            };
            let keys = holders
                .iter()
                .filter_map(|&(p, _)| key(centre, p, RelationKind::Shared))
                .collect();
            self.add(keys, false);
        }
    }
}

/// Pairs every process's holdings (decisions 3 to 5) and counts its terminals (decision 9).
pub fn pair(processes: &[Holdings<'_>], unix: &[UnixSocket], tables: &[Vec<Row>]) -> Paired {
    let mut all_sockets: HashMap<u64, Vec<ProcessId>> = HashMap::new();
    let mut placed_sockets: HashMap<u64, Vec<ProcessId>> = HashMap::new();
    let mut fifos: HashMap<FifoId, (Vec<ProcessId>, Vec<ProcessId>)> = HashMap::new();
    let mut objects: HashMap<SharedId, Vec<(ProcessId, bool)>> = HashMap::new();
    let dumped: HashSet<u64> = unix.iter().map(|s| s.inode).collect();
    let mut builder = Builder::default();

    for h in processes {
        for m in h.shared {
            objects
                .entry(m.object)
                .or_default()
                .push((h.id, m.writable));
        }
        let Some(d) = h.descriptors else { continue };
        for &s in &d.sockets {
            all_sockets.entry(s).or_default().push(h.id);
            if d.netns.is_some() {
                placed_sockets.entry(s).or_default().push(h.id);
            } else if !dumped.contains(&s) {
                // No namespace to match it in (decision 2).
                builder.ends(h.id).unplaced += 1;
            }
        }
        for f in &d.fifos {
            let (writers, readers) = fifos.entry(f.object).or_default();
            if f.writes {
                writers.push(h.id);
            }
            if f.reads {
                readers.push(h.id);
            }
        }
    }
    // Sockets the unix dump names are unix sockets, never inet ones.
    placed_sockets.retain(|s, _| !dumped.contains(s));

    builder.unix(unix, &all_sockets);
    builder.pipes(&fifos);
    builder.inet(&InetIndex::new(tables), &placed_sockets);
    builder.shared(&objects);

    let Builder { mut paired, ports } = builder;
    for (id, ports) in ports {
        paired
            .ends
            .entry(id)
            .or_default()
            .set_ports(ports, usize::MAX);
    }
    paired
}

/// Withholds every relation not between two of the user's own processes, counting it as
/// unpaired at each own end, and every other user's process's ends (decision 10).
pub fn conceal(paired: &mut Paired, own: impl Fn(ProcessId) -> bool) {
    let mut withheld = Vec::new();
    paired.relations.retain(|_, r| {
        let keep = own(r.a) && own(r.b);
        if !keep {
            withheld.push(*r);
        }
        keep
    });
    paired.ends.retain(|&id, _| own(id));
    for r in withheld {
        for end in [r.a, r.b].into_iter().filter(|&p| own(p)) {
            let unpaired = &mut paired.ends.entry(end).or_default().unpaired;
            let slot = match r.kind {
                RelationKind::Unix => &mut unpaired.unix,
                RelationKind::Pipe => &mut unpaired.pipe,
                RelationKind::Inet => &mut unpaired.inet,
                RelationKind::Shared => continue,
            };
            *slot = slot.saturating_add(r.count);
        }
    }
}

#[cfg(test)]
mod tests {
    use procscape_protocol::{Perms, PortProto, PortScope};

    use super::*;
    use crate::fds::FifoEnd;

    /// Process `n`, started at tick `n`.
    fn id(n: u32) -> ProcessId {
        ProcessId {
            pid: n,
            start_ticks: u64::from(n),
        }
    }

    /// One process's descriptors and maps, built up by the tests.
    #[derive(Clone)]
    struct Proc {
        descriptors: Descriptors,
        shared: Vec<SharedMap>,
    }

    impl Proc {
        fn new() -> Self {
            Self {
                descriptors: Descriptors {
                    netns: Some(1),
                    ..Descriptors::default()
                },
                shared: Vec::new(),
            }
        }
        fn sockets(mut self, inodes: &[u64]) -> Self {
            self.descriptors.sockets.extend(inodes);
            self
        }
        fn fifo(mut self, object: u64, reads: bool, writes: bool) -> Self {
            self.descriptors.fifos.push(FifoEnd {
                object: (0, object),
                reads,
                writes,
            });
            self
        }
        fn shared(mut self, inode: u64, writable: bool) -> Self {
            self.shared.push(SharedMap {
                object: (1, inode),
                writable,
            });
            self
        }
        fn no_netns(mut self) -> Self {
            self.descriptors.netns = None;
            self
        }
    }

    fn run(procs: &[(ProcessId, Proc)], unix: &[UnixSocket], tables: &[Vec<Row>]) -> Paired {
        let holdings: Vec<Holdings<'_>> = procs
            .iter()
            .map(|(id, p)| Holdings {
                id: *id,
                descriptors: Some(&p.descriptors),
                shared: &p.shared,
            })
            .collect();
        pair(&holdings, unix, tables)
    }

    fn rel(paired: &Paired, a: ProcessId, b: ProcessId, kind: RelationKind) -> Option<Relation> {
        paired.relations.get(&RelationKey { a, b, kind }).copied()
    }

    fn ends(paired: &Paired, p: ProcessId) -> Ends {
        paired.ends.get(&p).cloned().unwrap_or_default()
    }

    fn connected(inode: u64, peer: u64) -> UnixSocket {
        UnixSocket {
            inode,
            peer: Some(peer),
            listening: false,
        }
    }

    fn listening(inode: u64) -> UnixSocket {
        UnixSocket {
            inode,
            peer: None,
            listening: true,
        }
    }

    const fn v4(a: u8, b: u8, c: u8, d: u8, port: u16) -> Endpoint {
        Endpoint {
            addr: Addr::V4([a, b, c, d]),
            port,
        }
    }

    const UNSET: Endpoint = v4(0, 0, 0, 0, 0);

    fn row(proto: PortProto, local: Endpoint, remote: Endpoint, state: u8, inode: u64) -> Row {
        Row {
            proto,
            local,
            remote,
            state,
            inode,
        }
    }

    fn tcp(local: Endpoint, remote: Endpoint, inode: u64) -> Row {
        row(PortProto::Tcp, local, remote, 1, inode)
    }

    #[test]
    fn should_pair_unix_sockets_by_peer_inode_once_per_connection_and_count_them() {
        let procs = [
            (id(5), Proc::new().sockets(&[10, 12])),
            (id(3), Proc::new().sockets(&[11, 13])),
        ];
        let unix = [
            connected(10, 11),
            connected(11, 10),
            connected(12, 13),
            connected(13, 12),
        ];
        let paired = run(&procs, &unix, &[]);
        assert_eq!(paired.relations.len(), 1);
        let r = rel(&paired, id(3), id(5), RelationKind::Unix).expect("lower identity first");
        assert_eq!((r.count, r.candidate), (2, false));
        assert!(paired.ends.is_empty(), "every socket formed a relation");
    }

    #[test]
    fn should_run_a_pipe_from_its_writer_to_its_reader() {
        // The writer has the higher pid, so only the access mode can put it first.
        let procs = [
            (id(9), Proc::new().fifo(1, false, true)),
            (id(2), Proc::new().fifo(1, true, false)),
        ];
        let paired = run(&procs, &[], &[]);
        assert_eq!(paired.relations.len(), 1);
        let r = rel(&paired, id(9), id(2), RelationKind::Pipe).expect("writer first");
        assert_eq!(r.count, 1);
    }

    #[test]
    fn should_make_pipes_running_both_ways_two_relations() {
        let procs = [
            (id(1), Proc::new().fifo(1, false, true).fifo(2, true, false)),
            (id(2), Proc::new().fifo(1, true, false).fifo(2, false, true)),
        ];
        let paired = run(&procs, &[], &[]);
        assert!(rel(&paired, id(1), id(2), RelationKind::Pipe).is_some());
        assert!(rel(&paired, id(2), id(1), RelationKind::Pipe).is_some());
    }

    #[test]
    fn should_relate_no_process_to_itself_nor_count_its_own_pipe_unpaired() {
        let procs = [(id(1), Proc::new().fifo(1, true, true).sockets(&[10, 11]))];
        let paired = run(&procs, &[connected(10, 11), connected(11, 10)], &[]);
        assert!(paired.relations.is_empty());
        assert!(ends(&paired, id(1)).is_empty());
    }

    #[test]
    fn should_pair_every_holder_up_to_64_pairs_then_form_a_star() {
        // 8 writers and 8 readers make 64 pairs: every pair.
        let side = |range: std::ops::Range<u32>, writes: bool| {
            range
                .map(move |n| (id(n), Proc::new().fifo(1, !writes, writes)))
                .collect::<Vec<_>>()
        };
        let mut procs = side(1..9, true);
        procs.extend(side(11..19, false));
        assert_eq!(run(&procs, &[], &[]).relations.len(), 64);

        // A ninth writer makes 72: a star, each holder joined to the other side's earliest.
        procs.push((id(9), Proc::new().fifo(1, false, true)));
        let paired = run(&procs, &[], &[]);
        assert_eq!(
            paired.relations.len(),
            9 + 8 - 1,
            "earliest pair counted once"
        );
        for w in 1..10 {
            assert!(rel(&paired, id(w), id(11), RelationKind::Pipe).is_some());
        }
        for r in 11..19 {
            assert!(rel(&paired, id(1), id(r), RelationKind::Pipe).is_some());
        }
    }

    #[test]
    fn should_join_a_star_to_the_earliest_started_holder_not_the_lowest_pid() {
        let late = |n| ProcessId {
            pid: n,
            start_ticks: 1000,
        };
        let early = ProcessId {
            pid: 99,
            start_ticks: 1,
        };
        let mut procs: Vec<_> = (1..=65)
            .map(|n| (late(n), Proc::new().fifo(1, false, true)))
            .collect();
        procs.push((late(200), Proc::new().fifo(1, true, false)));
        procs.push((early, Proc::new().fifo(1, true, false)));
        let paired = run(&procs, &[], &[]);
        assert!(rel(&paired, late(5), early, RelationKind::Pipe).is_some());
        assert!(rel(&paired, late(5), late(200), RelationKind::Pipe).is_none());
    }

    #[test]
    fn should_star_shared_memory_around_its_earliest_writer_and_skip_read_only_objects() {
        let procs = [
            (id(4), Proc::new().shared(1, false)),
            (id(3), Proc::new().shared(1, true)),
            (id(2), Proc::new().shared(1, false).shared(2, false)),
            (id(7), Proc::new().shared(1, true).shared(2, false)),
        ];
        let paired = run(&procs, &[], &[]);
        assert_eq!(
            paired.relations.len(),
            3,
            "n - 1 spokes, none for read-only 2"
        );
        for other in [2, 4, 7] {
            let (a, b) = if other < 3 { (other, 3) } else { (3, other) };
            assert!(
                rel(&paired, id(a), id(b), RelationKind::Shared).is_some(),
                "spoke to {other}"
            );
        }
        assert!(paired.ends.is_empty(), "shared memory has no terminal");
    }

    #[test]
    fn should_pair_tcp_by_reversed_tuples_across_v4_and_mapped_v6() {
        let (client, server) = (v4(127, 0, 0, 1, 40_000), v4(127, 0, 0, 1, 8080));
        let tables = [vec![
            tcp(client, server, 20),
            row(PortProto::Tcp6, server, client, 1, 21),
            row(PortProto::Tcp6, server, UNSET, 0x0a, 22),
        ]];
        let procs = [
            (id(1), Proc::new().sockets(&[20])),
            (id(2), Proc::new().sockets(&[21, 22])),
        ];
        let paired = run(&procs, &[], &tables);
        let r = rel(&paired, id(1), id(2), RelationKind::Inet).expect("confirmed pair");
        assert_eq!((r.count, r.candidate), (1, false));
        let server_ends = ends(&paired, id(2));
        assert_eq!(server_ends.listening.inet, 1);
        assert_eq!(
            server_ends.ports,
            [Port {
                proto: PortProto::Tcp6,
                port: 8080,
                scope: PortScope::Loopback
            }]
        );
    }

    #[test]
    fn should_pair_a_udp_client_with_its_local_server_as_a_candidate() {
        let resolver = v4(127, 0, 0, 53, 53);
        let tables = [vec![
            row(PortProto::Udp, resolver, UNSET, 7, 30),
            row(PortProto::Udp, v4(127, 0, 0, 1, 50_000), resolver, 1, 31),
            row(
                PortProto::Udp,
                v4(127, 0, 0, 1, 50_001),
                v4(127, 0, 0, 1, 9),
                1,
                32,
            ),
            row(PortProto::Udp, v4(0, 0, 0, 0, 9), UNSET, 7, 33),
        ]];
        let procs = [
            (id(1), Proc::new().sockets(&[30, 33])),
            (id(2), Proc::new().sockets(&[31, 32])),
        ];
        let paired = run(&procs, &[], &tables);
        let r = rel(&paired, id(1), id(2), RelationKind::Inet).expect("candidate");
        assert_eq!(
            (r.count, r.candidate),
            (2, true),
            "exact and wildcard servers"
        );
        assert_eq!(
            ends(&paired, id(1)).listening.inet,
            2,
            "a server keeps counting as listening"
        );
    }

    #[test]
    fn should_pair_across_namespaces_only_a_unique_reverse_off_loopback() {
        let (a, b) = (v4(10, 0, 0, 2, 40_000), v4(10, 0, 0, 1, 443));
        let procs = [
            (id(1), Proc::new().sockets(&[40])),
            (id(2), Proc::new().sockets(&[41, 42])),
        ];
        let tables = [vec![tcp(a, b, 40)], vec![tcp(b, a, 41)]];
        let r = rel(&run(&procs, &[], &tables), id(1), id(2), RelationKind::Inet).unwrap();
        assert!(r.candidate, "inferred across namespaces");

        let twice = [
            vec![tcp(a, b, 40)],
            vec![tcp(b, a, 41)],
            vec![tcp(b, a, 42)],
        ];
        let paired = run(&procs, &[], &twice);
        assert!(
            rel(&paired, id(1), id(2), RelationKind::Inet).is_none(),
            "found twice: no pair"
        );
        assert_eq!(
            ends(&paired, id(1)).unpaired.inet,
            1,
            "but it is on this host"
        );

        let (la, lb) = (v4(127, 0, 0, 1, 40_000), v4(127, 0, 0, 1, 443));
        let loopback = [vec![tcp(la, lb, 40)], vec![tcp(lb, la, 41)]];
        assert!(run(&procs, &[], &loopback).relations.is_empty(), "loopback");
    }

    #[test]
    fn should_keep_a_relation_a_candidate_only_while_every_object_is_inferred() {
        let resolver = v4(127, 0, 0, 53, 53);
        let (c, s) = (v4(127, 0, 0, 1, 40_000), v4(127, 0, 0, 1, 8080));
        let tables = [vec![
            row(PortProto::Udp, resolver, UNSET, 7, 30),
            row(PortProto::Udp, v4(127, 0, 0, 1, 50_000), resolver, 1, 31),
            tcp(s, c, 32),
            tcp(c, s, 33),
        ]];
        let procs = [
            (id(1), Proc::new().sockets(&[30, 32])),
            (id(2), Proc::new().sockets(&[31, 33])),
        ];
        let r = rel(&run(&procs, &[], &tables), id(1), id(2), RelationKind::Inet).unwrap();
        assert_eq!((r.count, r.candidate), (2, false));
    }

    #[test]
    fn should_count_each_terminal_class() {
        let tables = [vec![
            // Listening TCP on any address, and a bound UDP socket on loopback.
            row(PortProto::Tcp, v4(0, 0, 0, 0, 22), UNSET, 0x0a, 50),
            row(PortProto::Udp, v4(127, 0, 0, 1, 5353), UNSET, 7, 51),
            // Talking to another machine.
            tcp(v4(192, 168, 1, 5, 50_000), v4(93, 184, 216, 34, 443), 52),
            // Talking to this host, to a socket no readable process holds.
            tcp(v4(192, 168, 1, 5, 50_001), v4(192, 168, 1, 5, 631), 53),
            tcp(v4(192, 168, 1, 5, 631), v4(192, 168, 1, 5, 50_001), 54),
            // A TCP socket bound but neither listening nor connected: no class.
            row(PortProto::Tcp, v4(0, 0, 0, 0, 9), UNSET, 7, 55),
        ]];
        let unix = [
            listening(60),
            connected(61, 999),
            // Bound datagram socket: neither peer nor LISTEN, no class.
            UnixSocket {
                inode: 62,
                peer: None,
                listening: false,
            },
        ];
        let me = Proc::new()
            .sockets(&[50, 51, 52, 53, 55, 60, 61, 62, 70])
            .fifo(1, false, true)
            .fifo(2, true, false);
        let lost = Proc::new().no_netns().sockets(&[71, 72, 61]);
        let paired = run(&[(id(1), me), (id(2), lost)], &unix, &tables);
        let e = ends(&paired, id(1));
        assert_eq!((e.listening.unix, e.listening.inet), (1, 2));
        assert_eq!(e.off_host, 1);
        assert_eq!(
            (e.unpaired.unix, e.unpaired.pipe, e.unpaired.inet),
            (1, 2, 1)
        );
        assert_eq!(e.unplaced, 0);
        assert_eq!(
            e.ports,
            [
                Port {
                    proto: PortProto::Tcp,
                    port: 22,
                    scope: PortScope::Any
                },
                Port {
                    proto: PortProto::Udp,
                    port: 5353,
                    scope: PortScope::Loopback
                },
            ]
        );
        // Its sockets the dump does not name are unplaced; the one it names counts as unix.
        let lost = ends(&paired, id(2));
        assert_eq!(lost.unplaced, 2);
        assert_eq!(lost.unpaired.unix, 1);
    }

    #[test]
    fn should_not_match_an_unplaced_process_socket_as_inet() {
        let (c, s) = (v4(127, 0, 0, 1, 40_000), v4(127, 0, 0, 1, 8080));
        let tables = [vec![tcp(c, s, 80), tcp(s, c, 81)]];
        let procs = [
            (id(1), Proc::new().sockets(&[80])),
            (id(2), Proc::new().no_netns().sockets(&[81])),
        ];
        let paired = run(&procs, &[], &tables);
        assert!(paired.relations.is_empty());
        assert_eq!(ends(&paired, id(1)).unpaired.inet, 1);
        assert_eq!(ends(&paired, id(2)).unplaced, 1);
    }

    #[test]
    fn should_count_each_holder_of_an_inherited_socket() {
        let procs = [
            (id(1), Proc::new().sockets(&[10])),
            (id(2), Proc::new().sockets(&[10])),
        ];
        let paired = run(&procs, &[connected(10, 999)], &[]);
        assert_eq!(ends(&paired, id(1)).unpaired.unix, 1);
        assert_eq!(ends(&paired, id(2)).unpaired.unix, 1);
    }

    #[test]
    fn should_withhold_relations_with_another_users_process_and_count_them_unpaired() {
        let procs = [
            (
                id(1),
                Proc::new()
                    .sockets(&[10, 12])
                    .fifo(1, false, true)
                    .shared(1, true),
            ),
            (
                id(2),
                Proc::new()
                    .sockets(&[11])
                    .fifo(1, true, false)
                    .shared(1, false),
            ),
            (id(3), Proc::new().sockets(&[13, 20])),
        ];
        let unix = [
            connected(10, 11),
            connected(11, 10),
            connected(12, 13),
            connected(13, 12),
            listening(20),
        ];
        let mut paired = run(&procs, &unix, &[]);
        assert_eq!(paired.relations.len(), 4);
        conceal(&mut paired, |p| p != id(2));
        assert_eq!(paired.relations.len(), 1, "only 1 and 3, both the user's");
        assert!(rel(&paired, id(1), id(3), RelationKind::Unix).is_some());
        let e = ends(&paired, id(1));
        assert_eq!(
            (e.unpaired.unix, e.unpaired.pipe, e.unpaired.inet),
            (1, 1, 0),
            "the shared spoke is withheld uncounted"
        );
        assert!(
            !paired.ends.contains_key(&id(2)),
            "another user's ends are withheld"
        );
        assert_eq!(ends(&paired, id(3)).listening.unix, 1);
    }

    /// postcard's varint encoding of `n`.
    fn varint(mut n: u64) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let byte = u8::try_from(n & 0x7f).unwrap();
            n >>= 7;
            if n == 0 {
                out.push(byte);
                return out;
            }
            out.push(byte | 0x80);
        }
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }

    #[test]
    fn should_send_no_inode_address_or_remote_port_in_a_snapshot_of_relations() {
        // Distinctive values, so a match in the bytes cannot be chance.
        let (unix_a, unix_b, listen, client, peer) = (
            0x0bad_cafe_1001,
            0x0bad_cafe_1002,
            0x0bad_cafe_1003,
            0x0bad_cafe_1004,
            0x0bad_cafe_1005,
        );
        let (fifo, shm) = (0x0bad_cafe_1006, 0x0bad_cafe_1007);
        let (here, there) = ([198, 51, 100, 9], [203, 0, 113, 77]);
        let (local_port, remote_port, listen_port) = (40_001, 54_321, 8443);
        let local = Endpoint {
            addr: Addr::V4(here),
            port: local_port,
        };
        let tables = [vec![
            row(
                PortProto::Tcp,
                Endpoint {
                    port: listen_port,
                    ..local
                },
                UNSET,
                0x0a,
                listen,
            ),
            tcp(
                local,
                Endpoint {
                    addr: Addr::V4(there),
                    port: remote_port,
                },
                client,
            ),
        ]];
        let unix = [connected(unix_a, unix_b), connected(unix_b, unix_a)];
        let mut p1 = Proc::new()
            .sockets(&[unix_a, listen, client])
            .fifo(fifo, false, true)
            .shared(shm, true);
        p1.descriptors.fifos[0].object = (0x0bad_cafe_1008, fifo);
        let mut p2 = Proc::new()
            .sockets(&[unix_b, peer])
            .fifo(fifo, true, false)
            .shared(shm, false);
        p2.descriptors.fifos[0].object = (0x0bad_cafe_1008, fifo);
        let paired = run(&[(id(1), p1), (id(2), p2)], &unix, &tables);
        assert_eq!(paired.relations.len(), 3, "unix, pipe and shared");

        let mut relations: Vec<Relation> = paired.relations.values().copied().collect();
        relations.sort_unstable_by_key(Relation::key);
        let snapshot = procscape_protocol::ServerFrame::Snapshot(procscape_protocol::Snapshot {
            seq: 1,
            captured_at_ms: 0,
            paths: Vec::new(),
            processes: Vec::new(),
            relations,
            ends: paired.ends.into_iter().collect(),
        });
        let mut bytes = Vec::new();
        procscape_protocol::framing::write_frame(&mut bytes, &snapshot, &mut Vec::new()).unwrap();

        assert!(
            contains(&bytes, &varint(listen_port.into())),
            "control: the listening port is sent"
        );
        for inode in [
            unix_a,
            unix_b,
            listen,
            client,
            peer,
            fifo,
            shm,
            0x0bad_cafe_1008,
        ] {
            for needle in [
                varint(inode),
                inode.to_le_bytes().to_vec(),
                inode.to_be_bytes().to_vec(),
                u32::try_from(inode & 0xffff_ffff)
                    .unwrap()
                    .to_le_bytes()
                    .to_vec(),
            ] {
                assert!(!contains(&bytes, &needle), "inode {inode:#x} leaked");
            }
        }
        for addr in [here, there] {
            let mut reversed = addr;
            reversed.reverse();
            assert!(!contains(&bytes, &addr) && !contains(&bytes, &reversed));
        }
        for port in [local_port, remote_port] {
            assert!(!contains(&bytes, &varint(port.into())), "port {port}");
            assert!(!contains(&bytes, &port.to_le_bytes()));
            assert!(!contains(&bytes, &port.to_be_bytes()));
        }
    }

    #[test]
    fn should_take_shared_objects_only_from_pairable_shared_mappings() {
        let paths = [
            "",
            "/dev/dri/renderD128",
            "/dev/shm/wl",
            "/dev/zero (deleted)",
            "/memfd:x (deleted)",
        ];
        let region = |path: u32, inode, perms| Region {
            start: 0,
            end: 0x1000,
            perms: Perms(perms),
            offset: 0,
            dev: 5,
            inode,
            path: PathId(path),
        };
        let rw_s = Perms::READ | Perms::WRITE | Perms::SHARED;
        let regions = [
            region(1, 1, rw_s),
            region(2, 2, Perms::READ | Perms::SHARED),
            region(2, 2, rw_s),
            region(3, 3, rw_s),
            region(4, 4, rw_s),
            region(4, 0, rw_s),
            region(4, 5, Perms::READ | Perms::WRITE),
        ];
        let maps = shared_maps(&regions, |p| paths[p.0 as usize]);
        let writable = |inode| SharedMap {
            object: (5, inode),
            writable: true,
        };
        assert_eq!(maps, [writable(2), writable(3), writable(4)]);
    }
}

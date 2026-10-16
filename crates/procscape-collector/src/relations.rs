//! Pairs the kernel objects processes hold into relations, and counts the sockets that
//! form none as terminals (ADR-200 decisions 3, 4, 5, 9 and 10).
//!
//! Everything here works on what a scan already read, so it is pure and testable with
//! fixtures: each process's descriptors and shared mappings, the unix sockets from the
//! `sock_diag` dump, each network namespace's TCP and UDP tables, and the host's bridges.
//! A connection off the host is classified once more (ADR-202 decision 1): toward a local
//! bridge, as a client of a port served here, or as a service; the far ends are counted per
//! process by key, and the endpoint table gives them their ids.
//!
//! Other users' processes shape the input, so the work is bounded. Each object's holders
//! pair in time linear in their number, a tuple or bound endpoint shared by too many
//! sockets pairs with nothing, and the whole pass runs within an operation budget: a
//! pass that spends it is marked cut and its result is not used. The relations that come
//! out are capped per process and kind and in total, and the ports per scan, so what a
//! snapshot carries stays bounded.

mod inet;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};

use procscape_protocol::{
    Bridge, EndpointKey, Ends, PathId, Port, ProcessId, Region, Relation, RelationKey, RelationKind,
};

use crate::{
    fds::{Descriptors, FifoId},
    nettables::NsTables,
    sockdiag::UnixSocket,
};

/// Most pairs one object's holders form before it becomes a star (decision 4).
pub const MAX_PAIRS_PER_OBJECT: usize = 64;

/// What one pass may do at most, and how much of its result travels.
#[derive(Clone, Copy, Debug)]
pub struct Caps {
    /// Operations one pass may spend: an input read, a row or object visited, a holder
    /// looked at, a key made.
    pub ops: u64,
    /// Most relations one process keeps per kind.
    pub per_kind: usize,
    /// Most relations in all.
    pub relations: usize,
    /// Most listening ports in all.
    pub ports: usize,
}

/// Operations one pass may spend. A scan on the reference desktop spends about 43,000
/// unprivileged, in 2 ms, about 46 ns each; privileged, with every process's descriptors
/// and maps readable, about three times that is expected. This allows thirty times the
/// privileged figure, about 0.2 s of pairing.
pub const MAX_PAIR_OPS: u64 = 1 << 22;
/// Most relations one process keeps per kind: four times the busiest process measured on
/// the reference desktop unprivileged (80 pipe relations; unix 76, shared 73, inet 2).
pub const MAX_RELATIONS_PER_KIND: usize = 320;
/// Most relations a scan sends: about four times SPEC §16's 6,816 relations at the
/// reference scale. At [`procscape_protocol::MAX_RELATION_BYTES`] each, at most 1.2 MiB.
pub const MAX_RELATIONS: usize = 32_768;
/// Most listening ports a scan sends, across processes; 64 KiB at four bytes each.
pub const MAX_PORTS_PER_SCAN: usize = 16_384;

impl Default for Caps {
    fn default() -> Self {
        Self {
            ops: MAX_PAIR_OPS,
            per_kind: MAX_RELATIONS_PER_KIND,
            relations: MAX_RELATIONS,
            ports: MAX_PORTS_PER_SCAN,
        }
    }
}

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
/// for many unrelated buffers, such as a GPU's render node, and an anonymous inode
/// (`anon_inode:[perf_event]`, a KVM vcpu, a BPF map) is one inode the kernel shares
/// between unrelated objects.
fn pairable_path(path: &str) -> bool {
    if path.starts_with("anon_inode:") {
        return false;
    }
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
    /// Wholly the user's own by ADR-401's test. Another user's input never displaces a
    /// relation with an own end: such relations rank first under every cap.
    pub own: bool,
}

impl Holdings<'_> {
    /// What pairing may see of a process: everything when `visible`, nothing otherwise.
    /// Under `--conceal` another user's process is invisible, so the result is what an
    /// unprivileged collector would find among the user's own processes (decision 10):
    /// how many hidden processes hold an object, and which of them started first, cannot
    /// move a count or a star's centre.
    #[must_use]
    pub fn visible(self, visible: bool) -> Self {
        if visible {
            self
        } else {
            Self {
                descriptors: None,
                shared: &[],
                ..self
            }
        }
    }
}

/// Where one process's connections off the host go (ADR-202 decisions 1 to 3): its
/// connections to each endpoint, by key, and to each local bridge, by index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    /// Service and client connections, by endpoint.
    pub endpoints: HashMap<EndpointKey, u32>,
    /// Connections whose remote address lies in a bridge's subnet, by the bridge's index.
    pub bridged: BTreeMap<u32, u32>,
}

/// Relations and the terminal counts of every process with any.
#[derive(Debug, Default)]
pub struct Paired {
    /// One relation per key.
    pub relations: HashMap<RelationKey, Relation>,
    /// Terminal counts and ports; a process with none is absent. `fds` is left at its
    /// default for the caller to set, and its endpoints and bridged counts for the endpoint
    /// table to fill from `reach`.
    pub ends: HashMap<ProcessId, Ends>,
    /// Where each process's connections off the host go; a process with none is absent.
    pub reach: HashMap<ProcessId, Reach>,
    /// Operations spent.
    pub ops: u64,
    /// The operation budget ran out: the result is incomplete and must not be sent.
    pub cut: bool,
    /// More relations than [`Caps::relations`]; the rest were left out.
    pub relations_cut: bool,
    /// The most relations one process had of each kind before the caps, in
    /// [`RelationKind::ALL`] order.
    pub busiest: [usize; 4],
    /// Relations the caps left out.
    pub left_out: usize,
}

/// Counts operations against a budget.
#[derive(Debug)]
struct Ops {
    spent: u64,
    limit: u64,
}

impl Ops {
    /// Spends `n`; false once the budget is gone.
    fn spend(&mut self, n: usize) -> bool {
        self.spent = self.spent.saturating_add(n as u64);
        self.spent <= self.limit
    }

    fn exhausted(&self) -> bool {
        self.spent > self.limit
    }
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

/// The order of who started first.
fn started(p: ProcessId) -> (u64, u32) {
    (p.start_ticks, p.pid)
}

/// The two earliest-started holders of a side.
fn two_earliest(side: &[ProcessId]) -> (Option<ProcessId>, Option<ProcessId>) {
    let (mut first, mut second): (Option<ProcessId>, Option<ProcessId>) = (None, None);
    for &p in side {
        if first.is_none_or(|f| started(p) < started(f)) {
            (first, second) = (Some(p), first);
        } else if second.is_none_or(|s| started(p) < started(s)) {
            second = Some(p);
        }
    }
    (first, second)
}

/// How many holders appear on both sides; a small side is searched directly, a large
/// one through a set, so the count is linear in the holders either way.
fn on_both_sides(a: &[ProcessId], b: &[ProcessId]) -> usize {
    if b.len() <= 16 {
        a.iter().filter(|p| b.contains(p)).count()
    } else {
        let b: HashSet<ProcessId> = b.iter().copied().collect();
        a.iter().filter(|p| b.contains(p)).count()
    }
}

/// The relation keys one object makes between its holders on side `a` and side `b`
/// (decision 4): every holder of one side with every holder of the other while that
/// makes at most [`MAX_PAIRS_PER_OBJECT`] pairs, else a star, each holder joined to the
/// earliest-started holder of the other side other than itself. Linear in the holders.
/// The sides hold each process once.
fn object_keys(
    a: &[ProcessId],
    b: &[ProcessId],
    kind: RelationKind,
    ops: &mut Ops,
) -> Vec<RelationKey> {
    ops.spend(a.len() + b.len());
    let pairs = a
        .len()
        .saturating_mul(b.len())
        .saturating_sub(on_both_sides(a, b));
    let mut keys = Vec::new();
    if pairs <= MAX_PAIRS_PER_OBJECT {
        // At most 64 pairs plus one skipped self-pair per process on both sides.
        for &x in a {
            keys.extend(b.iter().filter_map(|&y| key(x, y, kind)));
        }
    } else {
        let other = |(first, second): (Option<ProcessId>, Option<ProcessId>), x| {
            if first == Some(x) { second } else { first }
        };
        let (ea, eb) = (two_earliest(a), two_earliest(b));
        for &x in a {
            keys.extend(other(eb, x).and_then(|y| key(x, y, kind)));
        }
        for &y in b {
            keys.extend(other(ea, y).and_then(|x| key(x, y, kind)));
        }
    }
    keys.sort_unstable();
    keys.dedup();
    ops.spend(keys.len());
    keys
}

/// A pipe's writers and readers.
type Sides = (Vec<ProcessId>, Vec<ProcessId>);

/// Where a relation ranks under every cap: 0 between two of the user's own processes,
/// 1 between an own process and another user's, 2 between two of other users'. Another
/// user's input never displaces the user's own, nor a link between their own processes
/// one of theirs with a stranger.
pub fn rank(key: RelationKey, own: impl Fn(ProcessId) -> bool) -> usize {
    2 - usize::from(own(key.a)) - usize::from(own(key.b))
}

/// Accumulates relations and terminal counts.
struct Builder {
    paired: Paired,
    ports: HashMap<ProcessId, Vec<Port>>,
    ops: Ops,
    /// Most relations made before the caps trim them: four times what may travel. A
    /// relation between two own processes is exempt; past it, a new relation displaces
    /// one of a worse rank, or is not made.
    ceiling: usize,
    /// The user's own processes.
    own: HashSet<ProcessId>,
    /// Relations made, by rank, in the order made: where one to displace is found.
    made: [Vec<RelationKey>; 3],
    /// Relations not made or displaced, each counted once at both its ends.
    unmade: HashSet<RelationKey>,
}

impl Builder {
    fn ends(&mut self, id: ProcessId) -> &mut Ends {
        self.paired.ends.entry(id).or_default()
    }

    fn reach(&mut self, id: ProcessId) -> &mut Reach {
        self.paired.reach.entry(id).or_default()
    }

    /// Adds one object to each of `keys`; a relation stays a candidate only while every
    /// object behind it is. Past the ceiling, a new relation displaces the most recently
    /// made one of a worse [`rank`], or is not made, so the table the caps then trim stays
    /// a bounded multiple of what may travel and holds the best-ranked relations.
    fn add(&mut self, keys: &[RelationKey], candidate: bool) {
        for &key in keys {
            if let Some(r) = self.paired.relations.get_mut(&key) {
                r.count = r.count.saturating_add(1);
                r.candidate &= candidate;
                continue;
            }
            let own = &self.own;
            let rank = rank(key, |p| own.contains(&p));
            if rank > 0 && self.paired.relations.len() >= self.ceiling {
                let Some(displaced) = self.displace(rank) else {
                    self.unmake(key);
                    continue;
                };
                self.unmake(displaced);
            }
            self.make(key, rank, candidate);
        }
    }

    fn make(&mut self, key: RelationKey, rank: usize, candidate: bool) {
        self.paired.relations.insert(
            key,
            Relation {
                a: key.a,
                b: key.b,
                kind: key.kind,
                count: 1,
                candidate,
            },
        );
        if rank > 0 {
            self.made[rank].push(key);
        }
        // Made after all: no longer counted as left out.
        if self.unmade.remove(&key) {
            self.paired.left_out -= 1;
            for end in [key.a, key.b] {
                let left = &mut self.ends(end).relations_left;
                *left = left.saturating_sub(1);
            }
        }
    }

    /// Removes a relation of a rank worse than `rank`, the worst first.
    fn displace(&mut self, rank: usize) -> Option<RelationKey> {
        for worse in (rank + 1..3).rev() {
            while let Some(key) = self.made[worse].pop() {
                if self.paired.relations.remove(&key).is_some() {
                    return Some(key);
                }
            }
        }
        None
    }

    /// Counts a relation left out at both its ends, once.
    fn unmake(&mut self, key: RelationKey) {
        self.paired.relations_cut = true;
        if self.unmade.insert(key) {
            self.paired.left_out += 1;
            for end in [key.a, key.b] {
                let left = &mut self.ends(end).relations_left;
                *left = left.saturating_add(1);
            }
        }
    }

    fn unix(&mut self, unix: &[UnixSocket], holders: &HashMap<u64, Vec<ProcessId>>) {
        self.ops.spend(unix.len());
        let dumped: HashMap<u64, &UnixSocket> = unix.iter().map(|s| (s.inode, s)).collect();
        for socket in unix {
            if !self.ops.spend(1) {
                return;
            }
            let Some(here) = holders.get(&socket.inode) else {
                continue;
            };
            self.ops.spend(here.len());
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
                        let keys = object_keys(here, there, RelationKind::Unix, &mut self.ops);
                        self.add(&keys, false);
                    }
                }
            }
        }
    }

    fn pipes(&mut self, fifos: &[(FifoId, Sides)]) {
        for (_, (writers, readers)) in fifos {
            if !self.ops.spend(1) {
                return;
            }
            if !writers.is_empty() && !readers.is_empty() {
                let keys = object_keys(writers, readers, RelationKind::Pipe, &mut self.ops);
                self.add(&keys, false);
            }
            // An end whose other side no readable process holds, the holder included.
            let lone = writers.iter().filter(|_| readers.is_empty());
            for &p in lone.chain(readers.iter().filter(|_| writers.is_empty())) {
                self.ends(p).unpaired.pipe += 1;
            }
        }
    }

    fn shared(&mut self, objects: &[(SharedId, Vec<(ProcessId, bool)>)]) {
        for (_, holders) in objects {
            if !self.ops.spend(holders.len()) {
                return;
            }
            // A star around the earliest-started writer: n - 1 relations, never n(n - 1)/2.
            let Some(centre) = holders
                .iter()
                .filter(|h| h.1)
                .map(|h| h.0)
                .min_by_key(|&p| started(p))
            else {
                continue;
            };
            let keys: Vec<RelationKey> = holders
                .iter()
                .filter_map(|&(p, _)| key(centre, p, RelationKind::Shared))
                .collect();
            self.ops.spend(keys.len());
            self.add(&keys, false);
        }
    }
}

/// Sorts a map into a list in key order, so a pass visits objects the same way each time.
fn sorted<K: Ord + Copy, V>(map: HashMap<K, V>) -> Vec<(K, V)> {
    let mut list: Vec<(K, V)> = map.into_iter().collect();
    list.sort_unstable_by_key(|(k, _)| *k);
    list
}

/// Pairs every process's holdings (decisions 3 to 5), counts its terminals (decision 9),
/// sorts its connections off the host among `bridges`, clients and services (ADR-202
/// decision 1), and applies `caps`, breaking ties toward relations already `sent`. A process
/// is placed when its network namespace's tables are among `tables`; a socket of any other
/// process that the unix dump does not name is unplaced.
pub fn pair(
    processes: &[Holdings<'_>],
    unix: &[UnixSocket],
    tables: &[NsTables],
    bridges: &[Bridge],
    caps: Caps,
    sent: &HashSet<RelationKey>,
) -> Paired {
    let mut builder = Builder {
        paired: Paired::default(),
        ports: HashMap::new(),
        ops: Ops {
            spent: 0,
            limit: caps.ops,
        },
        ceiling: caps.relations.saturating_mul(4),
        own: processes.iter().filter(|h| h.own).map(|h| h.id).collect(),
        made: [Vec::new(), Vec::new(), Vec::new()],
        unmade: HashSet::new(),
    };
    let read: HashMap<u64, bool> = tables.iter().map(|t| (t.netns, t.cut)).collect();
    let dumped: HashSet<u64> = unix.iter().map(|s| s.inode).collect();
    let mut all_sockets: HashMap<u64, Vec<ProcessId>> = HashMap::new();
    let mut placed_sockets: HashMap<u64, Vec<ProcessId>> = HashMap::new();
    let mut fifos: HashMap<FifoId, Sides> = HashMap::new();
    let mut objects: HashMap<SharedId, Vec<(ProcessId, bool)>> = HashMap::new();

    for h in processes {
        let d = h.descriptors;
        if !builder
            .ops
            .spend(1 + h.shared.len() + d.map_or(0, Descriptors::len))
        {
            break;
        }
        for m in h.shared {
            objects
                .entry(m.object)
                .or_default()
                .push((h.id, m.writable));
        }
        let Some(d) = d else { continue };
        // Placed only when the namespace's tables were read; cut when they were cut.
        let placed = d.netns.and_then(|ns| read.get(&ns).copied());
        for &s in &d.sockets {
            all_sockets.entry(s).or_default().push(h.id);
            if dumped.contains(&s) {
                continue;
            }
            match placed {
                Some(cut) => {
                    placed_sockets.entry(s).or_default().push(h.id);
                    if cut {
                        builder.ends(h.id).tables_cut = true;
                    }
                }
                // No namespace to match it in (decisions 2 and 9).
                None => builder.ends(h.id).unplaced += 1,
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

    if !builder.ops.exhausted() {
        builder.unix(unix, &all_sockets);
        builder.pipes(&sorted(fifos));
        builder.inet(tables, bridges, &placed_sockets);
        builder.shared(&sorted(objects));
    }
    let Builder {
        mut paired,
        ports,
        ops,
        own,
        ..
    } = builder;
    paired.ops = ops.spent;
    paired.cut = ops.exhausted();
    // Listening ports go to the user's own processes first.
    let mut room = caps.ports;
    let mut ports = sorted(ports);
    ports.sort_by_key(|(id, _)| !own.contains(id));
    for (id, ports) in ports {
        room -= paired.ends.entry(id).or_default().set_ports(ports, room);
    }
    limit(&mut paired, caps, &own, sent);
    paired
}

/// What [`limit_relations`] left out.
#[derive(Debug, Default)]
pub struct Limited {
    /// Relations left out, by each of their ends.
    pub left: HashMap<ProcessId, u32>,
    /// Relations left out.
    pub left_out: usize,
    /// The cap on relations in all was reached.
    pub relations_cut: bool,
    /// The most relations one process had of each kind before the caps.
    pub busiest: [usize; 4],
}

/// Keeps at most `caps.per_kind` relations per process and kind and `caps.relations` in
/// all, by [`rank`] first, then the relations standing for the most objects, then those
/// already `sent`, so a tie at a cap keeps the same relations scan after scan instead of
/// trading one for another, and says what it left out.
pub fn limit_relations(
    relations: &mut HashMap<RelationKey, Relation>,
    caps: Caps,
    own: impl Fn(ProcessId) -> bool,
    sent: impl Fn(&RelationKey) -> bool,
) -> Limited {
    let kind = |k: RelationKind| RelationKind::ALL.iter().position(|x| *x == k).unwrap_or(0);
    let mut limited = Limited::default();
    let mut per: HashMap<(ProcessId, usize), usize> = HashMap::new();
    for r in relations.values() {
        for end in [r.a, r.b] {
            let n = per.entry((end, kind(r.kind))).or_default();
            *n += 1;
            limited.busiest[kind(r.kind)] = limited.busiest[kind(r.kind)].max(*n);
        }
    }
    if relations.len() <= caps.relations && per.values().all(|&n| n <= caps.per_kind) {
        return limited;
    }
    let mut order: Vec<Relation> = relations.values().copied().collect();
    order.sort_unstable_by_key(|r| {
        let key = r.key();
        (
            rank(key, &own),
            std::cmp::Reverse(r.count),
            !sent(&key),
            key,
        )
    });
    let mut kept: HashMap<(ProcessId, usize), usize> = HashMap::new();
    let mut total = 0;
    for r in order {
        let k = kind(r.kind);
        let room = |end| kept.get(&(end, k)).copied().unwrap_or(0) < caps.per_kind;
        if total < caps.relations && room(r.a) && room(r.b) {
            *kept.entry((r.a, k)).or_default() += 1;
            *kept.entry((r.b, k)).or_default() += 1;
            total += 1;
            continue;
        }
        limited.relations_cut |= total >= caps.relations;
        relations.remove(&r.key());
        limited.left_out += 1;
        for end in [r.a, r.b] {
            *limited.left.entry(end).or_default() += 1;
        }
    }
    limited
}

/// Applies the caps to a pass's relations and counts what they left out in the ends.
fn limit(paired: &mut Paired, caps: Caps, own: &HashSet<ProcessId>, sent: &HashSet<RelationKey>) {
    let limited = limit_relations(
        &mut paired.relations,
        caps,
        |p| own.contains(&p),
        |k| sent.contains(k),
    );
    for (i, n) in limited.busiest.into_iter().enumerate() {
        paired.busiest[i] = paired.busiest[i].max(n);
    }
    paired.left_out += limited.left_out;
    paired.relations_cut |= limited.relations_cut;
    for (end, n) in limited.left {
        let left = &mut paired.ends.entry(end).or_default().relations_left;
        *left = left.saturating_add(n);
    }
}

/// Drops every relation not between two of the user's own processes and every other
/// user's ends and reach (decision 10, ADR-202 decision 7). With other users' holdings made
/// invisible before pairing, there are none to drop; this holds the line should that change.
pub fn conceal(paired: &mut Paired, own: impl Fn(ProcessId) -> bool) {
    paired.relations.retain(|_, r| own(r.a) && own(r.b));
    paired.ends.retain(|&id, _| own(id));
    paired.reach.retain(|&id, _| own(id));
}

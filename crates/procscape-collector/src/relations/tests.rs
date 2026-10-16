//! Pairing, terminals and caps against fixtures (ADR-200 decisions 3 to 10).

use procscape_protocol::{Perms, PortProto, PortScope, Role, Transport};

use super::*;
use crate::{
    fds::FifoEnd,
    nettables::{Addr, Endpoint, Row},
};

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
    own: bool,
}

impl Proc {
    fn new() -> Self {
        Self {
            descriptors: Descriptors {
                netns: Some(1),
                ..Descriptors::default()
            },
            shared: Vec::new(),
            own: true,
        }
    }
    /// Another user's process.
    fn other(mut self) -> Self {
        self.own = false;
        self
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

/// Each list of rows as one namespace's tables, the first being namespace 1.
fn namespaces(tables: &[Vec<Row>]) -> Vec<NsTables> {
    (1..)
        .zip(tables)
        .map(|(netns, rows)| NsTables {
            netns,
            rows: rows.clone(),
            cut: false,
        })
        .collect()
}

fn holdings(procs: &[(ProcessId, Proc)]) -> Vec<Holdings<'_>> {
    procs
        .iter()
        .map(|(id, p)| Holdings {
            id: *id,
            descriptors: Some(&p.descriptors),
            shared: &p.shared,
            own: p.own,
        })
        .collect()
}

fn run(procs: &[(ProcessId, Proc)], unix: &[UnixSocket], tables: &[Vec<Row>]) -> Paired {
    run_with(procs, unix, &namespaces(tables), Caps::default())
}

fn run_with(
    procs: &[(ProcessId, Proc)],
    unix: &[UnixSocket],
    tables: &[NsTables],
    caps: Caps,
) -> Paired {
    let paired = pair(&holdings(procs), unix, tables, &[], caps, &HashSet::new());
    assert!(!paired.cut, "a fixture fits the operation budget");
    paired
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

    // A browser's QUIC to a remote 443 finds no local server bound to 0.0.0.0:443.
    let quic = [vec![
        row(PortProto::Udp, v4(0, 0, 0, 0, 443), UNSET, 7, 40),
        row(
            PortProto::Udp,
            v4(192, 168, 1, 5, 50_000),
            v4(142, 250, 1, 1, 443),
            1,
            41,
        ),
    ]];
    let procs = [
        (id(1), Proc::new().sockets(&[40])),
        (id(2), Proc::new().sockets(&[41])),
    ];
    let paired = run(&procs, &[], &quic);
    assert!(paired.relations.is_empty(), "no pair with a local server");
    assert_eq!(ends(&paired, id(2)).off_host, 1);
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
fn should_pair_under_conceal_as_if_other_users_processes_were_not_there() {
    // The user's 1 and 3 share a socket pair; 1's other socket's peer is held by three
    // processes of other users, and a shared object has an earlier writer among them.
    let mut procs = vec![
        (id(1), Proc::new().sockets(&[10, 12]).shared(1, true)),
        (id(3), Proc::new().sockets(&[13]).shared(1, true)),
    ];
    for hidden in [20, 21, 22] {
        procs.push((
            ProcessId {
                pid: hidden,
                start_ticks: 0,
            },
            Proc::new().sockets(&[11]).shared(1, true),
        ));
    }
    let unix = [
        connected(10, 11),
        connected(11, 10),
        connected(12, 13),
        connected(13, 12),
    ];
    let own = |p: ProcessId| p.start_ticks != 0;
    let visible: Vec<Holdings<'_>> = holdings(&procs)
        .into_iter()
        .map(|h| h.visible(own(h.id)))
        .collect();
    let mut paired = pair(&visible, &unix, &[], &[], Caps::default(), &HashSet::new());
    conceal(&mut paired, own);
    let mut keys: Vec<RelationKey> = paired.relations.keys().copied().collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            RelationKey {
                a: id(1),
                b: id(3),
                kind: RelationKind::Unix
            },
            RelationKey {
                a: id(1),
                b: id(3),
                kind: RelationKind::Shared
            },
        ],
        "the star centres on the earliest own writer, not the hidden earlier one"
    );
    assert_eq!(
        ends(&paired, id(1)).unpaired.unix,
        1,
        "one socket whose peer no visible process holds, however many hide behind it"
    );
    assert!(paired.ends.keys().all(|&p| own(p)));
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

/// Relations and ends carry no inode, address or port but a listening one's. The far end of
/// a connection off the host travels only as an entry of the endpoint table (ADR-202), which
/// pairing does not fill: the state's tests check what that table sends.
#[test]
#[allow(clippy::too_many_lines)] // one snapshot, checked byte by byte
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
        storage: procscape_protocol::Storage::default(),
        files: Vec::new(),
        endpoints: Vec::new(),
        bridges: Vec::new(),
        cpus: Vec::new(),
        firmware: procscape_protocol::Firmware::default(),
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
            varint(inode & 0xffff_ffff),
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
        "anon_inode:[perf_event]",
        "anon_inode:kvm-vcpu:0",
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
        region(5, 6, rw_s),
        region(6, 7, rw_s),
    ];
    let maps = shared_maps(&regions, |p| paths[p.0 as usize]);
    let writable = |inode| SharedMap {
        object: (5, inode),
        writable: true,
    };
    assert_eq!(maps, [writable(2), writable(3), writable(4)]);
}

/// Who holds a crowd of sockets.
#[derive(Clone, Copy, Debug)]
enum Owners {
    /// One process holds them all.
    One,
    /// One process holds each crowd, a different one each.
    Split,
    /// Two processes share the first crowd.
    Mixed,
}

/// `k` UDP sockets sharing one connected loopback tuple, and `k` sharing its reverse, as
/// `SO_REUSEADDR` lets any user make them, held as `owners` says.
fn reuseaddr_crowd(k: u64, owners: Owners) -> (Vec<(ProcessId, Proc)>, Vec<Vec<Row>>) {
    let (a, b) = (v4(127, 0, 0, 1, 40_000), v4(127, 0, 0, 1, 40_001));
    let mut rows = Vec::new();
    for i in 0..k {
        rows.push(row(PortProto::Udp, a, b, 1, 1_000_000 + i));
        rows.push(row(PortProto::Udp, b, a, 1, 2_000_000 + i));
    }
    let forward: Vec<u64> = (0..k).map(|i| 1_000_000 + i).collect();
    let back: Vec<u64> = (0..k).map(|i| 2_000_000 + i).collect();
    let procs = match owners {
        Owners::One => vec![(id(1), Proc::new().sockets(&[forward, back].concat()))],
        Owners::Split => vec![
            (id(1), Proc::new().sockets(&forward)),
            (id(2), Proc::new().sockets(&back)),
        ],
        Owners::Mixed => {
            let (even, odd): (Vec<u64>, Vec<u64>) = forward.iter().partition(|&&i| i % 2 == 0);
            vec![
                (id(1), Proc::new().sockets(&even)),
                (id(3), Proc::new().sockets(&odd)),
                (id(2), Proc::new().sockets(&back)),
            ]
        }
    };
    (procs, vec![rows])
}

/// `k` UDP sockets bound to one loopback endpoint and `k` clients of it in another
/// process; the servers are one process's, or split between two when `mixed`.
fn bound_crowd(k: u64, mixed: bool) -> (Vec<(ProcessId, Proc)>, Vec<Vec<Row>>) {
    let server = v4(127, 0, 0, 53, 53);
    let mut rows = Vec::new();
    for i in 0..k {
        rows.push(row(PortProto::Udp, server, UNSET, 7, 1_000_000 + i));
        let client = v4(127, 0, 0, 1, u16::try_from(10_000 + i).unwrap());
        rows.push(row(PortProto::Udp, client, server, 1, 2_000_000 + i));
    }
    let servers: Vec<u64> = (0..k).map(|i| 1_000_000 + i).collect();
    let clients: Vec<u64> = (0..k).map(|i| 2_000_000 + i).collect();
    let mut procs = vec![(id(2), Proc::new().sockets(&clients))];
    if mixed {
        let (even, odd): (Vec<u64>, Vec<u64>) = servers.iter().partition(|&&i| i % 2 == 0);
        procs.push((id(1), Proc::new().sockets(&even)));
        procs.push((id(3), Proc::new().sockets(&odd)));
    } else {
        procs.push((id(1), Proc::new().sockets(&servers)));
    }
    (procs, vec![rows])
}

/// One FIFO opened read-write by `n` processes.
fn rdwr_fifo(n: u32) -> Vec<(ProcessId, Proc)> {
    (1..=n)
        .map(|p| (id(p), Proc::new().fifo(1, true, true)))
        .collect()
}

/// Operations a fixture spends, for each size.
fn ops_at(sizes: &[u64], fixture: impl Fn(u64) -> Paired) -> Vec<u64> {
    sizes.iter().map(|&k| fixture(k).ops).collect()
}

/// Work that grows linearly: doubling the input at most a little more than doubles the
/// operations, and each input item costs a few operations, not one per other item.
#[allow(clippy::cast_precision_loss)] // ratios of small counts
fn assert_linear(what: &str, sizes: &[u64], ops: &[u64]) {
    eprintln!("{what}: sizes {sizes:?} ops {ops:?}");
    for (pair, sizes) in ops.windows(2).zip(sizes.windows(2)) {
        let (grew, by) = (
            pair[1] as f64 / pair[0] as f64,
            sizes[1] as f64 / sizes[0] as f64,
        );
        assert!(
            grew <= by * 1.1,
            "{what}: ops grew {grew:.2}x for {by:.2}x input"
        );
    }
    for (&k, &n) in sizes.iter().zip(ops) {
        assert!(n <= 16 * k, "{what}: {n} ops for {k} items");
    }
}

fn unpaired_inet(paired: &Paired) -> u64 {
    paired
        .ends
        .values()
        .map(|e| u64::from(e.unpaired.inet))
        .sum()
}

#[test]
fn should_pair_a_crowded_tuple_only_when_one_process_holds_it_in_linear_time() {
    let sizes = [1000, 2000, 4000];
    for owners in [Owners::One, Owners::Split, Owners::Mixed] {
        let ops = ops_at(&sizes, |k| {
            let (procs, tables) = reuseaddr_crowd(k, owners);
            let paired = run(&procs, &[], &tables);
            match owners {
                // One process on both ends: answered, and no relation to itself.
                Owners::One => {
                    assert!(paired.relations.is_empty());
                    assert_eq!(unpaired_inet(&paired), 0);
                }
                Owners::Split => {
                    assert!(rel(&paired, id(1), id(2), RelationKind::Inet).is_some());
                    assert_eq!(unpaired_inet(&paired), 0);
                }
                // Spread across processes: ambiguous, every socket unpaired.
                Owners::Mixed => {
                    assert!(paired.relations.is_empty());
                    assert_eq!(unpaired_inet(&paired), 2 * k);
                }
            }
            paired
        });
        assert_linear(&format!("SO_REUSEADDR tuple, {owners:?}"), &sizes, &ops);
    }
}

#[test]
fn should_pair_a_crowded_bound_endpoint_only_when_one_process_holds_it_in_linear_time() {
    let sizes = [1000, 2000, 4000];
    for mixed in [false, true] {
        let ops = ops_at(&sizes, |k| {
            let (procs, tables) = bound_crowd(k, mixed);
            let paired = run(&procs, &[], &tables);
            if mixed {
                assert!(paired.relations.is_empty());
                assert_eq!(
                    ends(&paired, id(2)).unpaired.inet,
                    u32::try_from(k).unwrap()
                );
            } else {
                assert!(rel(&paired, id(1), id(2), RelationKind::Inet).is_some());
                assert_eq!(ends(&paired, id(2)).unpaired.inet, 0);
            }
            paired
        });
        assert_linear(&format!("bound UDP endpoint, mixed {mixed}"), &sizes, &ops);
    }
}

#[test]
fn should_star_a_fifo_every_holder_reads_and_writes_in_linear_time() {
    let sizes = [2000, 4000, 8000];
    let ops = ops_at(&sizes, |n| {
        let paired = run(&rdwr_fifo(u32::try_from(n).unwrap()), &[], &[]);
        // Each holder writes to the earliest and reads from it; the earliest pairs with
        // the second both ways. The caps then trim the centre to its share.
        assert!(paired.relations.len() <= 2 * usize::try_from(n).unwrap());
        paired
    });
    assert_linear("O_RDWR FIFO", &sizes, &ops);
}

#[test]
fn should_pair_a_resolver_whatever_its_threads_unless_processes_share_its_port() {
    let resolver = v4(127, 0, 0, 53, 53);
    let client = row(PortProto::Udp, v4(127, 0, 0, 1, 50_000), resolver, 1, 99);
    // `threads` sockets bound to the resolver's address, every `split`-th one held by
    // another process.
    let run_threads = |threads: u64, split: Option<u64>| {
        let mut rows: Vec<Row> = (0..threads)
            .map(|i| row(PortProto::Udp, resolver, UNSET, 7, 10 + i))
            .collect();
        rows.push(client);
        let (theirs, mine): (Vec<u64>, Vec<u64>) = (0..threads)
            .map(|i| 10 + i)
            .partition(|i| split.is_some_and(|n| i % n == 0));
        let mut procs = vec![
            (id(1), Proc::new().sockets(&mine)),
            (id(2), Proc::new().sockets(&[99])),
        ];
        if !theirs.is_empty() {
            procs.push((id(3), Proc::new().sockets(&theirs)));
        }
        run(&procs, &[], &[rows])
    };
    for threads in [4, 8] {
        let paired = run_threads(threads, None);
        let r = rel(&paired, id(1), id(2), RelationKind::Inet).expect("one relation");
        assert_eq!(
            (r.count, r.candidate),
            (1, true),
            "{threads} threads: one object"
        );
        assert_eq!(
            ends(&paired, id(1)).listening.inet,
            u32::try_from(threads).unwrap()
        );
    }
    let shared = run_threads(5, Some(2));
    assert!(
        shared.relations.is_empty(),
        "five sockets two processes hold are ambiguous"
    );
    assert_eq!(ends(&shared, id(2)).unpaired.inet, 1);
}

#[test]
fn should_keep_a_cross_namespace_pair_found_from_its_higher_inode() {
    // X (inode 50) in namespace 1 finds a local server S bound to its remote address; Y
    // (inode 60) in namespace 2 finds X back across namespaces. Both pairs stand.
    let (a, b) = (v4(10, 0, 0, 2, 40_000), v4(10, 0, 0, 1, 5000));
    let tables = [
        vec![
            row(PortProto::Udp, a, b, 1, 50),
            row(PortProto::Udp, b, UNSET, 7, 51),
        ],
        vec![row(PortProto::Udp, b, a, 1, 60)],
    ];
    let procs = [
        (id(1), Proc::new().sockets(&[50])),
        (id(2), Proc::new().sockets(&[51])),
        (id(3), Proc::new().sockets(&[60])),
    ];
    let paired = run(&procs, &[], &tables);
    assert!(
        rel(&paired, id(1), id(2), RelationKind::Inet).is_some(),
        "X and S"
    );
    assert!(
        rel(&paired, id(1), id(3), RelationKind::Inet).is_some(),
        "Y and X"
    );
}

#[test]
fn should_count_sockets_of_an_unread_namespace_unplaced_and_flag_a_cut_one() {
    let (c, s) = (v4(127, 0, 0, 1, 40_000), v4(127, 0, 0, 1, 8080));
    let tables = [NsTables {
        netns: 1,
        rows: vec![tcp(c, s, 80), tcp(s, c, 81)],
        cut: true,
    }];
    let mut elsewhere = Proc::new().sockets(&[90, 91]);
    elsewhere.descriptors.netns = Some(99);
    let procs = [
        (id(1), Proc::new().sockets(&[80])),
        (id(2), Proc::new().sockets(&[81])),
        (id(3), elsewhere),
    ];
    let paired = run_with(&procs, &[], &tables, Caps::default());
    assert!(rel(&paired, id(1), id(2), RelationKind::Inet).is_some());
    assert!(
        ends(&paired, id(1)).tables_cut,
        "its namespace's tables were cut"
    );
    assert_eq!(
        ends(&paired, id(3)).unplaced,
        2,
        "its namespace was not read"
    );
}

#[test]
fn should_cap_relations_per_process_and_kind_and_count_the_rest_at_both_ends() {
    // A hub with 300 unix peers, capped at 100 per process and kind.
    let mut procs = vec![(
        id(1),
        Proc::new().sockets(&(1000..1300).collect::<Vec<_>>()),
    )];
    let mut unix = Vec::new();
    for i in 0..300u32 {
        procs.push((id(10 + i), Proc::new().sockets(&[2000 + u64::from(i)])));
        unix.push(connected(1000 + u64::from(i), 2000 + u64::from(i)));
    }
    let caps = Caps {
        per_kind: 100,
        ..Caps::default()
    };
    let paired = run_with(&procs, &unix, &[], caps);
    assert_eq!(paired.relations.len(), 100);
    assert_eq!(paired.busiest[0], 300, "measured before the caps");
    assert_eq!(paired.left_out, 200);
    assert!(
        !paired.relations_cut,
        "the per-kind cap is not the total cap"
    );
    assert_eq!(ends(&paired, id(1)).relations_left, 200);
    let dropped = (10..310).filter(|&p| ends(&paired, id(p)).relations_left == 1);
    assert_eq!(dropped.count(), 200);
}

#[test]
fn should_bound_a_fork_chain_of_shared_memory() {
    // Process i maps every object j <= i, the way a fork chain inherits MAP_SHARED
    // memfds and adds one: n(n - 1)/2 relations unbounded.
    let chain = |n: u32| -> Vec<(ProcessId, Proc)> {
        (0..n)
            .map(|i| {
                let mut p = Proc::new();
                for j in 0..=i {
                    p = p.shared(u64::from(j), true);
                }
                (id(i + 1), p)
            })
            .collect()
    };
    let caps = Caps {
        per_kind: 64,
        relations: 4000,
        ..Caps::default()
    };
    let paired = run_with(&chain(200), &[], &[], caps);
    assert_eq!(paired.busiest[3], 199);
    let mut per: HashMap<ProcessId, usize> = HashMap::new();
    for r in paired.relations.values() {
        *per.entry(r.a).or_default() += 1;
        *per.entry(r.b).or_default() += 1;
    }
    assert!(per.values().all(|&n| n <= 64), "per process and kind");
    assert!(paired.relations.len() <= 4000, "in all");
    assert_eq!(paired.left_out, 200 * 199 / 2 - paired.relations.len());

    // At the default caps the encoded relations stay far under a frame's limit.
    let paired = run_with(&chain(400), &[], &[], Caps::default());
    assert!(paired.relations.len() <= MAX_RELATIONS);
    assert!(paired.relations_cut);
    let frame = procscape_protocol::ServerFrame::Delta(procscape_protocol::Delta {
        relations: paired.relations.values().copied().collect(),
        ..procscape_protocol::Delta::empty(0, 0)
    });
    let mut encoded = Vec::new();
    procscape_protocol::framing::write_frame(&mut encoded, &frame, &mut Vec::new()).unwrap();
    let bytes = encoded.len();
    assert!(
        bytes <= MAX_RELATIONS * procscape_protocol::MAX_RELATION_BYTES,
        "{bytes} bytes"
    );

    // A chain that outgrows the operation budget is cut, not slow. A small budget stands
    // in for a chain of thousands, which would cost the same per operation.
    let started = std::time::Instant::now();
    let caps = Caps {
        ops: 100_000,
        ..Caps::default()
    };
    let paired = pair(&holdings(&chain(600)), &[], &[], &[], caps, &HashSet::new());
    assert!(paired.cut);
    assert!(
        paired.relations.len() <= 4 * MAX_RELATIONS,
        "the ceiling holds"
    );
    assert!(started.elapsed().as_secs() < 30);
}

#[test]
fn should_cap_the_ports_a_scan_sends() {
    let rows: Vec<Row> = (0..200u16)
        .map(|p| {
            row(
                PortProto::Tcp,
                v4(0, 0, 0, 0, 1000 + p),
                UNSET,
                0x0a,
                u64::from(p) + 1,
            )
        })
        .collect();
    let procs: Vec<(ProcessId, Proc)> = (0..200u32)
        .map(|p| (id(p + 1), Proc::new().sockets(&[u64::from(p) + 1])))
        .collect();
    let caps = Caps {
        ports: 50,
        ..Caps::default()
    };
    let paired = run_with(&procs, &[], &namespaces(&[rows]), caps);
    let sent: usize = paired.ends.values().map(|e| e.ports.len()).sum();
    let left: u32 = paired.ends.values().map(|e| e.ports_left).sum();
    assert_eq!((sent, left), (50, 150));
}

/// The user's own process `n`, numbered apart from every attacker.
fn victim(n: u32) -> ProcessId {
    ProcessId {
        pid: 900_000 + n,
        start_ticks: 900_000 + u64::from(n),
    }
}

/// Whether every one of `pairs` is kept as a relation of `kind`.
fn kept(paired: &Paired, pairs: &[(ProcessId, ProcessId)], kind: RelationKind) -> usize {
    pairs
        .iter()
        .filter(|&&(a, b)| rel(paired, a, b, kind).is_some())
        .count()
}

/// 100 pairs of the user's own processes, each sharing one writable object.
fn victim_pairs(procs: &mut Vec<(ProcessId, Proc)>) -> Vec<(ProcessId, ProcessId)> {
    (0..100)
        .map(|i| {
            let (a, b) = (victim(2 * i), victim(2 * i + 1));
            let object = 5_000_000 + u64::from(i);
            procs.push((a, Proc::new().shared(object, true)));
            procs.push((b, Proc::new().shared(object, true)));
            (a, b)
        })
        .collect()
}

#[test]
fn should_keep_the_users_relations_under_the_total_cap_against_a_fork_chain() {
    // The reviewer's shape at the default caps: a fork chain of 257 of another user's
    // processes, each adding two shared memfds and inheriting all earlier ones, makes
    // 257 * 256 / 2 = 32,896 relations of count 2, past the 32,768 cap; the user's 100
    // pairs stand for one object each.
    let mut procs: Vec<(ProcessId, Proc)> = (0..257u32)
        .map(|i| {
            let mut p = Proc::new().other();
            for j in 0..=i {
                p = p
                    .shared(u64::from(2 * j), true)
                    .shared(u64::from(2 * j + 1), true);
            }
            (id(i + 1), p)
        })
        .collect();
    let victims = victim_pairs(&mut procs);
    let paired = run_with(&procs, &[], &[], Caps::default());
    eprintln!(
        "fork chain: {} ops, {} relations",
        paired.ops,
        paired.relations.len()
    );
    assert!(paired.relations_cut);
    assert_eq!(paired.relations.len(), MAX_RELATIONS);
    assert_eq!(
        kept(&paired, &victims, RelationKind::Shared),
        100,
        "every victim pair"
    );
}

#[test]
fn should_make_the_users_relations_past_the_in_flight_ceiling() {
    // Another user's socket pairs come first in the dump and fill the ceiling (4 x the
    // total cap, scaled here to 4 x 1,000) before any of the user's; the ceiling does
    // not apply to a relation with an own end.
    let caps = Caps {
        relations: 1000,
        ..Caps::default()
    };
    let mut procs = Vec::new();
    let mut unix = Vec::new();
    for i in 0..4100u64 {
        let (a, b) = (10 + 2 * i, 11 + 2 * i);
        let pid = u32::try_from(1 + 2 * i).unwrap();
        procs.push((id(pid), Proc::new().other().sockets(&[a])));
        procs.push((id(pid + 1), Proc::new().other().sockets(&[b])));
        unix.extend([connected(a, b), connected(b, a)]);
    }
    let mut victims = Vec::new();
    for i in 0..100u32 {
        let (a, b) = (1_000_000 + 2 * u64::from(i), 1_000_001 + 2 * u64::from(i));
        let (pa, pb) = (victim(2 * i), victim(2 * i + 1));
        procs.push((pa, Proc::new().sockets(&[a])));
        procs.push((pb, Proc::new().sockets(&[b])));
        unix.extend([connected(a, b), connected(b, a)]);
        victims.push((pa, pb));
    }
    let paired = run_with(&procs, &unix, &[], caps);
    eprintln!(
        "ceiling: {} ops, {} relations",
        paired.ops,
        paired.relations.len()
    );
    assert!(paired.relations_cut, "the ceiling was reached");
    assert_eq!(
        kept(&paired, &victims, RelationKind::Unix),
        100,
        "every victim pair"
    );
    assert!(paired.relations.len() <= 1000);
}

#[test]
fn should_keep_the_users_relations_to_a_shared_daemon_under_its_cap_per_kind() {
    // 320 of another user's processes with two connections each to a system bus daemon
    // fill its 320 unix relations with count 2; five of the user's processes with one
    // connection each still keep theirs.
    let daemon = id(1);
    let mut daemon_sockets = Vec::new();
    let mut procs = Vec::new();
    let mut unix = Vec::new();
    let mut next = 10u64;
    let mut connect = |procs: &mut Vec<(ProcessId, Proc)>, p: ProcessId, own: bool, n: u64| {
        let mut sockets = Vec::new();
        for _ in 0..n {
            let (mine, theirs) = (next, next + 1);
            next += 2;
            sockets.push(mine);
            daemon_sockets.push(theirs);
            unix.extend([connected(mine, theirs), connected(theirs, mine)]);
        }
        let proc = Proc::new().sockets(&sockets);
        procs.push((p, if own { proc } else { proc.other() }));
    };
    for i in 0..320 {
        connect(&mut procs, id(100 + i), false, 2);
    }
    let users: Vec<ProcessId> = (0..5).map(victim).collect();
    for &u in &users {
        connect(&mut procs, u, true, 1);
    }
    procs.push((daemon, Proc::new().other().sockets(&daemon_sockets)));
    let paired = run_with(&procs, &unix, &[], Caps::default());
    eprintln!(
        "daemon: {} ops, {} relations",
        paired.ops,
        paired.relations.len()
    );
    let theirs: Vec<(ProcessId, ProcessId)> = users.iter().map(|&u| (daemon, u)).collect();
    assert_eq!(
        kept(&paired, &theirs, RelationKind::Unix),
        5,
        "every user's relation"
    );
    assert_eq!(
        paired.relations.len(),
        MAX_RELATIONS_PER_KIND,
        "the daemon's cap"
    );
    assert_eq!(ends(&paired, daemon).relations_left, 5);
}

#[test]
fn should_keep_an_own_clients_relation_to_an_own_server_against_a_foreign_crowd() {
    // The reviewer's shape: the user's server S, the user's client C with one
    // connection to it, and 320 of another user's processes with two connections each
    // to S. Own-to-foreign relations no longer tie with own-to-own ones.
    let (server, client) = (victim(0), victim(1));
    let mut server_sockets = Vec::new();
    let mut procs = Vec::new();
    let mut unix = Vec::new();
    let mut next = 10u64;
    let mut connect = |procs: &mut Vec<(ProcessId, Proc)>, p: ProcessId, own: bool, n: u64| {
        let mut sockets = Vec::new();
        for _ in 0..n {
            let (mine, theirs) = (next, next + 1);
            next += 2;
            sockets.push(mine);
            server_sockets.push(theirs);
            unix.extend([connected(mine, theirs), connected(theirs, mine)]);
        }
        let proc = Proc::new().sockets(&sockets);
        procs.push((p, if own { proc } else { proc.other() }));
    };
    for i in 0..320 {
        connect(&mut procs, id(100 + i), false, 2);
    }
    connect(&mut procs, client, true, 1);
    procs.push((server, Proc::new().sockets(&server_sockets)));
    let paired = run_with(&procs, &unix, &[], Caps::default());
    let (a, b) = if client < server {
        (client, server)
    } else {
        (server, client)
    };
    assert!(
        rel(&paired, a, b, RelationKind::Unix).is_some(),
        "own to own is kept"
    );
    assert_eq!(paired.relations.len(), MAX_RELATIONS_PER_KIND);
}

#[test]
fn should_rank_at_the_ceiling_own_to_foreign_ahead_of_foreign_to_foreign() {
    // 400 foreign pairs fill a ceiling of 4 x 100 first; 50 own-to-foreign pairs then
    // displace some of them, and the total cap of 100 keeps all 50.
    let caps = Caps {
        relations: 100,
        ..Caps::default()
    };
    let mut procs = Vec::new();
    let mut unix = Vec::new();
    for i in 0..450u64 {
        let (a, b) = (10 + 2 * i, 11 + 2 * i);
        let pid = u32::try_from(1 + 2 * i).unwrap();
        let first = if i < 400 {
            Proc::new().other()
        } else {
            Proc::new()
        };
        procs.push((id(pid), first.sockets(&[a])));
        procs.push((id(pid + 1), Proc::new().other().sockets(&[b])));
        unix.extend([connected(a, b), connected(b, a)]);
    }
    let paired = run_with(&procs, &unix, &[], caps);
    let own_ends = paired
        .relations
        .values()
        .filter(|r| r.a.pid > 800 || r.b.pid > 800)
        .count();
    assert_eq!(own_ends, 50, "every own-to-foreign relation");
    assert_eq!(paired.relations.len(), 100);
    assert_eq!(paired.left_out, 450 - 100, "each left out counted once");
    let left: u32 = paired.ends.values().map(|e| e.relations_left).sum();
    assert_eq!(left, 2 * 350);
}

#[test]
fn should_rank_own_to_own_then_own_to_foreign_then_foreign() {
    let own = |p: ProcessId| p.pid < 10;
    let key = |a, b| RelationKey {
        a: id(a),
        b: id(b),
        kind: RelationKind::Unix,
    };
    assert_eq!(rank(key(1, 2), own), 0);
    assert_eq!(rank(key(1, 20), own), 1);
    assert_eq!(rank(key(20, 1), own), 1);
    assert_eq!(rank(key(20, 21), own), 2);
}

#[test]
fn should_keep_the_relations_it_sent_when_ties_meet_a_cap() {
    // A daemon with tied relations to other users' processes, capped at 3. The first scan
    // keeps the three lowest keys; the next brings two lower ones, tied, and keeps what it
    // sent rather than trading relations at the boundary.
    let daemon = id(1);
    let tie = |peer: u32| Relation {
        a: daemon,
        b: id(peer),
        kind: RelationKind::Unix,
        count: 1,
        candidate: false,
    };
    let caps = Caps {
        per_kind: 3,
        ..Caps::default()
    };
    let none = |_: ProcessId| false;
    let scan = |peers: &[u32], sent: &HashSet<RelationKey>| {
        let mut relations: HashMap<RelationKey, Relation> =
            peers.iter().map(|&p| (tie(p).key(), tie(p))).collect();
        limit_relations(&mut relations, caps, none, |k| sent.contains(k));
        let mut kept: Vec<u32> = relations.values().map(|r| r.b.pid).collect();
        kept.sort_unstable();
        kept
    };
    let first = scan(&[13, 14, 15, 16, 17, 18], &HashSet::new());
    assert_eq!(first, [13, 14, 15]);
    let sent: HashSet<RelationKey> = first.iter().map(|&p| tie(p).key()).collect();
    assert_eq!(
        scan(&[13, 14, 15, 16, 17, 18], &sent),
        first,
        "stable input"
    );
    assert_eq!(
        scan(&[11, 12, 13, 14, 15, 16, 17, 18], &sent),
        first,
        "new ties do not displace what was sent"
    );
}

#[test]
fn should_conceal_every_relation_and_ends_of_another_users_process() {
    // Paired over every process, as if visibility had not been applied first.
    let procs = [
        (id(1), Proc::new().sockets(&[10, 12])),
        (id(2), Proc::new().sockets(&[11])),
        (id(3), Proc::new().other().sockets(&[13, 20])),
    ];
    let unix = [
        connected(10, 11),
        connected(11, 10),
        connected(12, 13),
        connected(13, 12),
        listening(20),
    ];
    let mut paired = run(&procs, &unix, &[]);
    assert_eq!(paired.relations.len(), 2);
    assert!(paired.ends.contains_key(&id(3)));
    conceal(&mut paired, |p| p != id(3));
    let keys: Vec<RelationKey> = paired.relations.keys().copied().collect();
    assert_eq!(
        keys,
        [RelationKey {
            a: id(1),
            b: id(2),
            kind: RelationKind::Unix
        }]
    );
    assert!(!paired.ends.contains_key(&id(3)), "another user's ends");
}

/// The bridge `docker0`, index 4, routing 172.17.0.0/16.
fn docker0() -> Bridge {
    Bridge {
        index: 4,
        name: "docker0".into(),
        subnets: vec![procscape_protocol::Subnet {
            addr: std::net::IpAddr::V4(std::net::Ipv4Addr::new(172, 17, 0, 0)),
            prefix: 16,
        }],
        up: true,
    }
}

fn run_bridged(procs: &[(ProcessId, Proc)], tables: &[Vec<Row>], bridges: &[Bridge]) -> Paired {
    let paired = pair(
        &holdings(procs),
        &[],
        &namespaces(tables),
        bridges,
        Caps::default(),
        &HashSet::new(),
    );
    assert!(!paired.cut);
    paired
}

fn reach(paired: &Paired, p: ProcessId) -> Reach {
    paired.reach.get(&p).cloned().unwrap_or_default()
}

fn key(role: Role, transport: Transport, addr: [u8; 4], port: u16) -> EndpointKey {
    EndpointKey {
        role,
        transport,
        addr: std::net::IpAddr::V4(addr.into()),
        port,
    }
}

#[test]
fn should_count_a_connection_into_a_bridges_subnet_toward_the_bridge_not_off_the_host() {
    let here = v4(172, 17, 0, 1, 50_000);
    let tables = [vec![
        tcp(here, v4(172, 17, 0, 3, 5432), 80),
        tcp(v4(192, 168, 1, 5, 50_001), v4(93, 184, 216, 34, 443), 81),
    ]];
    let procs = [(id(1), Proc::new().sockets(&[80, 81]))];
    let paired = run_bridged(&procs, &tables, &[docker0()]);
    assert_eq!(
        ends(&paired, id(1)).off_host,
        1,
        "only the one leaving the host"
    );
    let r = reach(&paired, id(1));
    assert_eq!(r.bridged, BTreeMap::from([(4, 1)]));
    assert_eq!(
        r.endpoints,
        HashMap::from([(
            key(Role::Service, Transport::Tcp, [93, 184, 216, 34], 443),
            1
        )])
    );
    // With no bridge the container's address is off the host, as ADR-200 had it.
    let paired = run_bridged(&procs, &tables, &[]);
    assert_eq!(ends(&paired, id(1)).off_host, 2);
    assert!(reach(&paired, id(1)).bridged.is_empty());
}

#[test]
fn should_key_an_accepted_socket_as_a_client_of_the_port_served_whoever_listens() {
    // sshd listens on 0.0.0.0:22; sshd-session holds the accepted socket and no listener.
    let tables = [vec![
        row(PortProto::Tcp, v4(0, 0, 0, 0, 22), UNSET, 0x0a, 90),
        tcp(v4(192, 168, 1, 5, 22), v4(198, 51, 100, 20, 51_234), 91),
        tcp(v4(192, 168, 1, 5, 22), v4(198, 51, 100, 20, 51_299), 92),
    ]];
    let procs = [
        (id(1), Proc::new().sockets(&[90]).other()),
        (id(2), Proc::new().sockets(&[91, 92])),
    ];
    let paired = run_bridged(&procs, &tables, &[]);
    let client = key(Role::Client, Transport::Tcp, [198, 51, 100, 20], 22);
    assert_eq!(
        reach(&paired, id(2)).endpoints,
        HashMap::from([(client, 2)]),
        "the client's own ports are not kept: one endpoint, two connections"
    );
    assert_eq!(ends(&paired, id(2)).off_host, 2);
    assert!(reach(&paired, id(1)).endpoints.is_empty());
}

#[test]
fn should_match_a_client_against_a_dual_stack_or_exact_listener_of_its_own_protocol() {
    let any6 = Endpoint {
        addr: Addr::V6([0; 16]),
        port: 443,
    };
    let tables = [vec![
        // A dual-stack HTTPS server on [::]:443, its v4 client reduced from a mapped row.
        row(PortProto::Tcp6, any6, UNSET, 0x0a, 100),
        tcp(v4(192, 168, 1, 5, 443), v4(203, 0, 113, 9, 40_000), 101),
        // A UDP server bound to one address, and a connected socket on it.
        row(PortProto::Udp, v4(192, 168, 1, 5, 4500), UNSET, 7, 102),
        row(
            PortProto::Udp,
            v4(192, 168, 1, 5, 4500),
            v4(203, 0, 113, 10, 4500),
            1,
            103,
        ),
        // TCP on the UDP server's port is no client of it.
        tcp(v4(192, 168, 1, 5, 4500), v4(203, 0, 113, 11, 80), 104),
    ]];
    let procs = [(id(1), Proc::new().sockets(&[101, 103, 104]))];
    let paired = run_bridged(&procs, &tables, &[]);
    assert_eq!(
        reach(&paired, id(1)).endpoints,
        HashMap::from([
            (key(Role::Client, Transport::Tcp, [203, 0, 113, 9], 443), 1),
            (
                key(Role::Client, Transport::Udp, [203, 0, 113, 10], 4500),
                1
            ),
            (key(Role::Service, Transport::Tcp, [203, 0, 113, 11], 80), 1),
        ])
    );
}

#[test]
fn should_share_one_service_endpoint_among_processes_connected_to_it() {
    let far = v4(203, 0, 113, 7, 443);
    let tables = [vec![
        tcp(v4(192, 168, 1, 5, 40_001), far, 110),
        tcp(v4(192, 168, 1, 5, 40_002), far, 111),
        tcp(v4(192, 168, 1, 5, 40_003), far, 112),
    ]];
    let procs = [
        (id(1), Proc::new().sockets(&[110, 111])),
        (id(2), Proc::new().sockets(&[112])),
    ];
    let paired = run_bridged(&procs, &tables, &[]);
    let service = key(Role::Service, Transport::Tcp, [203, 0, 113, 7], 443);
    assert_eq!(
        reach(&paired, id(1)).endpoints,
        HashMap::from([(service, 2)])
    );
    assert_eq!(
        reach(&paired, id(2)).endpoints,
        HashMap::from([(service, 1)])
    );
}

#[test]
fn should_reach_nothing_of_another_users_process_under_conceal() {
    let far = v4(203, 0, 113, 7, 443);
    let tables = [vec![
        tcp(v4(192, 168, 1, 5, 40_001), far, 120),
        tcp(v4(172, 17, 0, 1, 40_002), v4(172, 17, 0, 2, 80), 121),
    ]];
    let procs = [
        (id(1), Proc::new().sockets(&[120, 121]).other()),
        (id(2), Proc::new()),
    ];
    // Under --conceal another user's process is invisible to pairing, then dropped.
    let visible: Vec<Holdings<'_>> = holdings(&procs)
        .into_iter()
        .map(|h| h.visible(h.own))
        .collect();
    let mut paired = pair(
        &visible,
        &[],
        &namespaces(&tables),
        &[docker0()],
        Caps::default(),
        &HashSet::new(),
    );
    conceal(&mut paired, |p| p == id(2));
    assert!(paired.reach.is_empty(), "{:?}", paired.reach);
    // By default the same pass carries it.
    let paired = run_bridged(&procs, &tables, &[docker0()]);
    let r = reach(&paired, id(1));
    assert_eq!(r.endpoints.len(), 1);
    assert_eq!(r.bridged, BTreeMap::from([(4, 1)]));
}

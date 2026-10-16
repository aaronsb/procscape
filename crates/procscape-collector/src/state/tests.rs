//! The state's tick against this host and against fixtures.

use procscape_protocol::{BridgedCount, EndpointCount, Ends, RelationKind};

use super::*;

#[test]
fn should_see_this_process_and_then_report_only_changes() {
    let mut state = State::new(2, false);
    let first = state.tick();
    let me = std::process::id();
    let mine = first
        .added
        .iter()
        .find(|p| p.info.id.pid == me)
        .expect("this process");
    // Other test threads map memory meanwhile, so a read can tear; a torn read leaves the
    // map as it was (empty for a newcomer) and the next tick reads it again.
    assert!(matches!(mine.maps, MapState::Regions(_) | MapState::Empty));
    assert_eq!((first.base, first.seq), (0, 1));
    assert!(!first.new_paths.is_empty());

    let second = state.tick();
    assert_eq!((second.base, second.seq), (1, 2));
    assert!(
        second.added.iter().all(|p| p.info.id.pid != me),
        "a known process is not re-added"
    );
    assert!(
        second.added.len() < first.added.len() / 2,
        "most processes are already known"
    );
    let mapped = (0..10).any(|_| {
        let found = state
            .snapshot()
            .processes
            .into_iter()
            .any(|p| p.info.id.pid == me && matches!(p.maps, MapState::Regions(_)));
        if !found {
            state.tick();
        }
        found
    });
    assert!(mapped, "this process's map is read within a few ticks");
}

/// ADR-203's observable, `exec 3< FILE` in a shell, as this process: files opened raise its
/// count on their filesystem at the next scan, and closing them lowers it.
#[test]
fn should_count_this_processs_open_files_on_their_filesystem_at_each_scan() {
    let dir = std::env::temp_dir().join(format!("procscape-links-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut state = State::new(2, false).scan_every(1);
    let me = std::process::id();
    let count = |state: &State| {
        let mnt = rustix::fs::statx(
            rustix::fs::CWD,
            &dir,
            rustix::fs::AtFlags::empty(),
            rustix::fs::StatxFlags::MNT_ID,
        )
        .unwrap()
        .stx_mnt_id;
        let dev = state.mount_table().get(mnt).map(|m| m.dev);
        let snapshot = state.snapshot();
        assert!(
            dev.is_none_or(|dev| snapshot.storage.filesystems.iter().any(|f| f.dev == dev)),
            "a filesystem counted on is sent"
        );
        snapshot
            .files
            .iter()
            .find(|(id, _)| id.pid == me)
            .and_then(|(_, l)| l.files.iter().find(|f| Some(f.0) == dev))
            .map_or(0, |f| f.1)
    };
    // Other tests open and close files in this process meanwhile, on this filesystem too;
    // within a few tries the five held across one scan show, and leave with the next.
    let seen = (0..5).any(|_| {
        state.tick();
        let opened: Vec<std::fs::File> = (0..5)
            .map(|i| std::fs::File::create(dir.join(format!("f{i}"))).unwrap())
            .collect();
        state.tick();
        let during = count(&state);
        drop(opened);
        state.tick();
        let after = count(&state);
        during >= 5 && after + 5 <= during
    });
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        seen,
        "opening five files raised the count by five, and closing lowered it"
    );
}

#[test]
fn should_snapshot_every_known_process_with_parents_resolved() {
    let mut state = State::new(2, false);
    state.tick();
    let snap = state.snapshot();
    assert_eq!(snap.seq, 1);
    let me = snap
        .processes
        .iter()
        .find(|p| p.info.id.pid == std::process::id())
        .unwrap();
    let parent = me.info.parent.expect("the test runner's parent is visible");
    assert!(snap.processes.iter().any(|p| p.info.id == parent));
}

const GOOD: &[u8] = b"7f0000001000-7f0000002000 r--p 00000000 00:00 0\n";
const TORN: &[u8] = b"\
7f0000002000-7f0000004000 rw-p 00000000 00:00 0
7f0000001000-7f0000003000 rw-p 00000000 00:00 0
";

/// A process wholly `reader`'s.
fn identity(reader: Reader) -> Identity {
    Identity {
        uids: [reader.uid; 4],
        gids: [reader.gid; 4],
        capabilities: 0,
        owner: reader.uid,
        user_ns: reader.user_ns,
    }
}

fn observed(raw: &[u8], hash: u64) -> Observed {
    Observed {
        info: ProcessInfo {
            id: ProcessId {
                pid: 4242,
                start_ticks: 7,
            },
            parent: None,
            name: "busy".into(),
            cmdline: Vec::new(),
            uid: 0,
            euid: 0,
        },
        identity: Some(identity(Reader {
            uid: 0,
            gid: 0,
            user_ns: 1,
        })),
        identity_stable: true,
        ppid: 0,
        stats: ProcessStats::default(),
        maps: MapsRead::Changed {
            hash,
            raw: raw.to_vec(),
        },
        fds: None,
        exec: [0; 5],
    }
}

fn empty_delta() -> Delta {
    Delta::empty(0, 0)
}

#[test]
fn should_keep_the_last_map_through_torn_reads_until_the_tearing_lasts() {
    let mut state = State::new(1, false);
    let id = observed(GOOD, 1).info.id;
    let absorb = |state: &mut State, raw: &[u8], hash: u64| {
        let mut delta = empty_delta();
        state.absorb(observed(raw, hash), None, true, &mut delta);
        delta
    };
    let first = absorb(&mut state, GOOD, 1);
    assert!(matches!(first.added[0].maps, MapState::Regions(_)));

    // Torn reads below the limit change nothing and send nothing.
    for hash in 2..=u64::from(TORN_LIMIT) {
        let delta = absorb(&mut state, TORN, hash);
        assert!(delta.maps.is_empty(), "a torn read sends no change");
        assert!(matches!(state.entries[&id].maps, MapState::Regions(_)));
        assert_eq!(
            state.entries[&id].maps_hash,
            Some(1),
            "the good map's hash stays"
        );
    }
    // One more and the map is reported unreadable, with no address in the reason.
    let delta = absorb(&mut state, TORN, 99);
    assert_eq!(delta.maps.len(), 1);
    assert_eq!(
        state.entries[&id].maps,
        MapState::Unreadable(TORN_REASON.into())
    );
    // A good read, even of the very bytes seen before, brings the map back.
    let delta = absorb(&mut state, GOOD, 1);
    assert_eq!(delta.maps.len(), 1);
    assert!(matches!(state.entries[&id].maps, MapState::Regions(_)));
    assert_eq!(state.entries[&id].torn_streak, 0);
}

/// Two regions with a gap between them, so a plain shift and a concealed map differ.
const GAPPED: &[u8] = b"\
7f0000001000-7f0000002000 r--p 00000000 00:00 0
7f0000005000-7f0000006000 rw-p 00000000 00:00 0
";
const GAPPED_ABSOLUTE: [(u64, u64); 2] = [
    (0x7f00_0000_1000, 0x7f00_0000_2000),
    (0x7f00_0000_5000, 0x7f00_0000_6000),
];
const GAPPED_CONCEALED: [(u64, u64); 2] = [(0, 0x1000), (0x2000, 0x3000)];

/// The stored map's region spans; empty without regions.
fn spans(state: &State, id: ProcessId) -> Vec<(u64, u64)> {
    match &state.entries[&id].maps {
        MapState::Regions(Regions(r)) => r.iter().map(|r| (r.start, r.end)).collect(),
        _ => Vec::new(),
    }
}

/// The `GAPPED` process with effective uid `euid`, its identity read stably.
fn gapped(state: &State, maps: MapsRead, euid: u32) -> Observed {
    let mut own = identity(state.reader);
    (own.uids[1], own.owner) = (euid, euid);
    as_identity(maps, own)
}

/// The `GAPPED` process running as `identity`, read stably.
fn as_identity(maps: MapsRead, identity: Identity) -> Observed {
    let mut o = observed(GAPPED, 1);
    (o.info.uid, o.info.euid) = (identity.uids[0], identity.uids[1]);
    (o.identity, o.maps) = (Some(identity), maps);
    o
}

fn changed() -> MapsRead {
    MapsRead::Changed {
        hash: 1,
        raw: GAPPED.to_vec(),
    }
}

#[test]
fn should_send_another_users_map_raw_by_default() {
    let mut state = State::new(1, false);
    let other = gapped(&state, changed(), state.reader.uid.wrapping_add(1));
    let id = other.info.id;
    state.absorb(other, None, true, &mut empty_delta());
    assert_eq!(spans(&state, id), GAPPED_ABSOLUTE);
}

#[test]
fn should_conceal_a_known_map_when_its_process_becomes_another_users() {
    let mut state = State::new(1, true);
    let me = state.reader.uid;
    let first = gapped(&state, changed(), me);
    let id = first.info.id;
    state.absorb(first, None, true, &mut empty_delta());
    assert_eq!(spans(&state, id), GAPPED_ABSOLUTE, "own map is absolute");

    // A setuid exec: same map bytes, a new effective user.
    let setuid = gapped(&state, MapsRead::Same, me.wrapping_add(1));
    let mut delta = empty_delta();
    state.absorb(setuid, None, true, &mut delta);
    assert_eq!(delta.maps.len(), 1, "the concealed map is sent");
    assert_eq!(spans(&state, id), GAPPED_CONCEALED);
}

#[test]
fn should_read_absolute_addresses_again_when_a_process_returns_to_this_user() {
    let mut state = State::new(1, true);
    let me = state.reader.uid;
    let other = gapped(&state, changed(), me.wrapping_add(1));
    let id = other.info.id;
    state.absorb(other, None, true, &mut empty_delta());
    assert_eq!(spans(&state, id), GAPPED_CONCEALED);

    // Back to this user with unchanged bytes: the stored map stays concealed, and its
    // hash is forgotten so the next read is parsed again.
    state.absorb(
        gapped(&state, MapsRead::Same, me),
        None,
        true,
        &mut empty_delta(),
    );
    assert_eq!(spans(&state, id), GAPPED_CONCEALED);
    assert!(state.entries[&id].concealed);
    assert_eq!(state.entries[&id].maps_hash, None);

    state.absorb(
        gapped(&state, changed(), me),
        None,
        true,
        &mut empty_delta(),
    );
    assert_eq!(spans(&state, id), GAPPED_ABSOLUTE);
    assert!(!state.entries[&id].concealed);
}

#[test]
fn should_conceal_a_map_read_while_the_process_changed_identity() {
    let mut state = State::new(1, true);
    let mut torn_identity = gapped(&state, changed(), state.reader.uid);
    torn_identity.identity_stable = false;
    let id = torn_identity.info.id;
    state.absorb(torn_identity, None, true, &mut empty_delta());
    assert_eq!(spans(&state, id), GAPPED_CONCEALED);
}

#[test]
fn should_conceal_a_same_user_process_the_kernel_shields() {
    let mut state = State::new(1, true);
    if state.reader.uid == 0 {
        eprintln!("skipped: as root, uid 0 stands for another user here");
        return;
    }
    let own = identity(state.reader);
    let shielded = [
        (
            "setgid",
            Identity {
                gids: [state.reader.gid, 5, 5, 5],
                ..own
            },
        ),
        (
            "a saved uid",
            Identity {
                uids: [state.reader.uid, state.reader.uid, 0, state.reader.uid],
                ..own
            },
        ),
        ("not dumpable", Identity { owner: 0, ..own }),
        (
            "holding capabilities",
            Identity {
                capabilities: 1 << 35,
                ..own
            },
        ),
        (
            "in another user namespace",
            Identity {
                user_ns: own.user_ns.wrapping_add(1),
                ..own
            },
        ),
    ];
    for (pid, (what, identity)) in (1..).zip(shielded) {
        let mut o = as_identity(changed(), identity);
        o.info.id.pid = pid;
        state.absorb(o, None, true, &mut empty_delta());
        let id = ProcessId {
            pid,
            start_ticks: 7,
        };
        assert_eq!(spans(&state, id), GAPPED_CONCEALED, "{what}");
    }
    let o = as_identity(changed(), own);
    let id = o.info.id;
    state.absorb(o, None, true, &mut empty_delta());
    assert_eq!(spans(&state, id), GAPPED_ABSOLUTE, "wholly this user's");
}

#[test]
fn should_mark_a_process_started_between_scans_not_yet_read() {
    let mut state = State::new(1, false);
    let mut delta = empty_delta();
    state.absorb(observed(GOOD, 1), None, false, &mut delta);
    let id = observed(GOOD, 1).info.id;
    assert_eq!(delta.ends, [(id, Ends::not_yet_read())]);
    assert_eq!(state.snapshot().ends, [(id, Ends::not_yet_read())]);

    // On a scan tick the scan itself reads it; nothing is sent ahead of it.
    let mut state = State::new(1, false);
    let mut delta = empty_delta();
    state.absorb(observed(GOOD, 1), None, true, &mut delta);
    assert!(delta.ends.is_empty());
}

#[test]
fn should_keep_a_skipped_process_for_the_next_scan_and_resume_there() {
    let me = std::process::id();
    let mut state = State::new(2, false);
    // No budget: every process with a descriptor is skipped.
    state.limits.fds_per_scan = 0;
    state.tick();
    let scan = state.report.scan.clone().expect("the first tick scans");
    assert!(scan.skipped > 0);
    assert_ne!(state.resume, 0, "the next scan starts at the first skipped");
    let mine = |state: &State| {
        state
            .entries
            .iter()
            .find(|(id, _)| id.pid == me)
            .map(|(_, e)| (e.fds, e.descriptors.is_some()))
    };
    assert_eq!(mine(&state), Some((FdState::NotYetRead, false)));

    state.limits = Limits {
        fds_per_process: 2,
        ..Limits::default()
    };
    state.tick();
    assert_eq!(mine(&state), Some((FdState::Cut, true)), "cut at 2");
    assert_eq!(
        state.resume, 0,
        "nothing skipped: the next scan starts over"
    );

    state.limits.fds_per_scan = 0;
    state.tick();
    assert_eq!(
        mine(&state),
        Some((FdState::Cut, true)),
        "a skipped process keeps its last descriptors"
    );
}

#[test]
fn should_scan_relations_on_every_kth_tick_only() {
    let mut state = State::new(2, false).scan_every(3);
    let scanned: Vec<bool> = (0..4)
        .map(|_| {
            state.tick();
            state.report.scan.is_some()
        })
        .collect();
    assert_eq!(scanned, [true, false, false, true]);
}

/// Kills its children when dropped, so a failed assertion leaves no `sleep` behind.
struct Children(Vec<std::process::Child>);

impl Drop for Children {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// `sleep 600 | cat`, with a unix socket pair joining the two as well: sleep's stdin
/// and cat's stdout. Read unprivileged, the scan finds both relations.
#[test]
fn should_find_the_pipe_and_unix_relations_between_two_children() {
    use std::{
        os::{fd::OwnedFd, unix::net::UnixStream},
        process::{Command, Stdio},
    };
    let (ours, theirs) = UnixStream::pair().unwrap();
    let mut sleep = Command::new("sleep")
        .arg("600")
        .stdin(Stdio::from(OwnedFd::from(ours)))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pipe = sleep.stdout.take().unwrap();
    let mut children = Children(vec![sleep]);
    let cat = Command::new("cat")
        .stdin(Stdio::from(pipe))
        .stdout(Stdio::from(OwnedFd::from(theirs)))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let (sleep_pid, cat_pid) = (children.0[0].id(), cat.id());
    children.0.push(cat);

    let mut state = State::new(2, false);
    state.tick();
    let relations = state.relations();
    let between = |kind| {
        relations
            .iter()
            .find(|r| r.kind == kind && [r.a.pid, r.b.pid].contains(&cat_pid))
            .copied()
    };
    let pipe = between(RelationKind::Pipe).expect("the pipe");
    assert_eq!(
        (pipe.a.pid, pipe.b.pid),
        (sleep_pid, cat_pid),
        "writer first"
    );
    assert_eq!((pipe.count, pipe.candidate), (1, false));

    let scan = state.report.scan.clone().unwrap();
    if let Some(e) = scan.unix_error {
        eprintln!("skipped the unix relation: sock_diag unavailable here: {e}");
        return;
    }
    let unix = between(RelationKind::Unix).expect("the socket pair");
    let mut ends = [unix.a.pid, unix.b.pid];
    ends.sort_unstable();
    let mut expected = [sleep_pid, cat_pid];
    expected.sort_unstable();
    assert_eq!(ends, expected);
    assert_eq!(unix.count, 1);
    assert!(unix.a < unix.b, "the lower identity first");
}

/// Process `pid` with `sockets`, wholly this user's when `own`, its descriptors read on
/// this tick when `read`.
fn holder(state: &State, pid: u32, own: bool, sockets: &[u64], read: bool) -> Observed {
    let mut identity = identity(state.reader);
    if !own {
        identity.uids = [state.reader.uid.wrapping_add(1); 4];
        identity.owner = identity.uids[0];
    }
    let mut o = observed(GOOD, 1);
    o.info.id = ProcessId {
        pid,
        start_ticks: u64::from(pid),
    };
    (o.info.uid, o.info.euid) = (identity.uids[0], identity.uids[0]);
    o.identity = Some(identity);
    o.maps = MapsRead::Empty;
    o.fds = read.then(|| {
        let descriptors = Descriptors {
            sockets: sockets.to_vec(),
            netns: Some(1),
            ..Descriptors::default()
        };
        (FdRead::Read(descriptors), crate::fds::FdCounts::default())
    });
    o
}

fn id(pid: u32) -> ProcessId {
    ProcessId {
        pid,
        start_ticks: u64::from(pid),
    }
}

/// A unix dump: 10 and 11 connected, 12 and 13 listening.
fn dump(_: &crate::scan::Namespaces, _: &mut ScanReport) -> Sources {
    let socket = |inode, peer, listening| crate::sockdiag::UnixSocket {
        inode,
        peer,
        listening,
    };
    Sources {
        unix: vec![
            socket(10, Some(11), false),
            socket(11, Some(10), false),
            socket(12, None, true),
            socket(13, None, true),
        ],
        tables: Vec::new(),
        bridges: Vec::new(),
    }
}

fn unix_key(a: u32, b: u32) -> procscape_protocol::RelationKey {
    procscape_protocol::RelationKey {
        a: id(a),
        b: id(b),
        kind: RelationKind::Unix,
    }
}

#[test]
fn should_end_an_exited_processs_relations_in_the_delta_that_reports_the_exit() {
    let mut state = State::new(1, false);
    let first = vec![
        holder(&state, 1, true, &[10], true),
        holder(&state, 2, true, &[11, 12], true),
    ];
    state.advance(first, true, 0.0, dump);
    assert_eq!(state.relations().len(), 1);

    // Process 2 exits between scans.
    let delta = state.advance(
        vec![holder(&state, 1, true, &[10], false)],
        false,
        0.0,
        dump,
    );
    assert_eq!(delta.exited, [id(2)]);
    assert_eq!(delta.relations_ended, [unix_key(1, 2)]);
    assert!(state.relations().is_empty());
    assert!(state.snapshot().ends.is_empty(), "its ends went with it");
}

#[test]
fn should_withhold_a_process_the_tick_it_stops_being_the_users_own() {
    let mut state = State::new(1, true);
    let first = vec![
        holder(&state, 1, true, &[10], true),
        holder(&state, 2, true, &[11, 12], true),
    ];
    state.advance(first, true, 0.0, dump);
    assert_eq!(state.relations().len(), 1);
    assert_eq!(state.ends_of(id(2)).listening.unix, 1);

    // A setuid exec between scans: process 2 is another user's now.
    let second = vec![
        holder(&state, 1, true, &[10], false),
        holder(&state, 2, false, &[11, 12], false),
    ];
    let delta = state.advance(second, false, 0.0, dump);
    assert_eq!(delta.relations_ended, [unix_key(1, 2)]);
    assert_eq!(delta.ends, [(id(2), Ends::default())]);
}

#[test]
fn should_send_nothing_of_another_users_process_from_a_concealed_scan() {
    let mut state = State::new(1, true);
    let mut other = holder(&state, 3, false, &[11, 13], true);
    // Cut, so even its descriptor state would say something if it were sent.
    if let Some((FdRead::Read(d), _)) = &mut other.fds {
        d.cut = true;
    }
    let delta = state.advance(
        vec![holder(&state, 1, true, &[10], true), other],
        true,
        0.0,
        dump,
    );
    assert!(delta.relations.is_empty(), "{:?}", delta.relations);
    assert!(
        delta.ends.iter().all(|(p, _)| *p == id(1)),
        "{:?}",
        delta.ends
    );
    assert_eq!(
        state.ends_of(id(1)).unpaired.unix,
        1,
        "its peer is held by no process the user may see"
    );

    // Without --conceal the same scan sends the relation and the other's ends.
    let mut open = State::new(1, false);
    let mut other = holder(&open, 3, false, &[11, 13], true);
    if let Some((FdRead::Read(d), _)) = &mut other.fds {
        d.cut = true;
    }
    let delta = open.advance(
        vec![holder(&open, 1, true, &[10], true), other],
        true,
        0.0,
        dump,
    );
    assert_eq!(delta.relations.len(), 1);
    assert!(delta.ends.iter().any(|(p, _)| *p == id(3)));
}

#[test]
fn should_say_a_process_that_becomes_the_users_own_between_scans_is_not_yet_read() {
    let mut state = State::new(1, true);
    state.advance(vec![holder(&state, 2, false, &[12], true)], true, 0.0, dump);
    assert!(state.ends_of(id(2)).is_empty());
    let delta = state.advance(
        vec![holder(&state, 2, true, &[12], false)],
        false,
        0.0,
        dump,
    );
    assert_eq!(delta.ends, [(id(2), Ends::not_yet_read())]);
}

#[test]
fn should_drop_descriptors_read_before_an_exec() {
    let mut state = State::new(1, false);
    state.advance(vec![holder(&state, 1, true, &[10], true)], true, 0.0, dump);
    assert!(state.entries[&id(1)].descriptors.is_some());
    let mut execed = holder(&state, 1, true, &[10], false);
    execed.exec = [1, 2, 3, 4, 5];
    state.advance(vec![execed], false, 0.0, dump);
    let entry = &state.entries[&id(1)];
    assert_eq!(
        (entry.fds, entry.descriptors.is_some()),
        (FdState::NotYetRead, false)
    );
}

#[test]
fn should_drop_the_oldest_stored_descriptors_past_the_cap() {
    let mut state = State::new(1, false);
    state.limits.stored = 3;
    state.advance(
        vec![holder(&state, 1, true, &[20, 21], true)],
        true,
        0.0,
        dump,
    );
    // Process 1 is skipped by the next scan's budget; process 2 is read afresh.
    let mut skipped = holder(&state, 1, true, &[20, 21], true);
    skipped.fds = Some((FdRead::Skipped, crate::fds::FdCounts::default()));
    let delta = state.advance(
        vec![skipped, holder(&state, 2, true, &[22, 23], true)],
        true,
        0.0,
        dump,
    );
    assert_eq!(state.report.scan.as_ref().unwrap().dropped, 1);
    assert_eq!(
        state.entries[&id(1)].fds,
        FdState::NotYetRead,
        "the older set went"
    );
    assert!(state.entries[&id(2)].descriptors.is_some());
    assert!(delta.ends.contains(&(id(1), Ends::not_yet_read())));
}

/// Every inode in `inodes`, in each form an encoding could carry it, is absent from
/// `bytes`. The forms are four bytes or more, so a chance match in a few kilobytes is
/// about one in a million per needle.
fn assert_no_inode(bytes: &[u8], inodes: &[u64], what: &str) {
    let varint = |mut n: u64| {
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
    };
    let low = |n: u64| n & 0xffff_ffff;
    for &inode in inodes {
        let mut needles = vec![
            inode.to_le_bytes().to_vec(),
            inode.to_be_bytes().to_vec(),
            u32::try_from(low(inode)).unwrap().to_le_bytes().to_vec(),
            u32::try_from(low(inode)).unwrap().to_be_bytes().to_vec(),
        ];
        needles.extend(
            [varint(inode), varint(low(inode))]
                .into_iter()
                .filter(|v| v.len() >= 3),
        );
        for needle in needles {
            assert!(
                !bytes.windows(needle.len()).any(|w| w == needle),
                "{what}: inode {inode} leaked as {needle:?}"
            );
        }
    }
}

/// Real frames, from a real tick and snapshot, carry none of the inodes of a pipe and a
/// socket pair this test holds, with and without --conceal. Only the relations and ends
/// are scanned: a map's regions carry inodes by design (SPEC §3).
#[test]
fn should_send_no_inode_of_a_real_scans_objects() {
    use std::os::unix::net::UnixStream;
    let (reader, writer) = std::io::pipe().unwrap();
    let (a, b) = UnixStream::pair().unwrap();
    let inodes: Vec<u64> = [
        rustix::fs::fstat(&reader).unwrap().st_ino,
        rustix::fs::fstat(&a).unwrap().st_ino,
        rustix::fs::fstat(&b).unwrap().st_ino,
    ]
    .into();
    for conceal in [false, true] {
        let mut state = State::new(2, conceal);
        let delta = state.tick();
        let snapshot = state.snapshot();
        let frames = [
            procscape_protocol::ServerFrame::Snapshot(Snapshot {
                paths: Vec::new(),
                processes: Vec::new(),
                ..snapshot
            }),
            procscape_protocol::ServerFrame::Delta(Delta {
                relations: delta.relations,
                relations_ended: delta.relations_ended,
                ends: delta.ends,
                ..Delta::empty(delta.base, delta.captured_at_ms)
            }),
        ];
        for frame in frames {
            let mut bytes = Vec::new();
            procscape_protocol::framing::write_frame(&mut bytes, &frame, &mut Vec::new()).unwrap();
            assert!(bytes.len() > 16, "the frame carries relations or ends");
            assert_no_inode(&bytes, &inodes, &format!("conceal {conceal}"));
        }
    }
    drop((reader, writer, a, b));
}

#[test]
fn should_drop_another_users_stored_descriptors_before_the_users_own() {
    let mut state = State::new(1, false);
    state.limits.stored = 3;
    // The user's set is read first, so it is the older one.
    state.advance(
        vec![holder(&state, 1, true, &[20, 21], true)],
        true,
        0.0,
        dump,
    );
    let mut skipped = holder(&state, 1, true, &[20, 21], true);
    skipped.fds = Some((FdRead::Skipped, crate::fds::FdCounts::default()));
    state.advance(
        vec![skipped, holder(&state, 2, false, &[22, 23], true)],
        true,
        0.0,
        dump,
    );
    assert_eq!(state.report.scan.as_ref().unwrap().dropped, 1);
    assert!(
        state.entries[&id(1)].descriptors.is_some(),
        "the user's older set stays"
    );
    assert_eq!(
        state.entries[&id(2)].fds,
        FdState::NotYetRead,
        "the other's went"
    );
}

/// `maps` text with `n` writable shared memfd mappings, inodes from `first`.
fn shared_maps_text(first: u64, n: u64) -> Vec<u8> {
    use std::fmt::Write;
    let mut text = String::new();
    for i in 0..n {
        let start = 0x1000_0000 + i * 0x2000;
        writeln!(
            text,
            "{start:x}-{:x} rw-s 00000000 00:01 {} /memfd:x (deleted)",
            start + 0x1000,
            first + i
        )
        .unwrap();
    }
    text.into_bytes()
}

/// Another user's processes 40 to 43, new, mapping enough shared memory between them to
/// spend a pass's whole budget of 2000 operations.
fn memory_hogs(state: &State) -> Vec<Observed> {
    (40..44)
        .enumerate()
        .map(|(n, pid)| {
            let mut o = holder(state, pid, false, &[], true);
            o.maps = MapsRead::Changed {
                hash: 1,
                raw: shared_maps_text(1_000_000 * (n as u64 + 1), 1000),
            };
            o
        })
        .collect()
}

/// Two unix connections between 1 and 2, and one between 1 and 3.
fn two_connections(_: &crate::scan::Namespaces, _: &mut ScanReport) -> Sources {
    let socket = |inode, peer| crate::sockdiag::UnixSocket {
        inode,
        peer: Some(peer),
        listening: false,
    };
    Sources {
        unix: [(10, 11), (14, 15), (20, 21), (30, 31)]
            .into_iter()
            .flat_map(|(a, b)| [socket(a, b), socket(b, a)])
            .collect(),
        tables: Vec::new(),
        bridges: Vec::new(),
    }
}

#[test]
fn should_send_the_users_relations_fresh_when_another_user_cuts_the_pass() {
    let mut state = State::new(1, false);
    state.caps.ops = 2000;
    // A good scan: the user's 1 and 2 share one connection, 1 and another user's 3 one.
    let first = vec![
        holder(&state, 1, true, &[10, 20], true),
        holder(&state, 2, true, &[11], true),
        holder(&state, 3, false, &[21], true),
    ];
    state.advance(first, true, 0.0, two_connections);
    let unix = |state: &State, a, b| {
        state
            .relations()
            .into_iter()
            .find(|r| r.key() == unix_key(a, b))
    };
    assert_eq!(unix(&state, 1, 2).map(|r| r.count), Some(1));
    assert!(unix(&state, 1, 3).is_some());

    // The user's processes now share a second connection, while another user's four
    // processes map enough shared memory to spend the whole operation budget.
    let mut second = vec![
        holder(&state, 1, true, &[10, 14, 20], true),
        holder(&state, 2, true, &[11, 15], true),
        holder(&state, 3, false, &[], true),
        // Started since the last complete scan, with a peer another user holds.
        holder(&state, 5, true, &[30], true),
        holder(&state, 6, false, &[31], true),
    ];
    second.extend(memory_hogs(&state));
    state.advance(second, true, 0.0, two_connections);
    let scan = state.report.scan.clone().unwrap();
    eprintln!(
        "cut pass: {} ops, own-only pass {} ops",
        scan.pair_ops, scan.fallback_ops
    );
    assert!(scan.pair_cut && scan.own_fallback && !scan.fallback_cut);
    assert_eq!(
        unix(&state, 1, 2).map(|r| r.count),
        Some(2),
        "the user's relation is sent fresh"
    );
    assert!(
        unix(&state, 1, 3).is_some(),
        "a relation with another user's end stays as the last complete scan left it"
    );
    let counted = state.ends_of(id(1));
    assert_eq!(
        (counted.unpaired.unix, counted.unpaired_stale),
        (0, true),
        "unpaired counts stay from the last complete scan, and say so"
    );
    let new = state.ends_of(id(5));
    assert_eq!(
        (new.unpaired.unix, new.unpaired_stale),
        (1, false),
        "a process that scan never counted takes the own-only count"
    );
}

#[test]
fn should_say_not_yet_read_for_what_a_cut_scan_could_not_count() {
    let mut state = State::new(1, false);
    let first = vec![
        holder(&state, 1, true, &[10, 20], true),
        holder(&state, 2, true, &[11], true),
        holder(&state, 3, false, &[21], true),
    ];
    state.advance(first, true, 0.0, two_connections);
    let unix = |state: &State, a, b| state.relations().iter().any(|r| r.key() == unix_key(a, b));
    assert!(unix(&state, 1, 2) && unix(&state, 1, 3));

    // Every pass is cut. Process 2 exits, process 1 execs (its stored descriptors drop),
    // and process 7 starts.
    state.caps.ops = 1;
    let mut execed = holder(&state, 1, true, &[10, 20], false);
    execed.exec = [1, 2, 3, 4, 5];
    let second = vec![
        execed,
        holder(&state, 3, false, &[21], true),
        holder(&state, 7, true, &[30], true),
    ];
    let delta = state.advance(second, true, 0.0, two_connections);
    let scan = state.report.scan.clone().unwrap();
    assert!(scan.pair_cut && scan.own_fallback && scan.fallback_cut);
    assert_eq!(delta.exited, [id(2)]);
    assert_eq!(
        delta.relations_ended,
        [unix_key(1, 2)],
        "an exit still ends"
    );
    assert!(
        unix(&state, 1, 3),
        "the rest stands as the last complete scan left it"
    );
    assert_eq!(
        state.ends_of(id(7)),
        Ends::not_yet_read(),
        "started this tick"
    );
    assert_eq!(
        state.ends_of(id(1)),
        Ends::not_yet_read(),
        "its descriptors dropped"
    );
    assert!(delta.ends.contains(&(id(7), Ends::not_yet_read())));
}

#[test]
fn should_say_not_yet_read_for_what_a_cut_concealed_scan_could_not_count() {
    let mut state = State::new(1, true);
    let first = vec![
        holder(&state, 1, true, &[10], true),
        holder(&state, 2, true, &[11], true),
        holder(&state, 9, false, &[], true),
    ];
    state.advance(first, true, 0.0, two_connections);
    state.caps.ops = 1;
    // Under --conceal no own-only pass follows a cut one.
    let second = vec![
        holder(&state, 1, true, &[10], true),
        holder(&state, 2, true, &[11], true),
        holder(&state, 7, true, &[], true),
        holder(&state, 8, false, &[], true),
        holder(&state, 9, true, &[], true),
    ];
    state.advance(second, true, 0.0, two_connections);
    let scan = state.report.scan.clone().unwrap();
    assert!(scan.pair_cut && !scan.own_fallback);
    assert_eq!(
        state.ends_of(id(7)),
        Ends::not_yet_read(),
        "started this tick"
    );
    assert_eq!(
        state.ends_of(id(9)),
        Ends::not_yet_read(),
        "became the user's own"
    );
    assert!(
        state.ends_of(id(8)).is_empty(),
        "another user's carries no ends"
    );
    assert_eq!(state.relations().len(), 1, "the user's relation stands");
}

#[test]
fn should_count_a_relation_the_merge_leaves_out_at_an_end_owed_not_yet_read() {
    let mut state = State::new(1, false);
    state.caps.ops = 2000;
    // A complete scan: the user's 1 and 2 share a connection, 1 and another user's 3 one.
    let first = vec![
        holder(&state, 1, true, &[10, 20], true),
        holder(&state, 2, true, &[11], true),
        holder(&state, 3, false, &[21], true),
    ];
    state.advance(first, true, 0.0, two_connections);
    assert!(state.relations().iter().any(|r| r.key() == unix_key(1, 3)));

    // Room for one relation now. Another user's shared memory cuts the pass, and 3 execs
    // before it is read, so its stored descriptors drop and its ends are owed.
    state.caps.relations = 1;
    let mut execed = holder(&state, 3, false, &[21], false);
    execed.exec = [1, 2, 3, 4, 5];
    let mut second = vec![
        holder(&state, 1, true, &[10, 20], true),
        holder(&state, 2, true, &[11], true),
        execed,
    ];
    second.extend(memory_hogs(&state));
    let delta = state.advance(second, true, 0.0, two_connections);
    let scan = state.report.scan.clone().unwrap();
    assert!(scan.pair_cut && scan.own_fallback && !scan.fallback_cut);
    assert_eq!(
        delta.relations_ended,
        [unix_key(1, 3)],
        "the merge keeps the user's own relation and leaves out the one with 3"
    );
    let ids: Vec<ProcessId> = delta.ends.iter().map(|(id, _)| *id).collect();
    assert!(
        ids.windows(2).all(|w| w[0] < w[1]),
        "each process's ends travel once, sorted: {ids:?}"
    );
    let owed = Ends {
        relations_left: 1,
        ..Ends::not_yet_read()
    };
    assert_eq!(
        state.ends_of(id(3)),
        owed,
        "not yet read, and the relation left out still counted there"
    );
    assert!(delta.ends.contains(&(id(3), owed.clone())));
    assert_eq!(
        state.ends_of(id(1)).relations_left,
        1,
        "and at its other end"
    );

    // Every pass is cut, and 1 execs before it is read: its ends say not yet read and
    // keep what they count, as the relations they count stand.
    state.caps.ops = 1;
    let mut execed = holder(&state, 1, true, &[10, 20], false);
    execed.exec = [1, 2, 3, 4, 5];
    let third = vec![
        execed,
        holder(&state, 2, true, &[11], true),
        holder(&state, 3, false, &[21], true),
    ];
    state.advance(third, true, 0.0, two_connections);
    let scan = state.report.scan.clone().unwrap();
    assert!(scan.pair_cut && scan.fallback_cut);
    let one = state.ends_of(id(1));
    assert_eq!((one.fds, one.relations_left), (FdState::NotYetRead, 1));
    assert_eq!(state.ends_of(id(3)), owed, "unchanged, so unsent");
}

/// Unix connections between process 1 and each of 11 to 18: socket 100 + n to 200 + n.
fn eight_peers(_: &crate::scan::Namespaces, _: &mut ScanReport) -> Sources {
    let socket = |inode, peer| crate::sockdiag::UnixSocket {
        inode,
        peer: Some(peer),
        listening: false,
    };
    Sources {
        unix: (11..=18)
            .flat_map(|n| [socket(100 + n, 200 + n), socket(200 + n, 100 + n)])
            .collect(),
        tables: Vec::new(),
        bridges: Vec::new(),
    }
}

/// Process 1 connected to each of `peers`, and the peers.
fn hub(state: &State, peers: std::ops::RangeInclusive<u32>) -> Vec<Observed> {
    let sockets: Vec<u64> = peers.clone().map(|n| 100 + u64::from(n)).collect();
    let mut observed = vec![holder(state, 1, true, &sockets, true)];
    observed.extend(peers.map(|n| holder(state, n, true, &[200 + u64::from(n)], true)));
    observed
}

#[test]
fn should_keep_the_relations_already_sent_at_a_tie_on_the_cap() {
    let mut state = State::new(1, false);
    state.caps.per_kind = 3;
    state.advance(hub(&state, 13..=18), true, 0.0, eight_peers);
    let peers = |state: &State| -> Vec<u32> { state.relations().iter().map(|r| r.b.pid).collect() };
    assert_eq!(peers(&state), [13, 14, 15], "the lowest keys, at a tie");

    // Two peers with lower keys join the tie; the relations already sent stay.
    let delta = state.advance(hub(&state, 11..=18), true, 0.0, eight_peers);
    assert_eq!(peers(&state), [13, 14, 15]);
    assert!(delta.relations.is_empty(), "{:?}", delta.relations);
    assert!(
        delta.relations_ended.is_empty(),
        "{:?}",
        delta.relations_ended
    );
    assert_eq!(state.ends_of(id(1)).relations_left, 5);
}

#[test]
fn should_send_not_yet_read_once_for_a_process_owed_it_by_two_cut_scans() {
    let mut state = State::new(1, false);
    state.caps.ops = 1;
    // Started on a scan tick whose passes are both cut: its ends say not yet read.
    let delta = state.advance(
        vec![holder(&state, 7, true, &[30], true)],
        true,
        0.0,
        two_connections,
    );
    let scan = state.report.scan.clone().unwrap();
    assert!(scan.pair_cut && scan.fallback_cut);
    assert_eq!(delta.ends, [(id(7), Ends::not_yet_read())]);

    // It execs before the next cut scan reads it, so that scan owes its ends again. They
    // already say not yet read, so nothing more is sent.
    let mut execed = holder(&state, 7, true, &[30], false);
    execed.exec = [1, 2, 3, 4, 5];
    let delta = state.advance(vec![execed], true, 0.0, two_connections);
    assert_eq!(
        state.report.scan.as_ref().unwrap().dropped,
        1,
        "it was owed"
    );
    assert!(delta.ends.is_empty(), "{:?}", delta.ends);
}

/// Sockets 20 and 21 connected to 203.0.113.7:443, 22 to 203.0.113.8:443, and 23 into
/// docker0's subnet, all in namespace 1; and the bridge docker0 when `bridge`.
fn off_host(bridge: bool) -> impl FnOnce(&crate::scan::Namespaces, &mut ScanReport) -> Sources {
    use crate::nettables::{Addr, Endpoint, NsTables, Row};
    use procscape_protocol::PortProto;
    fn at(a: [u8; 4], port: u16) -> Endpoint {
        Endpoint {
            addr: Addr::V4(a),
            port,
        }
    }
    let row = |local, remote, inode| Row {
        proto: PortProto::Tcp,
        local: at([192, 168, 1, 5], local),
        remote,
        state: 1,
        inode,
    };
    let far = at([203, 0, 113, 7], 443);
    move |_, _| Sources {
        unix: Vec::new(),
        tables: vec![NsTables {
            netns: 1,
            rows: vec![
                row(40_000, far, 20),
                row(40_001, far, 21),
                row(40_002, at([203, 0, 113, 8], 443), 22),
                row(40_003, at([172, 17, 0, 2], 80), 23),
            ],
            cut: false,
        }],
        bridges: if bridge { vec![docker0()] } else { Vec::new() },
    }
}

fn docker0() -> procscape_protocol::Bridge {
    procscape_protocol::Bridge {
        index: 4,
        name: "docker0".into(),
        subnets: vec![procscape_protocol::Subnet {
            addr: std::net::IpAddr::V4(std::net::Ipv4Addr::new(172, 17, 0, 0)),
            prefix: 16,
        }],
        up: true,
    }
}

/// Every endpoint id `ends` name is in `table`.
fn named_in(state: &State) -> bool {
    let held: HashSet<u32> = state.snapshot().endpoints.iter().map(|e| e.id).collect();
    state
        .snapshot()
        .ends
        .iter()
        .flat_map(|(_, e)| e.endpoints.iter())
        .all(|c| held.contains(&c.id))
}

#[test]
fn should_send_one_shared_endpoint_and_the_bridges_with_the_ends_that_name_them() {
    let mut state = State::new(1, false);
    let delta = state.advance(
        vec![
            holder(&state, 1, true, &[20, 23], true),
            holder(&state, 2, true, &[21, 22], true),
        ],
        true,
        0.0,
        off_host(true),
    );
    assert_eq!(delta.endpoints.len(), 2, "{:?}", delta.endpoints);
    let shared = delta
        .endpoints
        .iter()
        .find(|e| e.key.label() == "tcp 203.0.113.7:443")
        .unwrap()
        .id;
    let one = state.ends_of(id(1));
    assert_eq!(
        one.off_host, 1,
        "the bridged connection does not leave the host"
    );
    assert_eq!(
        one.endpoints,
        [EndpointCount {
            id: shared,
            count: 1
        }]
    );
    assert_eq!(
        one.bridged,
        [BridgedCount {
            bridge: 4,
            count: 1
        }]
    );
    let two = state.ends_of(id(2));
    assert!(two.endpoints.iter().any(|e| e.id == shared));
    assert_eq!(delta.bridges, [docker0()]);
    let snap = state.snapshot();
    assert_eq!((snap.endpoints.len(), snap.bridges.len()), (2, 1));
    assert!(named_in(&state));
    // The far end travels; the local address and the client's own ports never do.
    let mut bytes = Vec::new();
    let frame = procscape_protocol::ServerFrame::Snapshot(snap);
    procscape_protocol::framing::write_frame(&mut bytes, &frame, &mut Vec::new()).unwrap();
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(has(&[203, 0, 113, 7]), "control: the far end is sent");
    assert!(!has(&[192, 168, 1, 5]), "the local address is not");
    for port in [40_000u16, 40_001, 40_002] {
        let mut varint = vec![u8::try_from(port & 0x7f).unwrap() | 0x80];
        varint.extend([
            u8::try_from((port >> 7) & 0x7f).unwrap() | 0x80,
            u8::try_from(port >> 14).unwrap(),
        ]);
        assert!(!has(&varint), "local port {port}");
    }

    // A bridge that goes ends in the next scan's delta.
    let delta = state.advance(
        vec![
            holder(&state, 1, true, &[20, 23], true),
            holder(&state, 2, true, &[21, 22], true),
        ],
        true,
        0.0,
        off_host(false),
    );
    assert_eq!(delta.bridges_ended, [4]);
    assert!(delta.endpoints_ended.is_empty(), "ids kept");
    let labels: Vec<String> = delta.endpoints.iter().map(|e| e.key.label()).collect();
    assert_eq!(
        labels,
        ["tcp 172.17.0.2:80"],
        "with no bridge to hold it, the container's address rises"
    );
}

#[test]
fn should_end_an_endpoint_in_the_tick_its_last_holder_exits() {
    let mut state = State::new(1, false);
    state.advance(
        vec![
            holder(&state, 1, true, &[20], true),
            holder(&state, 2, true, &[21, 22], true),
        ],
        true,
        0.0,
        off_host(false),
    );
    let only_two = state
        .snapshot()
        .endpoints
        .iter()
        .find(|e| e.key.label() == "tcp 203.0.113.8:443")
        .unwrap()
        .id;
    // Process 2 exits between scans: the endpoint only it used goes in that tick.
    let delta = state.advance(
        vec![holder(&state, 1, true, &[20], false)],
        false,
        0.0,
        off_host(false),
    );
    assert_eq!(delta.endpoints_ended, [only_two]);
    assert_eq!(state.snapshot().endpoints.len(), 1, "the shared one stays");
    assert!(named_in(&state));
}

#[test]
fn should_send_no_endpoint_of_another_users_process_under_conceal() {
    let observed = |state: &State| {
        vec![
            holder(state, 1, true, &[20], true),
            holder(state, 3, false, &[22, 23], true),
        ]
    };
    let mut state = State::new(1, true);
    let delta = state.advance(observed(&state), true, 0.0, off_host(true));
    let labels: Vec<String> = delta.endpoints.iter().map(|e| e.key.label()).collect();
    assert_eq!(labels, ["tcp 203.0.113.7:443"], "only the user's own");
    assert!(state.ends_of(id(3)).is_empty());
    assert_eq!(delta.bridges, [docker0()], "bridges go out in both modes");

    // Without --conceal the other user's endpoint and bridged count go out too.
    let mut open = State::new(1, false);
    let delta = open.advance(observed(&open), true, 0.0, off_host(true));
    assert_eq!(delta.endpoints.len(), 2);
    assert_eq!(open.ends_of(id(3)).bridged.len(), 1);
}

#[test]
fn should_end_the_endpoints_of_a_process_the_tick_it_stops_being_the_users_own() {
    let mut state = State::new(1, true);
    state.advance(
        vec![holder(&state, 1, true, &[22], true)],
        true,
        0.0,
        off_host(false),
    );
    assert_eq!(state.snapshot().endpoints.len(), 1);
    let delta = state.advance(
        vec![holder(&state, 1, false, &[22], false)],
        false,
        0.0,
        off_host(false),
    );
    assert_eq!(delta.endpoints_ended.len(), 1);
    assert!(state.snapshot().endpoints.is_empty());
}

/// Seventy connections from one process, each to its own remote address.
fn seventy() -> impl FnOnce(&crate::scan::Namespaces, &mut ScanReport) -> Sources {
    use crate::nettables::{Addr, Endpoint, NsTables, Row};
    use procscape_protocol::PortProto;
    move |_, _| Sources {
        unix: Vec::new(),
        tables: vec![NsTables {
            netns: 1,
            rows: (0..70u8)
                .map(|n| Row {
                    proto: PortProto::Tcp,
                    local: Endpoint {
                        addr: Addr::V4([192, 168, 1, 5]),
                        port: 41_000 + u16::from(n),
                    },
                    remote: Endpoint {
                        addr: Addr::V4([203, 0, 113, n]),
                        port: 443,
                    },
                    state: 1,
                    inode: 100 + u64::from(n),
                })
                .collect(),
            cut: false,
        }],
        bridges: Vec::new(),
    }
}

/// The reviews' H1 at tick level: a process with 70 endpoints enters its 64 and ends none,
/// and a second scan of the same connections sends nothing of the table.
#[test]
fn should_enter_a_processs_64_endpoints_once_and_keep_them_across_scans() {
    let sockets: Vec<u64> = (100..170).collect();
    let mut state = State::new(1, false);
    let delta = state.advance(
        vec![holder(&state, 1, true, &sockets, true)],
        true,
        0.0,
        seventy(),
    );
    assert_eq!(delta.endpoints.len(), 64);
    assert!(
        delta.endpoints_ended.is_empty(),
        "{:?}",
        delta.endpoints_ended
    );
    assert_eq!(state.ends_of(id(1)).endpoints_left, 6);
    assert_eq!(state.snapshot().endpoints.len(), 64);
    let delta = state.advance(
        vec![holder(&state, 1, true, &sockets, true)],
        true,
        0.0,
        seventy(),
    );
    assert!(delta.endpoints.is_empty() && delta.endpoints_ended.is_empty());
    assert!(named_in(&state));
}

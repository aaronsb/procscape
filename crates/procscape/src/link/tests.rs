//! Tests of [`super`].

use super::*;
use crate::routes::Kind;
use procscape_protocol::{MapChange, ProcessInfo, ProcessStats, RelationKind};

fn pid(n: u32) -> ProcessId {
    ProcessId {
        pid: n,
        start_ticks: u64::from(n),
    }
}

fn record(n: u32, parent: Option<u32>, name: &str) -> ProcessRecord {
    ProcessRecord {
        info: ProcessInfo {
            id: pid(n),
            parent: parent.map(pid),
            name: name.to_owned(),
            cmdline: Vec::new(),
            uid: 1000,
            euid: 1000,
        },
        stats: ProcessStats::default(),
        maps: MapState::Empty,
    }
}

#[test]
fn should_place_a_new_parent_and_child_from_a_resync_without_moving_survivors() {
    let mut mirror = Mirror::default();
    for r in [record(1, None, "systemd"), record(10, Some(1), "zsh")] {
        mirror.processes.insert(r.info.id, r);
    }
    mirror.relayout();
    let zsh = mirror.placement.spot(pid(10));

    // The resync brings a new shell and its child, listed child first.
    let (specs, gone) = mirror.adopt(Snapshot {
        seq: 5,
        captured_at_ms: 0,
        paths: Vec::new(),
        processes: vec![
            record(31, Some(30), "node"),
            record(30, Some(1), "bash"),
            record(1, None, "systemd"),
            record(10, Some(1), "zsh"),
        ],
        relations: Vec::new(),
        ends: Vec::new(),
        storage: procscape_protocol::Storage::default(),
        files: Vec::new(),
        endpoints: Vec::new(),
        bridges: Vec::new(),
        cpus: Vec::new(),
        firmware: procscape_protocol::Firmware::default(),
    });
    assert!(gone.is_empty());
    assert_eq!(specs.len(), 4);
    assert_eq!(
        mirror.placement.spot(pid(10)),
        zsh,
        "a survivor never moves"
    );
    let child = mirror.placement.spot(pid(31)).unwrap();
    let parent = mirror.placement.spot(pid(30)).unwrap();
    assert!(
        child.at.y > parent.at.y,
        "the child stands behind its new parent"
    );
}

#[test]
fn should_calibrate_on_the_first_readable_map_when_the_layout_had_none() {
    use procscape_protocol::{Perms, Region, Regions};
    let mut mirror = Mirror::default();
    for r in [record(1, None, "systemd"), record(2, Some(1), "zsh")] {
        mirror.processes.insert(r.info.id, r);
    }
    mirror.relayout();
    assert_eq!(mirror.reference, None);

    // A delta then brings a readable map of a few modest regions.
    let mut zsh = record(2, Some(1), "zsh");
    zsh.maps = MapState::Regions(Regions(
        (0..20u64)
            .map(|i| Region {
                start: i << 20,
                end: (i << 20) + (256 << 10),
                perms: Perms(Perms::READ | Perms::WRITE),
                offset: 0,
                dev: 0,
                inode: 0,
                path: PathId::NONE,
            })
            .collect(),
    ));
    mirror.processes.insert(zsh.info.id, zsh);
    let spec = mirror.spec(pid(2)).unwrap();
    assert!(mirror.reference.is_some());
    assert!(!spec.stack.clipped);
    assert!(
        spec.stack.slots.iter().all(|s| !s.broken),
        "{:?}",
        spec.stack
    );
}

/// A map of one-page anonymous regions at these page numbers.
fn pages(pages: &[u64]) -> MapState {
    use procscape_protocol::{Perms, Region, Regions};
    MapState::Regions(Regions(
        pages
            .iter()
            .map(|&p| Region {
                start: p << 12,
                end: (p + 1) << 12,
                perms: Perms(Perms::READ | Perms::WRITE),
                offset: 0,
                dev: 0,
                inode: 0,
                path: PathId::NONE,
            })
            .collect(),
    ))
}

fn slots(spec: &TowerSpec) -> Vec<Option<u64>> {
    spec.cards
        .iter()
        .map(|c| c.as_ref().map(|c| c.start))
        .collect()
}

#[test]
fn should_keep_a_towers_slots_across_map_changes_until_rearrange() {
    let mut mirror = Mirror::default();
    let mut zsh = record(2, None, "zsh");
    zsh.maps = pages(&[1, 3, 5]);
    mirror.processes.insert(zsh.info.id, zsh.clone());
    mirror.relayout();

    zsh.maps = pages(&[1, 5]);
    mirror.processes.insert(zsh.info.id, zsh.clone());
    let spec = mirror.spec(pid(2)).unwrap();
    assert_eq!(slots(&spec), [Some(0x1000), None, Some(0x5000)]);

    let [FeedEvent::Reset(towers), _, _] = mirror.relayout() else {
        panic!("a full layout resets every tower");
    };
    assert_eq!(
        slots(&towers[0]),
        [Some(0x1000), Some(0x5000)],
        "R closes holes"
    );

    // An exited process takes its slots with it.
    mirror.apply(Delta {
        exited: vec![pid(2)],
        ..Delta::empty(0, 0)
    });
    assert!(mirror.layouts.is_empty());
}

#[test]
fn should_lay_a_tower_out_afresh_when_its_map_returns_after_going_empty() {
    let mut mirror = Mirror::default();
    let mut zsh = record(2, None, "zsh");
    zsh.maps = pages(&[1, 3, 5]);
    mirror.processes.insert(zsh.info.id, zsh.clone());
    mirror.relayout();

    zsh.maps = MapState::Empty;
    mirror.processes.insert(zsh.info.id, zsh.clone());
    assert!(mirror.spec(pid(2)).unwrap().cards.is_empty());
    zsh.maps = pages(&[1, 5]);
    mirror.processes.insert(zsh.info.id, zsh);
    let spec = mirror.spec(pid(2)).unwrap();
    assert_eq!(slots(&spec), [Some(0x1000), Some(0x5000)], "no hole kept");
}

#[test]
fn should_drop_the_slots_of_processes_a_resync_no_longer_lists() {
    let mut mirror = Mirror::default();
    for n in [2, 3] {
        let mut r = record(n, None, "zsh");
        r.maps = pages(&[1, 3]);
        mirror.processes.insert(r.info.id, r);
    }
    mirror.relayout();
    let mut kept = record(2, None, "zsh");
    kept.maps = pages(&[1, 3]);
    mirror.adopt(Snapshot {
        seq: 9,
        captured_at_ms: 0,
        paths: Vec::new(),
        processes: vec![kept],
        relations: Vec::new(),
        ends: Vec::new(),
        storage: procscape_protocol::Storage::default(),
        files: Vec::new(),
        endpoints: Vec::new(),
        bridges: Vec::new(),
        cpus: Vec::new(),
        firmware: procscape_protocol::Firmware::default(),
    });
    let mut ids: Vec<ProcessId> = mirror.layouts.keys().copied().collect();
    ids.sort_unstable();
    assert_eq!(ids, [pid(2)]);
}

#[test]
fn should_send_floors_and_families_with_every_full_layout_even_when_there_are_none() {
    let mut mirror = Mirror::default();
    let r = record(1, None, "systemd");
    mirror.processes.insert(r.info.id, r);
    let [reset, floors, families] = mirror.relayout();
    assert!(matches!(reset, FeedEvent::Reset(ref t) if t.len() == 1));
    assert!(matches!(floors, FeedEvent::Floors(ref f) if f.is_empty()));
    assert!(matches!(families, FeedEvent::Families(ref f) if f.is_empty()));
}

#[test]
fn should_resend_families_and_restyle_their_members_only_after_membership_changes() {
    let mut mirror = Mirror::default();
    mirror.processes.insert(pid(1), record(1, None, "systemd"));
    for n in 10..13 {
        let r = record(n, Some(1), &format!("agetty/{n}"));
        mirror.processes.insert(r.info.id, r);
    }
    let [FeedEvent::Reset(towers), _, FeedEvent::Families(families)] = mirror.relayout() else {
        panic!("a full layout sends the towers and the families");
    };
    assert_eq!(families.len(), 1);
    let shade =
        |towers: &[TowerSpec], n: u32| towers.iter().find(|t| t.id == pid(n)).map(|t| t.shade);
    // Members step through the ramp in PID order; others keep the base brightness.
    assert_eq!(shade(&towers, 10), Some(-1.0 / 6.0));
    assert_eq!(shade(&towers, 11), Some(0.0));
    assert_eq!(shade(&towers, 12), Some(1.0 / 6.0));
    assert_eq!(shade(&towers, 1), Some(0.0));
    let unchanged = mirror.layers_changed();
    assert!(unchanged.iter().all(Option::is_none), "nothing changed");

    // One agetty exits: the family falls below three and goes.
    mirror.apply(Delta {
        exited: vec![pid(12)],
        ..Delta::empty(0, 0)
    });
    let [_, families, shaded] = mirror.layers_changed();
    assert!(matches!(families, Some(FeedEvent::Families(ref f)) if f.is_empty()));
    // Of the two left, only the one whose shade moved returns to the base, and is sent.
    let Some(FeedEvent::Upsert(towers)) = shaded else {
        panic!("former members are restyled: {shaded:?}");
    };
    let ids: Vec<(ProcessId, f32)> = towers.iter().map(|t| (t.id, t.shade)).collect();
    assert_eq!(ids, [(pid(10), 0.0)]);
}

#[test]
fn should_accept_protocol_9_and_refuse_older() {
    assert!(check_version(9).is_ok());
    assert!(check_version(8).is_err());
    assert!(check_version(7).is_err());
    assert!(check_version(5).is_err());
}

fn relation(a: u32, b: u32, kind: RelationKind, count: u32, candidate: bool) -> Relation {
    Relation {
        a: pid(a),
        b: pid(b),
        kind,
        count,
        candidate,
    }
}

fn route(a: u32, b: u32, kind: Kind, candidate: bool) -> routes::Relation {
    routes::Relation {
        a: pid(a),
        b: pid(b),
        kind,
        candidate,
    }
}

/// A mirror of init, a shell, the shell's two tools and a browser, laid out.
fn desktop() -> Mirror {
    let mut mirror = Mirror::default();
    for r in [
        record(1, None, "systemd"),
        record(2, Some(1), "zsh"),
        record(3, Some(2), "cat"),
        record(4, Some(2), "grep"),
        record(5, Some(1), "firefox"),
    ] {
        mirror.processes.insert(r.info.id, r);
    }
    mirror.relayout();
    mirror
}

/// The relations of [`desktop`]: the shell writes to cat, grep writes to the shell, the
/// browser talks to init over a unix socket and to the shell over an inferred UDP pair.
fn desktop_relations() -> Vec<Relation> {
    vec![
        relation(1, 5, RelationKind::Unix, 2, false),
        relation(2, 3, RelationKind::Pipe, 1, false),
        relation(2, 5, RelationKind::Inet, 1, true),
        relation(4, 2, RelationKind::Pipe, 1, false),
    ]
}

fn listening(unix: u32, inet: u32) -> Ends {
    Ends {
        listening: procscape_protocol::Listening { unix, inet },
        ..Ends::default()
    }
}

#[test]
fn should_send_a_snapshots_relations_as_buses_and_its_ends_to_the_terminals() {
    let mut mirror = desktop();
    mirror.take_relations(
        desktop_relations(),
        vec![
            (pid(1), listening(3, 0)),
            (pid(3), Ends::default()),
            (pid(5), Ends::not_yet_read()),
        ],
    );
    let [
        Some(FeedEvent::Relations(buses)),
        Some(FeedEvent::Ends(ends)),
    ] = mirror.relations_changed()
    else {
        panic!("a snapshot sends its relations and ends");
    };
    assert_eq!(
        buses,
        [
            route(1, 5, Kind::Unix, false),
            route(2, 3, Kind::Pipe, false),
            route(2, 5, Kind::Inet, true),
            route(4, 2, Kind::Pipe, false),
        ],
        "every kind maps to its bus, in key order"
    );
    assert_eq!(
        ends,
        [(pid(1), listening(3, 0)), (pid(5), Ends::not_yet_read())],
        "ends with nothing to say are left out"
    );
    assert!(
        mirror.relations_changed().iter().all(Option::is_none),
        "nothing changed since"
    );
}

#[test]
fn should_add_and_end_buses_from_a_delta_and_take_its_ends_whole() {
    let mut mirror = desktop();
    mirror.take_relations(desktop_relations(), vec![(pid(1), listening(3, 0))]);
    mirror.relations_changed();
    mirror.apply(Delta {
        added: vec![record(6, Some(2), "less")],
        relations: vec![relation(2, 6, RelationKind::Pipe, 1, false)],
        relations_ended: vec![relation(2, 3, RelationKind::Pipe, 1, false).key()],
        ends: vec![(pid(1), Ends::default()), (pid(6), listening(0, 1))],
        ..Delta::empty(0, 0)
    });
    let [
        Some(FeedEvent::Relations(buses)),
        Some(FeedEvent::Ends(ends)),
    ] = mirror.relations_changed()
    else {
        panic!("the delta changed both");
    };
    assert_eq!(
        buses,
        [
            route(1, 5, Kind::Unix, false),
            route(2, 5, Kind::Inet, true),
            route(2, 6, Kind::Pipe, false),
            route(4, 2, Kind::Pipe, false),
        ],
        "the shell's pipe to cat ended and one to less began"
    );
    assert_eq!(ends, [(pid(6), listening(0, 1))], "init's ends emptied");
}

#[test]
fn should_not_reroute_when_only_a_count_moves_but_should_show_it_in_details() {
    let mut mirror = desktop();
    mirror.take_relations(desktop_relations(), Vec::new());
    mirror.relations_changed();
    mirror.apply(Delta {
        relations: vec![relation(1, 5, RelationKind::Unix, 7, false)],
        ..Delta::empty(0, 0)
    });
    assert!(
        mirror.relations_changed().iter().all(Option::is_none),
        "routing sees no change"
    );
    let users = HashMap::new();
    let details = mirror.details(Some(pid(5)), &users).expect("selected");
    let buses: Vec<(Kind, u32, u64, u32)> = details
        .sockets
        .buses
        .iter()
        .map(|b| (b.kind, b.count, b.objects, b.inferred))
        .collect();
    assert_eq!(
        buses,
        [(Kind::Unix, 1, 7, 0), (Kind::Inet, 1, 1, 1)],
        "the new count, and the inferred UDP pair named"
    );
}

#[test]
fn should_route_a_pipe_from_its_writer_as_the_collector_sends_it() {
    let mut mirror = desktop();
    // grep (4) writes into the shell (2): the writer is the higher identity.
    mirror.take_relations(
        vec![relation(4, 2, RelationKind::Pipe, 1, false)],
        Vec::new(),
    );
    let [Some(FeedEvent::Relations(buses)), _] = mirror.relations_changed() else {
        panic!("a bus");
    };
    assert_eq!(buses, [route(4, 2, Kind::Pipe, false)]);
    // The route leaves the lower identity, so the band runs against the data: the sweep
    // turns it round to run from the writer.
    let towers = HashMap::from([2, 4].map(|n| {
        (
            pid(n),
            routes::Endpoint {
                at: bevy::math::Vec3::new(9.6 * n as f32, 0.0, 0.0),
                floor: 0,
                half: 1.4,
                top: 8.3,
                category: 0,
            },
        )
    }));
    let routing = routes::route(
        &towers,
        &buses,
        routes::Style {
            trunk_at: routes::TRUNK_AT,
            bundling: routes::BUNDLING,
            ..routes::Style::default()
        },
    );
    assert!(
        routing.strands[0].reversed,
        "4 writes, so the data runs 4 → 2"
    );
}

#[test]
fn should_drop_an_exited_processs_ends_and_any_relation_it_left_behind() {
    let mut mirror = desktop();
    mirror.take_relations(desktop_relations(), vec![(pid(3), listening(1, 0))]);
    mirror.relations_changed();
    // cat exits; this delta forgets to end its relation, which must still not draw.
    mirror.apply(Delta {
        exited: vec![pid(3)],
        ..Delta::empty(0, 0)
    });
    let [
        Some(FeedEvent::Relations(buses)),
        Some(FeedEvent::Ends(ends)),
    ] = mirror.relations_changed()
    else {
        panic!("both change");
    };
    assert!(!buses.contains(&route(2, 3, Kind::Pipe, false)));
    assert_eq!(buses.len(), 3);
    assert!(ends.is_empty());
}

/// Relations and ends travel in protocol 3 and decode with a delta like any other part.
#[test]
fn should_decode_relations_and_ends_from_the_wire() {
    let mut mirror = desktop();
    let frame = ServerFrame::Delta(Delta {
        added: vec![record(6, Some(2), "cat")],
        relations: vec![relation(2, 6, RelationKind::Pipe, 1, false)],
        ends: vec![(pid(6), Ends::not_yet_read())],
        ..Delta::empty(0, 0)
    });
    let mut bytes = Vec::new();
    framing::write_frame(&mut bytes, &frame, &mut Vec::new()).unwrap();
    let ServerFrame::Delta(delta) =
        framing::read_frame(&mut bytes.as_slice(), &mut Vec::new(), MAX_FRAME).unwrap()
    else {
        panic!("a delta decodes as a delta");
    };
    let applied = mirror.apply(delta);
    assert!(applied.fits);
    assert_eq!(applied.added, [pid(6)]);
    let [
        Some(FeedEvent::Relations(buses)),
        Some(FeedEvent::Ends(ends)),
    ] = mirror.relations_changed()
    else {
        panic!("both arrive");
    };
    assert_eq!(buses, [route(2, 6, Kind::Pipe, false)]);
    assert_eq!(ends, [(pid(6), Ends::not_yet_read())]);
}

/// A delta adding these processes and changing no map.
fn arrivals(records: Vec<ProcessRecord>, maps: Vec<(ProcessId, MapChange)>) -> Delta {
    Delta {
        added: records,
        maps,
        ..Delta::empty(0, 0)
    }
}

#[test]
fn should_shift_every_members_shade_when_a_lower_pid_joins() {
    let mut mirror = Mirror::default();
    mirror.processes.insert(pid(1), record(1, None, "systemd"));
    for n in [20, 30, 40] {
        let r = record(n, Some(1), "worker");
        mirror.processes.insert(r.info.id, r);
    }
    mirror.relayout();
    let applied = mirror.apply(arrivals(vec![record(10, Some(1), "worker")], Vec::new()));
    mirror.settle(applied.added);
    let [_, _, Some(FeedEvent::Upsert(towers))] = mirror.layers_changed() else {
        panic!("the family's shades are sent again");
    };
    // 40 stays at the top of the ramp, so it alone is not sent again.
    let ids: Vec<u32> = towers.iter().map(|t| t.id.pid).collect();
    assert_eq!(ids, [10, 20, 30]);
    for (tower, eighteenths) in towers.iter().zip([-3.0, -1.0, 1.0]) {
        assert!((tower.shade - eighteenths / 18.0).abs() < 1e-6, "{tower:?}");
    }
    assert!((mirror.shade(pid(40)) - 3.0 / 18.0).abs() < 1e-6);
}

#[test]
fn should_not_place_arrivals_from_a_delta_that_did_not_fit() {
    let mut mirror = Mirror::default();
    mirror.processes.insert(pid(1), record(1, None, "systemd"));
    mirror.relayout();
    // A parent and its three workers arrive with a splice onto a map that has no
    // regions, so the delta does not fit and a resync will follow.
    let mut records = vec![record(50, Some(1), "pool")];
    records.extend((51..54).map(|n| record(n, Some(50), "worker")));
    let broken = MapChange::Splice {
        keep_front: 1,
        keep_back: 0,
        middle: procscape_protocol::Regions(Vec::new()),
    };
    let applied = mirror.apply(arrivals(records, vec![(pid(1), broken)]));
    assert!(!applied.fits);
    let [_, _, shaded] = mirror.layers_changed();
    assert!(
        matches!(shaded, Some(FeedEvent::Upsert(ref t)) if t.is_empty()),
        "{shaded:?}"
    );
    assert_eq!(
        mirror.placement.spot(pid(51)),
        None,
        "placed by the resync instead"
    );
}

#[test]
fn should_keep_the_last_selection_and_collapse_rearranges() {
    let (tx, rx) = mpsc::channel();
    let mut selected = Some(pid(1));
    assert!(!drain(&rx, &mut selected), "nothing queued");
    assert_eq!(selected, Some(pid(1)));
    for command in [
        LinkCommand::Select(Some(pid(2))),
        LinkCommand::Rearrange,
        LinkCommand::Select(Some(pid(3))),
        LinkCommand::Rearrange,
    ] {
        tx.send(command).unwrap();
    }
    assert!(drain(&rx, &mut selected));
    assert_eq!(selected, Some(pid(3)));
    tx.send(LinkCommand::Select(None)).unwrap();
    assert!(!drain(&rx, &mut selected));
    assert_eq!(selected, None);
}

#[test]
fn should_send_a_connections_first_relations_even_when_there_are_none() {
    // A fresh connection's mirror: the scene may still hold another connection's buses.
    let mut mirror = desktop();
    mirror.take_relations(Vec::new(), Vec::new());
    let [
        Some(FeedEvent::Relations(buses)),
        Some(FeedEvent::Ends(ends)),
    ] = mirror.relations_changed()
    else {
        panic!("a first snapshot sends its relations and ends, empty or not");
    };
    assert!(buses.is_empty() && ends.is_empty());
    assert!(
        mirror.relations_changed().iter().all(Option::is_none),
        "and only once"
    );
}

#[test]
fn should_say_another_users_process_is_not_read_under_conceal() {
    let mut root = record(1, None, "sshd");
    root.info.uid = 0;
    root.info.euid = 0;
    let mut setuid = record(3, Some(2), "su");
    setuid.info.euid = 0;
    let mut mirror = Mirror {
        processes: [root, record(2, None, "zsh"), setuid]
            .into_iter()
            .map(|r| (r.info.id, r))
            .collect(),
        conceal: Some(1000),
        ..Mirror::default()
    };
    let users = HashMap::new();
    let concealed = |mirror: &Mirror, n| {
        mirror
            .details(Some(pid(n)), &users)
            .expect("selected")
            .sockets
            .concealed
    };
    assert!(concealed(&mirror, 1), "root's");
    assert!(!concealed(&mirror, 2), "the user's own");
    assert!(concealed(&mirror, 3), "not wholly the user's");
    mirror.conceal = None;
    assert!(
        !concealed(&mirror, 1),
        "without --conceal every process is read"
    );
}

#[test]
fn should_not_say_descriptors_were_read_for_a_concealed_scan_with_no_ends() {
    let mut mirror = Mirror {
        processes: [
            record(2, None, "zsh"),
            record(4, None, "chrome"),
            record(5, None, "dbus"),
            record(6, None, "app"),
        ]
        .into_iter()
        .map(|r| (r.info.id, r))
        .collect(),
        conceal: Some(1000),
        ..Mirror::default()
    };
    mirror.ends.insert(
        pid(2),
        Ends {
            unplaced: 1,
            ..Ends::default()
        },
    );
    let bus = relation(5, 6, RelationKind::Unix, 1, false);
    mirror.relations.insert(bus.key(), bus);
    let users = HashMap::new();
    let unreported = |mirror: &Mirror, n| {
        mirror
            .details(Some(pid(n)), &users)
            .expect("selected")
            .sockets
            .unreported
    };
    assert!(unreported(&mirror, 4), "no ends under --conceal");
    assert!(!unreported(&mirror, 2), "ends arrived");
    assert!(
        !unreported(&mirror, 5),
        "a bus shows its descriptors were read"
    );
    mirror.conceal = None;
    assert!(
        !unreported(&mirror, 4),
        "without --conceal no ends is nothing to report"
    );
}

#[test]
fn should_detail_the_selected_process_until_it_exits() {
    let mut mirror = Mirror {
        processes: [record(1, None, "init"), record(2, Some(1), "shell")]
            .into_iter()
            .map(|r| (r.info.id, r))
            .collect(),
        ..Mirror::default()
    };
    let users = HashMap::new();
    assert_eq!(mirror.details(None, &users), None);
    let shell = mirror.details(Some(pid(2)), &users).expect("selected");
    assert_eq!((shell.id, shell.name.as_str()), (pid(2), "shell"));
    assert_eq!(
        mirror.details(Some(pid(1)), &users).map(|d| d.id),
        Some(pid(1)),
        "a new selection replaces the last"
    );
    mirror.processes.remove(&pid(2));
    assert_eq!(mirror.details(Some(pid(2)), &users), None, "exited");
}

#[test]
fn should_ask_for_a_rearrange_on_r_only_while_the_keyboard_is_the_scenes() {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, LinkStatusPlugin))
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<bevy_egui::input::EguiWantsInput>()
        .insert_resource(Link {
            status: Arc::default(),
            details: DetailsSlot::default(),
            commands: tx,
            dev_gate: Arc::new(crate::peer::DevGate::open()),
            display: Arc::default(),
        });
    let press_r = |app: &mut App| {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::KeyR);
        keys.clear();
        keys.press(KeyCode::KeyR);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
    };
    crate::camera::take_keyboard(&mut app);
    press_r(&mut app);
    assert!(rx.try_recv().is_err(), "typed into a panel");
    crate::camera::return_keyboard(&mut app);
    press_r(&mut app);
    assert!(matches!(rx.try_recv(), Ok(LinkCommand::Rearrange)));
}

/// A snapshot holding the demo's storage and `files`.
fn stored(files: Vec<(ProcessId, procscape_protocol::FileLinks)>) -> Snapshot {
    Snapshot {
        seq: 1,
        captured_at_ms: 10,
        paths: Vec::new(),
        processes: vec![record(1, None, "systemd"), record(2, Some(1), "zsh")],
        relations: Vec::new(),
        ends: Vec::new(),
        storage: crate::demo::storage_fixture(),
        files,
        endpoints: Vec::new(),
        bridges: Vec::new(),
        cpus: Vec::new(),
        firmware: procscape_protocol::Firmware::default(),
    }
}

#[test]
fn should_send_storage_once_it_changes_and_drop_an_exited_processs_files() {
    let root = crate::demo::ROOT;
    let links = |n| procscape_protocol::FileLinks::from_counts([(root, n)], 0);
    let mut mirror = Mirror::default();
    mirror.adopt(stored(vec![(pid(2), links(3))]));
    let Some(FeedEvent::Storage(scene)) = mirror.storage_changed() else {
        panic!("the snapshot's storage is sent");
    };
    assert_eq!(scene.files[&pid(2)].files, [(root, 3)]);
    assert_eq!(scene.at_ms, 10);
    assert!(mirror.storage_changed().is_none(), "sent once");

    let mut delta = Delta::empty(1, 20);
    delta.files = vec![(pid(2), links(5))];
    mirror.apply(delta);
    let Some(FeedEvent::Storage(scene)) = mirror.storage_changed() else {
        panic!("changed counts are sent");
    };
    assert_eq!(scene.files[&pid(2)].files, [(root, 5)]);

    let mut delta = Delta::empty(2, 30);
    delta.exited = vec![pid(2)];
    mirror.apply(delta);
    let Some(FeedEvent::Storage(scene)) = mirror.storage_changed() else {
        panic!("an exit takes its counts");
    };
    assert!(scene.files.is_empty());
    assert_eq!(
        scene.at_ms, 10,
        "no storage changed: the totals keep their time"
    );
}

#[test]
fn should_send_the_selected_processs_file_backed_cards_when_they_change() {
    let mut mirror = Mirror::default();
    let mut snapshot = stored(Vec::new());
    snapshot.processes[1].maps = pages(&[1, 3]);
    if let MapState::Regions(regions) = &mut snapshot.processes[1].maps {
        for r in &mut regions.0 {
            (r.dev, r.inode) = (crate::demo::ROOT, 7);
        }
    }
    mirror.adopt(snapshot);
    mirror.relayout();
    let Some(FeedEvent::Mapped(Some((id, cards)))) = mirror.mapped_changed(Some(pid(2))) else {
        panic!("the selection's cards are sent");
    };
    assert_eq!(id, pid(2));
    assert!(!cards.is_empty() && cards.iter().all(|c| c.dev == crate::demo::ROOT));
    assert!(
        mirror.mapped_changed(Some(pid(2))).is_none(),
        "unchanged: not sent again"
    );
    assert!(matches!(
        mirror.mapped_changed(None),
        Some(FeedEvent::Mapped(None))
    ));
}

/// The reviews' H1 on the viewer's side: an id a delta both enters and ends is not kept, and
/// the table never grows past what the collector's may hold.
#[test]
fn should_keep_no_endpoint_a_delta_enters_and_ends_and_hold_at_most_the_cap() {
    use procscape_protocol::{Endpoint, EndpointKey, Role, Transport, sky::MAX_ENDPOINTS};
    let key = |n: u32| EndpointKey {
        role: Role::Service,
        transport: Transport::Udp,
        addr: std::net::IpAddr::V4(std::net::Ipv4Addr::from(n)),
        port: 443,
    };
    let mut mirror = Mirror::default();
    mirror.apply_sky(
        vec![
            Endpoint { id: 5, key: key(5) },
            Endpoint { id: 6, key: key(6) },
        ],
        &[5],
        Vec::new(),
        &[],
    );
    let ids: Vec<u32> = mirror.sky.endpoints.keys().copied().collect();
    assert_eq!(ids, [6]);
    let flood: Vec<Endpoint> = (100..100 + 2 * u32::try_from(MAX_ENDPOINTS).unwrap())
        .map(|id| Endpoint { id, key: key(id) })
        .collect();
    mirror.apply_sky(flood, &[], Vec::new(), &[]);
    assert_eq!(mirror.sky.endpoints.len(), MAX_ENDPOINTS);
}

#[test]
fn should_send_the_cores_with_running_and_selected_lines_only_when_they_change() {
    use procscape_protocol::Cpu;
    let cpus: Vec<Cpu> = (0..4)
        .map(|number| Cpu {
            number,
            core: number % 2,
            package: 0,
            busy: 0,
        })
        .collect();
    let mut running = record(2, None, "cc1");
    running.stats.state = b'R';
    running.stats.processor = 3;
    let mut sleeping = record(3, None, "zsh");
    sleeping.stats.processor = 1;
    let mut mirror = Mirror::default();
    mirror.adopt(Snapshot {
        seq: 1,
        captured_at_ms: 0,
        paths: Vec::new(),
        processes: vec![running, sleeping],
        relations: Vec::new(),
        ends: Vec::new(),
        storage: procscape_protocol::Storage::default(),
        files: Vec::new(),
        cpus,
        endpoints: Vec::new(),
        bridges: Vec::new(),
        firmware: procscape_protocol::Firmware::default(),
    });
    let Some(FeedEvent::Cores(cores)) = mirror.cores_changed(None) else {
        panic!("the first cores are sent");
    };
    let lines: Vec<(u32, u32)> = cores.lines.iter().map(|l| (l.id.pid, l.cpu)).collect();
    assert_eq!(lines, [(2, 3)], "only the running process draws a line");
    assert!(
        mirror.cores_changed(None).is_none(),
        "nothing changed, nothing sent"
    );

    let Some(FeedEvent::Cores(cores)) = mirror.cores_changed(Some(pid(3))) else {
        panic!("a selection adds its line");
    };
    let lines: Vec<(u32, u32)> = cores.lines.iter().map(|l| (l.id.pid, l.cpu)).collect();
    assert_eq!(lines, [(2, 3), (3, 1)]);

    let mut delta = Delta::empty(1, 0);
    delta.cpu_busy = vec![(2, 64), (9, 99)];
    assert!(mirror.apply(delta).fits);
    let Some(FeedEvent::Cores(cores)) = mirror.cores_changed(Some(pid(3))) else {
        panic!("a busy share moved");
    };
    let busy: Vec<u8> = cores.cpus.iter().map(|c| c.cpu.busy).collect();
    assert_eq!(busy, [0, 0, 64, 0], "an unknown CPU's share is ignored");
}

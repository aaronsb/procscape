//! Tests of [`super`].

use super::*;
use procscape_protocol::{Perms, ProcessInfo, ProcessStats, Region, Regions};

fn region(start: u64, len: u64, perms: u8, path: u32) -> Region {
    Region {
        start,
        end: start + len,
        perms: Perms(perms),
        offset: 0,
        dev: 0,
        inode: 0,
        path: PathId(path),
    }
}

fn record(uid: u32, euid: u32, maps: MapState) -> ProcessRecord {
    ProcessRecord {
        info: ProcessInfo {
            id: ProcessId {
                pid: 42,
                start_ticks: 7,
            },
            parent: Some(ProcessId {
                pid: 1,
                start_ticks: 1,
            }),
            name: "demo".into(),
            cmdline: vec!["/usr/bin/demo".into(), "--flag".into()],
            uid,
            euid,
        },
        stats: ProcessStats {
            state: b'S',
            threads: 3,
            rss_bytes: 5 << 20,
            minor_faults: 10,
            major_faults: 1,
        },
        maps,
    }
}

#[test]
fn should_total_each_role_and_weigh_guards_as_one_page_in_the_bar() {
    const RW: u8 = Perms::READ | Perms::WRITE;
    let paths = ["[heap]"];
    let path = |id: PathId| id.0.checked_sub(1).map_or("", |i| paths[i as usize]);
    let regions = vec![
        region(0x1000, 8 << 20, RW, 1),
        region(0x10_0000_0000, 16 << 30, 0, 0),
        region(0x20_0000_0000, 4096, 0, 0),
        region(0x30_0000_0000, 1 << 20, RW, 0),
    ];
    let users = HashMap::new();
    let d = Details::new(
        &record(0, 0, MapState::Regions(Regions(regions))),
        path,
        &users,
    );
    let Memory::Mapped(usage) = d.memory else {
        panic!("mapped: {:?}", d.memory);
    };
    let by = |role| usage.roles.iter().find(|r| r.role == role).copied();
    assert_eq!(
        by(Role::Guard),
        Some(RoleUsage {
            role: Role::Guard,
            bytes: (16 << 30) + 4096,
            regions: 2
        })
    );
    assert_eq!(by(Role::Guard).unwrap().bar_bytes(), 2 * 4096);
    assert_eq!(by(Role::Heap).map(|r| r.bytes), Some(8 << 20));
    assert_eq!(by(Role::Writable).map(|r| r.bytes), Some(1 << 20));
    assert_eq!(usage.regions, 4);
    assert_eq!(usage.bytes, (16 << 30) + 4096 + (8 << 20) + (1 << 20));
    let order: Vec<Role> = usage.roles.iter().map(|r| r.role).collect();
    assert_eq!(order, [Role::Guard, Role::Heap, Role::Writable]);
}

#[test]
fn should_name_users_and_show_an_effective_user_only_when_it_differs() {
    let users =
        parse_passwd("root:x:0:0::/root:/bin/sh\naaron:x:1000:1000::/home/aaron:/bin/zsh\n");
    let same = Details::new(&record(1000, 1000, MapState::Empty), |_| "", &users);
    assert_eq!(same.user, "aaron (1000)");
    assert_eq!(same.effective_user, None);
    assert_eq!(same.memory, Memory::None);
    assert_eq!(same.cmdline, "/usr/bin/demo --flag");
    assert_eq!(same.parent, Some(1));
    let setuid = Details::new(&record(1000, 0, MapState::Empty), |_| "", &users);
    assert_eq!(setuid.effective_user.as_deref(), Some("root (0)"));
    let unknown = Details::new(&record(4242, 4242, MapState::Empty), |_| "", &users);
    assert_eq!(unknown.user, "4242");
}

#[test]
fn should_skip_malformed_passwd_lines() {
    let users = parse_passwd(
        "good:x:5:5::/:/bin/sh\n:x:6:6::/:\nnouid:x:abc:1\nshort:x\n\nalias:x:5:5::/:\n",
    );
    assert_eq!(
        users,
        HashMap::from([(5, "good".to_owned())]),
        "the first name wins"
    );
}

#[test]
fn should_write_sizes_in_binary_units() {
    assert_eq!(binary(0), "0 B");
    assert_eq!(binary(1023), "1023 B");
    assert_eq!(binary(1024), "1.0 KiB");
    assert_eq!(binary(1536 << 10), "1.5 MiB");
    assert_eq!(binary(16 << 30), "16.0 GiB");
    assert_eq!(binary((1 << 20) - 1), "1.0 MiB", "never 1024.0 KiB");
    assert_eq!(binary((1 << 30) - 1), "1.0 GiB");
    assert_eq!(binary(u64::MAX), "16.0 EiB");
}

#[test]
fn should_count_regions_in_the_singular_and_plural() {
    assert_eq!(regions(0), "0 regions");
    assert_eq!(regions(1), "1 region");
    assert_eq!(regions(2), "2 regions");
}

#[test]
fn should_spell_out_the_state() {
    assert_eq!(state(b'S'), "S (sleeping)");
    assert_eq!(state(b'D'), "D (waiting on I/O)");
    assert_eq!(state(b'?'), "? (unknown)");
}

#[test]
fn should_tell_the_link_each_time_the_selection_changes() {
    use crate::{link::LinkStatus, select::Selection};
    use std::sync::mpsc;
    let (tx, rx) = mpsc::channel();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<Selected>()
        .insert_resource(Link {
            status: Arc::new(Mutex::new(LinkStatus::Starting)),
            details: DetailsSlot::default(),
            commands: tx,
        })
        .add_message::<SelectRequest>()
        .add_plugins(DetailsPlugin);
    app.update();
    let pid = ProcessId {
        pid: 5,
        start_ticks: 5,
    };
    let root = app.world_mut().spawn_empty().id();
    app.world_mut().resource_mut::<Selected>().0 = Some(Selection { id: pid, root });
    app.update();
    app.update();
    let sent: Vec<LinkCommand> = rx.try_iter().collect();
    assert_eq!(
        sent,
        [LinkCommand::Select(None), LinkCommand::Select(Some(pid))],
        "once at start, once per change"
    );
}

#[test]
fn should_show_only_the_selected_processs_details() {
    let d = Details::new(&record(0, 0, MapState::Empty), |_| "", &HashMap::new());
    let id = d.id;
    let reused = ProcessId {
        start_ticks: id.start_ticks + 1,
        ..id
    };
    let slot = Some(d);
    assert_eq!(shown(slot.as_ref(), id).map(|d| d.id), Some(id));
    assert!(
        shown(slot.as_ref(), reused).is_none(),
        "a recycled PID is another process"
    );
    assert!(shown(None, id).is_none());
}

#[test]
fn should_tell_the_link_when_the_selected_tower_goes() {
    use crate::{
        link::LinkStatus,
        select::SelectPlugin,
        towers::{Extent, Tower},
    };
    use bevy::gizmos::GizmoAsset;
    use bevy_egui::input::EguiWantsInput;
    use procscape_layout::{Point, Spot};
    use std::sync::mpsc;
    let (tx, rx) = mpsc::channel();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, SelectPlugin, DetailsPlugin))
        .init_resource::<Assets<GizmoAsset>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<EguiWantsInput>()
        .insert_resource(Link {
            status: Arc::new(Mutex::new(LinkStatus::Starting)),
            details: DetailsSlot::default(),
            commands: tx,
        });
    let id = ProcessId {
        pid: 9,
        start_ticks: 9,
    };
    let tower = Tower {
        id,
        at: Spot {
            at: Point { x: 0.0, y: 0.0 },
            floor: 0,
        },
        category: 0,
        width: 2.0,
        height: 8.0,
    };
    let root = app
        .world_mut()
        .spawn((
            tower,
            Extent::default(),
            Transform::default(),
            GlobalTransform::default(),
        ))
        .id();
    app.world_mut().write_message(SelectRequest::Pid(9));
    app.update();
    app.world_mut().despawn(root);
    app.update();
    app.update();
    let sent: Vec<LinkCommand> = rx.try_iter().collect();
    assert_eq!(
        sent.last(),
        Some(&LinkCommand::Select(None)),
        "the link stops reading a process whose tower is gone: {sent:?}"
    );
    assert!(sent.contains(&LinkCommand::Select(Some(id))));
}

#[test]
fn should_keep_publishing_after_a_writer_panicked() {
    let slot = DetailsSlot::default();
    let writer = slot.clone();
    let _ = std::thread::spawn(move || {
        let _held = writer.lock();
        panic!("a writer panics holding the lock");
    })
    .join();
    let d = Details::new(&record(0, 0, MapState::Empty), |_| "", &HashMap::new());
    slot.publish(Some(d.clone()));
    assert_eq!(*slot.lock(), Some(d));
}

#[test]
fn should_say_how_far_the_collector_read_a_processs_sockets() {
    use procscape_protocol::{Listening, Unpaired};
    let ends = Ends {
        listening: Listening { unix: 1, inet: 2 },
        unpaired: Unpaired {
            unix: 0,
            pipe: 3,
            inet: 1,
        },
        unplaced: 2,
        relations_left: 1,
        tables_cut: true,
        fds: FdState::Cut,
        ..Ends::default()
    };
    assert_eq!(
        classes(&ends),
        [
            (Class::Listening, 3, "1 unix · 2 inet".to_owned()),
            (Class::Unpaired, 4, "3 pipe · 1 inet".to_owned()),
            (Class::Unplaced, 2, String::new()),
        ]
    );
    assert_eq!(
        notes(&ends),
        [
            "Descriptors cut at the collector's limit: counts may be short.",
            "Peer unseen: unreadable, concealed, or in another namespace.",
            "Unplaced: its network namespace, or that namespace's tables, could not be read.",
            "Its namespace's TCP and UDP tables were cut: network counts may be short.",
            "1 relation left out by the collector's caps.",
        ]
    );
    assert_eq!(
        notes(&Ends::not_yet_read()),
        ["Descriptors not yet read: it started after the last scan."]
    );
    assert_eq!(
        notes(&Ends {
            fds: FdState::Unreadable,
            ..Ends::default()
        }),
        ["Descriptors unreadable: none of its sockets are known."]
    );
    assert_eq!(scope(PortScope::Loopback), "local");
    assert_eq!(scope(PortScope::Any), "any address");
}

#[test]
fn should_count_a_processs_buses_by_kind_and_name_the_inferred() {
    let s = Sockets::new(
        Ends::default(),
        [
            (Kind::Inet, 1, true),
            (Kind::Unix, 2, false),
            (Kind::Inet, 3, false),
        ],
    );
    assert_eq!(
        s.buses,
        [
            BusCount {
                kind: Kind::Unix,
                count: 1,
                objects: 2,
                inferred: 0
            },
            BusCount {
                kind: Kind::Inet,
                count: 2,
                objects: 4,
                inferred: 1
            },
        ]
    );
}

#[test]
fn should_total_each_mark() {
    const RW: u8 = Perms::READ | Perms::WRITE;
    let regions = vec![
        region(0x1000, 2 << 20, RW | Perms::EXEC, 0),
        region(0x10_0000_0000, 8 << 30, 0, 0),
        region(0x20_0000_0000, 1 << 20, RW, 0),
    ];
    let d = Details::new(
        &record(0, 0, MapState::Regions(Regions(regions))),
        |_| "",
        &HashMap::new(),
    );
    let Memory::Mapped(usage) = d.memory else {
        panic!("mapped");
    };
    assert_eq!(
        usage.marks,
        [
            MarkUsage {
                mark: Mark::WriteExec,
                bytes: 2 << 20,
                regions: 1
            },
            MarkUsage {
                mark: Mark::Cage,
                bytes: 8 << 30,
                regions: 1
            },
        ]
    );
}

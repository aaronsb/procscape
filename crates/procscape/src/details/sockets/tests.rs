//! Tests of [`super`].

use super::*;
use crate::sky::SkyTable;

/// The notes for a process of the user's own with these ends.
fn notes_of(ends: Ends) -> Vec<String> {
    notes(&Sockets::new(ends, []))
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
        unpaired_stale: true,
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
        notes_of(ends),
        [
            "Descriptors cut at the collector's limit: counts may be short.",
            "Peer unseen: unreadable, concealed, or in another namespace.",
            "Unpaired counts are from the last complete scan.",
            "Unplaced: its network namespace, or that namespace's tables, could not be read.",
            "Its namespace's TCP and UDP tables were cut: network counts may be short.",
            "1 relation left out by the collector's caps.",
        ]
    );
    assert_eq!(
        notes_of(Ends::not_yet_read()),
        ["Descriptors not yet read: the collector has not scanned it since it started or changed."]
    );
    // Not yet read keeps what the ends count.
    assert_eq!(
        notes_of(Ends {
            relations_left: 2,
            ..Ends::not_yet_read()
        }),
        [
            "Descriptors not yet read: the collector has not scanned it since it started or changed.",
            "2 relations left out by the collector's caps.",
        ]
    );
    assert_eq!(
        notes_of(Ends {
            fds: FdState::Unreadable,
            ..Ends::default()
        }),
        ["Descriptors unreadable: none of its sockets are known."]
    );
    assert_eq!(
        notes_of(Ends::default()),
        ["Descriptors read in the last scan."]
    );
    assert_eq!(scope(PortScope::Loopback), "local");
    assert_eq!(scope(PortScope::Any), "any address");
}

#[test]
fn should_show_a_terminal_only_what_the_last_scan_read_of_its_class() {
    use procscape_protocol::{Listening, Unpaired};
    let s = Sockets::new(
        Ends {
            listening: Listening { unix: 1, inet: 2 },
            unpaired: Unpaired {
                unix: 0,
                pipe: 3,
                inet: 1,
            },
            unpaired_stale: true,
            tables_cut: true,
            ..Ends::default()
        },
        [],
    );
    let read = "Descriptors read in the last scan.".to_owned();
    assert_eq!(
        terminal_text(&s, Class::Unpaired, 4),
        (
            vec![
                ("Sockets", "4".to_owned()),
                ("By kind", "3 pipe · 1 inet".to_owned())
            ],
            vec![
                read.clone(),
                PEER_UNSEEN.to_owned(),
                STALE.to_owned(),
                TABLES_CUT.to_owned()
            ]
        )
    );
    assert_eq!(
        terminal_text(&s, Class::Listening, 3).0,
        [
            ("Sockets", "3".to_owned()),
            ("By kind", "1 unix · 2 inet".to_owned())
        ]
    );
    // Drawn at its held count of 2 after the class emptied: no count is claimed.
    assert_eq!(
        terminal_text(&s, Class::Unplaced, 2),
        (
            vec![],
            vec![
                read,
                "None in the last scan: its end-piece holds its last count, 2, for up to 5 s."
                    .to_owned()
            ]
        )
    );
}

#[test]
fn should_say_none_were_in_the_last_scan_only_where_it_read_the_descriptors() {
    let held = |s: Sockets| terminal_text(&s, Class::Unpaired, 3).1;
    let ends = |fds: FdState| Ends {
        fds,
        ..Ends::default()
    };
    assert_eq!(
        held(Sockets::new(ends(FdState::Read), [])),
        [
            "Descriptors read in the last scan.",
            "None in the last scan: its end-piece holds its last count, 3, for up to 5 s."
        ]
    );
    assert_eq!(
        held(Sockets::new(ends(FdState::Cut), [])),
        [
            "Descriptors cut at the collector's limit: counts may be short.",
            "None found in the last scan, which stopped at the collector's limit: its end-piece holds its last count, 3, for up to 5 s."
        ]
    );
    assert_eq!(
        held(Sockets::new(ends(FdState::NotYetRead), [])),
        [
            "Descriptors not yet read: the collector has not scanned it since it started or changed.",
            "Its end-piece holds its last count, 3, for up to 5 s."
        ]
    );
    assert_eq!(
        held(Sockets::new(ends(FdState::Unreadable), [])),
        [
            "Descriptors unreadable: none of its sockets are known.",
            "Its end-piece holds its last count, 3, for up to 5 s."
        ]
    );
    // Under --conceal the collector sends no ends, so their state reads as the default.
    assert_eq!(
        held(Sockets {
            concealed: true,
            ..Sockets::new(ends(FdState::Read), [])
        }),
        [
            "Another user's process: its sockets are not read under --conceal.",
            "Its end-piece holds its last count, 3, for up to 5 s."
        ]
    );
    assert_eq!(
        held(Sockets {
            unreported: true,
            ..Sockets::new(ends(FdState::Read), [])
        }),
        [
            "No sockets reported. Under --conceal that means either nothing to report, or a process that isn't wholly yours (another user, a sandbox, setgid or capabilities) whose sockets were not read.",
            "Its end-piece holds its last count, 3, for up to 5 s."
        ]
    );
}

#[test]
fn should_say_another_users_process_is_not_read_under_conceal() {
    let concealed = Sockets {
        concealed: true,
        ..Sockets::default()
    };
    assert_eq!(
        notes(&concealed),
        ["Another user's process: its sockets are not read under --conceal."],
        "not that its descriptors were read"
    );
}

#[test]
fn should_not_claim_descriptors_were_read_when_conceal_sent_no_ends() {
    let unreported = Sockets {
        unreported: true,
        ..Sockets::default()
    };
    assert_eq!(
        notes(&unreported),
        [
            "No sockets reported. Under --conceal that means either nothing to report, or a process that isn't wholly yours (another user, a sandbox, setgid or capabilities) whose sockets were not read."
        ]
    );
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
fn should_give_a_beam_its_off_host_count_and_say_when_no_endpoints_were_sent() {
    let ends = Ends {
        off_host: 12,
        tables_cut: true,
        ..Ends::default()
    };
    let none = SkyTable::default();
    assert_eq!(
        beam_text(&Sockets::new(ends, []), 12, &none),
        (
            vec![("Connections", "12".to_owned())],
            vec![],
            vec![
                "Descriptors read in the last scan.".to_owned(),
                ENDPOINTS.to_owned(),
                TABLES_CUT.to_owned()
            ]
        )
    );
    // Drawn at its held count of 37 after the count fell to none: no count is claimed.
    assert_eq!(
        beam_text(&Sockets::new(Ends::default(), []), 37, &none),
        (
            vec![],
            vec![],
            vec![
                "Descriptors read in the last scan.".to_owned(),
                "None in the last scan: its beam holds its last count, 37, for up to 5 s."
                    .to_owned(),
            ]
        )
    );
}

#[test]
fn should_list_a_beams_endpoints_with_their_connections_and_its_bridges() {
    use std::net::{IpAddr, Ipv4Addr};

    use procscape_protocol::{
        Bridge, BridgedCount, Endpoint, EndpointCount, EndpointKey, Role, Transport,
    };
    let key = EndpointKey {
        role: Role::Service,
        transport: Transport::Tcp,
        addr: IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7)),
        port: 443,
    };
    let sky = SkyTable::new(
        vec![Endpoint { id: 5, key }],
        vec![Bridge {
            index: 4,
            name: "docker0".into(),
            subnets: Vec::new(),
            up: true,
        }],
    );
    let ends = Ends {
        off_host: 9,
        endpoints: vec![EndpointCount { id: 5, count: 6 }],
        endpoints_left: 2,
        bridged: vec![BridgedCount {
            bridge: 4,
            count: 3,
        }],
        ..Ends::default()
    };
    let (rows, list, notes) = beam_text(&Sockets::new(ends, []), 9, &sky);
    assert_eq!(
        rows,
        [
            ("Connections", "9".to_owned()),
            ("Endpoints", "3".to_owned())
        ]
    );
    assert_eq!(
        list,
        [
            "tcp 203.0.113.7:443 ×6",
            "+2 more",
            "docker0 ×3 (a network on this host)"
        ]
    );
    assert!(!notes.contains(&ENDPOINTS.to_owned()));
}

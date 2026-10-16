//! Tests of [`super`].

use super::*;
use crate::inspector::{Subject, inspected_bus};

fn pid(pid: u32) -> ProcessId {
    ProcessId {
        pid,
        start_ticks: 1,
    }
}

/// A bus of `kind` from `a` to `b` along x from 0 to 10 on the floor, its first half
/// carrying `shared` buses.
fn line(a: u32, b: u32, kind: Kind, shared: u32) -> BusLine {
    let at = |x: f32| Vec3::new(x, 0.15, 0.0);
    BusLine {
        key: BusKey {
            a: pid(a),
            b: pid(b),
            kind,
        },
        strand: 0,
        candidate: false,
        group: (kind, 4),
        corners: vec![at(0.0), at(5.0), at(10.0)],
        counts: vec![shared, 1],
        radii: Vec::new(),
        drawn: vec![at(0.0), at(5.0), at(10.0)],
        half_widths: vec![0.3, 0.3, 0.15],
    }
}

fn names(id: ProcessId) -> Option<String> {
    match id.pid {
        1 => Some("bash".into()),
        2 => Some("cat".into()),
        3 => Some("less".into()),
        4 => Some("dbus-broker".into()),
        _ => None,
    }
}

/// A section as its kind, matched and total counts, and its hubs' names and counts.
type Summary = (Kind, usize, usize, Vec<(String, usize, usize)>);

fn end(name: &str, pid: u32) -> End {
    End {
        name: name.into(),
        pid,
    }
}

#[test]
fn should_anchor_a_bus_at_the_point_it_was_clicked_and_keep_off_its_band_there() {
    let bus = line(1, 2, Kind::Pipe, 1);
    let shown = inspected_bus(&bus, Vec3::new(4.0, 3.0, 0.4));
    assert_eq!(shown.subject, Subject::Bus(bus.key));
    assert!(
        shown.anchor.abs_diff_eq(Vec3::new(4.0, 0.15, 0.0), 1e-5),
        "{}",
        shown.anchor
    );
    assert_eq!(shown.category, Some(4), "the bus's own colour");
    let (lo, hi) = shown.bounds;
    assert!(lo.abs_diff_eq(Vec3::new(3.7, -0.15, -0.3), 1e-5), "{lo}");
    assert!(hi.abs_diff_eq(Vec3::new(4.3, 0.45, 0.3), 1e-5), "{hi}");
}

#[test]
fn should_show_a_single_bus_directly_writer_then_reader() {
    let lines = [line(2, 1, Kind::Pipe, 1)];
    let panel = panel(&lines, 0, Vec3::new(7.0, 0.15, 0.0), false, names);
    assert_eq!(
        panel.detail,
        Some(Detail {
            kind: Kind::Pipe,
            ends: [end("cat", 2), end("bash", 1)],
            candidate: false,
        })
    );
    assert_eq!(panel.carried, None, "a single bus carries no list");
    assert_eq!(title(&panel), "pipe · 2 to 1");
    let socket = [BusLine {
        candidate: true,
        ..line(1, 9, Kind::Inet, 1)
    }];
    let panel = super::panel(&socket, 0, Vec3::new(7.0, 0.15, 0.0), false, names);
    assert_eq!(title(&panel), "network socket · 1 ↔ 9");
    assert!(panel.detail.unwrap().candidate, "inferred");
}

/// Three pipes and a unix socket.
fn trunk() -> [BusLine; 4] {
    [
        line(1, 2, Kind::Pipe, 4),
        line(1, 3, Kind::Pipe, 4),
        line(3, 2, Kind::Pipe, 4),
        line(4, 1, Kind::Unix, 4),
    ]
}

#[test]
fn should_list_every_bus_a_clicked_stretch_carries_until_one_is_chosen() {
    let lines = [
        line(1, 2, Kind::Pipe, 3),
        line(1, 3, Kind::Pipe, 3),
        line(3, 2, Kind::Pipe, 3),
    ];
    let clicked = panel(&lines, 1, Vec3::new(2.0, 0.15, 0.0), false, names);
    assert_eq!(clicked.detail, None, "no bus chosen yet");
    assert_eq!(title(&clicked), "3 buses");
    let (count, entries) = clicked.carried.expect("a shared stretch");
    assert_eq!(count, 3);
    // Each end holds two of the three, so each bus is gathered under its lower pid.
    let listed: Vec<(&str, &str, bool)> = entries
        .iter()
        .map(|e| (e.hub.name.as_str(), e.label.as_str(), e.chosen))
        .collect();
    assert_eq!(
        listed,
        [
            ("bash", "to cat · 2", false),
            ("bash", "to less · 3", false),
            ("cat", "from less · 3", false),
        ]
    );
    assert_eq!(entries[2].text, "pipe less · 3 to cat · 2");
    let chosen = panel(&lines, 1, Vec3::new(2.0, 0.15, 0.0), true, names);
    assert_eq!(title(&chosen), "pipe · 1 to 3");
    let (_, entries) = chosen.carried.expect("still on the shared stretch");
    assert_eq!(
        entries.iter().map(|e| e.chosen).collect::<Vec<_>>(),
        [false, true, false]
    );
    let past = panel(&lines, 1, Vec3::new(8.0, 0.15, 0.0), false, names);
    assert!(
        past.carried.is_none() && past.detail.is_some(),
        "past where it parts"
    );
}

#[test]
fn should_group_by_kind_then_by_the_end_they_share_and_narrow_to_the_filter() {
    let lines = trunk();
    let keys: Vec<BusKey> = lines.iter().map(|l| l.key).collect();
    let entries = entries(&keys, None, &names);
    let summary = |filter: &str| -> Vec<Summary> {
        sections(&entries, filter)
            .into_iter()
            .map(|s| {
                let groups = s
                    .groups
                    .iter()
                    .map(|g| (g.hub.name.clone(), g.entries.len(), g.total))
                    .collect();
                (s.kind, s.matched, s.total, groups)
            })
            .collect()
    };
    // bash holds three of the four; cat and less two each, and cat's lower pid wins the tie.
    assert_eq!(
        summary(""),
        [
            (Kind::Unix, 1, 1, vec![("bash".into(), 1, 1)]),
            (
                Kind::Pipe,
                3,
                3,
                vec![("bash".into(), 2, 2), ("cat".into(), 1, 1)]
            ),
        ],
        "in tray order, unix sockets first"
    );
    assert_eq!(
        summary("LESS"),
        [(
            Kind::Pipe,
            2,
            3,
            vec![("bash".into(), 1, 2), ("cat".into(), 1, 1)]
        )],
        "matched against names, ignoring case; sections with none left out"
    );
    assert_eq!(
        summary(" unix "),
        [(Kind::Unix, 1, 1, vec![("bash".into(), 1, 1)])],
        "and against the kind"
    );
    assert_eq!(summary("· 3"), summary("less"), "and against pids");
    assert!(summary("zsh").is_empty());
}

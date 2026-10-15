//! Tests of [`super`].

use super::{
    class::{Shape, listening_label, named, scale},
    linger::Lingering,
    *,
};
use crate::{
    routes::Kind,
    towers::{
        FeedEvent,
        tests::{Frames, spot, tower_of},
    },
};
use procscape_protocol::{Listening, Port, Unpaired};
use procscape_protocol::{PortProto, PortScope};

fn id(pid: u32) -> ProcessId {
    ProcessId {
        pid,
        start_ticks: u64::from(pid),
    }
}

fn port(proto: PortProto, port: u16, scope: PortScope) -> Port {
    Port { proto, port, scope }
}

/// Ends with sockets in every local class and some off the host.
fn busy() -> Ends {
    Ends {
        listening: Listening { unix: 2, inet: 5 },
        off_host: 9,
        unpaired: Unpaired {
            unix: 1,
            pipe: 0,
            inet: 3,
        },
        unplaced: 4,
        ports: vec![
            port(PortProto::Tcp, 22, PortScope::Any),
            port(PortProto::Tcp, 631, PortScope::Loopback),
            port(PortProto::Tcp6, 22, PortScope::Any),
            port(PortProto::Udp, 5353, PortScope::Any),
            port(PortProto::Udp, 45_811, PortScope::Any),
        ],
        ports_left: 2,
        ..Ends::default()
    }
}

#[test]
fn should_shape_each_class_by_what_it_means() {
    assert_eq!(Class::Listening.shape(), Shape::Ball);
    assert_eq!(Class::Unpaired.shape(), Shape::DashedBox);
    assert_eq!(Class::Unplaced.shape(), Shape::Cloud);
    assert_eq!(Shape::Ball.size(), Vec3::new(0.8, 0.8, 0.8));
    assert_eq!(Shape::DashedBox.size(), Vec3::new(0.8, 1.2, 0.8));
    assert_eq!(Shape::Cloud.size(), Vec3::new(1.2, 0.7, 0.8));
}

#[test]
fn should_give_one_terminal_per_class_with_a_stub_per_kind_in_row_order() {
    let t = terminals(&busy());
    let got: Vec<(Class, u32, Vec<Option<Kind>>)> = t
        .iter()
        .map(|t| (t.class, t.count, t.stubs.clone()))
        .collect();
    assert_eq!(
        got,
        [
            (
                Class::Listening,
                7,
                vec![Some(Kind::Unix), Some(Kind::Inet)]
            ),
            (Class::Unpaired, 4, vec![Some(Kind::Unix), Some(Kind::Inet)]),
            (Class::Unplaced, 4, vec![None]),
        ],
        "off-host sockets make no local terminal"
    );
    assert_eq!(t[1].label, "unseen ×4");
    assert_eq!(t[2].label, "unplaced ×4");
    assert!(terminals(&Ends::default()).is_empty());
    assert!(terminals(&Ends::not_yet_read()).is_empty());
}

#[test]
fn should_name_three_ports_and_never_an_ephemeral_udp_one() {
    // The fifth port is a UDP client's and joins the two left out in "+N".
    assert_eq!(
        listening_label(&busy()),
        "tcp/22 tcp/631 local tcp6/22 +4 unix ×2"
    );
    let resolver = Ends {
        listening: Listening { unix: 0, inet: 2 },
        ports: vec![
            port(PortProto::Udp, 32_768, PortScope::Any),
            port(PortProto::Udp6, 60_999, PortScope::Specific),
        ],
        ..Ends::default()
    };
    assert_eq!(listening_label(&resolver), "+2");
    let tcp_high = Ends {
        listening: Listening { unix: 0, inet: 1 },
        ports: vec![port(PortProto::Tcp, 45_000, PortScope::Loopback)],
        ..Ends::default()
    };
    assert_eq!(
        listening_label(&tcp_high),
        "tcp/45000 local",
        "only UDP is a client's"
    );
    assert!(named(PortProto::Udp, 32_767));
    assert!(named(PortProto::Udp6, 61_000));
    assert!(!named(PortProto::Udp, 40_000));
}

#[test]
fn should_step_the_scale_with_each_doubling_up_to_twice() {
    let steps: Vec<f32> = [1, 2, 3, 4, 7, 8, 15, 16, 1000, 0]
        .into_iter()
        .map(scale)
        .collect();
    assert_eq!(
        steps,
        [1.0, 1.25, 1.25, 1.5, 1.5, 1.75, 1.75, 2.0, 2.0, 1.0]
    );
}

#[test]
fn should_hold_an_emptied_class_for_five_seconds_then_drop_it() {
    let mut lingering = Lingering::default();
    let mut ends = HashMap::from([(id(7), busy())]);
    assert!(lingering.update(&ends, 0.0));
    assert_eq!(lingering.shown().count(), 3);
    // The unplaced sockets go, and the listening count moves.
    let mut next = busy();
    next.unplaced = 0;
    next.listening.inet = 6;
    ends.insert(id(7), next);
    assert!(lingering.update(&ends, 1.0), "the listening count moved");
    assert!(!lingering.expire(5.9), "still within its 5 s");
    let held: Vec<(Class, u32)> = lingering.shown().map(|(_, t)| (t.class, t.count)).collect();
    assert_eq!(
        held,
        [
            (Class::Listening, 8),
            (Class::Unpaired, 4),
            (Class::Unplaced, 4)
        ],
        "an emptied class keeps its last count"
    );
    // Back within the linger: it stays, and its clock stops.
    ends.insert(id(7), busy());
    lingering.update(&ends, 3.0);
    assert!(!lingering.expire(9.0));
    assert_eq!(lingering.shown().count(), 3);
    // Gone for good.
    ends.clear();
    assert!(!lingering.update(&ends, 10.0), "nothing drawn changes yet");
    assert!(!lingering.expire(14.9));
    assert!(lingering.expire(15.0));
    assert_eq!(lingering.shown().count(), 0);
}

#[test]
fn should_drop_a_gone_processs_terminals_at_once() {
    let mut lingering = Lingering::default();
    lingering.update(&HashMap::from([(id(1), busy()), (id(2), busy())]), 0.0);
    assert!(lingering.retain_processes(|p| p == id(2)));
    let ids: HashSet<ProcessId> = lingering.shown().map(|(p, _)| p).collect();
    assert_eq!(ids, HashSet::from([id(2)]));
}

#[test]
fn should_count_off_host_connections_for_the_legend() {
    let mut quiet = busy();
    quiet.off_host = 0;
    let ends = HashMap::from([(id(1), busy()), (id(2), busy()), (id(3), quiet)]);
    assert_eq!(OffHost::of(&ends), OffHost { connections: 18 });
}

/// Each drawn terminal label's anchor, in the order the labels are kept.
fn anchors(frames: &Frames) -> Vec<Vec3> {
    frames
        .app
        .world()
        .resource::<TerminalLabels>()
        .0
        .iter()
        .map(|l| l.anchor)
        .collect()
}

#[test]
fn should_move_a_towers_terminals_with_it() {
    let mut frames = Frames::scene();
    frames.run(vec![
        FeedEvent::Upsert(vec![tower_of(id(1), 2, spot(0.0))]),
        FeedEvent::Ends(vec![(id(1), busy())]),
    ]);
    let before = anchors(&frames);
    assert_eq!(before.len(), 3, "one label per class");
    frames.run(vec![FeedEvent::Upsert(vec![tower_of(
        id(1),
        2,
        spot(20.0),
    )])]);
    let moved: Vec<Vec3> = before.iter().map(|a| *a + Vec3::X * 20.0).collect();
    let after = anchors(&frames);
    assert_eq!(after.len(), 3);
    for (a, b) in after.iter().zip(&moved) {
        assert!(a.distance(*b) < 1e-4, "{after:?} should be {moved:?}");
    }
}

#[test]
fn should_draw_ends_that_arrive_before_their_tower_once_it_stands() {
    let mut frames = Frames::scene();
    frames.run(vec![FeedEvent::Ends(vec![(id(1), busy())])]);
    frames.run(Vec::new());
    assert!(anchors(&frames).is_empty(), "no tower to stand in front of");
    frames.run(vec![FeedEvent::Upsert(vec![tower_of(id(1), 2, spot(0.0))])]);
    assert_eq!(anchors(&frames).len(), 3);
}

#[test]
fn should_take_an_exited_processs_terminals_with_its_tower() {
    let mut frames = Frames::scene();
    frames.run(vec![
        FeedEvent::Upsert(vec![tower_of(id(1), 2, spot(0.0))]),
        FeedEvent::Ends(vec![(id(1), busy())]),
    ]);
    frames.run(vec![FeedEvent::Remove(vec![id(1)])]);
    assert!(anchors(&frames).is_empty(), "at once, without lingering");
}

#[test]
fn should_place_again_only_the_rows_of_towers_holding_terminals() {
    let rows = |frames: &Frames| frames.app.world().resource::<TerminalStats>().rows;
    let mut frames = Frames::scene();
    frames.run(vec![
        FeedEvent::Upsert(vec![
            tower_of(id(1), 2, spot(0.0)),
            tower_of(id(2), 2, spot(14.4)),
        ]),
        FeedEvent::Ends(vec![(id(1), busy())]),
    ]);
    let before = rows(&frames);
    assert_eq!(before, 1, "one row placed");
    frames.run(vec![FeedEvent::Upsert(vec![tower_of(
        id(2),
        2,
        spot(30.0),
    )])]);
    assert_eq!(rows(&frames), before, "no terminals stand in front of it");
    frames.run(vec![FeedEvent::Upsert(vec![tower_of(
        id(1),
        2,
        spot(-10.0),
    )])]);
    assert_eq!(rows(&frames), before + 1);
}

//! Tests of [`super`].

use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use procscape_layout::Horizon;
use procscape_protocol::{Ends, Listening};

use super::{shape::riser_spot, *};
use crate::{
    strata::HeldHorizon,
    towers::{
        FeedEvent,
        tests::{Frames, pid, spot, tower_of},
    },
};

/// Ends with `n` sockets off the host.
fn off(n: u32) -> Ends {
    Ends {
        off_host: n,
        ..Ends::default()
    }
}

/// The scene with the beams, the horizon held at the ground floor, and a clock that moves a
/// quarter second each frame, the most virtual time moves in one.
fn frames() -> Frames {
    let mut frames = Frames::scene();
    frames
        .app
        .add_plugins(BeamPlugin)
        .insert_resource(HeldHorizon(Horizon::laid_out(0)))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            250,
        )));
    frames
}

fn drawn(frames: &Frames) -> Vec<DrawnBeam> {
    frames.app.world().resource::<DrawnBeams>().0.clone()
}

#[test]
fn should_hold_an_emptied_count_for_five_seconds_then_drop_it() {
    let mut rising = Rising::default();
    let mut ends = HashMap::from([(pid(1), off(3)), (pid(2), Ends::default())]);
    assert!(rising.update(&ends, 0.0));
    assert_eq!(
        rising.shown().collect::<Vec<_>>(),
        [(pid(1), 3)],
        "none at 0"
    );
    ends.insert(pid(1), off(12));
    assert!(rising.update(&ends, 1.0), "the count moved");
    ends.insert(pid(1), off(0));
    assert!(!rising.update(&ends, 2.0), "it holds its last count");
    assert!(!rising.expire(6.9));
    assert_eq!(rising.shown().collect::<Vec<_>>(), [(pid(1), 12)]);
    // Back within the hold: it stays, and its clock stops.
    ends.insert(pid(1), off(12));
    rising.update(&ends, 3.0);
    assert!(!rising.expire(9.0));
    // Gone for good.
    ends.clear();
    rising.update(&ends, 10.0);
    assert!(!rising.expire(14.9));
    assert!(rising.expire(15.0));
    assert_eq!(rising.shown().count(), 0);
}

#[test]
fn should_drop_a_gone_processs_beam_at_once() {
    let mut rising = Rising::default();
    rising.update(&HashMap::from([(pid(1), off(3)), (pid(2), off(4))]), 0.0);
    assert!(rising.retain_processes(|p| p == pid(2)));
    assert_eq!(rising.shown().collect::<Vec<_>>(), [(pid(2), 4)]);
}

#[test]
fn should_raise_a_beam_from_a_tower_with_off_host_connections_to_the_horizon() {
    let mut frames = frames();
    frames.run(vec![
        FeedEvent::Upsert(vec![
            tower_of(pid(1), 2, spot(0.0)),
            tower_of(pid(2), 2, spot(20.0)),
        ]),
        FeedEvent::Ends(vec![(pid(1), off(3)), (pid(2), off(0))]),
    ]);
    let beams = drawn(&frames);
    assert_eq!(
        beams.len(),
        1,
        "none for a process with no connections off the host"
    );
    let beam = &beams[0];
    assert_eq!(
        (beam.id, beam.count, beam.text.as_str()),
        (pid(1), 3, "off host ×3")
    );
    // Up at its spot to the horizon, flush with its collar's top.
    let spot = riser_spot(Vec2::ZERO, 0);
    assert!(
        beam.top().distance(Vec3::new(spot.x, 54.15, spot.y)) < 1e-4,
        "{beam:?}"
    );
    assert!(
        (beam.width_px - 1.875).abs() < 1e-4,
        "two sockets or three: a step up"
    );
    // Leaving the +z face at mid-height, the face's middle with no terminals before it.
    assert!((beam.line[0].x).abs() < 1e-4 && beam.line[0].z > 0.0);
    // Four collar bars, and its line in the gizmo of its width step, the only one shown.
    let world = frames.app.world_mut();
    assert_eq!(world.query::<&BeamPart>().iter(world).count(), 4);
    let shown: Vec<usize> = world
        .query_filtered::<&BeamLines, With<bevy::gizmos::retained::Gizmo>>()
        .iter(world)
        .map(|l| l.0)
        .collect();
    assert_eq!(shown, [1]);
}

#[test]
fn should_leave_the_slot_past_the_terminal_row() {
    let mut frames = frames();
    let busy = Ends {
        listening: Listening { unix: 2, inet: 0 },
        off_host: 1,
        ..Ends::default()
    };
    frames.run(vec![
        FeedEvent::Upsert(vec![tower_of(pid(1), 2, spot(0.0))]),
        FeedEvent::Ends(vec![(pid(1), busy)]),
    ]);
    let end = frames
        .app
        .world()
        .resource::<crate::terminals::DrawnTerminals>()
        .0[0]
        .bounds()
        .1
        .x;
    let beam = &drawn(&frames)[0];
    assert!((beam.line[0].x - (end + 0.3)).abs() < 1e-4, "{beam:?}");
}

/// Whether the boxes `a` and `b`, each by its lowest and highest corners, overlap.
fn meet((alo, ahi): (Vec3, Vec3), (blo, bhi): (Vec3, Vec3)) -> bool {
    alo.cmplt(bhi).all() && blo.cmplt(ahi).all()
}

#[test]
fn should_carry_the_stub_clear_of_the_terminal_row_in_front_of_a_wide_short_tower() {
    // A tower as wide as a card grows (MAX_WIDTH) and short, as one huge mapping makes it,
    // with a large unpaired box in front.
    let mut wide = tower_of(pid(1), 2, spot(0.0));
    for slot in &mut wide.stack.slots {
        slot.width = 3.0;
    }
    let ends = Ends {
        unpaired: procscape_protocol::Unpaired {
            unix: 16,
            pipe: 0,
            inet: 0,
        },
        off_host: 16,
        ..Ends::default()
    };
    let mut frames = frames();
    frames.run(vec![
        FeedEvent::Upsert(vec![wide]),
        FeedEvent::Ends(vec![(pid(1), ends)]),
    ]);
    let terminals = frames
        .app
        .world()
        .resource::<crate::terminals::DrawnTerminals>()
        .0
        .clone();
    assert_eq!(terminals.len(), 1);
    let beam = &drawn(&frames)[0];
    // It leaves the face at mid-height, below the tower's top, and climbs in its slot.
    let (mid, face, top) = stand_of(&mut frames);
    assert!(
        (beam.line[0].y - mid).abs() < 1e-4 && (beam.line[0].z - face).abs() < 1e-4,
        "{beam:?}"
    );
    assert!(beam.line[0].y < top);
    assert_eq!(beam.line.len(), 6, "a climb in the slot: {beam:?}");
    // In front of a tower this wide a large end-piece reaches past the spot's depth, so the
    // run along x passes over it: no leg meets an end-piece.
    for leg in beam.line.windows(2) {
        let swept = (leg[0].min(leg[1]), leg[0].max(leg[1]) + Vec3::splat(1e-3));
        for t in &terminals {
            assert!(!meet(swept, t.bounds()), "{leg:?} meets {:?}", t.bounds());
        }
    }
}

/// The only tower's mid-height, +z face and selection box top, in the world.
fn stand_of(frames: &mut Frames) -> (f32, f32, f32) {
    let world = frames.app.world_mut();
    let tower = world
        .query::<&crate::towers::Tower>()
        .single(world)
        .unwrap();
    let top = tower.height + crate::buses::BOX_MARGIN;
    let face = tower.at.at.y + tower.width * 0.5 + crate::buses::BOX_MARGIN;
    (top * 0.5, face, top)
}

#[test]
fn should_keep_a_narrow_short_towers_stub_on_its_face_at_mid_height() {
    // One card, about 0.8 tall with its box, and a peer box 1.2 tall in front: its run along
    // x lies beyond the row, so nothing raises it.
    let ends = Ends {
        unpaired: procscape_protocol::Unpaired {
            unix: 1,
            pipe: 0,
            inet: 0,
        },
        off_host: 1,
        ..Ends::default()
    };
    let mut frames = frames();
    frames.run(vec![
        FeedEvent::Upsert(vec![tower_of(pid(1), 1, spot(0.0))]),
        FeedEvent::Ends(vec![(pid(1), ends)]),
    ]);
    let beam = &drawn(&frames)[0];
    let (mid, face, top) = stand_of(&mut frames);
    assert!(beam.line[0].y < top, "{beam:?}");
    assert!((beam.line[0].z - face).abs() < 1e-4, "{beam:?}");
    assert_eq!(beam.line.len(), 4, "no climb: {beam:?}");
    for p in &beam.line[..beam.line.len() - 1] {
        assert!((p.y - mid).abs() < 1e-4, "{beam:?}");
    }
}

#[test]
fn should_thicken_the_line_as_its_count_doubles_and_drop_it_once_its_count_holds_at_none() {
    let mut frames = frames();
    frames.run(vec![
        FeedEvent::Upsert(vec![tower_of(pid(1), 2, spot(0.0))]),
        FeedEvent::Ends(vec![(pid(1), off(1))]),
    ]);
    assert!((drawn(&frames)[0].width_px - 1.5).abs() < 1e-4);
    frames.run(vec![FeedEvent::Ends(vec![(pid(1), off(37))])]);
    let beam = &drawn(&frames)[0];
    assert_eq!(beam.count, 37);
    assert!((beam.width_px - 3.0).abs() < 1e-4, "at most 3 px");
    // At none it holds its last count for 5 s, then goes.
    frames.run(vec![FeedEvent::Ends(vec![(pid(1), off(0))])]);
    for _ in 0..19 {
        frames.run(Vec::new());
        assert_eq!(drawn(&frames)[0].count, 37, "held");
    }
    frames.run(Vec::new());
    assert!(drawn(&frames).is_empty(), "gone after its hold");
    let world = frames.app.world_mut();
    assert_eq!(world.query::<&BeamPart>().iter(world).count(), 0);
}

#[test]
fn should_take_an_exited_processs_beam_with_its_tower() {
    let mut frames = frames();
    frames.run(vec![
        FeedEvent::Upsert(vec![tower_of(pid(1), 2, spot(0.0))]),
        FeedEvent::Ends(vec![(pid(1), off(5))]),
    ]);
    frames.run(vec![FeedEvent::Remove(vec![pid(1)])]);
    assert!(drawn(&frames).is_empty(), "at once, without holding");
    assert_eq!(
        frames.app.world().resource::<Rising>().shown().count(),
        0,
        "dropped from the beams to draw, not merely left without a tower"
    );
}

/// Every entity drawing beams or collars.
fn parts(frames: &mut Frames) -> Vec<Entity> {
    let world = frames.app.world_mut();
    let mut parts: Vec<Entity> = world
        .query_filtered::<Entity, With<BeamPart>>()
        .iter(world)
        .collect();
    parts.sort();
    parts
}

#[test]
fn should_relabel_without_rebuilding_when_a_count_moves_within_a_power_of_two() {
    let mut frames = frames();
    frames.run(vec![
        FeedEvent::Upsert(vec![tower_of(pid(1), 2, spot(0.0))]),
        FeedEvent::Ends(vec![(pid(1), off(37))]),
    ]);
    let before = parts(&mut frames);
    frames.run(vec![FeedEvent::Ends(vec![(pid(1), off(38))])]);
    assert_eq!(drawn(&frames)[0].text, "off host ×38", "the label follows");
    assert_eq!(parts(&mut frames), before, "the line and collar stay");
    // A doubling widens it, which rebuilds.
    frames.run(vec![FeedEvent::Ends(vec![(pid(1), off(8))])]);
    assert_ne!(parts(&mut frames), before);
}

#[test]
fn should_draw_ends_that_arrive_before_their_tower_once_it_stands_and_follow_it() {
    let mut frames = frames();
    frames.run(vec![FeedEvent::Ends(vec![(pid(1), off(2))])]);
    assert!(drawn(&frames).is_empty(), "no tower to rise beside");
    frames.run(vec![FeedEvent::Upsert(vec![tower_of(
        pid(1),
        2,
        spot(0.0),
    )])]);
    let before = drawn(&frames)[0].top();
    frames.run(vec![FeedEvent::Upsert(vec![tower_of(
        pid(1),
        2,
        spot(20.0),
    )])]);
    assert!(drawn(&frames)[0].top().distance(before + Vec3::X * 20.0) < 1e-4);
}

#[test]
fn should_follow_the_held_horizon() {
    let mut frames = frames();
    frames.run(vec![
        FeedEvent::Upsert(vec![tower_of(pid(1), 2, spot(0.0))]),
        FeedEvent::Ends(vec![(pid(1), off(2))]),
    ]);
    frames
        .app
        .insert_resource(HeldHorizon(Horizon::laid_out(1)));
    frames.run(Vec::new());
    assert!((drawn(&frames)[0].top().y - 72.15).abs() < 1e-4);
}

#[test]
fn should_fan_from_the_collar_to_each_endpoint_reached_meeting_it_from_below() {
    use procscape_protocol::{Endpoint, EndpointCount, EndpointKey, Role, Transport};
    let mut frames = frames();
    frames
        .app
        .init_asset::<StandardMaterial>()
        .add_plugins(crate::sky::SkyPlugin);
    let endpoint = |id: u32, port| Endpoint {
        id,
        key: EndpointKey {
            role: Role::Service,
            transport: Transport::Tcp,
            addr: std::net::IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 7)),
            port,
        },
    };
    let ends = Ends {
        off_host: 3,
        endpoints: vec![
            EndpointCount { id: 1, count: 2 },
            EndpointCount { id: 2, count: 1 },
        ],
        ..Ends::default()
    };
    frames.run(vec![
        FeedEvent::Upsert(vec![tower_of(pid(1), 2, spot(0.0))]),
        FeedEvent::Sky(crate::sky::SkyTable::new(
            vec![endpoint(1, 443), endpoint(2, 22)],
            Vec::new(),
        )),
        FeedEvent::Ends(vec![(pid(1), ends)]),
    ]);
    frames.run(Vec::new());
    let beam = &drawn(&frames)[0];
    assert_eq!(
        beam.fans.iter().map(|f| f.endpoint).collect::<Vec<_>>(),
        [1, 2]
    );
    let sky = frames
        .app
        .world()
        .resource::<crate::sky::DrawnSky>()
        .clone();
    for fan in &beam.fans {
        let end = sky.endpoint(fan.endpoint).unwrap().vertex;
        assert!(fan.curve[0].distance(beam.top()) < 1e-4, "from the collar");
        assert!(
            fan.curve.last().unwrap().distance(end) < 1e-3,
            "to its vertex"
        );
        // Leaving straight up: its first step covers less ground than a straight line's.
        let flat = |v: Vec3| Vec2::new(v.x, v.z).length();
        let first = flat(fan.curve[1] - fan.curve[0]);
        assert!(
            first < flat(end - fan.curve[0]) / 16.0,
            "leaving straight up"
        );
    }
    // Selected, its line and fan turn the selection colour, 1 px wider, in their own sets.
    frames
        .app
        .insert_resource(crate::select::Selected(Some(crate::select::Selection {
            id: pid(1),
            root: Entity::PLACEHOLDER,
            focus: crate::select::Focus::Beam,
        })));
    frames.run(Vec::new());
    let world = frames.app.world_mut();
    let mut shown: Vec<(usize, f32)> = world
        .query::<(&BeamLines, &bevy::gizmos::retained::Gizmo)>()
        .iter(world)
        .map(|(l, g)| (l.0, g.line_config.width))
        .collect();
    shown.sort_by_key(|s| s.0);
    let chosen: Vec<(usize, f32)> = shown.into_iter().filter(|s| s.0 >= 6).collect();
    assert_eq!(chosen.len(), 2, "{chosen:?}");
    assert!((chosen[0].1 - (beam.width_px + 1.0)).abs() < 1e-4);
    assert!((chosen[1].1 - 2.5).abs() < 1e-4);
}

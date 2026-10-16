//! Tests of [`super`].

use std::collections::HashMap;

use procscape_layout::Placement;

use super::*;
use crate::{
    buses::BOX_MARGIN,
    demo,
    routes::{self, Endpoint, Kind, TRUNK_AT},
};
use procscape_protocol::ProcessId;

fn id(pid: u32) -> ProcessId {
    ProcessId {
        pid,
        start_ticks: u64::from(pid),
    }
}

fn end(x: f32, z: f32) -> Endpoint {
    Endpoint {
        at: Vec3::new(x, 0.0, z),
        floor: 0,
        half: 1.4,
        top: 8.3,
        category: 2,
    }
}

fn relation(a: u32, b: u32, kind: Kind) -> Relation {
    Relation {
        a: id(a),
        b: id(b),
        kind,
        candidate: false,
    }
}

/// A straight bus along x from 0 to 10, its centre `z` across and 0.15 up.
fn straight(pid: u32, z: f32) -> BusLine {
    let (a, b) = (Vec3::new(0.0, 0.15, z), Vec3::new(10.0, 0.15, z));
    BusLine {
        key: BusKey::of(&relation(pid, pid + 1, Kind::Unix)),
        strand: 0,
        candidate: false,
        group: (Kind::Unix, 0),
        corners: vec![a, b],
        counts: vec![1],
        radii: Vec::new(),
        drawn: vec![a, b],
        half_widths: vec![0.15, 0.15],
    }
}

fn down_onto(x: f32, z: f32) -> Ray3d {
    Ray3d::new(
        Vec3::new(x, 20.0, z + 10.0),
        Dir3::new(Vec3::new(0.0, -19.85, -10.0)).unwrap(),
    )
}

#[test]
fn should_key_each_line_by_the_relation_its_strand_draws() {
    let towers = HashMap::from([(id(1), end(0.0, 0.0)), (id(2), end(28.8, 39.0))]);
    // Dropped by routing: a relation to itself, and one whose far end stands nowhere.
    let relations = [
        relation(1, 1, Kind::Unix),
        relation(1, 9, Kind::Pipe),
        relation(2, 1, Kind::Pipe),
        relation(1, 2, Kind::Shared),
    ];
    let lines = build(
        &routes::route(
            &towers,
            &relations,
            routes::Style {
                trunk_at: TRUNK_AT,
                bundling: routes::BUNDLING,
                ..routes::Style::default()
            },
        ),
        &relations,
    );
    let keys: Vec<BusKey> = lines.iter().map(|l| l.key).collect();
    assert_eq!(keys, [BusKey::of(&relations[2]), BusKey::of(&relations[3])]);
    assert_eq!(keys[0].a, id(2), "a pipe's key keeps its writer first");
    assert!(
        lines.iter().all(|l| l.drawn.len() > l.corners.len()),
        "corners are rounded"
    );
}

#[test]
fn should_pick_a_bus_on_its_centreline_where_the_ray_passes() {
    let lines = [straight(1, 0.0)];
    let hit = hit(down_onto(4.0, 0.1), 1e-3, &lines).expect("over the band");
    assert_eq!(hit.line, 0);
    assert!(
        hit.at.abs_diff_eq(Vec3::new(4.0, 0.15, 0.0), 0.02),
        "{}",
        hit.at
    );
    assert!(hit.depth > 20.0, "{}", hit.depth);
}

#[test]
fn should_reach_a_few_pixels_past_the_band_and_no_further() {
    let lines = [straight(1, 0.0)];
    // Half a unit beside the centreline, 22 units away: past the band's half width.
    assert_eq!(hit(down_onto(4.0, 0.5), 1e-4, &lines), None);
    // At 5 px of 4 milliradians each, the reach is 0.15 + 0.44.
    assert!(hit(down_onto(4.0, 0.5), 4e-3, &lines).is_some());
    assert_eq!(
        hit(down_onto(12.0, 0.0), 1e-3, &lines),
        None,
        "past its end"
    );
}

#[test]
fn should_pick_the_bus_the_pointer_is_most_squarely_on() {
    let lines = [straight(1, 0.0), straight(3, 0.34)];
    assert_eq!(
        hit(down_onto(4.0, 0.3), 4e-3, &lines).map(|h| h.line),
        Some(1)
    );
    assert_eq!(
        hit(down_onto(4.0, 0.05), 4e-3, &lines).map(|h| h.line),
        Some(0)
    );
}

#[test]
fn should_find_the_middle_and_the_nearest_point_of_a_route() {
    let mut line = straight(1, 0.0);
    line.drawn = vec![
        Vec3::ZERO,
        Vec3::new(4.0, 0.0, 0.0),
        Vec3::new(4.0, 0.0, 6.0),
    ];
    assert!(middle(&line).abs_diff_eq(Vec3::new(4.0, 0.0, 1.0), 1e-5));
    assert!(nearest(&line, Vec3::new(5.0, 2.0, 3.0)).abs_diff_eq(Vec3::new(4.0, 0.0, 3.0), 1e-5));
}

/// The demo's buses, routed with trunks of `trunk_at`, every tower a nominal size.
fn demo_lines(trunk_at: usize) -> Vec<BusLine> {
    let nodes = demo::machine();
    let placement = Placement::full(&nodes);
    let ends: HashMap<ProcessId, Endpoint> = nodes
        .iter()
        .filter_map(|n| {
            let spot = placement.spot(n.id)?;
            Some((
                n.id,
                Endpoint {
                    at: Vec3::new(spot.at.x, 0.0, spot.at.y),
                    floor: spot.floor,
                    half: 1.1 + BOX_MARGIN,
                    top: 8.0 + BOX_MARGIN,
                    category: n.category,
                },
            ))
        })
        .collect();
    let relations = demo::relations(&nodes);
    build(
        &routes::route(
            &ends,
            &relations,
            routes::Style {
                trunk_at,
                bundling: routes::BUNDLING,
                ..routes::Style::default()
            },
        ),
        &relations,
    )
}

#[test]
fn should_list_as_many_buses_on_a_trunk_as_it_carries_in_the_demo_scene() {
    for trunk_at in [TRUNK_AT, 3] {
        let lines = demo_lines(trunk_at);
        let mut trunks = 0;
        for (i, line) in lines.iter().enumerate() {
            for (k, w) in line.corners.windows(2).enumerate() {
                let at = w[0].lerp(w[1], 0.5);
                let members = carried(&lines, i, at);
                let count = line.counts[k] as usize;
                assert_eq!(members.len(), count, "trunks at {trunk_at}, {at}");
                assert!(members.contains(&i));
                assert!(members.iter().all(|&j| lines[j].group == line.group));
                trunks += usize::from(count > 1);
            }
        }
        assert!(trunks > 0, "trunks at {trunk_at}: the demo has trunks");
    }
}

//! Tests of [`super`].

use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};

use bevy::time::TimeUpdateStrategy;
use procscape_layout::Horizon;
use procscape_protocol::{EndpointCount, Ends, Transport};

use super::{draw::EndpointPart, *};
use crate::towers::{
    FeedEvent,
    tests::{Frames, pid},
};

fn service(n: u32) -> Endpoint {
    let [_, _, a, b] = n.to_be_bytes();
    Endpoint {
        id: n,
        key: EndpointKey {
            role: Role::Service,
            transport: Transport::Tcp,
            addr: IpAddr::V4(Ipv4Addr::new(203, 0, a, b)),
            port: 443,
        },
    }
}

fn reaching(ids: impl IntoIterator<Item = u32>, count: u32) -> Ends {
    let endpoints: Vec<EndpointCount> = ids
        .into_iter()
        .map(|id| EndpointCount { id, count })
        .collect();
    Ends {
        off_host: count * u32::try_from(endpoints.len()).unwrap_or(0),
        endpoints,
        ..Ends::default()
    }
}

#[test]
fn should_count_an_endpoints_connections_over_every_process_reaching_it() {
    let table: BTreeMap<u32, EndpointKey> = [service(1), service(2)]
        .into_iter()
        .map(|e| (e.id, e.key))
        .collect();
    let mut book = Book::default();
    book.update(&table, 0.0);
    let ends = HashMap::from([(pid(1), reaching([1], 3)), (pid(2), reaching([1, 2], 5))]);
    let sky = laid(&book, &ends, 90.0);
    let shared = sky.endpoint(1).unwrap();
    assert_eq!(shared.connections, 8);
    assert_eq!(shared.holders, [(pid(2), 5), (pid(1), 3)], "most first");
    assert!((shared.scale - 1.75).abs() < 1e-4, "eight: three doublings");
    assert!((shared.vertex.y - 90.0).abs() < 1e-6, "on the deck");
    assert_eq!(shared.text, "tcp 203.0.0.1:443");
    let cloud = sky.cloud(CloudKey::Port(443)).unwrap();
    assert_eq!((cloud.endpoints(), cloud.connections), (2, 13));
    assert!((shared.across() - BALL * 1.75).abs() < 1e-4);
}

/// The scene with the sky, the horizon held at the ground floor, and a clock that moves a
/// quarter second each frame.
fn frames() -> Frames {
    let mut frames = Frames::scene();
    frames
        .app
        .init_asset::<StandardMaterial>()
        .add_plugins(SkyPlugin)
        .insert_resource(HeldHorizon(Horizon::laid_out(0)))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            250,
        )));
    frames
}

fn standing(frames: &mut Frames) -> usize {
    let world = frames.app.world_mut();
    world.query::<&EndpointPart>().iter(world).count()
}

#[test]
fn should_spawn_a_full_table_a_few_at_a_time_and_take_a_gone_endpoint_after_its_hold() {
    let mut frames = frames();
    let all: Vec<Endpoint> = (1..=150).map(service).collect();
    frames.run(vec![
        FeedEvent::Sky(SkyTable::new(all.clone(), Vec::new())),
        FeedEvent::Ends(vec![(pid(1), reaching(1..=150, 1))]),
    ]);
    let laid_out = frames.app.world().resource::<DrawnSky>().endpoints.len();
    assert_eq!(laid_out, 150);
    assert!(
        standing(&mut frames) <= draw::SPAWN_PER_FRAME,
        "never all at once"
    );
    for _ in 0..3 {
        frames.run(Vec::new());
    }
    assert_eq!(
        standing(&mut frames),
        150,
        "the rest follow in later frames"
    );
    // All 150 lie in 203.0.0.0/24: one block, nine to a square.
    let squares = frames.app.world().resource::<DrawnSky>().clouds[0]
        .squares
        .len();
    assert_eq!(squares, 150_usize.div_ceil(9), "nine to a square");

    // Ten leave the table: they hold their vertices 5 s, then go.
    frames.run(vec![FeedEvent::Sky(SkyTable::new(
        all[10..].to_vec(),
        Vec::new(),
    ))]);
    assert_eq!(standing(&mut frames), 150, "held");
    for _ in 0..24 {
        frames.run(Vec::new());
    }
    assert_eq!(standing(&mut frames), 140);
    let sky = frames.app.world().resource::<DrawnSky>();
    assert!(sky.endpoint(1).is_none() && sky.endpoint(11).is_some());
}

#[test]
fn should_lay_the_clouds_out_again_at_a_full_layout_only() {
    let mut frames = frames();
    let some: Vec<Endpoint> = (1..=3).map(service).collect();
    frames.run(vec![FeedEvent::Sky(SkyTable::new(some, Vec::new()))]);
    let first = frames.app.world().resource::<DrawnSky>().clouds[0].squares[0].cell;
    // The ground's footprint moves: standing clouds stay put.
    frames.app.insert_resource(crate::scene::FloorBounds {
        lo: Vec2::splat(100.0),
        hi: Vec2::splat(200.0),
    });
    frames.run(Vec::new());
    let sky = frames.app.world().resource::<DrawnSky>();
    assert_eq!(sky.clouds[0].squares[0].cell, first, "never drifts");
    // Rearrange: a full layout lays them out again over the new footprint.
    frames.run(vec![FeedEvent::Reset(Vec::new())]);
    let sky = frames.app.world().resource::<DrawnSky>();
    assert_eq!(
        sky.clouds[0].squares[0].cell,
        book::cell_at(Vec2::splat(150.0), book::GRID_CELL)
    );
}

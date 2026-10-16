//! The tower system in a bare app, fed one frame at a time; also the harness for the systems
//! that follow the towers (buses, terminals).

use super::*;
use crate::cards::Stripe;
use crate::slots::Slot;
use crate::strata::{HeldHorizon, hold_horizon};
use procscape_layout::Point;
use procscape_protocol::classify::Role;
use std::sync::mpsc::{self, Sender};

fn id() -> ProcessId {
    pid(42)
}

/// A process identity whose start time is its pid.
pub(crate) fn pid(pid: u32) -> ProcessId {
    ProcessId {
        pid,
        start_ticks: u64::from(pid),
    }
}

/// A spot on the ground floor at `x` along the row.
pub(crate) fn spot(x: f32) -> Spot {
    Spot {
        at: Point { x, y: 0.0 },
        floor: 0,
    }
}

fn tower(cards: usize, at: Spot) -> TowerSpec {
    tower_of(id(), cards, at)
}

/// A tower for `id` of `cards` heap cards, standing at `at`.
pub(crate) fn tower_of(id: ProcessId, cards: usize, at: Spot) -> TowerSpec {
    let cards: Vec<Card> = (0..cards)
        .map(|i| Card {
            start: i as u64 * 4096,
            stripes: vec![Stripe {
                role: Role::Heap,
                mark: crate::cards::Mark::None,
                bytes: 4096,
            }],
        })
        .collect();
    let slots: Vec<Slot> = (0..cards.len())
        .map(|i| Slot {
            bottom: i as f32 * 0.5,
            height: 0.5,
            width: 1.0,
            broken: false,
        })
        .collect();
    TowerSpec {
        id,
        name: "demo".into(),
        category: 0,
        stack: Stack {
            height: slots.len() as f32 * 0.5,
            slots,
            clipped: false,
        },
        cards: cards.into_iter().map(Some).collect(),
        at,
        shade: 0.0,
    }
}

/// Runs one frame of the tower system over `events`, queued together.
fn frame(events: Vec<FeedEvent>) -> App {
    frames(vec![events])
}

/// Runs one frame of the tower system per batch of events.
fn frames(batches: Vec<Vec<FeedEvent>>) -> App {
    let mut frames = Frames::new();
    for events in batches {
        frames.run(events);
    }
    frames.app
}

/// An app holding the tower system and the resources its feed writes, with the feed's
/// sending end; add the systems under test to `app` before the first frame.
pub(crate) struct Frames {
    pub(crate) app: App,
    tx: Sender<FeedEvent>,
}

impl Frames {
    pub(crate) fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TowerPlugin))
            .insert_resource(Feed(Mutex::new(rx)))
            .insert_resource(Faceted {
                cube: Handle::default(),
                solid: Handle::default(),
                lid: Handle::default(),
                join: Handle::default(),
                slab: Handle::default(),
            })
            .init_resource::<FloorBounds>()
            .init_resource::<UpperFloors>()
            .init_resource::<Families>()
            .init_resource::<crate::buses::Relations>()
            .init_resource::<SocketEnds>()
            .init_resource::<FirmwareInfo>()
            .init_resource::<crate::storage::StorageScene>()
            .init_resource::<crate::storage::MappedCards>();
        Self { app, tx }
    }

    /// [`Frames::new`] with the systems that follow the towers as the viewer runs them:
    /// the buses and the terminals, over assets that are stored but never drawn.
    pub(crate) fn scene() -> Self {
        let mut frames = Self::new();
        frames
            .app
            .add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<Mesh>()
            .init_asset::<FacetedMaterial>()
            .init_asset::<GizmoAsset>()
            .add_plugins((crate::buses::BusPlugin, crate::terminals::TerminalPlugin));
        frames
    }

    /// Runs one frame over `events`, queued together.
    pub(crate) fn run(&mut self, events: Vec<FeedEvent>) {
        for e in events {
            self.tx.send(e).unwrap();
        }
        self.app.update();
    }
}

/// A tower with a pid of its own, standing on `floor`.
fn on_floor(pid: u32, floor: u32) -> TowerSpec {
    TowerSpec {
        id: ProcessId {
            pid,
            start_ticks: 0,
        },
        at: Spot {
            at: Point {
                x: pid as f32 * 10.0,
                y: 0.0,
            },
            floor,
        },
        ..tower(1, spot(0.0))
    }
}

#[test]
fn should_take_a_full_layouts_highest_floor() {
    let spots = [0, 4, 2].map(|floor| on_floor(floor + 1, floor).at);
    assert_eq!(FullLayout::of(spots).highest, 4);
    assert_eq!(FullLayout::of([]).highest, 0);
}

#[test]
fn should_hold_the_strata_horizon_from_each_reset_through_the_feed() {
    let mut frames = Frames::new();
    frames
        .app
        .init_resource::<HeldHorizon>()
        .add_systems(Update, hold_horizon.after(FeedApplied));
    let mut held = |event| {
        frames.run(vec![event]);
        frames.app.world().resource::<HeldHorizon>().0.floor()
    };
    let laid_out = (0..=3).map(|floor| on_floor(floor + 1, floor)).collect();
    assert_eq!(held(FeedEvent::Reset(laid_out)), 3);
    assert_eq!(
        held(FeedEvent::Upsert(vec![on_floor(10, 5)])),
        4,
        "a newcomer two floors up moves it"
    );
    let lower = vec![on_floor(1, 0), on_floor(2, 1)];
    assert_eq!(
        held(FeedEvent::Reset(lower)),
        1,
        "the next layout sets it afresh"
    );
}

#[test]
fn should_apply_an_update_to_a_tower_spawned_earlier_in_the_same_frame() {
    let first = tower(0, spot(0.0));
    let second = tower(5, spot(0.0));
    let mut app = frame(vec![
        FeedEvent::Upsert(vec![first]),
        FeedEvent::Upsert(vec![second.clone()]),
    ]);
    let mut wanted = Vec::new();
    parts(&second, &mut wanted);
    let mut drawn: Vec<(Transform, u32)> = app
        .world_mut()
        .query_filtered::<(&Transform, &MeshTag), With<TowerPart>>()
        .iter(app.world())
        .map(|(t, tag)| (*t, **tag))
        .collect();
    drawn.sort_by(|a, b| a.0.translation.y.total_cmp(&b.0.translation.y));
    let expected: Vec<(Transform, u32)> = wanted.iter().map(|p| (p.transform(), p.tag)).collect();
    assert_eq!(drawn, expected);
}

#[test]
fn should_move_a_tower_spawned_earlier_in_the_frame_to_its_spot_from_a_reset() {
    let mut app = frame(vec![
        FeedEvent::Upsert(vec![tower(1, spot(0.0))]),
        FeedEvent::Reset(vec![tower(1, spot(50.0))]),
    ]);
    let (t, at) = app
        .world_mut()
        .query::<(&Transform, &Tower)>()
        .single(app.world())
        .unwrap();
    assert_eq!(t.translation, Vec3::new(50.0, 0.0, 0.0));
    assert_eq!(at.at, spot(50.0));
}

#[test]
fn should_follow_a_size_that_creeps_once_the_total_passes_the_slack() {
    let committed = Tower {
        id: id(),
        at: spot(0.0),
        category: 0,
        width: 2.0,
        height: 8.0,
    };
    let creep = |height| Tower {
        height,
        ..committed
    };
    assert!(!committed.moved(&creep(8.3)), "0.3 is within the slack");
    assert!(
        committed.moved(&creep(8.6)),
        "0.6 from the committed size is past it"
    );
    assert!(committed.moved(&Tower {
        at: spot(1.0),
        ..committed
    }));
}

#[test]
fn should_rename_a_tower_spawned_earlier_in_the_same_frame() {
    let first = tower(1, spot(0.0));
    let renamed = TowerSpec {
        name: "after-exec".into(),
        ..first.clone()
    };
    let mut app = frame(vec![
        FeedEvent::Upsert(vec![first]),
        FeedEvent::Upsert(vec![renamed]),
    ]);
    let name = app
        .world_mut()
        .query_filtered::<&Name, With<Tower>>()
        .single(app.world())
        .unwrap();
    assert_eq!(name.as_str(), "after-exec");
}

#[test]
fn should_follow_a_change_within_the_slack_in_the_extent_only() {
    let first = tower(4, spot(0.0));
    let mut grown = first.clone();
    grown.stack.slots[3].height += 0.2;
    grown.stack.height += 0.2;
    let extent = |spec: &TowerSpec| {
        let mut wanted = Vec::new();
        parts(spec, &mut wanted);
        Extent::of(&wanted)
    };
    let (before, after) = (extent(&first), extent(&grown));
    let change = after.height - before.height;
    assert!(
        change > 0.0 && change < SIZE_SLACK,
        "{before:?} → {after:?}"
    );
    let mut app = frames(vec![
        vec![FeedEvent::Upsert(vec![first])],
        vec![FeedEvent::Upsert(vec![grown])],
    ]);
    let (committed, drawn) = app
        .world_mut()
        .query::<(&Tower, &Extent)>()
        .single(app.world())
        .unwrap();
    assert_eq!(*drawn, after);
    assert!(
        (committed.height - before.height).abs() < 1e-6,
        "the tower holds its size"
    );
}

/// A tower of `cards` heap cards for process `n`, at a spot of its own along the row.
fn numbered(n: u32, cards: usize) -> TowerSpec {
    tower_of(pid(n), cards, spot(n as f32 * 10.0))
}

/// Boxes a tower of this spec draws.
fn boxes_of(spec: &TowerSpec) -> usize {
    let mut wanted = Vec::new();
    parts(spec, &mut wanted);
    wanted.len()
}

/// Each standing tower as drawn: its process, spot and name, and its boxes in order.
type World = Vec<(ProcessId, Spot, String, Vec<(Transform, u32)>)>;

fn drawn(app: &mut App) -> World {
    let mut world: World = app
        .world_mut()
        .query::<(&Tower, &Name, Option<&Children>)>()
        .iter(app.world())
        .map(|(tower, name, children)| {
            let boxes = children
                .into_iter()
                .flatten()
                .map(|&part| {
                    let part = app.world().entity(part);
                    (
                        *part.get::<Transform>().unwrap(),
                        **part.get::<MeshTag>().unwrap(),
                    )
                })
                .collect();
            (tower.id, tower.at, name.as_str().to_owned(), boxes)
        })
        .collect();
    world.sort_by_key(|(id, ..)| *id);
    world
}

/// The world these specs describe, drawn all at once.
fn described(specs: &[TowerSpec]) -> World {
    let mut world: World = specs
        .iter()
        .map(|spec| {
            let mut wanted = Vec::new();
            parts(spec, &mut wanted);
            let boxes = wanted.iter().map(|p| (p.transform(), p.tag)).collect();
            (spec.id, spec.at, spec.name.clone(), boxes)
        })
        .collect();
    world.sort_by_key(|(id, ..)| *id);
    world
}

fn boxes_standing(app: &mut App) -> usize {
    app.world_mut()
        .query_filtered::<(), With<TowerPart>>()
        .iter(app.world())
        .count()
}

/// Runs frames with nothing new until the backlog is empty, and returns how many it took.
fn settle(frames: &mut Frames) -> usize {
    for n in 1..=200 {
        if frames.app.world().resource::<Backlog>().is_empty() {
            return n - 1;
        }
        frames.run(Vec::new());
    }
    panic!("the backlog never emptied");
}

/// Sixty towers of twenty cards: about 1,300 boxes, more than two frames' budget.
fn many() -> Vec<TowerSpec> {
    (1..=60).map(|n| numbered(n, 20)).collect()
}

#[test]
fn should_spread_a_full_layouts_spawns_over_frames_within_the_budget() {
    let layout = many();
    let largest = layout.iter().map(boxes_of).max().unwrap() + 1;
    let total: usize = layout.iter().map(boxes_of).sum();
    assert!(total > 2 * BOXES_PER_FRAME, "{total} boxes");
    let mut frames = Frames::new();
    frames.run(vec![FeedEvent::Reset(layout.clone())]);
    let mut standing = boxes_standing(&mut frames.app);
    assert!(standing > 0 && standing < total, "{standing} of {total}");
    while !frames.app.world().resource::<Backlog>().is_empty() {
        frames.run(Vec::new());
        let now = boxes_standing(&mut frames.app);
        assert!(
            now - standing <= BOXES_PER_FRAME + largest,
            "{} boxes in one frame",
            now - standing
        );
        standing = now;
    }
    assert_eq!(drawn(&mut frames.app), described(&layout));
}

#[test]
fn should_spread_despawns_over_frames_within_the_budget() {
    let mut frames = Frames::new();
    frames.run(vec![FeedEvent::Reset(many())]);
    settle(&mut frames);
    let largest = many().iter().map(boxes_of).max().unwrap() + 1;
    let mut standing = boxes_standing(&mut frames.app);
    frames.run(vec![FeedEvent::Remove(
        many().iter().map(|s| s.id).collect(),
    )]);
    let mut frames_taken = 1;
    loop {
        let now = boxes_standing(&mut frames.app);
        assert!(
            standing - now <= BOXES_PER_FRAME + largest,
            "{} boxes gone in one frame",
            standing - now
        );
        standing = now;
        if frames.app.world().resource::<Backlog>().is_empty() {
            break;
        }
        frames.run(Vec::new());
        frames_taken += 1;
    }
    assert!(frames_taken > 1, "spread over {frames_taken} frames");
    assert_eq!(standing, 0);
    assert_eq!(drawn(&mut frames.app), World::new());
}

#[test]
fn should_converge_to_the_world_the_feed_describes_however_the_budget_splits_it() {
    // One frame's feed: a full layout, then changes to towers still queued behind it.
    let layout = many();
    let restyled = numbered(60, 5); // the layout's last tower, still queued
    let renamed = TowerSpec {
        name: "after-exec".into(),
        ..numbered(30, 20)
    };
    let readded = numbered(10, 2); // removed and added again within the backlog
    let families = vec![Family {
        category: 0,
        name: "demo".into(),
        members: vec![pid(1), pid(2), pid(3)],
    }];
    let mut frames = Frames::new();
    frames.run(vec![
        FeedEvent::Reset(layout.clone()),
        FeedEvent::Upsert(vec![restyled.clone(), renamed.clone()]),
        FeedEvent::Remove(vec![pid(10), pid(20)]),
        FeedEvent::Upsert(vec![readded.clone()]),
        FeedEvent::Families(families.clone()),
    ]);
    assert!(settle(&mut frames) > 1, "the budget split it");
    let mut expected: Vec<TowerSpec> = layout
        .into_iter()
        .filter(|s| ![10, 20, 30, 60].contains(&s.id.pid))
        .collect();
    expected.extend([restyled, renamed, readded]);
    assert_eq!(drawn(&mut frames.app), described(&expected));
    assert_eq!(frames.app.world().resource::<Families>().0, families);
}

#[test]
fn should_never_raise_a_tower_a_later_full_layout_supersedes() {
    let mut frames = Frames::new();
    frames.run(vec![
        FeedEvent::Reset(many()),
        FeedEvent::Upsert(vec![numbered(99, 3)]),
        FeedEvent::Reset(vec![numbered(1, 4), numbered(2, 4)]),
    ]);
    let mut raised = HashSet::new();
    loop {
        raised.extend(drawn(&mut frames.app).into_iter().map(|(id, ..)| id.pid));
        if frames.app.world().resource::<Backlog>().is_empty() {
            break;
        }
        frames.run(Vec::new());
    }
    assert_eq!(raised, HashSet::from([1, 2]));
    assert_eq!(
        drawn(&mut frames.app),
        described(&[numbered(1, 4), numbered(2, 4)])
    );
}

#[test]
fn should_remove_what_a_full_layout_leaves_out_after_the_budget_spread_it() {
    let mut frames = Frames::new();
    frames.run(vec![FeedEvent::Reset(many())]);
    settle(&mut frames);
    frames.run(vec![FeedEvent::Reset(vec![numbered(5, 20)])]);
    settle(&mut frames);
    assert_eq!(drawn(&mut frames.app), described(&[numbered(5, 20)]));
}

#[test]
fn should_raise_a_queued_tower_at_its_newest_update_only() {
    let mut frames = Frames::new();
    frames.run(vec![FeedEvent::Upsert(many())]);
    // Another burst, then two updates of process 60's tower, the last in the first burst,
    // while it is still queued: they take its step's place rather than the second burst's
    // tail.
    frames.run(vec![
        FeedEvent::Upsert((61..=120).map(|n| numbered(n, 20)).collect()),
        FeedEvent::Upsert(vec![numbered(60, 3)]),
        FeedEvent::Upsert(vec![numbered(60, 7)]),
    ]);
    let first = loop {
        let world = drawn(&mut frames.app);
        if let Some(tower) = world.into_iter().find(|(id, ..)| *id == pid(60)) {
            break tower;
        }
        assert!(!frames.app.world().resource::<Backlog>().is_empty());
        frames.run(Vec::new());
    };
    assert_eq!(vec![first], described(&[numbered(60, 7)]));
}

#[test]
fn should_never_raise_a_queued_tower_the_feed_removes_before_it_stands() {
    let mut frames = Frames::new();
    // Its removal queued frames of work behind its spawn.
    let more: Vec<TowerSpec> = (101..=160).map(|n| numbered(n, 20)).collect();
    frames.run(vec![
        FeedEvent::Upsert(many()),
        FeedEvent::Upsert(vec![numbered(99, 3)]),
        FeedEvent::Upsert(more.clone()),
        FeedEvent::Remove(vec![pid(99)]),
    ]);
    loop {
        let raised = drawn(&mut frames.app);
        assert!(raised.iter().all(|(id, ..)| *id != pid(99)), "99 stood");
        if frames.app.world().resource::<Backlog>().is_empty() {
            break;
        }
        frames.run(Vec::new());
    }
    assert_eq!(drawn(&mut frames.app), described(&[many(), more].concat()));
}

#[test]
fn should_spread_a_restyle_of_many_small_towers_over_frames() {
    // Towers without a readable map: two boxes each, a solid block and its lid.
    let small = |n: u32, shade: f32| TowerSpec {
        shade,
        ..numbered(n, 0)
    };
    let count = 5_000;
    assert_eq!(boxes_of(&small(1, 0.0)), 2);
    assert!(2 * count as usize > BOXES_PER_FRAME * RESTYLES_PER_BOX);
    let mut frames = Frames::new();
    frames.run(vec![FeedEvent::Upsert(
        (1..=count).map(|n| small(n, 0.0)).collect(),
    )]);
    settle(&mut frames);
    let mut wanted = Vec::new();
    parts(&small(1, 0.1), &mut wanted);
    let lit: Vec<u32> = wanted.iter().map(|p| p.tag).collect();
    let restyled = |app: &mut App| {
        app.world_mut()
            .query_filtered::<&MeshTag, With<TowerPart>>()
            .iter(app.world())
            .filter(|tag| lit.contains(&***tag))
            .count()
    };
    frames.run(vec![FeedEvent::Upsert(
        (1..=count).map(|n| small(n, 0.1)).collect(),
    )]);
    let first = restyled(&mut frames.app);
    assert!(
        first > 0 && first < 2 * count as usize,
        "{first} in one frame"
    );
    assert!(settle(&mut frames) > 0);
    assert_eq!(restyled(&mut frames.app), 2 * count as usize);
}

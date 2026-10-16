//! One tower of memory cards per process, updated in place from a feed (SPEC §4, §7).
//!
//! A feed (the collector link, or the demo field) sends [`FeedEvent`]s over a channel, each
//! tower carrying its spot from the layout and its cards laid out by the volume rule. Each
//! frame applies a bounded batch: new processes spawn at their spot, changed ones restyle
//! their parts in place, exited ones despawn. A [`FeedEvent::Reset`] from a full layout
//! (Rearrange) glides surviving towers to their new spots. Nothing is rebuilt wholesale.
//!
//! A tower is a root entity at its ground point with one child per box: each stripe of each
//! card, the translucent join of a broken card, and the lid ([`crate::tower_parts`]). Every
//! box shares one mesh and is colored by its tag (see [`crate::faceted`]), so all towers
//! draw as a few instanced batches.
//!
//! Bevy is y-up: a spot's `x` stays `x`, its depth `y` becomes Bevy `z`, and its floor
//! becomes height.

use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, mpsc::Receiver},
};

use bevy::{mesh::MeshTag, prelude::*};
use procscape_layout::{FLOOR_HEIGHT, Family, Spot, UpperFloor};
use procscape_protocol::{Ends, Firmware, ProcessId};

use crate::{
    buses::Relations,
    camera::OrbitCamera,
    cards::Card,
    faceted::{Faceted, FacetedMaterial},
    firmware::FirmwareInfo,
    hulls::Families,
    routes::Relation,
    scene::FloorBounds,
    slabs::UpperFloors,
    slots::Stack,
    storage::{MappedCard, MappedCards, StorageScene},
    terminals::SocketEnds,
    tower_parts::{Finish, Part, parts},
};

/// Feed events applied per frame, so a burst never stalls a frame.
const EVENTS_PER_FRAME: usize = 8;
/// How long a tower takes to glide to a new spot after Rearrange.
const GLIDE_SECONDS: f32 = 0.6;

/// What a feed says about one process's tower.
#[derive(Clone, Debug, PartialEq)]
pub struct TowerSpec {
    /// Process identity.
    pub id: ProcessId,
    /// Process name, for its label.
    pub name: String,
    /// Category index into [`crate::palette::CATEGORIES`].
    pub category: usize,
    /// One entry per slot, bottom to top: a card, or `None` where one unmapped (ADR-300).
    /// Empty for a process without a readable map.
    pub cards: Vec<Option<Card>>,
    /// Where each slot sits, under the volume rule.
    pub stack: Stack,
    /// Where the layout put it.
    pub at: Spot,
    /// Where it stands in its family's brightness ramp: toward white when positive, toward
    /// black when negative, from −1/6 to 1/6; 0 outside a family (SPEC §8).
    pub shade: f32,
}

/// A change to the set of towers.
#[derive(Debug)]
pub enum FeedEvent {
    /// A full layout: these are all the towers; others go, survivors glide to their spots.
    Reset(Vec<TowerSpec>),
    /// Add or update towers.
    Upsert(Vec<TowerSpec>),
    /// Remove towers.
    Remove(Vec<ProcessId>),
    /// The floors of stacked blocks above the ground, after a layout or a newcomer.
    Floors(Vec<UpperFloor>),
    /// The families, after a layout or when membership changes.
    Families(Vec<Family>),
    /// Every relation between processes, whenever any changes.
    Relations(Vec<Relation>),
    /// Every process's ends that have something to say, whenever any changes.
    Ends(Vec<(ProcessId, Ends)>),
    /// Storage and every process's file links, whenever any changes (ADR-203).
    Storage(Box<StorageScene>),
    /// The selected process's file-backed cards, whenever they change.
    Mapped(Option<(ProcessId, Vec<MappedCard>)>),
    /// The host's firmware, with every snapshot (ADR-305 §11).
    Firmware(Firmware),
}

/// The channel a feed writes into.
#[derive(Resource)]
pub struct Feed(pub Mutex<Receiver<FeedEvent>>);

/// Marks a tower's root entity. Its size moves in steps of [`SIZE_SLACK`]; [`Extent`] holds
/// the size as drawn.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Tower {
    /// Process this tower stands for.
    pub id: ProcessId,
    /// Where the layout put it.
    pub at: Spot,
    /// Category index into [`crate::palette::CATEGORIES`].
    pub category: usize,
    /// Widest box, lid included, as of the last change larger than [`SIZE_SLACK`].
    pub width: f32,
    /// Top of the lid above the tower's floor, as of the last change larger than
    /// [`SIZE_SLACK`].
    pub height: f32,
}

/// How much a tower's size must change before its [`Tower`] follows. Hulls rebuild when a
/// tower changes, and maps change every second; small moves do not show on a hull.
const SIZE_SLACK: f32 = 0.5;

/// A tower's size as drawn, following every change; selection picks and outlines by it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Extent {
    /// Widest box, lid included.
    pub width: f32,
    /// Top of the lid above the tower's floor.
    pub height: f32,
}

impl Extent {
    /// The size these boxes draw.
    fn of(parts: &[Part]) -> Self {
        let (width, height) = parts.iter().fold((0.0_f32, 0.0_f32), |(w, h), p| {
            (w.max(p.size.x), h.max(p.centre.y + p.size.y * 0.5))
        });
        Self { width, height }
    }
}

impl Tower {
    /// The tower a spec draws at this size.
    fn new(spec: &TowerSpec, extent: Extent) -> Self {
        Self {
            id: spec.id,
            at: spec.at,
            category: spec.category,
            width: extent.width,
            height: extent.height,
        }
    }

    /// Whether `next` differs enough to be worth a change.
    fn moved(&self, next: &Self) -> bool {
        self.at != next.at
            || self.category != next.category
            || (self.width - next.width).abs() > SIZE_SLACK
            || (self.height - next.height).abs() > SIZE_SLACK
    }
}

/// Marks one box of a tower.
#[derive(Component)]
struct TowerPart;

/// A tower moving to a new spot.
#[derive(Component)]
struct Glide {
    from: Vec3,
    to: Vec3,
    elapsed: f32,
}

/// A standing tower: its root and its boxes in [`parts`] order.
struct Placed {
    root: Entity,
    parts: Vec<Entity>,
}

/// The towers standing now, and whether the camera has been fitted to them.
#[derive(Resource, Default)]
struct Towers {
    placed: HashMap<ProcessId, Placed>,
    fitted: bool,
}

/// A full layout ran, as the feed's reset says: the highest floor it put a tower on. The
/// strata frame holds its horizon from it (ADR-308).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullLayout {
    /// Highest floor index; 0 for a single floor or no towers.
    pub highest: u32,
}

impl FullLayout {
    /// The full layout that placed towers at `spots`.
    pub fn of(spots: impl IntoIterator<Item = Spot>) -> Self {
        Self {
            highest: spots.into_iter().map(|s| s.floor).max().unwrap_or(0),
        }
    }
}

/// Systems that read what the feed changed run after this set.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FeedApplied;

/// Applies feed events to tower entities, and announces each full layout as a [`FullLayout`].
pub struct TowerPlugin;

impl Plugin for TowerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Towers>()
            .init_resource::<StorageScene>()
            .init_resource::<MappedCards>()
            .add_message::<FullLayout>()
            .add_systems(Update, (apply_feed.in_set(FeedApplied), glide).chain());
    }
}

/// The ground point of a spot in Bevy space.
fn ground(at: Spot) -> Vec3 {
    #[allow(clippy::cast_precision_loss)]
    Vec3::new(at.at.x, at.floor as f32 * FLOOR_HEIGHT, at.at.y)
}

/// The material handle of a finish.
fn material(faceted: &Faceted, finish: Finish) -> &Handle<FacetedMaterial> {
    match finish {
        Finish::Solid => &faceted.solid,
        Finish::Join => &faceted.join,
        Finish::Lid => &faceted.lid,
    }
}

/// Tower roots, which glide; parts never do.
type Roots<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Transform,
        &'static mut Tower,
        &'static mut Extent,
        Option<&'static mut Glide>,
    ),
    Without<TowerPart>,
>;

/// Tower boxes, restyled in place.
type Boxes<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Transform,
        &'static mut MeshTag,
        &'static mut MeshMaterial3d<FacetedMaterial>,
    ),
    With<TowerPart>,
>;

/// Moves a root to its spot and size; with `glide`, gradually from where it stands.
fn move_root(
    commands: &mut Commands,
    roots: &mut Roots,
    root: Entity,
    (tower, extent): (Tower, Extent),
    glide: bool,
) {
    let to = ground(tower.at);
    let Ok((mut t, mut current, mut size, moving)) = roots.get_mut(root) else {
        // Spawned earlier in this batch and not in the world yet; it has never been drawn,
        // so it takes its spot outright. Commands apply in order, after the spawn.
        commands
            .entity(root)
            .insert((tower, extent, Transform::from_translation(to)));
        return;
    };
    if current.moved(&tower) {
        *current = tower;
    }
    size.set_if_neq(extent);
    if let Some(mut moving) = moving {
        // Re-target from where the tower is now, so it never jumps; a glide already headed
        // there runs on undisturbed.
        if moving.to != to {
            moving.from = t.translation;
            moving.to = to;
            moving.elapsed = 0.0;
        }
    } else if glide && t.translation.distance_squared(to) > 1e-6 {
        commands.entity(root).insert(Glide {
            from: t.translation,
            to,
            elapsed: 0.0,
        });
    } else if t.translation != to {
        t.translation = to;
    }
}

/// Brings a tower's boxes to `wanted`: existing boxes restyle in place, extra ones spawn,
/// surplus ones despawn.
fn restyle(
    commands: &mut Commands,
    boxes: &mut Boxes,
    faceted: &Faceted,
    placed: &mut Placed,
    wanted: &[Part],
) {
    for (part, &entity) in wanted.iter().zip(&placed.parts) {
        let Ok((mut t, mut tag, mut m)) = boxes.get_mut(entity) else {
            // Spawned earlier in this batch and not in the world yet: overwrite it in order.
            commands.entity(entity).insert((
                part.transform(),
                MeshTag::new(part.tag),
                MeshMaterial3d(material(faceted, part.finish).clone()),
            ));
            continue;
        };
        let transform = part.transform();
        if *t != transform {
            *t = transform;
        }
        if **tag != part.tag {
            *tag = MeshTag::new(part.tag);
        }
        let material = material(faceted, part.finish);
        if m.0 != *material {
            m.0 = material.clone();
        }
    }
    for entity in placed.parts.drain(wanted.len().min(placed.parts.len())..) {
        commands.entity(entity).despawn();
    }
    for part in &wanted[placed.parts.len()..] {
        let entity = spawn_part(commands, faceted, placed.root, part);
        placed.parts.push(entity);
    }
}

fn spawn_part(commands: &mut Commands, faceted: &Faceted, root: Entity, part: &Part) -> Entity {
    commands
        .spawn((
            TowerPart,
            Mesh3d(faceted.cube.clone()),
            MeshMaterial3d(material(faceted, part.finish).clone()),
            MeshTag::new(part.tag),
            part.transform(),
            ChildOf(root),
        ))
        .id()
}

/// The scene's layers that a feed event replaces whole: the upper floors, the families, the
/// relations, the ends, storage, the selected process's file-backed cards and the firmware.
#[derive(bevy::ecs::system::SystemParam)]
struct Layers<'w> {
    floors: ResMut<'w, UpperFloors>,
    families: ResMut<'w, Families>,
    relations: ResMut<'w, Relations>,
    ends: ResMut<'w, SocketEnds>,
    storage: ResMut<'w, StorageScene>,
    mapped: ResMut<'w, MappedCards>,
    firmware: ResMut<'w, FirmwareInfo>,
}

impl Layers<'_> {
    /// Replaces the layer `event` carries, changed only when it differs; gives back an event
    /// about the towers themselves.
    fn take(&mut self, event: FeedEvent) -> Option<FeedEvent> {
        match event {
            FeedEvent::Floors(upper) => {
                self.floors.set_if_neq(UpperFloors(upper));
            }
            FeedEvent::Families(list) => {
                self.families.set_if_neq(Families(list));
            }
            FeedEvent::Relations(list) => {
                self.relations.set_if_neq(Relations(list));
            }
            FeedEvent::Ends(list) => {
                self.ends.set_if_neq(SocketEnds(list.into_iter().collect()));
            }
            FeedEvent::Storage(scene) => {
                self.storage.set_if_neq(*scene);
            }
            FeedEvent::Mapped(cards) => {
                self.mapped.set_if_neq(MappedCards(cards));
            }
            FeedEvent::Firmware(read) => {
                self.firmware.set_if_neq(FirmwareInfo(Some(read)));
            }
            towers => return Some(towers),
        }
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_feed(
    mut commands: Commands,
    feed: Option<Res<Feed>>,
    faceted: Res<Faceted>,
    mut towers: ResMut<Towers>,
    mut bounds: ResMut<FloorBounds>,
    mut layers: Layers,
    mut roots: Roots,
    mut boxes: Boxes,
    mut names: Query<&mut Name, With<Tower>>,
    mut cameras: Query<&mut OrbitCamera>,
    mut layouts: MessageWriter<FullLayout>,
    mut wanted: Local<Vec<Part>>,
) {
    let Some(feed) = feed else { return };
    let Ok(rx) = feed.0.lock() else { return };
    for _ in 0..EVENTS_PER_FRAME {
        let Ok(event) = rx.try_recv() else { return };
        let Some(event) = layers.take(event) else {
            continue;
        };
        let (specs, glide) = match event {
            FeedEvent::Reset(specs) => {
                layouts.write(FullLayout::of(specs.iter().map(|s| s.at)));
                let keep: HashSet<ProcessId> = specs.iter().map(|s| s.id).collect();
                towers.placed.retain(|id, placed| {
                    let alive = keep.contains(id);
                    if !alive {
                        commands.entity(placed.root).despawn();
                    }
                    alive
                });
                if !specs.is_empty() {
                    let laid_out = extent(&specs);
                    bounds.set_if_neq(laid_out);
                    if !towers.fitted {
                        towers.fitted = true;
                        cameras.iter_mut().for_each(|mut o| o.fit(&laid_out));
                    }
                }
                (specs, true)
            }
            FeedEvent::Upsert(specs) => (specs, false),
            FeedEvent::Remove(ids) => {
                for id in ids {
                    if let Some(placed) = towers.placed.remove(&id) {
                        commands.entity(placed.root).despawn();
                    }
                }
                continue;
            }
            // [`Layers::take`] has applied every other event.
            _ => continue,
        };
        for spec in &specs {
            parts(spec, &mut wanted);
            let extent = Extent::of(&wanted);
            if let Some(placed) = towers.placed.get_mut(&spec.id) {
                let tower = Tower::new(spec, extent);
                move_root(
                    &mut commands,
                    &mut roots,
                    placed.root,
                    (tower, extent),
                    glide,
                );
                if let Ok(mut name) = names.get_mut(placed.root) {
                    if name.as_str() != spec.name {
                        name.set(spec.name.clone());
                    }
                } else {
                    commands
                        .entity(placed.root)
                        .insert(Name::new(spec.name.clone()));
                }
                restyle(&mut commands, &mut boxes, &faceted, placed, &wanted);
            } else {
                let root = commands
                    .spawn((
                        Tower::new(spec, extent),
                        extent,
                        Name::new(spec.name.clone()),
                        Transform::from_translation(ground(spec.at)),
                        Visibility::default(),
                    ))
                    .id();
                let parts = wanted
                    .iter()
                    .map(|part| spawn_part(&mut commands, &faceted, root, part))
                    .collect();
                towers.placed.insert(spec.id, Placed { root, parts });
                // A newcomer past the edge grows the floor; one inside changes nothing.
                let at = ground(spec.at).xz();
                let grown = FloorBounds {
                    lo: bounds.lo.min(at),
                    hi: bounds.hi.max(at),
                };
                bounds.set_if_neq(grown);
            }
        }
        // A Reset ends the frame's batch, so the glides it starts exist before any later
        // update re-targets them.
        if glide {
            return;
        }
    }
}

/// The floor-plan extent of a full layout.
fn extent(specs: &[TowerSpec]) -> FloorBounds {
    let (lo, hi) = specs.iter().map(|s| ground(s.at).xz()).fold(
        (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    );
    FloorBounds { lo, hi }
}

/// Eases gliding towers to their spots.
fn glide(
    mut commands: Commands,
    time: Res<Time>,
    mut roots: Query<(Entity, &mut Transform, &mut Glide)>,
) {
    for (entity, mut transform, mut moving) in &mut roots {
        moving.elapsed += time.delta_secs();
        let t = (moving.elapsed / GLIDE_SECONDS).min(1.0);
        let eased = t * t * (3.0 - 2.0 * t);
        transform.translation = moving.from.lerp(moving.to, eased);
        if t >= 1.0 {
            commands.entity(entity).remove::<Glide>();
        }
    }
}

/// The tower system in a bare app, fed one frame at a time; also the harness for the systems
/// that follow the towers (buses, terminals).
#[cfg(test)]
pub(crate) mod tests {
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
                .init_resource::<StorageScene>()
                .init_resource::<MappedCards>()
                .init_resource::<FirmwareInfo>();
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
        let expected: Vec<(Transform, u32)> =
            wanted.iter().map(|p| (p.transform(), p.tag)).collect();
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
}

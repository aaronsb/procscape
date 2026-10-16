//! One tower of memory cards per process, updated in place from a feed (SPEC §4, §7).
//!
//! A feed (the collector link, or the demo field) sends [`FeedEvent`]s over a channel, each
//! tower carrying its spot from the layout and its cards laid out by the volume rule. Every
//! event joins a [`Backlog`] of steps, one per tower, applied in the order the feed sent
//! them, a tower's newer update taking the place of one still queued: new processes spawn at their spot, changed ones restyle their parts in place,
//! exited ones despawn. Each frame applies steps until it has spent [`BOXES_PER_FRAME`], so
//! a full layout of a thousand towers or a burst of newcomers spreads over frames instead of
//! holding one. A [`FeedEvent::Reset`] from a full layout (Rearrange) glides surviving
//! towers to their new spots. Nothing is rebuilt wholesale.
//!
//! A tower is a root entity at its ground point with one child per box: each stripe of each
//! card, the translucent join of a broken card, and the lid ([`crate::tower_parts`]). Every
//! box shares one mesh and is colored by its tag (see [`crate::faceted`]), so all towers
//! draw as a few instanced batches.
//!
//! Bevy is y-up: a spot's `x` stays `x`, its depth `y` becomes Bevy `z`, and its floor
//! becomes height.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Mutex, mpsc::Receiver},
};

use bevy::{mesh::MeshTag, prelude::*};
use procscape_layout::{FLOOR_HEIGHT, Family, Spot, UpperFloor};
use procscape_protocol::{Ends, ProcessId};

use crate::{
    buses::Relations,
    camera::OrbitCamera,
    cards::Card,
    faceted::{Faceted, FacetedMaterial},
    hulls::Families,
    routes::Relation,
    scene::FloorBounds,
    slabs::UpperFloors,
    slots::Stack,
    terminals::SocketEnds,
    tower_parts::{Finish, Part, parts},
};

/// Boxes a frame may spawn or despawn. Each costs about 28 µs when the frame's commands
/// apply, so a frame holds about 15 ms of them; a tower is never split, so one larger than
/// the budget still lands whole in a frame of its own.
pub const BOXES_PER_FRAME: usize = 500;
/// Boxes restyled in place for the cost of one spawned: a restyle changes components on
/// entities that already exist, and the link sends hundreds when a family's ramp shifts.
const RESTYLES_PER_BOX: usize = 16;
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

/// One step of the feed, applied in the order the feed sent it.
enum Step {
    /// A full layout begins: the towers it does not name go, the floor takes its extent, and
    /// the strata frame its highest floor.
    Layout {
        keep: HashSet<ProcessId>,
        laid_out: FullLayout,
        bounds: Option<FloorBounds>,
    },
    /// Add or update one tower; `glide` when a full layout moves it.
    Tower { spec: TowerSpec, glide: bool },
    /// Remove one tower.
    Remove(ProcessId),
    /// A full layout's towers all stand: the frame's batch ends, so the glides it started
    /// exist before any later update re-targets them.
    Settled,
    /// A layer drawn over the towers: their floors, families, relations or ends.
    Layer(FeedEvent),
}

/// The feed's steps not yet applied, oldest first. A tower's update replaces the one still
/// queued for it, so only its newest state is applied (SPEC §4) and a burst of updates never
/// grows the backlog past one step per tower.
#[derive(Resource, Default)]
pub struct Backlog {
    steps: VecDeque<Step>,
    /// The number of the first step: steps are numbered as they are queued, and keep their
    /// number while steps ahead of them are taken or removals go in front.
    first: i64,
    /// The number of each tower's queued update, while no removal of it follows.
    queued: HashMap<ProcessId, i64>,
}

impl Backlog {
    /// Steps still to apply.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket reports it
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Whether every step has been applied.
    #[cfg_attr(not(test), allow(dead_code))] // tests wait on it
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Queues an event's steps. A full layout names every tower and removes the rest, so
    /// the tower steps still queued before it would only be undone: they are dropped, and
    /// the layers stay in order.
    fn push(&mut self, event: FeedEvent) {
        match event {
            FeedEvent::Reset(specs) => {
                self.steps.retain(|step| matches!(step, Step::Layer(_)));
                self.queued.clear();
                self.steps.push_back(Step::Layout {
                    keep: specs.iter().map(|s| s.id).collect(),
                    laid_out: FullLayout::of(specs.iter().map(|s| s.at)),
                    bounds: (!specs.is_empty()).then(|| extent(&specs)),
                });
                for spec in specs {
                    self.tower(spec, true);
                }
                self.steps.push_back(Step::Settled);
            }
            FeedEvent::Upsert(specs) => {
                for spec in specs {
                    self.tower(spec, false);
                }
            }
            FeedEvent::Remove(ids) => {
                for id in ids {
                    self.queued.remove(&id);
                    self.steps.push_back(Step::Remove(id));
                }
            }
            layer => self.steps.push_back(Step::Layer(layer)),
        }
    }

    /// Queues a tower's update, or puts it in place of the one still queued for it.
    #[allow(clippy::cast_possible_wrap)]
    fn tower(&mut self, spec: TowerSpec, glide: bool) {
        if let Some(&number) = self.queued.get(&spec.id)
            && let Some(Step::Tower { spec: queued, .. }) = usize::try_from(number - self.first)
                .ok()
                .and_then(|i| self.steps.get_mut(i))
            && queued.id == spec.id
        {
            *queued = spec;
            return;
        }
        self.queued
            .insert(spec.id, self.first + self.steps.len() as i64);
        self.steps.push_back(Step::Tower { spec, glide });
    }

    /// Takes the first step.
    fn pop(&mut self) -> Option<Step> {
        let step = self.steps.pop_front()?;
        if let Step::Tower { spec, .. } = &step
            && self.queued.get(&spec.id) == Some(&self.first)
        {
            self.queued.remove(&spec.id);
        }
        self.first += 1;
        Some(step)
    }

    /// Puts a step in front of every other.
    fn push_front(&mut self, step: Step) {
        self.first -= 1;
        self.steps.push_front(step);
    }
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
            .init_resource::<Backlog>()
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

/// Spawns a newcomer's tower at its spot with these boxes.
fn spawn_tower(
    commands: &mut Commands,
    faceted: &Faceted,
    spec: &TowerSpec,
    wanted: &[Part],
) -> Placed {
    let extent = Extent::of(wanted);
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
        .map(|part| spawn_part(commands, faceted, root, part))
        .collect();
    Placed { root, parts }
}

/// The resources the feed's layers set.
type Layers<'w> = (
    ResMut<'w, UpperFloors>,
    ResMut<'w, Families>,
    ResMut<'w, Relations>,
    ResMut<'w, SocketEnds>,
);

/// Takes what the feed sent into the backlog, then applies its steps in order until the
/// frame has spent [`BOXES_PER_FRAME`] or a full layout's towers all stand.
#[allow(clippy::too_many_arguments)]
fn apply_feed(
    mut commands: Commands,
    feed: Option<Res<Feed>>,
    faceted: Res<Faceted>,
    mut towers: ResMut<Towers>,
    mut backlog: ResMut<Backlog>,
    mut bounds: ResMut<FloorBounds>,
    (mut floors, mut families, mut relations, mut ends): Layers,
    mut roots: Roots,
    mut boxes: Boxes,
    mut names: Query<&mut Name, With<Tower>>,
    mut cameras: Query<&mut OrbitCamera>,
    mut layouts: MessageWriter<FullLayout>,
    mut wanted: Local<Vec<Part>>,
) {
    if let Some(feed) = feed
        && let Ok(rx) = feed.0.lock()
    {
        for event in rx.try_iter() {
            backlog.push(event);
        }
    }
    let mut spent = 0;
    while spent < BOXES_PER_FRAME
        && let Some(step) = backlog.pop()
    {
        match step {
            Step::Layout {
                keep,
                laid_out,
                bounds: extent,
            } => {
                layouts.write(laid_out);
                // The towers it leaves out go first, each a step under the budget.
                let gone: Vec<ProcessId> = towers
                    .placed
                    .keys()
                    .filter(|id| !keep.contains(id))
                    .copied()
                    .collect();
                for id in gone {
                    backlog.push_front(Step::Remove(id));
                }
                if let Some(extent) = extent {
                    bounds.set_if_neq(extent);
                    if !towers.fitted {
                        towers.fitted = true;
                        fit(&mut cameras, extent);
                    }
                }
            }
            Step::Tower { spec, glide } => {
                parts(&spec, &mut wanted);
                let extent = Extent::of(&wanted);
                if let Some(placed) = towers.placed.get_mut(&spec.id) {
                    let tower = Tower::new(&spec, extent);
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
                    let before = placed.parts.len();
                    restyle(&mut commands, &mut boxes, &faceted, placed, &wanted);
                    spent += before.abs_diff(wanted.len()) + wanted.len() / RESTYLES_PER_BOX;
                } else {
                    let placed = spawn_tower(&mut commands, &faceted, &spec, &wanted);
                    towers.placed.insert(spec.id, placed);
                    spent += wanted.len() + 1;
                    // A newcomer past the edge grows the floor; one inside changes nothing.
                    let at = ground(spec.at).xz();
                    let grown = FloorBounds {
                        lo: bounds.lo.min(at),
                        hi: bounds.hi.max(at),
                    };
                    bounds.set_if_neq(grown);
                }
            }
            Step::Remove(id) => {
                if let Some(placed) = towers.placed.remove(&id) {
                    commands.entity(placed.root).despawn();
                    spent += placed.parts.len() + 1;
                }
            }
            Step::Settled => return,
            Step::Layer(FeedEvent::Floors(upper)) => {
                floors.set_if_neq(UpperFloors(upper));
            }
            Step::Layer(FeedEvent::Families(list)) => {
                families.set_if_neq(Families(list));
            }
            Step::Layer(FeedEvent::Relations(list)) => {
                relations.set_if_neq(Relations(list));
            }
            Step::Layer(FeedEvent::Ends(list)) => {
                ends.set_if_neq(SocketEnds(list.into_iter().collect()));
            }
            Step::Layer(FeedEvent::Reset(_) | FeedEvent::Upsert(_) | FeedEvent::Remove(_)) => {
                unreachable!("towers queue as steps of their own")
            }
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

/// Points the camera at the middle of the floor plan from far enough to see all of it.
fn fit(cameras: &mut Query<&mut OrbitCamera>, bounds: FloorBounds) {
    let Ok(mut orbit) = cameras.single_mut() else {
        return;
    };
    let centre = (bounds.lo + bounds.hi) * 0.5;
    orbit.target = Vec3::new(centre.x, 0.0, centre.y);
    orbit.distance = (bounds.hi - bounds.lo).length() * 0.75;
    orbit.clamp_limits();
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
pub(crate) mod tests;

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
    sync::{
        Mutex,
        mpsc::{Receiver, TryRecvError},
    },
};

use bevy::{mesh::MeshTag, prelude::*};
use procscape_layout::{FLOOR_HEIGHT, Spot, UpperFloor};
use procscape_protocol::ProcessId;

use crate::{
    camera::OrbitCamera,
    cards::{Card, Stack},
    faceted::{Faceted, FacetedMaterial},
    scene::FloorBounds,
    slabs::UpperFloors,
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
    /// Category index into [`palette::CATEGORIES`].
    pub category: usize,
    /// Cards bottom to top; empty for a process without a readable map.
    pub cards: Vec<Card>,
    /// Where each card sits, under the volume rule.
    pub stack: Stack,
    /// Where the layout put it.
    pub at: Spot,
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
}

/// The channel a feed writes into.
#[derive(Resource)]
pub struct Feed(pub Mutex<Receiver<FeedEvent>>);

/// Marks a tower's root entity.
#[derive(Component)]
pub struct Tower {
    /// Process this tower stands for.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))]
    // read by the dev socket; picking reads it in milestone 7
    pub id: ProcessId,
    /// Where the layout put it.
    pub at: Spot,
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

/// Applies feed events to tower entities.
pub struct TowerPlugin;

impl Plugin for TowerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Towers>()
            .add_systems(Update, (apply_feed, glide).chain());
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

/// Moves a root to its spot; with `glide`, gradually from where it stands.
fn move_root(commands: &mut Commands, roots: &mut Roots, root: Entity, at: Spot, glide: bool) {
    let Ok((mut t, mut tower, moving)) = roots.get_mut(root) else {
        return;
    };
    if tower.at != at {
        tower.at = at;
    }
    let to = ground(at);
    if let Some(mut moving) = moving {
        // Re-target from where the tower is now, so it never jumps.
        moving.from = t.translation;
        moving.to = to;
        moving.elapsed = 0.0;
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

#[allow(clippy::too_many_arguments)]
fn apply_feed(
    mut commands: Commands,
    feed: Option<Res<Feed>>,
    faceted: Res<Faceted>,
    mut towers: ResMut<Towers>,
    mut bounds: ResMut<FloorBounds>,
    mut floors: ResMut<UpperFloors>,
    mut roots: Roots,
    mut boxes: Boxes,
    mut cameras: Query<&mut OrbitCamera>,
    mut wanted: Local<Vec<Part>>,
) {
    let Some(feed) = feed else { return };
    let Ok(rx) = feed.0.lock() else { return };
    for _ in 0..EVENTS_PER_FRAME {
        let (specs, glide) = match rx.try_recv() {
            Ok(FeedEvent::Reset(specs)) => {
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
                        fit(&mut cameras, laid_out);
                    }
                }
                (specs, true)
            }
            Ok(FeedEvent::Upsert(specs)) => (specs, false),
            Ok(FeedEvent::Remove(ids)) => {
                for id in ids {
                    if let Some(placed) = towers.placed.remove(&id) {
                        commands.entity(placed.root).despawn();
                    }
                }
                continue;
            }
            Ok(FeedEvent::Floors(upper)) => {
                floors.set_if_neq(UpperFloors(upper));
                continue;
            }
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => return,
        };
        for spec in &specs {
            parts(spec, &mut wanted);
            if let Some(placed) = towers.placed.get_mut(&spec.id) {
                move_root(&mut commands, &mut roots, placed.root, spec.at, glide);
                restyle(&mut commands, &mut boxes, &faceted, placed, &wanted);
            } else {
                let root = commands
                    .spawn((
                        Tower {
                            id: spec.id,
                            at: spec.at,
                        },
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
        // A Reset is applied alone in its frame, so the glides it starts exist before any
        // later update re-targets them.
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

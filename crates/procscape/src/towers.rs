//! One tower per process, updated in place from a feed (SPEC §4).
//!
//! A feed (the collector link, or the demo field) sends [`FeedEvent`]s over a channel, each
//! tower carrying its spot from the layout. Each frame applies a bounded batch: new
//! processes spawn at their spot, changed ones update in place, exited ones despawn. A
//! [`FeedEvent::Reset`] from a full layout (Rearrange) moves surviving towers by gliding them
//! to their new spots. Nothing is rebuilt wholesale.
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

use bevy::prelude::*;
use procscape_layout::{FLOOR_HEIGHT, Spot};
use procscape_protocol::ProcessId;

use crate::{camera::OrbitCamera, palette, scene::FloorBounds};

/// Nominal tower footprint (SPEC §5).
pub const FOOTPRINT: f32 = 2.2;
/// Nominal tower height (SPEC §5).
pub const NOMINAL_HEIGHT: f32 = 8.0;
/// Lid overhang and height (SPEC §7).
const LID_OVERHANG: f32 = 0.3;
const LID_HEIGHT: f32 = 0.35;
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
    /// Footprint width.
    pub width: f32,
    /// Body height, excluding the lid.
    pub height: f32,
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
}

/// The channel a feed writes into.
#[derive(Resource)]
pub struct Feed(pub Mutex<Receiver<FeedEvent>>);

/// Marks a tower body.
#[derive(Component)]
pub struct Tower {
    /// Process this tower stands for.
    #[allow(dead_code, reason = "picking and selection read it (milestone 7)")]
    pub id: ProcessId,
}

/// Marks a tower lid. Lids are not children of bodies, which are scaled.
#[derive(Component)]
struct LidOf;

/// A part moving to a new translation.
#[derive(Component)]
struct Glide {
    from: Vec3,
    to: Vec3,
    elapsed: f32,
}

struct Placed {
    body: Entity,
    lid: Entity,
}

/// The towers standing now, and whether the camera has been fitted to them.
#[derive(Resource, Default)]
struct Towers {
    placed: HashMap<ProcessId, Placed>,
    fitted: bool,
}

/// Shared meshes and materials: one cube, a body and a lid material per category.
#[derive(Resource)]
struct TowerAssets {
    cube: Handle<Mesh>,
    bodies: Vec<Handle<StandardMaterial>>,
    lids: Vec<Handle<StandardMaterial>>,
}

/// Applies feed events to tower entities.
pub struct TowerPlugin;

impl Plugin for TowerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Towers>()
            .add_systems(Startup, load_assets)
            .add_systems(Update, (apply_feed, glide).chain());
    }
}

fn load_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut material = |color: Color, roughness: f32| {
        materials.add(StandardMaterial {
            base_color: color,
            perceptual_roughness: roughness,
            ..default()
        })
    };
    let bodies = palette::CATEGORIES
        .iter()
        .map(|&c| material(c.mix(&palette::BACKGROUND, 0.35), 0.35))
        .collect();
    let lids = palette::CATEGORIES
        .iter()
        .map(|&c| material(c, 0.2))
        .collect();
    commands.insert_resource(TowerAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        bodies,
        lids,
    });
}

/// The ground point of a spot in Bevy space.
fn ground(at: Spot) -> Vec3 {
    #[allow(clippy::cast_precision_loss)]
    Vec3::new(at.at.x, at.floor as f32 * FLOOR_HEIGHT, at.at.y)
}

fn body_transform(spec: &TowerSpec) -> Transform {
    Transform::from_translation(ground(spec.at) + Vec3::Y * spec.height * 0.5)
        .with_scale(Vec3::new(spec.width, spec.height, spec.width))
}

fn lid_transform(spec: &TowerSpec) -> Transform {
    let lid = spec.width + LID_OVERHANG;
    Transform::from_translation(ground(spec.at) + Vec3::Y * (spec.height + LID_HEIGHT * 0.5))
        .with_scale(Vec3::new(lid, LID_HEIGHT, lid))
}

/// The transform, material and glide of tower parts matching `F`.
type Parts<'w, 's, F> = Query<
    'w,
    's,
    (
        &'static mut Transform,
        &'static mut MeshMaterial3d<StandardMaterial>,
        Option<&'static mut Glide>,
    ),
    F,
>;

/// Restyles one part in place; when `glide` is set, moves it there gradually.
fn restyle<F: bevy::ecs::query::QueryFilter>(
    commands: &mut Commands,
    parts: &mut Parts<F>,
    entity: Entity,
    target: Transform,
    material: &Handle<StandardMaterial>,
    glide: bool,
) {
    let Ok((mut t, mut m, moving)) = parts.get_mut(entity) else {
        return;
    };
    if m.0 != *material {
        m.0 = material.clone();
    }
    t.scale = target.scale;
    if let Some(mut moving) = moving {
        // Re-target from where the part is now, so it never jumps.
        moving.from = t.translation;
        moving.to = target.translation;
        moving.elapsed = 0.0;
    } else if glide && t.translation.distance_squared(target.translation) > 1e-6 {
        commands.entity(entity).insert(Glide {
            from: t.translation,
            to: target.translation,
            elapsed: 0.0,
        });
    } else {
        t.translation = target.translation;
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_feed(
    mut commands: Commands,
    feed: Option<Res<Feed>>,
    assets: Option<Res<TowerAssets>>,
    mut towers: ResMut<Towers>,
    mut bounds: ResMut<FloorBounds>,
    mut body_parts: Parts<With<Tower>>,
    mut lid_parts: Parts<(With<LidOf>, Without<Tower>)>,
    mut cameras: Query<&mut OrbitCamera>,
) {
    let (Some(feed), Some(assets)) = (feed, assets) else {
        return;
    };
    let Ok(rx) = feed.0.lock() else { return };
    for _ in 0..EVENTS_PER_FRAME {
        let (specs, glide) = match rx.try_recv() {
            Ok(FeedEvent::Reset(specs)) => {
                let keep: HashSet<ProcessId> = specs.iter().map(|s| s.id).collect();
                towers.placed.retain(|id, placed| {
                    let alive = keep.contains(id);
                    if !alive {
                        commands.entity(placed.body).despawn();
                        commands.entity(placed.lid).despawn();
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
                        commands.entity(placed.body).despawn();
                        commands.entity(placed.lid).despawn();
                    }
                }
                continue;
            }
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => return,
        };
        for spec in &specs {
            let body = &assets.bodies[spec.category];
            let lid = &assets.lids[spec.category];
            if let Some(placed) = towers.placed.get(&spec.id) {
                let (b, l) = (placed.body, placed.lid);
                restyle(
                    &mut commands,
                    &mut body_parts,
                    b,
                    body_transform(spec),
                    body,
                    glide,
                );
                restyle(
                    &mut commands,
                    &mut lid_parts,
                    l,
                    lid_transform(spec),
                    lid,
                    glide,
                );
            } else {
                let placed = spawn(&mut commands, &assets, spec);
                towers.placed.insert(spec.id, placed);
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

fn spawn(commands: &mut Commands, assets: &TowerAssets, spec: &TowerSpec) -> Placed {
    let lid = commands
        .spawn((
            LidOf,
            Mesh3d(assets.cube.clone()),
            MeshMaterial3d(assets.lids[spec.category].clone()),
            lid_transform(spec),
        ))
        .id();
    let body = commands
        .spawn((
            Tower { id: spec.id },
            Mesh3d(assets.cube.clone()),
            MeshMaterial3d(assets.bodies[spec.category].clone()),
            body_transform(spec),
        ))
        .id();
    Placed { body, lid }
}

/// Eases gliding parts to their spots.
fn glide(
    mut commands: Commands,
    time: Res<Time>,
    mut parts: Query<(Entity, &mut Transform, &mut Glide)>,
) {
    for (entity, mut transform, mut moving) in &mut parts {
        moving.elapsed += time.delta_secs();
        let t = (moving.elapsed / GLIDE_SECONDS).min(1.0);
        let eased = t * t * (3.0 - 2.0 * t);
        transform.translation = moving.from.lerp(moving.to, eased);
        if t >= 1.0 {
            commands.entity(entity).remove::<Glide>();
        }
    }
}

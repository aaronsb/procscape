//! One tower per process, updated in place from a feed (SPEC §4).
//!
//! A feed (the collector link, or the demo field) sends [`FeedEvent`]s over a channel. Each
//! frame applies a bounded batch: new processes take the lowest free grid slot, changed
//! ones update their transform and color, exited ones free their slot. Nothing is rebuilt
//! wholesale. Bevy is y-up; floor plans use (x, z) as SPEC (x, y).

use std::{
    collections::{BTreeSet, HashMap},
    sync::{
        Mutex,
        mpsc::{Receiver, TryRecvError},
    },
};

use bevy::prelude::*;
use procscape_protocol::ProcessId;

use crate::{camera::OrbitCamera, palette};

/// Neighbor pitch along x and along the floor's depth axis (SPEC §5).
pub const PITCH: Vec2 = Vec2::new(9.6, 13.0);
/// Nominal tower footprint (SPEC §5).
pub const FOOTPRINT: f32 = 2.2;
/// Nominal tower height (SPEC §5).
pub const NOMINAL_HEIGHT: f32 = 8.0;
/// Lid overhang and height (SPEC §7).
const LID_OVERHANG: f32 = 0.3;
const LID_HEIGHT: f32 = 0.35;
/// Feed events applied per frame, so a burst never stalls a frame.
const EVENTS_PER_FRAME: usize = 8;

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
}

/// A change to the set of towers.
#[derive(Debug)]
pub enum FeedEvent {
    /// Replace every tower; slots are reassigned in this order across `columns` columns.
    Reset {
        /// Grid columns.
        columns: u32,
        /// Every tower.
        towers: Vec<TowerSpec>,
    },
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

struct Placed {
    body: Entity,
    lid: Entity,
    slot: u32,
}

impl Placed {
    fn despawn(&self, commands: &mut Commands) {
        commands.entity(self.body).despawn();
        commands.entity(self.lid).despawn();
    }
}

/// Grid slots and the towers standing in them.
#[derive(Resource, Default)]
struct Grid {
    columns: u32,
    /// Position of slot 0, fixed when the grid is laid out so no slot ever moves as the
    /// grid grows; new rows extend past the far edge.
    origin: Vec2,
    towers: HashMap<ProcessId, Placed>,
    free: BTreeSet<u32>,
    next: u32,
    fitted: bool,
}

impl Grid {
    /// A grid of `columns` columns centred on the floor for `count` towers.
    fn laid_out(columns: u32, count: u32, fitted: bool) -> Self {
        let columns = columns.max(1);
        let rows = count.div_ceil(columns).max(1);
        Self {
            columns,
            origin: -PITCH * Vec2::new(columns as f32, rows as f32) * 0.5 + PITCH * 0.5,
            next: count,
            fitted,
            ..default()
        }
    }

    fn take_slot(&mut self) -> u32 {
        self.free.pop_first().unwrap_or_else(|| {
            self.next += 1;
            self.next - 1
        })
    }

    fn position(&self, slot: u32) -> Vec2 {
        let columns = self.columns.max(1);
        let cell = Vec2::new((slot % columns) as f32, (slot / columns) as f32);
        self.origin + cell * PITCH
    }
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
        app.init_resource::<Grid>()
            .add_systems(Startup, load_assets)
            .add_systems(Update, apply_feed);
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

fn body_transform(at: Vec2, spec: &TowerSpec) -> Transform {
    Transform::from_xyz(at.x, spec.height * 0.5, at.y).with_scale(Vec3::new(
        spec.width,
        spec.height,
        spec.width,
    ))
}

fn lid_transform(at: Vec2, spec: &TowerSpec) -> Transform {
    let lid = spec.width + LID_OVERHANG;
    Transform::from_xyz(at.x, spec.height + LID_HEIGHT * 0.5, at.y)
        .with_scale(Vec3::new(lid, LID_HEIGHT, lid))
}

/// The transform and material of tower parts matching `F`.
type Parts<'w, 's, F> = Query<
    'w,
    's,
    (
        &'static mut Transform,
        &'static mut MeshMaterial3d<StandardMaterial>,
    ),
    F,
>;

/// Moves and recolors one part in place.
fn restyle<F: bevy::ecs::query::QueryFilter>(
    parts: &mut Parts<F>,
    entity: Entity,
    transform: Transform,
    material: &Handle<StandardMaterial>,
) {
    if let Ok((mut t, mut m)) = parts.get_mut(entity) {
        *t = transform;
        if m.0 != *material {
            m.0 = material.clone();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_feed(
    mut commands: Commands,
    feed: Option<Res<Feed>>,
    assets: Option<Res<TowerAssets>>,
    mut grid: ResMut<Grid>,
    mut body_parts: Parts<With<Tower>>,
    mut lid_parts: Parts<(With<LidOf>, Without<Tower>)>,
    mut cameras: Query<&mut OrbitCamera>,
) {
    let (Some(feed), Some(assets)) = (feed, assets) else {
        return;
    };
    let Ok(rx) = feed.0.lock() else { return };
    for _ in 0..EVENTS_PER_FRAME {
        let event = match rx.try_recv() {
            Ok(event) => event,
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => return,
        };
        match event {
            FeedEvent::Reset { columns, towers } => {
                for placed in grid.towers.values() {
                    placed.despawn(&mut commands);
                }
                let count = u32::try_from(towers.len()).unwrap_or(u32::MAX);
                *grid = Grid::laid_out(columns, count, grid.fitted);
                for (slot, spec) in (0..).zip(&towers) {
                    spawn(&mut commands, &assets, &mut grid, spec, slot);
                }
                if !grid.fitted && !towers.is_empty() {
                    grid.fitted = true;
                    if let Ok(mut orbit) = cameras.single_mut() {
                        let corner = grid.position(0).abs() + PITCH;
                        orbit.target = Vec3::ZERO;
                        orbit.distance = corner.length() * 1.6;
                        orbit.clamp_limits();
                    }
                }
            }
            FeedEvent::Upsert(specs) => {
                for spec in &specs {
                    if let Some(placed) = grid.towers.get(&spec.id) {
                        let at = grid.position(placed.slot);
                        let body = &assets.bodies[spec.category];
                        let lid = &assets.lids[spec.category];
                        restyle(&mut body_parts, placed.body, body_transform(at, spec), body);
                        restyle(&mut lid_parts, placed.lid, lid_transform(at, spec), lid);
                    } else {
                        let slot = grid.take_slot();
                        spawn(&mut commands, &assets, &mut grid, spec, slot);
                    }
                }
            }
            FeedEvent::Remove(ids) => {
                for id in ids {
                    if let Some(placed) = grid.towers.remove(&id) {
                        placed.despawn(&mut commands);
                        grid.free.insert(placed.slot);
                    }
                }
            }
        }
    }
}

fn spawn(
    commands: &mut Commands,
    assets: &TowerAssets,
    grid: &mut Grid,
    spec: &TowerSpec,
    slot: u32,
) {
    let at = grid.position(slot);
    let lid = commands
        .spawn((
            LidOf,
            Mesh3d(assets.cube.clone()),
            MeshMaterial3d(assets.lids[spec.category].clone()),
            lid_transform(at, spec),
        ))
        .id();
    let body = commands
        .spawn((
            Tower { id: spec.id },
            Mesh3d(assets.cube.clone()),
            MeshMaterial3d(assets.bodies[spec.category].clone()),
            body_transform(at, spec),
        ))
        .id();
    grid.towers.insert(spec.id, Placed { body, lid, slot });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_reuse_the_lowest_freed_slot() {
        let mut grid = Grid::laid_out(4, 6, false);
        grid.free.extend([4, 1]);
        assert_eq!(grid.take_slot(), 1);
        assert_eq!(grid.take_slot(), 4);
        assert_eq!(grid.take_slot(), 6);
    }

    #[test]
    fn should_keep_every_slot_in_place_as_the_grid_grows() {
        let mut grid = Grid::laid_out(2, 4, false);
        let before: Vec<Vec2> = (0..4).map(|slot| grid.position(slot)).collect();
        for _ in 0..3 {
            grid.take_slot();
        }
        let after: Vec<Vec2> = (0..4).map(|slot| grid.position(slot)).collect();
        assert_eq!(after, before);
    }

    #[test]
    fn should_center_the_grid_on_the_origin() {
        let grid = Grid::laid_out(2, 4, false);
        let corners = [grid.position(0), grid.position(3)];
        assert_eq!(corners[0], -corners[1]);
    }
}

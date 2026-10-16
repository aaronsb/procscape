//! Core lines (ADR-304 decision 6, ADR-305 §8): a hairline from each running or selected
//! process's riser spot straight down to the ground plane, then straight to the apex of the
//! core its main thread last ran on.
//!
//! All of them are one retained gizmo, 1.5 px at any distance. It is built again when the cores
//! the feed sends change (their lines, but also their busy shares and counts), when a tower
//! with a line moves, when the cores are laid out again, or when the selection changes: at
//! most once a tick, and in practice about once a tick on a live host, since load moves every
//! tick. Never per frame, and each build is a few short line strips.

use std::collections::HashMap;

use bevy::{gizmos::retained::Gizmo, prelude::*};
use procscape_layout::FLOOR_HEIGHT;
use procscape_protocol::ProcessId;

use super::{Cores, DrawnCores};
use crate::{beams::shape::riser_spot, palette, select::Selected, towers::Tower};

/// A hairline's width, in pixels (ADR-304 decision 6).
pub const WIDTH: f32 = 1.5;
/// A hairline's strength in its process's category colour, unless its process is selected
/// (SPEC §12's family lines).
pub const ALPHA: f32 = 0.4;

/// The core lines' gizmo, holding its asset.
#[derive(Component)]
pub(super) struct CoreLineGizmo(Handle<GizmoAsset>);

pub(super) fn setup(mut commands: Commands, mut assets: ResMut<Assets<GizmoAsset>>) {
    let handle = assets.add(GizmoAsset::default());
    commands.spawn((
        CoreLineGizmo(handle.clone()),
        Gizmo {
            handle,
            line_config: GizmoLineConfig {
                width: WIDTH,
                ..default()
            },
            ..default()
        },
        Transform::default(),
    ));
}

/// A core line's points: from `tower`'s riser spot on its floor, down to the ground plane when
/// it stands above it, then to `apex`.
#[must_use]
pub fn path(tower: &Tower, apex: Vec3) -> Vec<Vec3> {
    let spot = riser_spot(Vec2::new(tower.at.at.x, tower.at.at.y), tower.at.floor);
    let ground = Vec3::new(spot.x, 0.0, spot.y);
    #[allow(clippy::cast_precision_loss)]
    let start = ground + Vec3::Y * (tower.at.floor as f32 * FLOOR_HEIGHT);
    if tower.at.floor == 0 {
        vec![ground, apex]
    } else {
        vec![start, ground, apex]
    }
}

/// Each line to draw, with its colour: one per line whose tower stands and whose core is drawn.
#[must_use]
pub fn lines<'a>(
    cores: &Cores,
    drawn: &DrawnCores,
    selected: Option<ProcessId>,
    towers: impl Iterator<Item = &'a Tower>,
) -> Vec<(Vec<Vec3>, Color)> {
    let towers: HashMap<ProcessId, &Tower> = towers.map(|t| (t.id, t)).collect();
    cores
        .lines
        .iter()
        .filter_map(|line| {
            let tower = towers.get(&line.id)?;
            let apex = drawn.get(line.cpu)?.apex();
            let alpha = if Some(line.id) == selected {
                1.0
            } else {
                ALPHA
            };
            let color = palette::CATEGORIES[tower.category].with_alpha(alpha);
            Some((path(tower, apex), color))
        })
        .collect()
}

/// Builds the lines' gizmo again when what places or colours a line changed.
pub(super) fn follow(
    cores: Res<Cores>,
    drawn: Res<DrawnCores>,
    selected: Res<Selected>,
    towers: Query<&Tower>,
    retowered: Query<&Tower, Changed<Tower>>,
    gizmo: Query<&CoreLineGizmo>,
    mut assets: ResMut<Assets<GizmoAsset>>,
) {
    let moved = retowered
        .iter()
        .any(|t| cores.lines.binary_search_by_key(&t.id, |l| l.id).is_ok());
    if !cores.is_changed() && !drawn.is_changed() && !selected.is_changed() && !moved {
        return;
    }
    let Ok(CoreLineGizmo(handle)) = gizmo.single() else {
        return;
    };
    let Some(mut asset) = assets.get_mut(handle) else {
        return;
    };
    let mut built = GizmoAsset::default();
    for (points, color) in lines(&cores, &drawn, selected.0.map(|s| s.id), towers.iter()) {
        built.linestrip(points, color);
    }
    *asset = built;
}

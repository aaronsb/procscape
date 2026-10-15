//! Prototype: one shadowless point light per tower, placed beside it on the side away from
//! the sun, so each tower carries its own fill. Spawned as a child of the tower's root, it
//! moves with the tower on Rearrange and despawns with it.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::{
    hulls::HullLabels,
    scene::Fill,
    towers::{Extent, FeedApplied, Tower},
};

/// Marks a tower's own fill light.
#[derive(Component)]
pub struct TowerLight;

/// Keeps a light by each tower that should have one.
pub struct TowerFillPlugin;

impl Plugin for TowerFillPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, light_towers.after(FeedApplied));
    }
}

/// Luminous power for `lux` at `distance`, in Bevy's lumens.
pub fn lumens(lux: f32, distance: f32) -> f32 {
    lux * 4.0 * std::f32::consts::PI * distance * distance
}

fn light_towers(
    mut commands: Commands,
    fill: Res<Fill>,
    hulls: Res<HullLabels>,
    towers: Query<(Entity, &Tower, &Extent)>,
    mut lights: Query<&mut Transform, With<TowerLight>>,
    mut lit: Local<HashMap<Entity, Entity>>,
) {
    if fill.towers <= 0.0 && fill.singles <= 0.0 {
        return;
    }
    lit.retain(|root, _| towers.contains(*root));
    let away = -fill.sun_dir().with_y(0.0).normalize_or_zero();
    for (root, tower, extent) in &towers {
        let lux = if fill.towers > 0.0 {
            fill.towers
        } else if hulls.hulled.contains(&tower.id) {
            0.0
        } else {
            fill.singles
        };
        let gap = 3.0;
        let at = away * (extent.width * 0.5 + gap) + Vec3::Y * (extent.height * 0.5);
        match (lit.get(&root), lux > 0.0) {
            (Some(&light), true) => {
                if let Ok(mut t) = lights.get_mut(light)
                    && t.translation != at
                {
                    t.translation = at;
                }
            }
            (Some(&light), false) => {
                commands.entity(light).despawn();
                lit.remove(&root);
            }
            (None, true) => {
                let light = commands
                    .spawn((
                        TowerLight,
                        PointLight {
                            intensity: lumens(lux, gap + 1.0),
                            range: fill.tower_range,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_translation(at),
                        ChildOf(root),
                    ))
                    .id();
                lit.insert(root, light);
            }
            (None, false) => {}
        }
    }
}

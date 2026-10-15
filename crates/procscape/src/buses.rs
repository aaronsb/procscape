//! Buses between towers (SPEC §9, ADR-301): routes every known relation and draws it as
//! boxes of the shared faceted material.

use std::collections::HashMap;

use bevy::{mesh::MeshTag, prelude::*};

use crate::{
    faceted::{self, Faceted},
    palette,
    routes::{self, Endpoint, Kind, Part, Relation},
    towers::{FeedApplied, Tower},
};

/// Margin of a tower's selection box around its widest box; a bus ends on that box.
const BOX_MARGIN: f32 = 0.3;
/// How far a bus's color is drawn toward the floor, so buses stay quiet under the towers.
const MUTE: f32 = 0.45;

/// The relations to draw; the feed sets them.
#[derive(Resource, Default, PartialEq)]
pub struct Relations(pub Vec<Relation>);

/// Marks a bus box.
#[derive(Component)]
struct Bus;

/// Keeps the buses in step with the towers and relations.
pub struct BusPlugin;

impl Plugin for BusPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Relations>()
            .add_systems(Update, follow.after(FeedApplied));
    }
}

/// The color of a bus of `category` and `kind`, or of a tray rail, as sRGB bytes.
fn color(part: Part) -> [u8; 3] {
    let base = match part {
        Part::Bus { category, kind } => {
            let c = palette::CATEGORIES[category % palette::CATEGORIES.len()];
            // Kinds differ in brightness until patterns arrive with the swept meshes.
            let lift = match kind {
                Kind::Unix => 0.0,
                Kind::Pipe => 0.1,
                Kind::Inet => 0.2,
                Kind::Shared => -0.1,
            };
            c.mix(&palette::FLOOR, (MUTE - lift).clamp(0.0, 1.0))
        }
        Part::Rail => palette::GRID,
    };
    let [r, g, b, _] = base.to_srgba().to_u8_array();
    [r, g, b]
}

/// Reroutes everything when a tower or the relations change. Routing is a global pass over
/// every relation (ADR-301 consequences); the prototype simply replaces every box.
fn follow(
    mut commands: Commands,
    faceted: Res<Faceted>,
    relations: Res<Relations>,
    towers: Query<&Tower>,
    changed: Query<(), Changed<Tower>>,
    existing: Query<Entity, With<Bus>>,
) {
    if !relations.is_changed() && changed.is_empty() {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let ends: HashMap<_, _> = towers
        .iter()
        .map(|t| {
            (
                t.id,
                Endpoint {
                    at: Vec3::new(t.at.at.x, 0.0, t.at.at.y),
                    floor: t.at.floor,
                    half: t.width * 0.5 + BOX_MARGIN,
                    top: t.height + BOX_MARGIN,
                    category: t.category,
                },
            )
        })
        .collect();
    for piece in routes::route(&ends, &relations.0) {
        commands.spawn((
            Bus,
            Mesh3d(faceted.cube.clone()),
            MeshMaterial3d(faceted.solid.clone()),
            MeshTag::new(faceted::tag_value(color(piece.part), 0)),
            Transform::from_translation(piece.centre).with_scale(piece.size),
        ));
    }
}

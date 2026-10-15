//! Buses between towers (SPEC §9, ADR-301): routes every known relation, sweeps each into
//! one band with rounded bends, and draws the bands of each kind and category as one mesh of
//! the shared faceted material, with the trays' rails as thin boxes.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, MeshTag, PrimitiveTopology},
    prelude::*,
};

use crate::{
    faceted::{self, Faceted},
    palette,
    routes::{self, Endpoint, Group, Kind, Relation, TRUNK_AT},
    sweep::MeshData,
    towers::{FeedApplied, Tower},
};

/// Margin of a tower's selection box around its widest box; a bus ends on that box.
const BOX_MARGIN: f32 = 0.3;
/// How far a bus's color is drawn toward the floor, so buses stay quiet under the towers.
const MUTE: f32 = 0.45;

/// The relations to draw; the feed sets them.
#[derive(Resource, Default, PartialEq)]
pub struct Relations(pub Vec<Relation>);

/// How buses are drawn: groups this large sharing a port or a stretch of tray collapse into
/// one ruled trunk, a level of detail for processes with more buses than the scene can show
/// one by one.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusStyle {
    /// The trunk threshold.
    pub trunk_at: usize,
}

impl Default for BusStyle {
    fn default() -> Self {
        Self { trunk_at: TRUNK_AT }
    }
}

/// Marks an entity drawing buses or rails.
#[derive(Component)]
struct Bus;

/// Keeps the buses in step with the towers and relations.
pub struct BusPlugin;

impl Plugin for BusPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Relations>()
            .init_resource::<BusStyle>()
            .add_systems(Update, follow.after(FeedApplied));
    }
}

/// The color of a bus of `group` as sRGB bytes. Kinds differ in brightness until their
/// patterns are drawn.
fn color((kind, category): Group) -> [u8; 3] {
    let c = palette::CATEGORIES[category % palette::CATEGORIES.len()];
    let lift = match kind {
        Kind::Unix => 0.0,
        Kind::Pipe => 0.1,
        Kind::Inet => 0.2,
        Kind::Shared => -0.1,
    };
    let [r, g, b, _] = c
        .mix(&palette::FLOOR, (MUTE - lift).clamp(0.0, 1.0))
        .to_srgba()
        .to_u8_array();
    [r, g, b]
}

fn mesh(data: MeshData) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, data.lanes)
    .with_inserted_indices(Indices::U32(data.indices))
}

/// Reroutes everything when a tower, the relations or the style change. Routing is a global
/// pass over every relation (ADR-301 consequences); the meshes are simply rebuilt.
#[allow(clippy::too_many_arguments)]
fn follow(
    mut commands: Commands,
    faceted: Res<Faceted>,
    mut meshes: ResMut<Assets<Mesh>>,
    relations: Res<Relations>,
    style: Res<BusStyle>,
    towers: Query<&Tower>,
    changed: Query<(), Changed<Tower>>,
    existing: Query<Entity, With<Bus>>,
) {
    if !relations.is_changed() && !style.is_changed() && changed.is_empty() {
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
    let routing = routes::route(&ends, &relations.0, style.trunk_at);
    let mut groups: HashMap<Group, MeshData> = HashMap::new();
    for strand in &routing.strands {
        groups
            .entry(strand.group)
            .or_default()
            .sweep(&strand.points, &strand.counts);
    }
    for (group, data) in groups {
        commands.spawn((
            Bus,
            Mesh3d(meshes.add(mesh(data))),
            MeshMaterial3d(faceted.solid.clone()),
            MeshTag::new(faceted::tag_value(color(group), 0)),
            Transform::IDENTITY,
        ));
    }
    let [r, g, b, _] = palette::GRID.to_srgba().to_u8_array();
    for rail in routing.rails {
        commands.spawn((
            Bus,
            Mesh3d(faceted.cube.clone()),
            MeshMaterial3d(faceted.solid.clone()),
            MeshTag::new(faceted::tag_value([r, g, b], 0)),
            Transform::from_translation(rail.centre).with_scale(rail.size),
        ));
    }
}

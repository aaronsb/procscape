//! Drawing the sky: every cloud's filled squares as one translucent mesh and every outline and
//! ruling as one line mesh, both refilled under the same handles when a cloud changes; and each
//! endpoint as an entity of one of two shared meshes, the ball and the cup, in the shared
//! faceted material tagged steel, moved in place as it grows.
//!
//! A full table can hold 4,096 endpoints, so endpoints are spawned at most
//! [`SPAWN_PER_FRAME`] a frame, nearest the camera first; the rest wait for the next frames.
//! An endpoint that leaves is despawned at once.

use std::collections::{HashMap, HashSet};

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, MeshTag, PrimitiveTopology},
    prelude::*,
};
use procscape_protocol::Role;

use super::{
    BALL, CUP, DrawnSky,
    book::{RULE, SQUARE},
};
use crate::{
    camera::OrbitCamera,
    faceted::{self, Faceted},
    palette::STEEL,
    terminals::ball_mesh,
};

/// Most endpoints spawned in one frame, so a full table arriving at once never stalls a frame.
pub const SPAWN_PER_FRAME: usize = 64;
/// A filled square's opacity: ADR-306's hull fill.
pub const FILL_ALPHA: f32 = 0.06;
/// A cloud outline's opacity: ADR-306's edge at 0.45.
pub const EDGE_ALPHA: f32 = 0.45;
/// The ruling's opacity inside a filled square.
pub const RULE_ALPHA: f32 = 0.18;
/// How far the outlines stand over the fill, so neither fights the other.
const LIFT: f32 = 0.01;
/// A cup's wall and floor thickness, as a share of its side.
const CUP_WALL: f32 = 0.12;
/// A cup's height, as a share of its side.
const CUP_HEIGHT: f32 = 0.6;

/// The sky's shared meshes and materials.
#[derive(Resource)]
pub(super) struct SkyAssets {
    ball: Handle<Mesh>,
    cup: Handle<Mesh>,
    fill: Handle<Mesh>,
    edges: Handle<Mesh>,
    rules: Handle<Mesh>,
}

/// Marks an endpoint's entity.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct EndpointPart(pub u32);

/// A square cup of unit side, mouth up, standing on the origin: a floor and four walls.
fn cup_mesh() -> Mesh {
    let (w, h) = (CUP_WALL, CUP_HEIGHT);
    let pieces = [
        (Vec3::new(0.0, w * 0.5, 0.0), Vec3::new(1.0, w, 1.0)),
        (Vec3::new(0.0, h * 0.5, 0.5 - w * 0.5), Vec3::new(1.0, h, w)),
        (
            Vec3::new(0.0, h * 0.5, -0.5 + w * 0.5),
            Vec3::new(1.0, h, w),
        ),
        (
            Vec3::new(0.5 - w * 0.5, h * 0.5, 0.0),
            Vec3::new(w, h, 1.0 - 2.0 * w),
        ),
        (
            Vec3::new(-0.5 + w * 0.5, h * 0.5, 0.0),
            Vec3::new(w, h, 1.0 - 2.0 * w),
        ),
    ];
    let mut pieces = pieces
        .into_iter()
        .map(|(centre, size)| Cuboid::from_size(size).mesh().build().translated_by(centre));
    let mut mesh = pieces.next().expect("a cup has a floor");
    for piece in pieces {
        // Every piece is a cuboid with the same attributes, so they always merge.
        let _ = mesh.merge(&piece);
    }
    mesh
}

fn empty(topology: PrimitiveTopology) -> Mesh {
    Mesh::new(topology, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new())
}

pub(super) fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut material = |alpha: f32| {
        materials.add(StandardMaterial {
            base_color: STEEL.with_alpha(alpha),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            double_sided: true,
            cull_mode: None,
            ..default()
        })
    };
    let (fill_material, edge_material, rule_material) = (
        material(FILL_ALPHA),
        material(EDGE_ALPHA),
        material(RULE_ALPHA),
    );
    let assets = SkyAssets {
        ball: meshes.add(ball_mesh()),
        cup: meshes.add(cup_mesh()),
        fill: meshes.add(empty(PrimitiveTopology::TriangleList)),
        edges: meshes.add(empty(PrimitiveTopology::LineList)),
        rules: meshes.add(empty(PrimitiveTopology::LineList)),
    };
    for (mesh, material) in [
        (&assets.fill, fill_material),
        (&assets.edges, edge_material),
        (&assets.rules, rule_material),
    ] {
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            Transform::default(),
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
    commands.insert_resource(assets);
}

/// Points of a mesh, three floats each.
type Points = Vec<[f32; 3]>;

/// The filled squares' triangles, every square's outline where it borders no square of its
/// own cloud, and the ruling inside filled squares, on the sky's deck.
fn cloud_geometry(sky: &DrawnSky) -> (Points, Points, Points) {
    let (mut fill, mut edges, mut rules) = (Vec::new(), Vec::new(), Vec::new());
    let deck = sky.deck;
    for cloud in &sky.clouds {
        let cells: HashSet<IVec2> = cloud.squares.iter().map(|s| s.cell).collect();
        for square in &cloud.squares {
            let origin = square.cell.as_vec2() * SQUARE;
            let corner = |dx: f32, dz: f32| [origin.x + dx, deck, origin.y + dz];
            if square.endpoints > 0 {
                let [a, b, c, d] = [
                    corner(0.0, 0.0),
                    corner(SQUARE, 0.0),
                    corner(SQUARE, SQUARE),
                    corner(0.0, SQUARE),
                ];
                fill.extend([a, b, c, a, c, d]);
                for k in 1..4 {
                    #[allow(clippy::cast_precision_loss)]
                    let along = RULE * k as f32;
                    rules.extend([corner(along, 0.0), corner(along, SQUARE)]);
                    rules.extend([corner(0.0, along), corner(SQUARE, along)]);
                }
            }
            let lift = |mut p: [f32; 3]| {
                p[1] += LIFT;
                p
            };
            // An empty square's every side is drawn, so its outline shows inside the cloud.
            let outline_all = square.endpoints == 0;
            let sides = [
                (IVec2::NEG_Y, (0.0, 0.0), (SQUARE, 0.0)),
                (IVec2::X, (SQUARE, 0.0), (SQUARE, SQUARE)),
                (IVec2::Y, (SQUARE, SQUARE), (0.0, SQUARE)),
                (IVec2::NEG_X, (0.0, SQUARE), (0.0, 0.0)),
            ];
            for (side, (ax, az), (bx, bz)) in sides {
                if outline_all || !cells.contains(&(square.cell + side)) {
                    edges.extend([lift(corner(ax, az)), lift(corner(bx, bz))]);
                }
            }
        }
    }
    (fill, edges, rules)
}

/// Draws the clouds again when they change, and keeps one entity per endpoint, spawning at
/// most [`SPAWN_PER_FRAME`] a frame, nearest the camera first.
#[allow(clippy::too_many_arguments)]
pub(super) fn follow(
    mut commands: Commands,
    assets: Option<Res<SkyAssets>>,
    faceted: Res<Faceted>,
    sky: Res<DrawnSky>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut parts: Query<(Entity, &EndpointPart, &mut Transform)>,
    cameras: Query<&GlobalTransform, With<OrbitCamera>>,
    mut pending: Local<bool>,
) {
    let Some(assets) = assets else { return };
    if !sky.is_changed() && !*pending {
        return;
    }
    if sky.is_changed() {
        let (fill, edges, rules) = cloud_geometry(&sky);
        for (handle, positions, topology) in [
            (&assets.fill, fill, PrimitiveTopology::TriangleList),
            (&assets.edges, edges, PrimitiveTopology::LineList),
            (&assets.rules, rules, PrimitiveTopology::LineList),
        ] {
            let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
            let count = u32::try_from(positions.len()).unwrap_or(u32::MAX);
            let mesh = Mesh::new(topology, RenderAssetUsages::RENDER_WORLD)
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
                .with_inserted_indices(Indices::U32((0..count).collect()));
            let _ = meshes.insert(handle, mesh);
        }
    }
    let place = |e: &super::DrawnEndpoint| {
        let across = match e.key.role {
            Role::Service => BALL,
            Role::Client => CUP,
        } * e.scale;
        let lift = if e.key.role == Role::Service {
            across * 0.5
        } else {
            0.0
        };
        Transform::from_translation(e.vertex + Vec3::Y * lift).with_scale(Vec3::splat(across))
    };
    let mut standing: HashMap<u32, Entity> = HashMap::new();
    for (entity, part, mut transform) in &mut parts {
        match sky.endpoint(part.0) {
            Some(e) => {
                transform.set_if_neq(place(e));
                standing.insert(part.0, entity);
            }
            None => commands.entity(entity).despawn(),
        }
    }
    let eye = cameras
        .single()
        .map_or(Vec3::ZERO, GlobalTransform::translation);
    let mut missing: Vec<&super::DrawnEndpoint> = sky
        .endpoints
        .iter()
        .filter(|e| !standing.contains_key(&e.id))
        .collect();
    missing.sort_by(|a, b| {
        a.vertex
            .distance_squared(eye)
            .total_cmp(&b.vertex.distance_squared(eye))
    });
    *pending = missing.len() > SPAWN_PER_FRAME;
    let [r, g, b, _] = STEEL.to_srgba().to_u8_array();
    let steel = MeshTag::new(faceted::tag_value([r, g, b], 0));
    for e in missing.into_iter().take(SPAWN_PER_FRAME) {
        let mesh = match e.key.role {
            Role::Service => assets.ball.clone(),
            Role::Client => assets.cup.clone(),
        };
        commands.spawn((
            EndpointPart(e.id),
            Mesh3d(mesh),
            MeshMaterial3d(faceted.solid.clone()),
            steel.clone(),
            place(e),
            NotShadowCaster,
        ));
    }
}

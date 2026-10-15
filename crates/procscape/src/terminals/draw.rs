//! Drawing terminals (ADR-303 decisions 2 to 4): each process's row placed against the
//! routed bands and rails, its end-pieces and stubs, and their labels.

use std::collections::{BTreeMap, HashMap};

use bevy::{
    gizmos::{config::GizmoLineStyle, retained::Gizmo},
    mesh::MeshTag,
    pbr::ExtendedMaterial,
    prelude::*,
};
use procscape_layout::FLOOR_HEIGHT;
use procscape_protocol::ProcessId;

use super::{
    Lingering, Shape, Terminal, TerminalLabel, TerminalLabels,
    ball::ball_mesh,
    class::CLOUD,
    place::{Face, Obstacles, Placed, place},
};
use crate::{
    buses::{self, Routed},
    faceted::{self, Faceted, FacetedMaterial, Facets, Pattern},
    routes::Kind,
    sweep::MeshData,
    towers::Tower,
};

/// The dashed box's line width, in pixels.
const DASH_WIDTH_PX: f32 = 1.5;
/// A dash's length, in pixels.
const DASH_PX: f32 = 6.0;
/// The gap between dashes, in pixels.
const DASH_GAP_PX: f32 = 4.0;
/// The neutral grey of an unplaced cloud, as sRGB bytes.
pub const CLOUD_GREY: [u8; 3] = [0x8a, 0x95, 0xa0];
/// An unplaced terminal's plain stub, as sRGB bytes: its sockets are of no known kind.
pub const UNPLACED_STUB: [u8; 3] = [0x5d, 0x68, 0x73];
/// How opaque the cloud is.
const CLOUD_ALPHA: f32 = 0.3;
/// A label's anchor over its end-piece.
const LABEL_LIFT: f32 = 0.3;

/// The meshes and materials terminals share.
#[derive(Resource)]
pub(super) struct TerminalAssets {
    ball: Handle<Mesh>,
    /// The ball's material: matte, so a facet facing the key light (which follows the
    /// camera) shows no flat white highlight.
    matte: Handle<FacetedMaterial>,
    cloud: Handle<FacetedMaterial>,
    dashes: Handle<GizmoAsset>,
}

/// Marks an entity drawing terminals.
#[derive(Component)]
pub(super) struct TerminalPart;

/// The entity drawing every dashed box.
#[derive(Component)]
pub(super) struct DashedBoxes;

pub(super) fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FacetedMaterial>>,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
) {
    let assets = TerminalAssets {
        ball: meshes.add(ball_mesh()),
        matte: materials.add(ExtendedMaterial {
            base: StandardMaterial {
                perceptual_roughness: 0.9,
                reflectance: 0.2,
                ..default()
            },
            extension: Facets::default(),
        }),
        cloud: materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: Color::srgba(1.0, 1.0, 1.0, CLOUD_ALPHA),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.9,
                reflectance: 0.2,
                ..default()
            },
            extension: Facets::default(),
        }),
        dashes: gizmos.add(GizmoAsset::default()),
    };
    commands.spawn((DashedBoxes, Transform::default()));
    commands.insert_resource(assets);
}

/// Places and draws every terminal again when the terminals, the routing or a tower change.
#[allow(clippy::too_many_arguments)]
pub(super) fn follow(
    mut commands: Commands,
    faceted: Res<Faceted>,
    assets: Res<TerminalAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut gizmo_assets: ResMut<Assets<GizmoAsset>>,
    lingering: Res<Lingering>,
    routed: Res<Routed>,
    towers: Query<&Tower>,
    changed: Query<(), Changed<Tower>>,
    existing: Query<Entity, With<TerminalPart>>,
    boxes: Query<(Entity, Has<Gizmo>), With<DashedBoxes>>,
    mut labels: ResMut<TerminalLabels>,
) {
    if !lingering.is_changed() && !routed.is_changed() && changed.is_empty() {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let by_id: HashMap<ProcessId, &Tower> = towers.iter().map(|t| (t.id, t)).collect();
    let obstacles = Obstacles::new(&routed.0);
    let mut rows: BTreeMap<ProcessId, Vec<&Terminal>> = BTreeMap::new();
    for (id, terminal) in lingering.shown() {
        rows.entry(id).or_default().push(terminal);
    }
    let mut stubs: HashMap<(Option<Kind>, usize), MeshData> = HashMap::new();
    let mut dashes = GizmoAsset::default();
    let mut boxes_drawn = false;
    labels.0.clear();
    for (id, row) in rows {
        let Some(tower) = by_id.get(&id) else {
            continue;
        };
        let floor_y = tower.at.floor as f32 * FLOOR_HEIGHT;
        let face = Face {
            at: Vec3::new(tower.at.at.x, floor_y, tower.at.at.y),
            half: tower.width * 0.5 + buses::BOX_MARGIN,
            top: tower.height + buses::BOX_MARGIN,
        };
        let colour = buses::color(tower.category);
        for (terminal, placed) in row
            .iter()
            .zip(place(face, tower.at.floor, &row, &obstacles))
        {
            for (kind, line) in &placed.stubs {
                let data = stubs.entry((*kind, tower.category)).or_default();
                data.sweep(line, &vec![1; line.len() - 1], &[]);
            }
            let shape = terminal.class.shape();
            boxes_drawn |= shape == Shape::DashedBox;
            end_piece(&mut commands, &assets, &mut dashes, shape, &placed, colour);
            labels.0.push(TerminalLabel {
                text: terminal.label.clone(),
                anchor: placed.base + Vec3::Y * (placed.size.y + LABEL_LIFT),
                category: tower.category,
                id,
            });
        }
    }
    for ((kind, category), data) in stubs {
        let (colour, pattern) = match kind {
            Some(kind) => (buses::color(category), buses::pattern(kind)),
            None => (UNPLACED_STUB, Pattern::Solid),
        };
        commands.spawn((
            TerminalPart,
            Mesh3d(meshes.add(buses::mesh(data))),
            MeshMaterial3d(faceted.solid.clone()),
            MeshTag::new(faceted::tag_value(colour, pattern.bits())),
            Transform::IDENTITY,
        ));
    }
    let _ = gizmo_assets.insert(&assets.dashes, dashes);
    if let Ok((entity, drawn)) = boxes.single() {
        if boxes_drawn && !drawn {
            let (width, dash, gap) = (DASH_WIDTH_PX, DASH_PX, DASH_GAP_PX);
            commands.entity(entity).insert(Gizmo {
                handle: assets.dashes.clone(),
                line_config: GizmoLineConfig {
                    width,
                    style: GizmoLineStyle::Dashed {
                        gap_scale: gap / width,
                        line_scale: dash / width,
                    },
                    ..default()
                },
                ..default()
            });
        } else if !boxes_drawn && drawn {
            commands.entity(entity).remove::<Gizmo>();
        }
    }
}

/// Draws one end-piece: spawns a ball or a cloud's lobes, or adds a box's twelve edges to the
/// dashed boxes' gizmo.
fn end_piece(
    commands: &mut Commands,
    assets: &TerminalAssets,
    dashes: &mut GizmoAsset,
    shape: Shape,
    placed: &Placed,
    colour: [u8; 3],
) {
    let centre = placed.base + Vec3::Y * placed.size.y * 0.5;
    match shape {
        Shape::Ball => {
            commands.spawn((
                TerminalPart,
                Mesh3d(assets.ball.clone()),
                MeshMaterial3d(assets.matte.clone()),
                MeshTag::new(faceted::tag_value(colour, 0)),
                Transform::from_translation(centre).with_scale(placed.size),
            ));
        }
        Shape::DashedBox => {
            let [r, g, b] = buses::ink(colour);
            dashes.cube(
                Transform::from_translation(centre).with_scale(placed.size),
                Color::srgb_u8(r, g, b),
            );
        }
        Shape::Cloud => {
            let k = placed.size.x / CLOUD.x;
            for (offset, radius) in CLOUD_LOBES {
                commands.spawn((
                    TerminalPart,
                    Mesh3d(assets.ball.clone()),
                    MeshMaterial3d(assets.cloud.clone()),
                    MeshTag::new(faceted::tag_value(CLOUD_GREY, 0)),
                    Transform::from_translation(placed.base + Vec3::from_array(offset) * k)
                        .with_scale(Vec3::new(1.0, CLOUD_SQUASH, 1.0) * (radius * 2.0 * k)),
                ));
            }
        }
    }
}

/// The cloud's three spheres at one socket: each one's centre from the cloud's base centre
/// and its radius, overlapping into a low cloud about 1.2 across and 0.7 tall.
const CLOUD_LOBES: [([f32; 3], f32); 3] = [
    ([-0.3, 0.24, 0.05], 0.32),
    ([0.3, 0.26, -0.08], 0.32),
    ([0.0, 0.34, 0.12], 0.36),
];
/// How much the cloud's spheres are flattened, so they read as one low cloud rather than as
/// balls.
const CLOUD_SQUASH: f32 = 0.75;

//! Drawing terminals (ADR-303 decisions 2 to 4): each process's row placed against the
//! routed bands and rails, its end-pieces and stubs, and where each stands, kept up to date in
//! place (SPEC §4).
//!
//! The routed bands and rails are bucketed once per routing pass ([`Clearance`]). A row is
//! placed again only when its terminals change, its tower changes, or a routing pass moved
//! what lies in front of it; every other row keeps where it stood, so a tower no terminal
//! stands in front of never costs a placement. Each end-piece is an entity of its own, moved
//! and restyled in place; the stubs of each kind and category are one mesh, refilled under
//! the same handle when a stub of theirs moves; every dashed box is a line in one gizmo.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    time::Instant,
};

use bevy::{
    gizmos::{config::GizmoLineStyle, retained::Gizmo},
    mesh::MeshTag,
    pbr::ExtendedMaterial,
    prelude::*,
};
use procscape_layout::FLOOR_HEIGHT;
use procscape_protocol::ProcessId;

use super::{
    Class, DrawnTerminal, DrawnTerminals, Lingering, Shape, Terminal,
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
/// One bus per segment of a stub's centreline, which has at most four points.
const ONE_BUS: [u32; 3] = [1; 3];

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

/// The routed bands and rails, bucketed for placement; rebuilt with each routing pass.
#[derive(Resource, Default)]
pub(super) struct Clearance(Obstacles);

/// How much drawing terminals has cost since the viewer started, for the dev socket's
/// `state`: how often anything was drawn again, and how much of it.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct TerminalStats {
    /// Runs that drew anything again.
    pub runs: u64,
    /// Times the obstacles were bucketed: one per routing pass.
    pub obstacles: u64,
    /// Rows placed, summed over runs.
    pub rows: u64,
    /// Stub meshes filled, summed over runs.
    pub meshes: u64,
    /// End-piece entities spawned, summed over runs.
    pub spawned: u64,
    /// The last run's time, in milliseconds.
    pub ms: f32,
}

/// Which stub mesh a stub joins: its kind (none for an unplaced socket) and its tower's
/// category.
type StubKey = (Option<Kind>, usize);

/// One process's terminals as drawn: its tower's category, and each terminal where it stands.
#[derive(Debug, PartialEq)]
struct Row {
    category: usize,
    terminals: Vec<(Terminal, Placed)>,
}

impl Row {
    /// The stub meshes the row has a stub in, and whether it holds a dashed box.
    fn note(&self, changes: &mut Changes) {
        for (terminal, placed) in &self.terminals {
            changes.boxes |= terminal.class.shape() == Shape::DashedBox;
            for (kind, _) in &placed.stubs {
                changes.stubs.insert((*kind, self.category));
            }
        }
    }
}

/// What is drawn now: each process's row, each stub mesh, and each end-piece's entities.
#[derive(Resource, Default)]
pub(super) struct Drawn {
    rows: BTreeMap<ProcessId, Row>,
    stubs: HashMap<StubKey, (Entity, Handle<Mesh>)>,
    pieces: HashMap<(ProcessId, Class), Vec<Entity>>,
}

/// What placing rows again changed: the rows that differ from what was drawn, the stub
/// meshes they reach, and whether a dashed box may have moved.
#[derive(Default)]
struct Changes {
    rows: Vec<ProcessId>,
    stubs: HashSet<StubKey>,
    boxes: bool,
    placed: u64,
}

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

/// Draws again what the terminals, a routing pass or a tower holding terminals changed.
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
    retowered: Query<&Tower, Changed<Tower>>,
    mut parts: Query<(&mut Transform, &mut MeshTag), With<TerminalPart>>,
    boxes: Query<(Entity, Has<Gizmo>), With<DashedBoxes>>,
    mut clearance: ResMut<Clearance>,
    mut drawn: ResMut<Drawn>,
    mut drawn_terminals: ResMut<DrawnTerminals>,
    mut stats: ResMut<TerminalStats>,
) {
    let rerouted = routed.is_changed();
    // Only a tower with terminals in front of it moves any, as only one a bus reaches
    // reroutes the buses.
    let moved: Vec<ProcessId> = retowered
        .iter()
        .map(|t| t.id)
        .filter(|&id| lingering.holds(id))
        .collect();
    if !rerouted && !lingering.is_changed() && moved.is_empty() {
        return;
    }
    let started = Instant::now();
    if rerouted {
        clearance.0 = Obstacles::new(&routed.0);
        stats.obstacles += 1;
    }
    let mut wanted: BTreeMap<ProcessId, Vec<&Terminal>> = BTreeMap::new();
    for (id, terminal) in lingering.shown() {
        wanted.entry(id).or_default().push(terminal);
    }
    let Drawn {
        rows,
        stubs,
        pieces,
    } = &mut *drawn;
    let dirty = dirty_rows(rows, &wanted, rerouted, lingering.is_changed(), moved);
    let towers: HashMap<ProcessId, &Tower> = towers
        .iter()
        .filter(|t| dirty.contains(&t.id))
        .map(|t| (t.id, t))
        .collect();
    let changes = place_all(&dirty, &wanted, &towers, &clearance.0, rows);
    if changes.rows.is_empty() {
        return;
    }
    stats.spawned += sync_pieces(&mut commands, &assets, &mut parts, pieces, rows, &changes);
    stats.meshes += stub_meshes(&mut commands, &faceted, &mut meshes, stubs, rows, &changes);
    if changes.boxes {
        sync_dashes(&mut commands, &assets, &mut gizmo_assets, &boxes, rows);
    }
    drawn_terminals.0 = as_drawn(rows);
    stats.runs += 1;
    stats.rows += changes.placed;
    stats.ms = started.elapsed().as_secs_f32() * 1000.0;
}

/// The rows to place again: every row after a routing pass, since what lies in front of
/// each may have moved; otherwise the rows whose terminals changed or went, and those of the
/// `moved` towers.
fn dirty_rows(
    rows: &BTreeMap<ProcessId, Row>,
    wanted: &BTreeMap<ProcessId, Vec<&Terminal>>,
    rerouted: bool,
    terminals_changed: bool,
    moved: Vec<ProcessId>,
) -> BTreeSet<ProcessId> {
    let mut dirty: BTreeSet<ProcessId> = moved.into_iter().collect();
    if rerouted {
        dirty.extend(wanted.keys().chain(rows.keys()));
    } else if terminals_changed {
        for (id, want) in wanted {
            let same = rows.get(id).is_some_and(|row| {
                row.terminals.len() == want.len()
                    && row.terminals.iter().zip(want).all(|((t, _), w)| t == *w)
            });
            if !same {
                dirty.insert(*id);
            }
        }
        dirty.extend(rows.keys().filter(|id| !wanted.contains_key(id)));
    }
    dirty
}

/// Places each dirty row in front of its tower, keeping the ones that come out as they were
/// drawn. A row whose process has no tower yet, or no terminals left, is not drawn; ends that
/// arrive before their tower are placed once it stands.
#[allow(clippy::cast_precision_loss)]
fn place_all(
    dirty: &BTreeSet<ProcessId>,
    wanted: &BTreeMap<ProcessId, Vec<&Terminal>>,
    towers: &HashMap<ProcessId, &Tower>,
    obstacles: &Obstacles,
    rows: &mut BTreeMap<ProcessId, Row>,
) -> Changes {
    let mut changes = Changes::default();
    for id in dirty {
        let row = wanted
            .get(id)
            .zip(towers.get(id))
            .map(|(terminals, tower)| {
                changes.placed += 1;
                let face = Face {
                    at: Vec3::new(
                        tower.at.at.x,
                        tower.at.floor as f32 * FLOOR_HEIGHT,
                        tower.at.at.y,
                    ),
                    half: tower.width * 0.5 + buses::BOX_MARGIN,
                    top: tower.height + buses::BOX_MARGIN,
                };
                let placed = place(face, tower.at.floor, terminals, obstacles);
                Row {
                    category: tower.category,
                    terminals: terminals.iter().map(|t| (*t).clone()).zip(placed).collect(),
                }
            });
        if rows.get(id) == row.as_ref() {
            continue;
        }
        for old in rows.remove(id).iter().chain(&row) {
            old.note(&mut changes);
        }
        if let Some(row) = row {
            rows.insert(*id, row);
        }
        changes.rows.push(*id);
    }
    changes
}

/// The solid end-piece entities a terminal draws, each as its transform and tag: a ball, a
/// cloud's three lobes, or none for a dashed box, which is a gizmo's lines.
fn solids(shape: Shape, placed: &Placed, colour: [u8; 3]) -> Vec<(Transform, MeshTag)> {
    let centre = placed.base + Vec3::Y * placed.size.y * 0.5;
    match shape {
        Shape::Ball => vec![(
            Transform::from_translation(centre).with_scale(placed.size),
            MeshTag::new(faceted::tag_value(colour, 0)),
        )],
        Shape::DashedBox => Vec::new(),
        Shape::Cloud => {
            let k = placed.size.x / CLOUD.x;
            CLOUD_LOBES
                .iter()
                .map(|(offset, radius)| {
                    (
                        Transform::from_translation(placed.base + Vec3::from_array(*offset) * k)
                            .with_scale(Vec3::new(1.0, CLOUD_SQUASH, 1.0) * (radius * 2.0 * k)),
                        MeshTag::new(faceted::tag_value(CLOUD_GREY, 0)),
                    )
                })
                .collect()
        }
    }
}

/// Keeps the changed rows' end-pieces in step: the entities that stand are moved and
/// restyled in place, a terminal that appears spawns its own, and one that goes takes its
/// own. Returns how many entities were spawned.
fn sync_pieces(
    commands: &mut Commands,
    assets: &TerminalAssets,
    parts: &mut Query<(&mut Transform, &mut MeshTag), With<TerminalPart>>,
    pieces: &mut HashMap<(ProcessId, Class), Vec<Entity>>,
    rows: &BTreeMap<ProcessId, Row>,
    changes: &Changes,
) -> u64 {
    let mut spawned = 0;
    for &id in &changes.rows {
        let row = rows.get(&id);
        for class in Class::ALL {
            let want = row
                .and_then(|r| {
                    let (terminal, placed) = r.terminals.iter().find(|(t, _)| t.class == class)?;
                    Some(solids(
                        terminal.class.shape(),
                        placed,
                        buses::color(r.category),
                    ))
                })
                .unwrap_or_default();
            let have = pieces.remove(&(id, class)).unwrap_or_default();
            let kept = if have.len() == want.len() {
                for (&entity, (transform, tag)) in have.iter().zip(&want) {
                    if let Ok((mut t, mut m)) = parts.get_mut(entity) {
                        t.set_if_neq(*transform);
                        m.set_if_neq(tag.clone());
                    }
                }
                have
            } else {
                for entity in have {
                    commands.entity(entity).despawn();
                }
                let material = match class.shape() {
                    Shape::Cloud => &assets.cloud,
                    Shape::Ball | Shape::DashedBox => &assets.matte,
                };
                spawned += want.len() as u64;
                want.into_iter()
                    .map(|(transform, tag)| {
                        commands
                            .spawn((
                                TerminalPart,
                                Mesh3d(assets.ball.clone()),
                                MeshMaterial3d(material.clone()),
                                tag,
                                transform,
                            ))
                            .id()
                    })
                    .collect()
            };
            if !kept.is_empty() {
                pieces.insert((id, class), kept);
            }
        }
    }
    spawned
}

/// Fills again the stub meshes the changed rows reach, each from every row's stubs of its
/// kind and category, under the handle it already has; a mesh left with no stubs goes, and
/// a new one spawns. Returns how many meshes were filled.
fn stub_meshes(
    commands: &mut Commands,
    faceted: &Faceted,
    meshes: &mut Assets<Mesh>,
    stubs: &mut HashMap<StubKey, (Entity, Handle<Mesh>)>,
    rows: &BTreeMap<ProcessId, Row>,
    changes: &Changes,
) -> u64 {
    let mut data: HashMap<StubKey, MeshData> = changes
        .stubs
        .iter()
        .map(|&key| (key, MeshData::default()))
        .collect();
    for row in rows.values() {
        for (_, placed) in &row.terminals {
            for (kind, line) in &placed.stubs {
                if let Some(data) = data.get_mut(&(*kind, row.category)) {
                    data.sweep(line, &ONE_BUS[..line.len() - 1], &[]);
                }
            }
        }
    }
    let mut filled = 0;
    for (key, data) in data {
        if data.positions.is_empty() {
            if let Some((entity, _)) = stubs.remove(&key) {
                commands.entity(entity).despawn();
            }
            continue;
        }
        filled += 1;
        if let Some((_, handle)) = stubs.get(&key) {
            let _ = meshes.insert(handle, buses::mesh(data));
            continue;
        }
        let (kind, category) = key;
        let (colour, pattern) = match kind {
            Some(kind) => (buses::color(category), buses::pattern(kind)),
            None => (UNPLACED_STUB, Pattern::Solid),
        };
        let handle = meshes.add(buses::mesh(data));
        let entity = commands
            .spawn((
                TerminalPart,
                Mesh3d(handle.clone()),
                MeshMaterial3d(faceted.solid.clone()),
                MeshTag::new(faceted::tag_value(colour, pattern.bits())),
                Transform::IDENTITY,
            ))
            .id();
        stubs.insert(key, (entity, handle));
    }
    filled
}

/// Draws every dashed box again as twelve dashed edges in one gizmo, in its bus's pattern
/// ink, and shows the gizmo only while a box stands.
fn sync_dashes(
    commands: &mut Commands,
    assets: &TerminalAssets,
    gizmo_assets: &mut Assets<GizmoAsset>,
    boxes: &Query<(Entity, Has<Gizmo>), With<DashedBoxes>>,
    rows: &BTreeMap<ProcessId, Row>,
) {
    let mut dashes = GizmoAsset::default();
    let mut any = false;
    for row in rows.values() {
        let [r, g, b] = buses::ink(buses::color(row.category));
        for (terminal, placed) in &row.terminals {
            if terminal.class.shape() == Shape::DashedBox {
                any = true;
                let centre = placed.base + Vec3::Y * placed.size.y * 0.5;
                dashes.cube(
                    Transform::from_translation(centre).with_scale(placed.size),
                    Color::srgb_u8(r, g, b),
                );
            }
        }
    }
    let _ = gizmo_assets.insert(&assets.dashes, dashes);
    let Ok((entity, shown)) = boxes.single() else {
        return;
    };
    if any && !shown {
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
    } else if !any && shown {
        commands.entity(entity).remove::<Gizmo>();
    }
}

/// Every terminal as drawn, by process and in row order.
fn as_drawn(rows: &BTreeMap<ProcessId, Row>) -> Vec<DrawnTerminal> {
    rows.iter()
        .flat_map(|(&id, row)| {
            row.terminals
                .iter()
                .map(move |(terminal, placed)| DrawnTerminal {
                    id,
                    class: terminal.class,
                    count: terminal.count,
                    text: terminal.label.clone(),
                    category: row.category,
                    base: placed.base,
                    size: placed.size,
                })
        })
        .collect()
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

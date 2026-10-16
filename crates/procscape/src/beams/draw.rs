//! Drawing beams (ADR-305 §4): each beam laid beside its tower's terminal row and up to the
//! held horizon, the beams of each category swept into one mesh of the shared faceted
//! material, and each collar as four steel bars.
//!
//! Beams are laid again whenever their counts, the horizon, a terminal row or the tower of a
//! process with a beam change, and drawn again only when that moves, resizes, recolours, adds
//! or removes one. There are tens of them on a desktop, one per process talking off the host,
//! so every beam mesh and collar is then simply rebuilt.

use std::collections::{BTreeMap, HashMap};

use bevy::{light::NotShadowCaster, mesh::MeshTag, prelude::*};
use procscape_layout::{FLOOR_HEIGHT, Horizon};
use procscape_protocol::ProcessId;

use super::{
    DrawnBeam, DrawnBeams, Rising,
    shape::{COLLAR_THICK, Row, Stand, centreline, collar_bars, depth, level, slot_x, width},
};
use crate::{
    buses,
    faceted::{self, Faceted},
    palette,
    routes::{BAND_WIDTH, Kind},
    strata::HeldHorizon,
    sweep::MeshData,
    terminals::{DrawnTerminal, DrawnTerminals},
    towers::Tower,
};

/// One bus per segment of a beam's centreline, which has at most seven points.
const ONE_BUS: [u32; 6] = [1; 6];

/// Marks an entity drawing beams or collars.
#[derive(Component)]
pub(super) struct BeamPart;

/// Lays every beam again when what places one changed. The labels, picking and the inspector
/// always take the new beams; the meshes and collars are built again only when a beam's
/// shape or colour changed or one came or went, so a count that moves within a power of two
/// rebuilds nothing.
#[allow(clippy::too_many_arguments)]
pub(super) fn follow(
    mut commands: Commands,
    faceted: Res<Faceted>,
    mut meshes: ResMut<Assets<Mesh>>,
    rising: Res<Rising>,
    horizon: Res<HeldHorizon>,
    terminals: Res<DrawnTerminals>,
    towers: Query<&Tower>,
    retowered: Query<&Tower, Changed<Tower>>,
    parts: Query<Entity, With<BeamPart>>,
    mut drawn: ResMut<DrawnBeams>,
) {
    // Only a tower with a beam beside it moves one, as only one a bus reaches reroutes buses.
    let moved = retowered.iter().any(|t| rising.holds(t.id));
    if !rising.is_changed() && !horizon.is_changed() && !terminals.is_changed() && !moved {
        return;
    }
    let beams = lay(&rising, horizon.0, &terminals.0, towers.iter());
    let same_shape = beams.len() == drawn.0.len()
        && beams.iter().zip(&drawn.0).all(|(a, b)| {
            (a.id, a.category, &a.line, a.size) == (b.id, b.category, &b.line, b.size)
        });
    drawn.0 = beams;
    if same_shape {
        return;
    }
    for entity in &parts {
        commands.entity(entity).despawn();
    }
    let mut by_category: BTreeMap<usize, MeshData> = BTreeMap::new();
    for beam in &drawn.0 {
        by_category.entry(beam.category).or_default().sweep_scaled(
            &beam.line,
            &ONE_BUS[..beam.line.len() - 1],
            &[],
            beam.size.x / BAND_WIDTH,
        );
    }
    let flags = buses::pattern(Kind::Inet).bits() | buses::arrows(Kind::Inet).bits();
    for (category, data) in by_category {
        commands.spawn((
            BeamPart,
            Mesh3d(meshes.add(buses::mesh(data))),
            MeshMaterial3d(faceted.solid.clone()),
            MeshTag::new(faceted::tag_value(buses::color(category), flags)),
            Transform::IDENTITY,
            NotShadowCaster,
        ));
    }
    let [r, g, b, _] = palette::STEEL.to_srgba().to_u8_array();
    let steel = MeshTag::new(faceted::tag_value([r, g, b], 0));
    for beam in &drawn.0 {
        let level = beam.top().y - COLLAR_THICK;
        for (centre, size) in collar_bars(beam.top().xz(), level) {
            commands.spawn((
                BeamPart,
                Mesh3d(faceted.cube.clone()),
                MeshMaterial3d(faceted.solid.clone()),
                steel.clone(),
                Transform::from_translation(centre).with_scale(size),
                NotShadowCaster,
            ));
        }
    }
}

/// Each process's terminal row as drawn: the x of its +x end, the z of its far side and the
/// height of its tallest end-piece's top, all in the world.
fn rows(terminals: &[DrawnTerminal]) -> HashMap<ProcessId, Row> {
    let mut rows: HashMap<ProcessId, Row> = HashMap::new();
    for t in terminals {
        let hi = t.bounds().1;
        rows.entry(t.id)
            .and_modify(|r| {
                r.end = r.end.max(hi.x);
                r.far = r.far.max(hi.z);
                r.top = r.top.max(hi.y);
            })
            .or_insert(Row {
                end: hi.x,
                far: hi.z,
                top: hi.y,
            });
    }
    rows
}

/// Each beam to draw, by process: from its tower's +z face, past the +x end of the terminal
/// row drawn in front of it and over its end-pieces, up to a collar lying on `horizon`. A
/// beam whose process has no tower yet is not drawn.
pub(super) fn lay<'a>(
    rising: &Rising,
    horizon: Horizon,
    terminals: &[DrawnTerminal],
    towers: impl Iterator<Item = &'a Tower>,
) -> Vec<DrawnBeam> {
    let towers: HashMap<ProcessId, &Tower> = towers.map(|t| (t.id, t)).collect();
    let rows = rows(terminals);
    let top = horizon.height() + COLLAR_THICK;
    rising
        .shown()
        .filter_map(|(id, count)| {
            let tower = towers.get(&id)?;
            #[allow(clippy::cast_precision_loss)]
            let stand = Stand {
                at: Vec3::new(
                    tower.at.at.x,
                    tower.at.floor as f32 * FLOOR_HEIGHT,
                    tower.at.at.y,
                ),
                floor: tower.at.floor,
                half: tower.width * 0.5 + buses::BOX_MARGIN,
                top: tower.height + buses::BOX_MARGIN,
            };
            // The row's top, measured from the tower's floor.
            let row = rows.get(&id).map(|r| Row {
                top: r.top - stand.at.y,
                ..*r
            });
            let exit = slot_x(stand, row, count);
            Some(DrawnBeam {
                id,
                count,
                text: format!("off host ×{count}"),
                category: tower.category,
                line: centreline(stand, exit, level(stand, row, count), top),
                size: Vec2::new(width(count), depth(count)),
            })
        })
        .collect()
}

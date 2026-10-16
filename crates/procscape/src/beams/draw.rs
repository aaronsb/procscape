//! Drawing beams (ADR-305 §4): each beam laid beside its tower's terminal row and up to the
//! held horizon, the beams of each category swept into one mesh of the shared faceted
//! material, and each collar as four steel bars.
//!
//! Beams are laid again whenever their counts, a tower, the horizon or a terminal row change,
//! and drawn again only when that moves or resizes one. There are tens of them on a desktop,
//! one per process talking off the host, so every beam mesh and collar is simply rebuilt.

use std::collections::{BTreeMap, HashMap};

use bevy::{light::NotShadowCaster, mesh::MeshTag, prelude::*};
use procscape_layout::{FLOOR_HEIGHT, Horizon};
use procscape_protocol::ProcessId;

use super::{
    DrawnBeam, DrawnBeams, Rising,
    shape::{COLLAR_THICK, Stand, centreline, collar_bars, depth, slot_x, width},
};
use crate::{
    buses,
    faceted::{self, Faceted},
    palette,
    routes::Kind,
    strata::HeldHorizon,
    sweep::MeshData,
    terminals::{DrawnTerminal, DrawnTerminals, scale},
    towers::Tower,
};

/// One bus per segment of a beam's centreline, which has at most five points.
const ONE_BUS: [u32; 4] = [1; 4];

/// Marks an entity drawing beams or collars.
#[derive(Component)]
pub(super) struct BeamPart;

/// Lays every beam again when what places one changed, and draws them again when that moved
/// or resized any.
#[allow(clippy::too_many_arguments)]
pub(super) fn follow(
    mut commands: Commands,
    faceted: Res<Faceted>,
    mut meshes: ResMut<Assets<Mesh>>,
    rising: Res<Rising>,
    horizon: Res<HeldHorizon>,
    terminals: Res<DrawnTerminals>,
    towers: Query<&Tower>,
    retowered: Query<(), Changed<Tower>>,
    parts: Query<Entity, With<BeamPart>>,
    mut drawn: ResMut<DrawnBeams>,
) {
    if !rising.is_changed()
        && !horizon.is_changed()
        && !terminals.is_changed()
        && retowered.is_empty()
    {
        return;
    }
    let beams = lay(&rising, horizon.0, &terminals.0, towers.iter());
    if beams == drawn.0 {
        return;
    }
    for entity in &parts {
        commands.entity(entity).despawn();
    }
    let mut by_category: BTreeMap<usize, MeshData> = BTreeMap::new();
    for beam in &beams {
        by_category.entry(beam.category).or_default().sweep_scaled(
            &beam.line,
            &ONE_BUS[..beam.line.len() - 1],
            &[],
            scale(beam.count),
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
    for beam in &beams {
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
    drawn.0 = beams;
}

/// Each beam to draw, by process: from its tower's +z face, past the +x end of the terminal
/// row drawn in front of it, up to a collar lying on `horizon`. A beam whose process has no
/// tower yet is not drawn.
pub(super) fn lay<'a>(
    rising: &Rising,
    horizon: Horizon,
    terminals: &[DrawnTerminal],
    towers: impl Iterator<Item = &'a Tower>,
) -> Vec<DrawnBeam> {
    let towers: HashMap<ProcessId, &Tower> = towers.map(|t| (t.id, t)).collect();
    let mut row_ends: HashMap<ProcessId, f32> = HashMap::new();
    for t in terminals {
        let end = t.bounds().1.x;
        row_ends
            .entry(t.id)
            .and_modify(|e| *e = e.max(end))
            .or_insert(end);
    }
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
            let slot = slot_x(stand, row_ends.get(&id).copied(), count);
            Some(DrawnBeam {
                id,
                count,
                text: format!("off host ×{count}"),
                category: tower.category,
                line: centreline(stand, slot, top),
                size: Vec2::new(width(count), depth(count)),
            })
        })
        .collect()
}

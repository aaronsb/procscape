//! Drawing beams (ADR-305 §4, as PR #108's record draws it): each beam laid beside its
//! tower's terminal row and up to the held horizon, its fan curves on to the endpoints it
//! reaches, all as retained gizmo lines in steel, and each collar as four steel bars.
//!
//! A retained gizmo draws every line in it at one width, so the lines are sorted into a few
//! gizmo assets: one per width step of the doubling rule for stubs and risers, one for fans,
//! and two for the selected process's line and fan in the selection colour. Each is refilled
//! under its handle only when a beam's shape, count step, fan or the selection changes, as the
//! terminals' dashed boxes are, and shown only while it holds a line.

use std::collections::HashMap;

use bevy::{gizmos::retained::Gizmo, light::NotShadowCaster, mesh::MeshTag, prelude::*};
use procscape_layout::{FLOOR_HEIGHT, Horizon};
use procscape_protocol::ProcessId;

use super::{
    DrawnBeam, DrawnBeams, Fan, Rising,
    shape::{
        CHOSEN_PX, COLLAR_THICK, FAN_PX, LINE_PX, Row, Stand, centreline, collar_bars, fan, level,
        slot_x, width_px,
    },
};
use crate::{
    buses,
    faceted::{self, Faceted},
    palette,
    select::Selected,
    sky::DrawnSky,
    strata::HeldHorizon,
    terminals::{DrawnTerminal, DrawnTerminals},
    towers::Tower,
};

/// Width steps a beam's line takes, from one connection to sixteen or more.
const STEPS: usize = 5;
/// The set holding unselected fans.
const FANS: usize = STEPS;
/// The set holding the selected process's stub and riser.
const CHOSEN: usize = STEPS + 1;
/// The set holding the selected process's fan.
const CHOSEN_FANS: usize = STEPS + 2;
/// Sets in all.
const SETS: usize = STEPS + 3;

/// Marks an entity drawing a collar.
#[derive(Component)]
pub(super) struct BeamPart;

/// An entity drawing one set of lines, by its index, with what it was last drawn at: its
/// width, and whether it holds a line.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub(super) struct BeamLines(pub usize);

/// The gizmo asset of each set of lines.
#[derive(Resource)]
pub(super) struct BeamAssets([Handle<GizmoAsset>; SETS]);

/// The width step of a line drawn for `count` connections.
fn step(count: u32) -> usize {
    let steps = usize::try_from(count.max(1).ilog2()).unwrap_or(usize::MAX);
    steps.min(STEPS - 1)
}

/// The width of set `set`, the selected process's line drawn at `chosen` when it has one.
#[allow(clippy::cast_precision_loss)]
fn set_width(set: usize, chosen: Option<f32>) -> f32 {
    match set {
        FANS => FAN_PX,
        CHOSEN => chosen.unwrap_or(LINE_PX) + CHOSEN_PX,
        CHOSEN_FANS => FAN_PX + CHOSEN_PX,
        k => LINE_PX * (1.0 + 0.25 * k as f32),
    }
}

pub(super) fn setup(mut commands: Commands, mut gizmos: ResMut<Assets<GizmoAsset>>) {
    let handles = std::array::from_fn(|_| gizmos.add(GizmoAsset::default()));
    for set in 0..SETS {
        commands.spawn((BeamLines(set), Transform::default()));
    }
    commands.insert_resource(BeamAssets(handles));
}

/// Lays every beam again when what places one changed. The labels, picking and the inspector
/// always take the new beams; the lines and collars are drawn again only when a beam's shape,
/// width step or fan changed, one came or went, or the selection moved, so a count that moves
/// within a power of two redraws nothing.
#[allow(clippy::too_many_arguments)]
pub(super) fn follow(
    mut commands: Commands,
    faceted: Res<Faceted>,
    assets: Option<Res<BeamAssets>>,
    mut gizmo_assets: ResMut<Assets<GizmoAsset>>,
    rising: Res<Rising>,
    horizon: Res<HeldHorizon>,
    terminals: Res<DrawnTerminals>,
    sky: Option<Res<DrawnSky>>,
    selected: Option<Res<Selected>>,
    towers: Query<&Tower>,
    retowered: Query<&Tower, Changed<Tower>>,
    collars: Query<Entity, With<BeamPart>>,
    sets: Query<(Entity, &BeamLines, Has<Gizmo>)>,
    mut drawn: ResMut<DrawnBeams>,
    mut last_chosen: Local<Option<ProcessId>>,
) {
    let Some(assets) = assets else { return };
    let chosen = selected.as_ref().and_then(|s| s.0).map(|s| s.id);
    let sky_moved = sky.as_ref().is_some_and(Res::is_changed);
    // Only a tower with a beam beside it moves one, as only one a bus reaches reroutes buses.
    let moved = retowered.iter().any(|t| rising.holds(t.id));
    if !rising.is_changed()
        && !horizon.is_changed()
        && !terminals.is_changed()
        && !sky_moved
        && !moved
        && chosen == *last_chosen
    {
        return;
    }
    let vertex = |id: u32| sky.as_ref().and_then(|s| s.endpoint(id)).map(|e| e.vertex);
    let beams = lay(&rising, horizon.0, &terminals.0, towers.iter(), vertex);
    let same_shape = chosen == *last_chosen
        && beams.len() == drawn.0.len()
        && beams.iter().zip(&drawn.0).all(|(a, b)| {
            (a.id, &a.line, step(a.count), &a.fans) == (b.id, &b.line, step(b.count), &b.fans)
        });
    drawn.0 = beams;
    *last_chosen = chosen;
    if same_shape {
        return;
    }
    for entity in &collars {
        commands.entity(entity).despawn();
    }
    let mut lines: [GizmoAsset; SETS] = std::array::from_fn(|_| GizmoAsset::default());
    let mut chosen_width = None;
    for beam in &drawn.0 {
        let picked = Some(beam.id) == chosen;
        let (line_set, fan_set, color) = if picked {
            chosen_width = Some(beam.width_px);
            (CHOSEN, CHOSEN_FANS, palette::SELECTION)
        } else {
            (step(beam.count), FANS, palette::BEAM)
        };
        lines[line_set].linestrip(beam.line.iter().copied(), color);
        for fan in &beam.fans {
            lines[fan_set].linestrip(fan.curve.iter().copied(), color);
        }
    }
    for (entity, set, shown) in &sets {
        let filled = !lines[set.0].strip_positions.is_empty();
        let asset = std::mem::take(&mut lines[set.0]);
        let _ = gizmo_assets.insert(&assets.0[set.0], asset);
        if filled && (!shown || set.0 == CHOSEN) {
            commands.entity(entity).insert(Gizmo {
                handle: assets.0[set.0].clone(),
                line_config: GizmoLineConfig {
                    width: set_width(set.0, chosen_width),
                    ..default()
                },
                ..default()
            });
        } else if !filled && shown {
            commands.entity(entity).remove::<Gizmo>();
        }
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
/// row drawn in front of it, up to a collar lying on `horizon`, and on to each endpoint whose
/// vertex `vertex` gives. A beam whose process has no tower yet is not drawn.
pub(super) fn lay<'a>(
    rising: &Rising,
    horizon: Horizon,
    terminals: &[DrawnTerminal],
    towers: impl Iterator<Item = &'a Tower>,
    vertex: impl Fn(u32) -> Option<Vec3>,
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
            let line = centreline(stand, slot_x(stand, row), level(stand, row), top);
            let collar = line[line.len() - 1];
            let fans = rising
                .endpoints(id)
                .iter()
                .filter_map(|c| {
                    Some(Fan {
                        endpoint: c.id,
                        curve: fan(collar, vertex(c.id)?),
                    })
                })
                .collect();
            Some(DrawnBeam {
                id,
                count,
                text: format!("off host ×{count}"),
                category: tower.category,
                line,
                width_px: width_px(count),
                fans,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_sort_a_line_into_its_width_step_and_draw_each_set_at_its_width() {
        let steps: Vec<usize> = [1, 2, 3, 4, 8, 15, 16, 1000]
            .into_iter()
            .map(step)
            .collect();
        assert_eq!(steps, [0, 1, 1, 2, 3, 3, 4, 4]);
        for count in [1, 2, 4, 8, 16, 37] {
            assert!((set_width(step(count), None) - width_px(count)).abs() < 1e-4);
        }
        assert!((set_width(FANS, None) - 1.5).abs() < 1e-4);
        assert!(
            (set_width(CHOSEN, Some(3.0)) - 4.0).abs() < 1e-4,
            "1 px wider"
        );
        assert!((set_width(CHOSEN_FANS, None) - 2.5).abs() < 1e-4);
    }
}

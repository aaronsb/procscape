//! The selected buses in the selection colour, along their whole routes (SPEC §15).
//!
//! The buses a selection holds ([`BusSelection::held`]): the chosen bus, or every bus the
//! clicked stretch carries until one is chosen. Each is swept again, port to port with its
//! risers, bends and hops, into a band a little larger than its own and drawn in the
//! selection colour the tower's outline uses, with its kind's pattern and marks, so it
//! encloses the bus's band and the whole route reads at a glance against any category's
//! colour. A trunk is one band ruled into lanes with no lane belonging to any one bus, so on a
//! trunk the whole trunk is recoloured where the bus runs in it. The highlight is rebuilt
//! whenever the selection or the routing changes, and goes when the bus panel closes.
//!
//! [`BusSelection::held`]: crate::select::BusSelection::held

use std::collections::HashMap;

use bevy::{mesh::MeshTag, prelude::*};

use crate::{
    buses::{Routed, arrows, lines::BusLines, mesh, pattern, sweep_strand},
    faceted::{self, Arrows, Faceted},
    palette,
    routes::Kind,
    select::SelectedBus,
    sweep::MeshData,
};

/// How far a highlight stands out from the band it covers, on every face.
const SWELL: f32 = 0.01;

/// Marks an entity drawing selected buses in the selection colour.
#[derive(Component)]
pub struct Highlight;

/// Keeps the selected buses highlighted. It runs after every update, so it sees the frame's
/// selection and routing whatever order they ran in.
pub struct HighlightPlugin;

impl Plugin for HighlightPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SelectedBus>()
            .init_resource::<BusLines>()
            .init_resource::<Routed>()
            .add_systems(
                PostUpdate,
                highlight
                    .run_if(resource_changed::<SelectedBus>.or_else(resource_changed::<BusLines>)),
            );
    }
}

/// The selection colour as sRGB bytes.
#[must_use]
pub fn colour() -> [u8; 3] {
    let [r, g, b, _] = palette::SELECTION.to_srgba().to_u8_array();
    [r, g, b]
}

/// Moves every vertex of `data` out along its face's normal by `by`, so the band encloses
/// the one swept from the same centreline.
fn swell(data: &mut MeshData, by: f32) {
    for (p, n) in data.positions.iter_mut().zip(&data.normals) {
        *p = (Vec3::from_array(*p) + Vec3::from_array(*n) * by).to_array();
    }
}

/// Redraws the selected buses' highlight, one mesh for each kind and confirmation.
fn highlight(
    mut commands: Commands,
    faceted: Res<Faceted>,
    mut meshes: ResMut<Assets<Mesh>>,
    selected: Res<SelectedBus>,
    buses: Res<BusLines>,
    routed: Res<Routed>,
    drawn: Query<Entity, With<Highlight>>,
) {
    for entity in &drawn {
        commands.entity(entity).despawn();
    }
    let Some(selection) = selected.0 else {
        return;
    };
    let mut groups: HashMap<(Kind, bool), MeshData> = HashMap::new();
    for i in selection.held(&buses) {
        let line = &buses.0[i];
        if let Some(strand) = routed.0.strands.get(line.strand) {
            sweep_strand(
                groups.entry((line.key.kind, line.candidate)).or_default(),
                strand,
            );
        }
    }
    for ((kind, candidate), mut data) in groups {
        swell(&mut data, SWELL);
        let marks = if candidate {
            Arrows::None
        } else {
            arrows(kind)
        };
        commands.spawn((
            Highlight,
            Mesh3d(meshes.add(mesh(data))),
            MeshMaterial3d(faceted.solid.clone()),
            MeshTag::new(faceted::tag_value(
                colour(),
                pattern(kind).bits() | marks.bits(),
            )),
            Transform::IDENTITY,
        ));
    }
}

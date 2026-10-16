//! Drawing the cores: the stratum's slab, the package and core plates, and a pyramid per CPU,
//! all sharing the faceted material's meshes and materials, coloured by their tags.
//!
//! The floor stands between them and the sun, so they neither take nor cast shadows: the
//! stratum is lit as the ground is, and a pyramid's brightness reads as its load.
//!
//! They are laid out again only when the CPUs' topology changes or a full layout re-centres
//! them, and then the few dozen entities are simply replaced. A change of load only retags
//! the pyramids whose busy share moved.

use bevy::{
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::MeshTag,
    prelude::*,
};
use procscape_protocol::Cpu;

use super::{
    Cores, DrawnCores,
    layout::{self, BASE, HEIGHT, Laid, Plate},
    mesh,
};
use crate::{
    faceted::{self, Faceted, HIDE_TOP},
    palette,
    scene::FloorBounds,
    towers::FullLayout,
};

/// Light on a package plate, as a fraction of steel's, in linear light: darker than the
/// pyramids, so their brightness reads against it.
const PACKAGE_LIGHT: f32 = 0.3;
/// Light on a core plate, as a fraction of steel's.
const CORE_PLATE_LIGHT: f32 = 0.5;
/// Light on an idle pyramid, as a fraction of steel's.
const IDLE_LIGHT: f32 = 0.06;
/// Light a fully busy pyramid gains over an idle one.
const BUSY_LIGHT: f32 = 1.24;

/// The pyramid mesh the cores share.
#[derive(Resource)]
pub(super) struct PyramidMesh(Handle<Mesh>);

/// Marks an entity drawing the cores: a slab, a plate, or a CPU's pyramid.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CorePart {
    /// The stratum's slab, or a package's or core's plate.
    Plate,
    /// The pyramid of the CPU with this number.
    Pyramid(u32),
}

pub(super) fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    commands.insert_resource(PyramidMesh(meshes.add(mesh::pyramid())));
}

/// Steel under light `k`, in linear light, as sRGB bytes.
fn steel_lit(k: f32) -> [u8; 3] {
    let lin = palette::STEEL.to_linear();
    let lit = LinearRgba::rgb(lin.red * k, lin.green * k, lin.blue * k);
    let [r, g, b, _] = Color::from(lit).to_srgba().to_u8_array();
    [r, g, b]
}

/// A pyramid's colour at `busy` percent: steel, brighter as it is busier.
#[must_use]
pub fn busy_rgb(busy: u8) -> [u8; 3] {
    steel_lit(IDLE_LIGHT + BUSY_LIGHT * f32::from(busy.min(100)) / 100.0)
}

/// What fixes the layout: each CPU's number, core and package.
type Topology = Vec<(u32, u32, u32)>;

fn topology(cpus: &[Cpu]) -> Topology {
    cpus.iter().map(|c| (c.number, c.core, c.package)).collect()
}

/// Lays the cores out again when their topology changes or a full layout re-centres them on
/// the ground's footprint, and draws them.
#[allow(clippy::too_many_arguments)]
pub(super) fn place(
    mut commands: Commands,
    faceted: Res<Faceted>,
    pyramid: Res<PyramidMesh>,
    cores: Res<Cores>,
    bounds: Res<FloorBounds>,
    mut layouts: MessageReader<FullLayout>,
    parts: Query<Entity, With<CorePart>>,
    mut drawn: ResMut<DrawnCores>,
    mut held: Local<(Topology, Option<Vec2>)>,
) {
    let laid_out = layouts.read().last().is_some();
    let cpus: Vec<Cpu> = cores.cpus.iter().map(|c| c.cpu).collect();
    let shape = topology(&cpus);
    let (kept, centre) = &mut *held;
    if laid_out {
        *centre = Some(bounds.floor().0);
    }
    if !laid_out && shape == *kept {
        return;
    }
    kept.clone_from(&shape);
    for entity in &parts {
        commands.entity(entity).despawn();
    }
    let laid = layout::lay(&cpus, centre.unwrap_or_else(|| bounds.floor().0));
    spawn(&mut commands, &faceted, &pyramid.0, &laid, &cores);
    drawn.set_if_neq(DrawnCores(laid.pyramids));
}

/// Spawns the slab, the plates and the pyramids of `laid`.
fn spawn(
    commands: &mut Commands,
    faceted: &Faceted,
    pyramid: &Handle<Mesh>,
    laid: &Laid,
    cores: &Cores,
) {
    let [r, g, b, _] = palette::SLAB.to_srgba().to_u8_array();
    let plates = laid
        .slab
        .iter()
        .map(|p| (p, &faceted.slab, [r, g, b]))
        .chain(
            laid.packages
                .iter()
                .map(|p| (p, &faceted.solid, steel_lit(PACKAGE_LIGHT))),
        )
        .chain(
            laid.cores
                .iter()
                .map(|p| (p, &faceted.solid, steel_lit(CORE_PLATE_LIGHT))),
        );
    for (&Plate { centre, size }, material, rgb) in plates {
        commands.spawn((
            CorePart::Plate,
            Mesh3d(faceted.cube.clone()),
            MeshMaterial3d(material.clone()),
            MeshTag::new(faceted::tag_value(rgb, 0)),
            Transform::from_translation(centre).with_scale(size),
            // The slab is translucent, and the shadow pass would draw it solid (#83).
            NotShadowCaster,
            // The floor above would shade the whole stratum.
            NotShadowReceiver,
        ));
    }
    for p in &laid.pyramids {
        let busy = cores.spec(p.number).map_or(0, |c| c.cpu.busy);
        commands.spawn((
            CorePart::Pyramid(p.number),
            Mesh3d(pyramid.clone()),
            MeshMaterial3d(faceted.solid.clone()),
            MeshTag::new(faceted::tag_value(busy_rgb(busy), HIDE_TOP)),
            Transform::from_translation(p.base).with_scale(Vec3::new(BASE, HEIGHT, BASE)),
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
}

/// Retags each pyramid whose busy share moved.
pub(super) fn shade(cores: Res<Cores>, mut pyramids: Query<(&CorePart, &mut MeshTag)>) {
    if !cores.is_changed() {
        return;
    }
    for (part, mut tag) in &mut pyramids {
        let CorePart::Pyramid(number) = *part else {
            continue;
        };
        let busy = cores.spec(number).map_or(0, |c| c.cpu.busy);
        tag.set_if_neq(MeshTag::new(faceted::tag_value(busy_rgb(busy), HIDE_TOP)));
    }
}

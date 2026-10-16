//! The storage stratum (ADR-305 §10, ADR-304 decision 3), from what ADR-203 (proposed) has
//! the collector send: disks as slabs with their partitions as stripes, holders standing on
//! what they are built from, filesystems as plates with their used share solid, swap areas,
//! and each disk's glow by its measured sectors a second.
//!
//! For the selected process only, hairlines run from its tower's riser spot to each
//! filesystem holding its open files, labelled with the count, and from each of its
//! file-backed cards to the filesystem holding the file (ADR-304 decision 7). Every
//! process's counts arrive, so a filesystem's panel can list who holds files on it
//! ([`panel`]).
//!
//! The stratum is laid out afresh ([`layout`]) when storage or the floor's extent changes.
//! Each box keeps its entity for as long as what it belongs to is laid out, keyed by
//! [`PartKey`] (ADR-313): a relayout moves and resizes the boxes that stand, spawns the new
//! and despawns the gone, so a filesystem whose usage moved changes one plate's two boxes
//! and nothing else. A disk's glow keeps one material for as long as the disk stands, and
//! follows its rate each tick, and again after a relayout, without one.
//!
//! `B` turns the orbit to look at the stratum from below the floor, and `B` again turns it
//! back to where it looked before: a convenience for trying the stratum out, which no
//! record decides yet.

pub mod layout;
mod links;
pub mod panel;

use std::collections::HashMap;

use bevy::{
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::MeshTag,
    prelude::*,
};
use procscape_layout::Stratum;
use procscape_protocol::{DiskIo, FileLinks, ProcessId, Storage};

use self::layout::{Finish, Layout, PartKey};
use crate::{
    camera::{OrbitCamera, keyboard_free, not_flying},
    faceted::{self, Faceted},
    palette,
    scene::FloorBounds,
    towers::FeedApplied,
};

/// The key that looks at the storage stratum, and back.
pub const LOOK_KEY: KeyCode = KeyCode::KeyB;
/// The highest the camera stands when it looks at the stratum: under the floor, which hides
/// the stratum from above.
const UNDER_FLOOR: f32 = -6.0;

/// What a storage object one can select is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StorageKey {
    /// A block device: a disk or a holder, by its device number.
    Disk(u32),
    /// A filesystem, by its superblock's device number.
    Fs(u32),
}

/// Storage as the feed last sent it, with each process's file links and when it was read.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct StorageScene {
    /// Devices, filesystems, swap areas and I/O totals.
    pub storage: Storage,
    /// Each process's file links that say something.
    pub files: HashMap<ProcessId, FileLinks>,
    /// When the collector read it, Unix milliseconds.
    pub at_ms: u64,
}

/// One file-backed card of the selected process: the filesystem holding its file, and where
/// the card stands in its tower.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MappedCard {
    /// The filesystem's device, the region's device in `maps`.
    pub dev: u32,
    /// The card's middle, above its tower's floor.
    pub mid: f32,
    /// Half the card's width.
    pub half_width: f32,
}

impl MappedCard {
    /// The file-backed cards of a tower stacked as `stacked` from `regions`, sorted by
    /// start: each card whose first region maps a file on a filesystem `drawn` accepts.
    #[must_use]
    pub fn of(
        regions: &[procscape_protocol::Region],
        stacked: &crate::slots::Stacked,
        drawn: impl Fn(u32) -> bool,
    ) -> Vec<Self> {
        stacked
            .cards
            .iter()
            .zip(&stacked.stack.slots)
            .filter_map(|(card, slot)| {
                let card = card.as_ref()?;
                let i = regions
                    .binary_search_by_key(&card.start, |r| r.start)
                    .ok()?;
                let region = &regions[i];
                (region.inode != 0 && drawn(region.dev)).then_some(Self {
                    dev: region.dev,
                    mid: slot.bottom + slot.height * 0.5,
                    half_width: crate::tower_parts::FOOTPRINT * slot.width * 0.5,
                })
            })
            .collect()
    }
}

/// The selected process's file-backed cards, as the feed last sent them.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct MappedCards(pub Option<(ProcessId, Vec<MappedCard>)>);

/// A disk's rates from its last two I/O totals.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rate {
    /// Bytes read a second.
    pub read: f64,
    /// Bytes written a second.
    pub write: f64,
    /// The share of the time it was busy, 0 to 1.
    pub busy: f64,
}

impl Rate {
    /// The rate between two totals `ms` milliseconds apart; none when no time passed.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn between(old: &DiskIo, new: &DiskIo, ms: u64) -> Option<Self> {
        if ms == 0 {
            return None;
        }
        let seconds = ms as f64 / 1e3;
        let delta = |a: u64, b: u64| b.saturating_sub(a) as f64;
        Some(Self {
            read: delta(old.sectors_read, new.sectors_read) * 512.0 / seconds,
            write: delta(old.sectors_written, new.sectors_written) * 512.0 / seconds,
            busy: (delta(old.io_ms, new.io_ms) / ms as f64).clamp(0.0, 1.0),
        })
    }

    /// How brightly a disk glows at this rate: by the decade of bytes a second, from
    /// nothing at a kilobyte to full at a gigabyte.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn glow(&self) -> f32 {
        let bytes = self.read + self.write;
        if bytes < 1.0 {
            return 0.0;
        }
        ((bytes.log10() - 3.0) / 6.0).clamp(0.0, 1.0) as f32
    }
}

/// Each disk's rate, by device.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct DiskRates(pub HashMap<u32, Rate>);

/// The stratum as laid out now.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct DrawnStorage(pub Layout);

/// The selected storage object, in a panel slot of its own (ADR-311).
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectedStorage(pub Option<StorageKey>);

/// The labels the stratum asks for: each object's at the top of its box, and each of the
/// selected process's file links' counts at the filesystem it reaches.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct StorageLabels {
    /// Each object's label and anchor.
    pub objects: Vec<(String, Vec3)>,
    /// Each count's text, anchor and the process's category.
    pub counts: Vec<(String, Vec3, usize)>,
}

/// The systems that lay the stratum out and draw it: what reads [`DrawnStorage`] for the
/// frame runs after them.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct StorageDrawn;

/// A box of the stratum, by its key.
#[derive(Component)]
struct StoragePart(PartKey);

/// A disk's glow, by device; its material's alpha follows the disk's rate.
#[derive(Component)]
struct Glow(u32);

/// Lays out, draws and links the storage stratum.
pub struct StoragePlugin;

impl Plugin for StoragePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StorageScene>()
            .init_resource::<MappedCards>()
            .init_resource::<DiskRates>()
            .init_resource::<DrawnStorage>()
            .init_resource::<SelectedStorage>()
            .init_resource::<StorageLabels>()
            .add_systems(Startup, links::spawn_lines)
            .add_systems(
                Update,
                (
                    rates.run_if(resource_changed::<StorageScene>),
                    relayout,
                    draw.run_if(resource_changed::<DrawnStorage>),
                    glow.run_if(
                        resource_changed::<DiskRates>.or_else(resource_changed::<DrawnStorage>),
                    ),
                    links::follow,
                    forget_gone,
                )
                    .chain()
                    .in_set(StorageDrawn)
                    .after(FeedApplied),
            )
            .add_systems(Update, look_below.run_if(not_flying).run_if(keyboard_free));
    }
}

/// Each disk's rate from the totals just received and those before them. A scene read at
/// the same time as the last (its file links changed, not its totals) keeps the last rates.
fn rates(
    scene: Res<StorageScene>,
    mut last: Local<Option<(u64, HashMap<u32, DiskIo>)>>,
    mut rates: ResMut<DiskRates>,
) {
    if let Some((at, before)) = &*last {
        if scene.at_ms < *at {
            return;
        }
        if scene.at_ms > *at {
            let ms = scene.at_ms - at;
            let next: HashMap<u32, Rate> = scene
                .storage
                .io
                .iter()
                .filter_map(|io| Some((io.dev, Rate::between(before.get(&io.dev)?, io, ms)?)))
                .collect();
            rates.set_if_neq(DiskRates(next));
        }
    }
    *last = Some((
        scene.at_ms,
        scene.storage.io.iter().map(|io| (io.dev, *io)).collect(),
    ));
}

/// Lays the stratum out again when storage or the floor changed; the labels follow.
fn relayout(
    scene: Res<StorageScene>,
    bounds: Res<FloorBounds>,
    mut drawn: ResMut<DrawnStorage>,
    mut labels: ResMut<StorageLabels>,
) {
    if !scene.is_changed() && !bounds.is_changed() {
        return;
    }
    let (centre, _) = bounds.floor();
    let laid = layout::lay(&scene.storage, centre, Stratum::Storage.level(0));
    if laid == drawn.0 {
        return;
    }
    let objects: Vec<(String, Vec3)> = laid
        .placed
        .iter()
        .map(|p| (p.label.clone(), p.label_at))
        .collect();
    // A usage change moves no label: leave the labels unchanged, so nothing that reads them
    // runs again.
    if labels.objects != objects {
        labels.objects = objects;
    }
    drawn.0 = laid;
}

/// Brings the stratum's entities to the layout: each box that stands moves and resizes in
/// place, a new one is spawned and a gone one despawned; likewise each disk's glow, whose
/// material is made once with it. The dashed outlines are drawn again only when they moved.
#[allow(clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    faceted: Res<Faceted>,
    drawn: Res<DrawnStorage>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut parts: Query<(Entity, &StoragePart, &mut Transform, &mut MeshTag), Without<Glow>>,
    mut glows: Query<(Entity, &Glow, &mut Transform), Without<StoragePart>>,
    (mut dashes, lines): (ResMut<Assets<GizmoAsset>>, Res<links::Lines>),
    mut outlined: Local<Vec<(Vec3, Vec3, [u8; 3])>>,
) {
    let mut wanted: HashMap<PartKey, &layout::Part> =
        drawn.0.parts.iter().map(|p| (p.key, p)).collect();
    for (entity, part, mut at, mut tag) in &mut parts {
        let Some(next) = wanted.remove(&part.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        at.set_if_neq(placed(next));
        tag.set_if_neq(MeshTag::new(faceted::tag_value(
            next.color,
            next.pattern.bits(),
        )));
    }
    for part in wanted.into_values() {
        let material = match part.finish {
            Finish::Solid => faceted.solid.clone(),
            Finish::Clear => faceted.join.clone(),
        };
        commands.spawn((
            StoragePart(part.key),
            Mesh3d(faceted.cube.clone()),
            MeshMaterial3d(material),
            MeshTag::new(faceted::tag_value(part.color, part.pattern.bits())),
            placed(part),
        ));
    }
    let mut wanted: HashMap<u32, (Vec3, Vec3)> = drawn
        .0
        .glows
        .iter()
        .map(|&(dev, lo, hi)| (dev, (lo, hi)))
        .collect();
    for (entity, glow, mut at) in &mut glows {
        let Some((lo, hi)) = wanted.remove(&glow.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        at.set_if_neq(spanning(lo, hi));
    }
    let [r, g, b, _] = palette::CATEGORIES[1].to_srgba().to_f32_array();
    for (dev, (lo, hi)) in wanted {
        commands.spawn((
            Glow(dev),
            Mesh3d(faceted.cube.clone()),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgba(r, g, b, 0.0),
                emissive: LinearRgba::rgb(r, g, b),
                alpha_mode: AlphaMode::Add,
                unlit: true,
                ..default()
            })),
            spanning(lo, hi),
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
    if *outlined != drawn.0.dashed {
        links::outline(&mut dashes, &lines, &drawn.0);
        outlined.clone_from(&drawn.0.dashed);
    }
}

/// A box's transform: the unit cube moved to its centre and scaled to its size.
fn placed(part: &layout::Part) -> Transform {
    Transform::from_translation(part.centre).with_scale(part.size)
}

/// The unit cube spanning `lo..hi`.
fn spanning(lo: Vec3, hi: Vec3) -> Transform {
    Transform::from_translation((lo + hi) * 0.5).with_scale(hi - lo)
}

/// Sets each disk's glow by its rate: when the rates move, and after a relayout, which may
/// have spawned a glow.
fn glow(
    rates: Res<DiskRates>,
    glows: Query<(&Glow, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (glow, handle) in &glows {
        let alpha = rates.0.get(&glow.0).map_or(0.0, Rate::glow) * 0.8;
        // Only a material whose alpha moves is written, so the renderer prepares no other.
        let moved = materials
            .get(&handle.0)
            .is_some_and(|m| (m.base_color.alpha() - alpha).abs() > f32::EPSILON);
        if moved && let Some(mut material) = materials.get_mut(&handle.0) {
            material.base_color.set_alpha(alpha);
        }
    }
}

/// The orbit that looks at the stratum laid out within `lo..hi` from `current`'s yaw: from
/// far enough to hold it, tilted so the camera stays under the floor.
#[must_use]
pub fn looking_below(current: OrbitCamera, (lo, hi): (Vec3, Vec3)) -> OrbitCamera {
    let mut orbit = current;
    orbit.target = (lo + hi) * 0.5;
    orbit.distance = (hi - lo).max_element().max(40.0) * 1.2;
    let room = (UNDER_FLOOR - orbit.target.y) / orbit.distance;
    orbit.pitch = orbit.pitch.sin().min(room).clamp(-1.0, 1.0).asin();
    orbit.clamp_limits();
    orbit
}

/// Looks at the stratum on `B`, and back to the last view on `B` again.
fn look_below(
    keys: Res<ButtonInput<KeyCode>>,
    drawn: Res<DrawnStorage>,
    mut cameras: Query<&mut OrbitCamera>,
    mut before: Local<Option<OrbitCamera>>,
) {
    if !keys.just_pressed(LOOK_KEY) {
        return;
    }
    let Ok(mut orbit) = cameras.single_mut() else {
        return;
    };
    if let Some(back) = before.take() {
        *orbit = back;
    } else if let Some(bounds) = drawn.0.bounds() {
        *before = Some(*orbit);
        *orbit = looking_below(*orbit, bounds);
    }
}

/// Clears the storage selection once its object is no longer drawn.
fn forget_gone(drawn: Res<DrawnStorage>, mut selected: ResMut<SelectedStorage>) {
    if let Some(key) = selected.0
        && drawn.is_changed()
        && drawn.0.find(key).is_none()
    {
        selected.0 = None;
    }
}

#[cfg(test)]
mod tests;

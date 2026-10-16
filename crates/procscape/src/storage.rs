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
//! The stratum is laid out afresh ([`layout`]) when storage or the floor's extent changes,
//! and its boxes are then spawned again: there are tens of them. A disk's glow follows its
//! rate each tick without a relayout.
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

use self::layout::{Finish, Layout};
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

/// Marks a box of the stratum.
#[derive(Component)]
struct StoragePart;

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
                    glow.run_if(resource_changed::<DiskRates>),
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
    if laid != drawn.0 {
        labels.objects = laid
            .placed
            .iter()
            .map(|p| (p.label.clone(), p.label_at))
            .collect();
        drawn.0 = laid;
    }
}

/// Spawns every box of the stratum again, and each disk's glow.
fn draw(
    mut commands: Commands,
    faceted: Res<Faceted>,
    drawn: Res<DrawnStorage>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    parts: Query<Entity, With<StoragePart>>,
    mut dashes: ResMut<Assets<GizmoAsset>>,
    lines: Res<links::Lines>,
) {
    for entity in &parts {
        commands.entity(entity).despawn();
    }
    for part in &drawn.0.parts {
        let material = match part.finish {
            Finish::Solid => faceted.solid.clone(),
            Finish::Clear => faceted.join.clone(),
        };
        commands.spawn((
            StoragePart,
            Mesh3d(faceted.cube.clone()),
            MeshMaterial3d(material),
            MeshTag::new(faceted::tag_value(part.color, part.pattern.bits())),
            Transform::from_translation(part.centre).with_scale(part.size),
        ));
    }
    let [r, g, b, _] = palette::CATEGORIES[1].to_srgba().to_f32_array();
    for &(dev, lo, hi) in &drawn.0.glows {
        commands.spawn((
            StoragePart,
            Glow(dev),
            Mesh3d(faceted.cube.clone()),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgba(r, g, b, 0.0),
                emissive: LinearRgba::rgb(r, g, b),
                alpha_mode: AlphaMode::Add,
                unlit: true,
                ..default()
            })),
            Transform::from_translation((lo + hi) * 0.5).with_scale(hi - lo),
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }
    links::outline(&mut dashes, &lines, &drawn.0);
}

/// Sets each disk's glow by its rate.
fn glow(
    rates: Res<DiskRates>,
    glows: Query<(&Glow, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (glow, handle) in &glows {
        let level = rates.0.get(&glow.0).map_or(0.0, Rate::glow);
        if let Some(mut material) = materials.get_mut(&handle.0) {
            material.base_color.set_alpha(level * 0.8);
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

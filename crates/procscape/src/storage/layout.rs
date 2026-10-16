//! Where each storage object stands on the storage stratum (ADR-305 §10, ADR-304 decision
//! 3): plain data, laid out afresh whenever storage or the floor's extent changes.
//!
//! The disks stand in one row under the floor's centre, along x, each a square slab whose
//! side follows its capacity under the volume rule's γ = ⅓. Partitions are stripes across a
//! disk's top, placed and sized by their sectors. A holder (device-mapper, md) is a slab
//! standing on the stripes or disks it is built from, spanning them. A filesystem is a plate
//! on what it stands on, its used share a solid core and the rest clear; an overlay is a
//! smaller plate stacked on its upper layer's. A filesystem that stands on nothing the
//! collector names (network, FUSE, ZFS) stands in a row behind the disks; memory filesystems
//! in a row in front of them, until the machine stratum, where ADR-304 puts them, is drawn.
//! A swap area is a slab on its partition, or on its file's filesystem.

use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write as _,
};

use bevy::prelude::*;
use procscape_protocol::{BlockDevice, Filesystem, FsKind, Storage, SwapArea, SwapKind};

use super::StorageKey;
use crate::{faceted::Pattern, palette};

/// A disk slab's thickness.
pub const SLAB: f32 = 0.6;
/// A partition stripe's thickness.
pub const STRIPE: f32 = 0.15;
/// A holder slab's thickness.
pub const HOLDER: f32 = 0.45;
/// A filesystem plate's thickness.
pub const PLATE: f32 = 0.3;
/// A plate's free share stands this share of its thickness.
const FREE_SHEET: f32 = 0.3;
/// A disk of one TiB stands this wide; others by the cube root of their size.
pub const SIDE_PER_TIB: f32 = 14.0;
/// The narrowest and widest disk.
pub const SIDE: (f32, f32) = (6.0, 30.0);
/// Space between neighbouring disks, and between rows: a grid cell.
pub const GAP: f32 = 4.8;
/// How far a plate stands in from the edge of what it stands on.
const INSET: f32 = 0.2;
/// A plate that stands on nothing named: this wide.
const FREE_SIDE: f32 = 4.8;
/// A memory filesystem's narrowest and widest.
const MEMORY_SIDE: (f32, f32) = (2.4, 9.6);
/// An overlay's plate: this wide at most, standing on its upper layer's plate.
const OVERLAY_SIDE: f32 = 2.4;
/// How far a disk's glow reaches past its base on every side.
const GLOW_REACH: f32 = 0.6;

/// How a box draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// Opaque.
    Solid,
    /// Translucent: a plate's free space.
    Clear,
}

/// What a box of the stratum belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Owner {
    /// A disk's or a holder's slab, by its device.
    Disk(u32),
    /// A partition's stripe, by its device.
    Stripe(u32),
    /// A filesystem's plate, by its device.
    Fs(u32),
    /// A swap area, by its place in `/proc/swaps`.
    Swap(usize),
}

/// Which box of its owner a part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    /// A disk's, holder's or partition's one box.
    Slab,
    /// A plate's or swap area's used share, solid.
    Core,
    /// A plate's or swap area's free share, a thin clear sheet.
    Sheet,
}

/// A box's identity, stable for as long as its owner is laid out: what keeps its entity
/// when the box moves or resizes (ADR-313).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PartKey {
    /// What it belongs to.
    pub owner: Owner,
    /// Which of its owner's boxes it is.
    pub role: Role,
}

impl PartKey {
    const fn new(owner: Owner, role: Role) -> Self {
        Self { owner, role }
    }
}

/// One box of the stratum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// Its identity.
    pub key: PartKey,
    /// Its centre.
    pub centre: Vec3,
    /// Its size.
    pub size: Vec3,
    /// Its colour, sRGB.
    pub color: [u8; 3],
    /// How it draws.
    pub finish: Finish,
    /// The pattern over it.
    pub pattern: Pattern,
}

impl Part {
    fn spanning(
        key: PartKey,
        (lo, hi): (Vec3, Vec3),
        color: [u8; 3],
        finish: Finish,
        pattern: Pattern,
    ) -> Self {
        Self {
            key,
            centre: (lo + hi) * 0.5,
            size: hi - lo,
            color,
            finish,
            pattern,
        }
    }
}

/// An object one can select, with its box and label.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// What it is.
    pub key: StorageKey,
    /// Its box's lowest corner.
    pub lo: Vec3,
    /// Its box's highest corner.
    pub hi: Vec3,
    /// Its label.
    pub label: String,
    /// Where its label stands: a plate's at the middle of its top, a disk's or a holder's
    /// at the middle of its +z edge, so a disk's name stays clear of its plates' names.
    pub label_at: Vec3,
}

impl Placed {
    /// The centre of its top, where its links and its panel's hairline end.
    #[must_use]
    pub fn top(&self) -> Vec3 {
        Vec3::new(
            (self.lo.x + self.hi.x) * 0.5,
            self.hi.y,
            (self.lo.z + self.hi.z) * 0.5,
        )
    }
}

/// The stratum as laid out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /// Every box to draw.
    pub parts: Vec<Part>,
    /// Every object one can select: disks, holders, filesystems.
    pub placed: Vec<Placed>,
    /// Boxes outlined dashed: filesystems on a server or behind a process.
    pub dashed: Vec<(Vec3, Vec3, [u8; 3])>,
    /// Each disk's glow box under its base, by device.
    pub glows: Vec<(u32, Vec3, Vec3)>,
}

impl Layout {
    /// The placed object with this key.
    #[must_use]
    pub fn find(&self, key: StorageKey) -> Option<&Placed> {
        self.placed.iter().find(|p| p.key == key)
    }

    /// Every box laid out, as its lowest and highest corners.
    #[must_use]
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.placed
            .iter()
            .map(|p| (p.lo, p.hi))
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
    }
}

/// A rectangle on the floor plane and the height of its top.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Support {
    lo: Vec2,
    hi: Vec2,
    top: f32,
}

impl Support {
    fn inset(self, by: f32) -> Self {
        let by = by.min((self.hi - self.lo).min_element() * 0.25);
        Self {
            lo: self.lo + by,
            hi: self.hi - by,
            top: self.top,
        }
    }

    fn union(self, other: Self) -> Self {
        Self {
            lo: self.lo.min(other.lo),
            hi: self.hi.max(other.hi),
            top: self.top.max(other.top),
        }
    }

    fn box_of(self, thick: f32) -> (Vec3, Vec3) {
        (
            Vec3::new(self.lo.x, self.top, self.lo.y),
            Vec3::new(self.hi.x, self.top + thick, self.hi.y),
        )
    }

    /// The part of it from `a` to `b` along x, as shares of its width.
    fn slice(self, a: f32, b: f32) -> Self {
        let w = self.hi.x - self.lo.x;
        Self {
            lo: Vec2::new(self.lo.x + w * a, self.lo.y),
            hi: Vec2::new(self.lo.x + w * b, self.hi.y),
            top: self.top,
        }
    }
}

/// `color` drawn toward `to` by `share`.
fn mix(color: Color, to: Color, share: f32) -> [u8; 3] {
    let [r, g, b, _] = color.mix(&to, share).to_srgba().to_u8_array();
    [r, g, b]
}

/// The storage category's colour.
fn storage() -> Color {
    palette::CATEGORIES[1]
}

/// A disk's colour: the storage colour drawn toward the floor, as buses are.
#[must_use]
pub fn disk_color() -> [u8; 3] {
    mix(storage(), palette::FLOOR, 0.45)
}

/// A partition stripe's colour: lighter than its disk, alternating.
fn stripe_color(i: usize) -> [u8; 3] {
    mix(
        storage(),
        palette::FLOOR,
        if i.is_multiple_of(2) { 0.36 } else { 0.41 },
    )
}

/// A holder's colour.
#[must_use]
pub fn holder_color() -> [u8; 3] {
    mix(storage(), palette::STEEL, 0.35)
}

/// A filesystem plate's colour, by what holds its data.
#[must_use]
pub fn plate_color(kind: FsKind) -> [u8; 3] {
    let white = Color::WHITE;
    match kind {
        FsKind::Local | FsKind::Fuse => mix(storage(), white, 0.45),
        FsKind::Overlay => mix(storage(), white, 0.7),
        FsKind::Memory => mix(palette::CATEGORIES[2], white, 0.25),
        FsKind::Network => mix(palette::CATEGORIES[3], white, 0.25),
    }
}

/// A swap area's colour: memory's, since it holds pages.
#[must_use]
pub fn swap_color() -> [u8; 3] {
    mix(palette::CATEGORIES[2], palette::FLOOR, 0.2)
}

/// A side for `bytes` under the volume rule's γ = ⅓: one TiB at [`SIDE_PER_TIB`].
#[must_use]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn volume_side(bytes: u64) -> f32 {
    let tib = bytes as f64 / f64::from(1u32 << 30) / 1024.0;
    SIDE_PER_TIB * tib.cbrt() as f32
}

/// A disk's side for its size, within [`SIDE`].
#[must_use]
pub fn side(bytes: u64) -> f32 {
    volume_side(bytes).clamp(SIDE.0, SIDE.1)
}

/// A filesystem's label: up to three mount points and how many more, or its type; an
/// overlay's is its type alone, since its mount points are long and its panel lists them.
#[must_use]
pub fn fs_label(fs: &Filesystem) -> String {
    if fs.kind == FsKind::Overlay {
        return fs.fstype.clone();
    }
    let mut text = if fs.mounts.is_empty() {
        fs.fstype.clone()
    } else {
        fs.mounts.join(", ")
    };
    if fs.more_mounts > 0 {
        let _ = write!(text, " +{}", fs.more_mounts);
    }
    if let Some(source) = &fs.source {
        let _ = write!(text, " · {source}");
    }
    text
}

/// Lays out `storage` on the stratum whose slab's top is at `level`, its disks centred on
/// `centre` (x, z).
#[must_use]
pub fn lay(storage: &Storage, centre: Vec2, level: f32) -> Layout {
    let mut out = Layout::default();
    let mut supports: HashMap<u32, Support> = HashMap::new();
    let (roots, holders): (Vec<&BlockDevice>, Vec<&BlockDevice>) =
        storage.devices.iter().partition(|d| d.slaves.is_empty());
    let deepest = roots.iter().map(|d| side(d.bytes())).fold(SIDE.0, f32::max);
    let row: f32 = roots.iter().map(|d| side(d.bytes())).sum::<f32>()
        + GAP * roots.len().saturating_sub(1) as f32;
    let mut x = centre.x - row * 0.5;
    for disk in &roots {
        let s = side(disk.bytes());
        lay_disk(
            &mut out,
            &mut supports,
            disk,
            Vec2::new(x, centre.y),
            s,
            level,
        );
        x += s + GAP;
    }
    lay_holders(&mut out, &mut supports, &holders);
    let first_free = centre.x - row * 0.5;
    let rows = Rows {
        free: (first_free, centre.y + deepest * 0.5 + GAP + FREE_SIDE * 0.5),
        memory: (
            first_free,
            centre.y - deepest * 0.5 - GAP - MEMORY_SIDE.1 * 0.5,
        ),
        level,
    };
    let plates = lay_filesystems(&mut out, &supports, &storage.filesystems, rows);
    lay_swaps(&mut out, &supports, &plates, &storage.swaps);
    out
}

/// One disk at `at` (its −x edge and its centre along z) with side `s`, and its partitions.
fn lay_disk(
    out: &mut Layout,
    supports: &mut HashMap<u32, Support>,
    disk: &BlockDevice,
    at: Vec2,
    s: f32,
    level: f32,
) {
    let lo = Vec3::new(at.x, level, at.y - s * 0.5);
    let hi = Vec3::new(at.x + s, level + SLAB, at.y + s * 0.5);
    out.parts.push(Part::spanning(
        PartKey::new(Owner::Disk(disk.dev), Role::Slab),
        (lo, hi),
        disk_color(),
        Finish::Solid,
        Pattern::Solid,
    ));
    out.placed.push(Placed {
        key: StorageKey::Disk(disk.dev),
        lo,
        hi,
        label: disk.display_name().to_owned(),
        label_at: Vec3::new((lo.x + hi.x) * 0.5, hi.y, hi.z),
    });
    // A skirt around the disk's base, which its glow lights.
    out.glows.push((
        disk.dev,
        Vec3::new(lo.x - GLOW_REACH, level - 0.05, lo.z - GLOW_REACH),
        Vec3::new(hi.x + GLOW_REACH, level + SLAB * 0.5, hi.z + GLOW_REACH),
    ));
    let top = Support {
        lo: lo.xz(),
        hi: hi.xz(),
        top: hi.y,
    };
    supports.insert(disk.dev, top);
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let share = |sectors: u64| (sectors as f64 / disk.sectors.max(1) as f64).clamp(0.0, 1.0) as f32;
    for (i, p) in disk.partitions.iter().enumerate() {
        let (a, b) = (share(p.start), share(p.start.saturating_add(p.sectors)));
        let stripe = top.slice(a, b);
        let stripe = Support {
            lo: stripe.lo + Vec2::new(0.05, 0.15),
            hi: stripe.hi - Vec2::new(0.05, 0.15),
            top: stripe.top,
        };
        if stripe.hi.x <= stripe.lo.x {
            continue;
        }
        let (plo, phi) = stripe.box_of(STRIPE);
        out.parts.push(Part::spanning(
            PartKey::new(Owner::Stripe(p.dev), Role::Slab),
            (plo, phi),
            stripe_color(i),
            Finish::Solid,
            Pattern::Solid,
        ));
        supports.insert(
            p.dev,
            Support {
                top: phi.y,
                ..stripe
            },
        );
    }
}

/// Each holder on what it is built from, those built on holders after them; a holder whose
/// parts are not laid out is left out.
fn lay_holders(out: &mut Layout, supports: &mut HashMap<u32, Support>, holders: &[&BlockDevice]) {
    let mut left: Vec<&BlockDevice> = holders.to_vec();
    while !left.is_empty() {
        let before = left.len();
        left.retain(|holder| {
            let parts: Option<Vec<Support>> = holder
                .slaves
                .iter()
                .map(|s| supports.get(s).copied())
                .collect();
            let Some(parts) = parts.filter(|p| !p.is_empty()) else {
                return true;
            };
            let under = parts
                .into_iter()
                .reduce(Support::union)
                .unwrap_or_else(|| unreachable!());
            let at = under.inset(0.3);
            let (lo, hi) = at.box_of(HOLDER);
            out.parts.push(Part::spanning(
                PartKey::new(Owner::Disk(holder.dev), Role::Slab),
                (lo, hi),
                holder_color(),
                Finish::Solid,
                Pattern::Solid,
            ));
            out.placed.push(Placed {
                key: StorageKey::Disk(holder.dev),
                lo,
                hi,
                label: holder.display_name().to_owned(),
                label_at: Vec3::new((lo.x + hi.x) * 0.5, hi.y, hi.z),
            });
            supports.insert(holder.dev, Support { top: hi.y, ..at });
            false
        });
        if left.len() == before {
            break;
        }
    }
}

/// Where the free and memory rows start (x, z of the first plate's centre), and the
/// stratum's level.
#[derive(Clone, Copy)]
struct Rows {
    free: (f32, f32),
    memory: (f32, f32),
    level: f32,
}

/// One filesystem's plate on `under`: its used share solid and the rest clear, or all clear
/// when it was not measured; dashed when it stands on a server or behind a process.
fn plate(out: &mut Layout, fs: &Filesystem, under: Support) -> Support {
    let (lo, hi) = under.box_of(PLATE);
    let color = plate_color(fs.kind);
    let pattern = if fs.kind == FsKind::Fuse {
        Pattern::Dots
    } else {
        Pattern::Solid
    };
    // The free share is a thin translucent sheet beside the solid core of the used share, so
    // the plate reads as a bar of how full it is; a plate not measured is all sheet.
    let free_color = mix(
        Color::srgb_u8(color[0], color[1], color[2]),
        Color::WHITE,
        0.35,
    );
    let key = |role| PartKey::new(Owner::Fs(fs.dev), role);
    let sheet = |from: f32| {
        Part::spanning(
            key(Role::Sheet),
            (
                Vec3::new(from, lo.y, lo.z),
                Vec3::new(hi.x, lo.y + PLATE * FREE_SHEET, hi.z),
            ),
            free_color,
            Finish::Clear,
            pattern,
        )
    };
    match fs.usage {
        Some(usage) => {
            let used = usage.used_share();
            let split = lo.x + (hi.x - lo.x) * used;
            if used > 0.0 {
                let core_hi = Vec3::new(split, hi.y, hi.z);
                out.parts.push(Part::spanning(
                    key(Role::Core),
                    (lo, core_hi),
                    color,
                    Finish::Solid,
                    pattern,
                ));
            }
            if used < 1.0 {
                out.parts.push(sheet(split));
            }
        }
        None => out.parts.push(sheet(lo.x)),
    }
    if matches!(fs.kind, FsKind::Network | FsKind::Fuse) {
        out.dashed.push((lo, hi, color));
    }
    let label = fs_label(fs);
    out.placed.push(Placed {
        key: StorageKey::Fs(fs.dev),
        lo,
        hi,
        label_at: Vec3::new((lo.x + hi.x) * 0.5, hi.y, (lo.z + hi.z) * 0.5),
        label,
    });
    Support { top: hi.y, ..under }
}

/// Every filesystem: on what it stands on, overlays on their upper layer's plate, the rest
/// in the free and memory rows. Returns the plates of those standing on a device, by
/// filesystem: a filesystem's device number may be its partition's too, so they are kept
/// apart from the devices' tops.
fn lay_filesystems(
    out: &mut Layout,
    supports: &HashMap<u32, Support>,
    filesystems: &[Filesystem],
    rows: Rows,
) -> HashMap<u32, Support> {
    // Filesystems sharing what they stand on split it along x.
    let mut on: BTreeMap<u32, Vec<&Filesystem>> = BTreeMap::new();
    let mut overlays: Vec<&Filesystem> = Vec::new();
    let mut free: Vec<&Filesystem> = Vec::new();
    let mut memory: Vec<&Filesystem> = Vec::new();
    for fs in filesystems {
        match (fs.kind, fs.on) {
            (FsKind::Overlay, Some(_)) => overlays.push(fs),
            (FsKind::Memory, _) => memory.push(fs),
            (FsKind::Local, Some(dev)) if supports.contains_key(&dev) => {
                on.entry(dev).or_default().push(fs);
            }
            _ => free.push(fs),
        }
    }
    let mut plates: HashMap<u32, Support> = HashMap::new();
    for (dev, list) in on {
        let under = supports[&dev];
        #[allow(clippy::cast_precision_loss)]
        let n = list.len() as f32;
        for (i, fs) in list.into_iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let i = i as f32;
            let at = under.slice(i / n, (i + 1.0) / n).inset(INSET);
            plates.insert(fs.dev, plate(out, fs, at));
        }
    }
    // Overlays stand side by side on their host's plate, along its −z edge.
    let mut stood: HashMap<u32, usize> = HashMap::new();
    for fs in overlays {
        let Some(&host) = fs.on.and_then(|dev| plates.get(&dev)) else {
            free.push(fs);
            continue;
        };
        let k = stood.entry(fs.on.unwrap_or_default()).or_default();
        let side = OVERLAY_SIDE.min((host.hi - host.lo).min_element() * 0.4);
        #[allow(clippy::cast_precision_loss)]
        let x = host.lo.x + INSET + (side + INSET) * *k as f32;
        *k += 1;
        if x + side > host.hi.x {
            free.push(fs);
            continue;
        }
        let at = Support {
            lo: Vec2::new(x, host.lo.y + INSET),
            hi: Vec2::new(x + side, host.lo.y + INSET + side),
            top: host.top,
        };
        plate(out, fs, at);
    }
    let in_row = |out: &mut Layout, list: Vec<&Filesystem>, (x0, z): (f32, f32), memory: bool| {
        let mut x = x0;
        for fs in list {
            let s = if memory {
                fs.usage.map_or(MEMORY_SIDE.0, |u| {
                    volume_side(u.size).clamp(MEMORY_SIDE.0, MEMORY_SIDE.1)
                })
            } else {
                FREE_SIDE
            };
            let at = Support {
                lo: Vec2::new(x, z - s * 0.5),
                hi: Vec2::new(x + s, z + s * 0.5),
                top: rows.level,
            };
            plate(out, fs, at);
            x += s + GAP * 0.25;
        }
    };
    in_row(out, free, rows.free, false);
    in_row(out, memory, rows.memory, true);
    plates
}

/// Each swap area as a slab on its partition or device, or on its file's filesystem plate,
/// its used share solid.
fn lay_swaps(
    out: &mut Layout,
    supports: &HashMap<u32, Support>,
    plates: &HashMap<u32, Support>,
    swaps: &[SwapArea],
) {
    for (n, swap) in swaps.iter().enumerate() {
        let on = match swap.kind {
            SwapKind::Partition => supports,
            SwapKind::File => plates,
        };
        let Some(under) = swap.on.and_then(|dev| on.get(&dev)) else {
            continue;
        };
        let at = match swap.kind {
            SwapKind::Partition => under.inset(INSET),
            // A swap file is a small slab at its filesystem plate's +x end.
            SwapKind::File => under.slice(0.75, 1.0).inset(INSET),
        };
        let (lo, hi) = at.box_of(PLATE);
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        let used = if swap.size == 0 {
            0.0
        } else {
            (swap.used as f64 / swap.size as f64).clamp(0.0, 1.0) as f32
        };
        let split = lo.x + (hi.x - lo.x) * used;
        if used > 0.0 {
            out.parts.push(Part::spanning(
                PartKey::new(Owner::Swap(n), Role::Core),
                (lo, Vec3::new(split, hi.y, hi.z)),
                swap_color(),
                Finish::Solid,
                Pattern::Solid,
            ));
        }
        if used < 1.0 {
            out.parts.push(Part::spanning(
                PartKey::new(Owner::Swap(n), Role::Sheet),
                (
                    Vec3::new(split, lo.y, lo.z),
                    Vec3::new(hi.x, lo.y + PLATE * FREE_SHEET, hi.z),
                ),
                swap_color(),
                Finish::Clear,
                Pattern::Solid,
            ));
        }
    }
}

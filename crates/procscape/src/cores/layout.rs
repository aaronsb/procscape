//! Where the cores stand in the machine stratum (ADR-305 §8, ADR-304 decision 4): each CPU a
//! square pyramid, the SMT siblings of a core side by side on a core plate, a package's core
//! plates in rows on a package plate, the packages in a row, and the stratum's slab under them
//! all, centred on the ground's footprint.
//!
//! The order is fixed by the CPUs' numbers: packages by number, a package's cores by their
//! lowest CPU, row by row along +x then +z, and a core's siblings by number along +x. Nothing
//! here moves with load; only a pyramid's brightness does ([`super::draw`]).

use std::collections::BTreeMap;

use bevy::prelude::*;
use procscape_layout::Stratum;
use procscape_protocol::Cpu;

/// A pyramid's base, square.
pub const BASE: f32 = 2.4;
/// A pyramid's height, base to apex.
pub const HEIGHT: f32 = 2.4;
/// Between the centres of two siblings on a core plate.
const SIBLING_PITCH: f32 = 2.8;
/// A core plate's depth, along z: a pyramid's base and 0.4 either side.
const CORE_DEPTH: f32 = 3.2;
/// A core plate's thickness.
pub const CORE_THICK: f32 = 0.2;
/// Between two core plates on a package.
const CORE_GAP: f32 = 1.4;
/// A package plate's margin around its core plates.
const PACKAGE_MARGIN: f32 = 1.2;
/// A package plate's thickness.
pub const PACKAGE_THICK: f32 = 0.3;
/// Between two packages.
const PACKAGE_GAP: f32 = 2.4;
/// The stratum's slab's margin around the packages.
const SLAB_MARGIN: f32 = 2.0;
/// The stratum's slab's thickness, as the stacked floors' slab (slabs.rs).
pub const SLAB_THICK: f32 = 0.3;

/// A box by its centre and size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    /// Its centre.
    pub centre: Vec3,
    /// Its size.
    pub size: Vec3,
}

impl Plate {
    fn new(lo: Vec2, hi: Vec2, bottom: f32, thick: f32) -> Self {
        let mid = (lo + hi) * 0.5;
        Self {
            centre: Vec3::new(mid.x, bottom + thick * 0.5, mid.y),
            size: Vec3::new(hi.x - lo.x, thick, hi.y - lo.y),
        }
    }
}

/// One CPU's pyramid: its number and the centre of its base.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pyramid {
    /// The CPU's number.
    pub number: u32,
    /// The centre of its base.
    pub base: Vec3,
}

impl Pyramid {
    /// Its apex, where core lines end.
    #[must_use]
    pub fn apex(&self) -> Vec3 {
        self.base + Vec3::Y * HEIGHT
    }

    /// Its box, by its lowest and highest corners.
    #[must_use]
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let half = Vec3::new(BASE * 0.5, 0.0, BASE * 0.5);
        (self.base - half, self.base + half + Vec3::Y * HEIGHT)
    }
}

/// Everything the cores stand on and as, laid out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    /// One per CPU, by number.
    pub pyramids: Vec<Pyramid>,
    /// One per core.
    pub cores: Vec<Plate>,
    /// One per package.
    pub packages: Vec<Plate>,
    /// The stratum's slab under them all; `None` with no CPUs.
    pub slab: Option<Plate>,
}

/// Lays out `cpus` centred at `centre` (x, z) on the machine stratum's slab.
#[must_use]
pub fn lay(cpus: &[Cpu], centre: Vec2) -> Laid {
    // Package → core → its CPUs, each ordered by number.
    let mut packages: BTreeMap<u32, BTreeMap<u32, Vec<u32>>> = BTreeMap::new();
    for cpu in cpus {
        packages
            .entry(cpu.package)
            .or_default()
            .entry(cpu.core)
            .or_default()
            .push(cpu.number);
    }
    for cores in packages.values_mut() {
        for siblings in cores.values_mut() {
            siblings.sort_unstable();
        }
    }
    let top = Stratum::Machine.level(0);
    let (on_package, on_core) = (top + PACKAGE_THICK, top + PACKAGE_THICK + CORE_THICK);

    // Each package's grid, laid from x = 0, and its size.
    let shapes: Vec<(usize, Vec2, f32)> = packages
        .values()
        .map(|cores| {
            let widest = cores.values().map(Vec::len).max().unwrap_or(1);
            #[allow(clippy::cast_precision_loss)]
            let width = widest as f32 * SIBLING_PITCH;
            let n = cores.len();
            let cols = (1..=n).find(|c| c * c >= n).unwrap_or(1);
            let rows = n.div_ceil(cols);
            #[allow(clippy::cast_precision_loss)]
            let size = Vec2::new(
                cols as f32 * (width + CORE_GAP) - CORE_GAP,
                rows as f32 * (CORE_DEPTH + CORE_GAP) - CORE_GAP,
            ) + Vec2::splat(2.0 * PACKAGE_MARGIN);
            (cols, size, width)
        })
        .collect();
    let total = Vec2::new(
        shapes.iter().map(|s| s.1.x).sum::<f32>()
            + PACKAGE_GAP * shapes.len().saturating_sub(1) as f32,
        shapes.iter().map(|s| s.1.y).fold(0.0, f32::max),
    );

    let mut laid = Laid::default();
    let mut x = centre.x - total.x * 0.5;
    for (cores, &(cols, size, width)) in packages.values().zip(&shapes) {
        let lo = Vec2::new(x, centre.y - size.y * 0.5);
        laid.packages
            .push(Plate::new(lo, lo + size, top, PACKAGE_THICK));
        for (k, siblings) in cores.values().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let at = lo
                + Vec2::splat(PACKAGE_MARGIN)
                + Vec2::new(
                    (k % cols) as f32 * (width + CORE_GAP),
                    (k / cols) as f32 * (CORE_DEPTH + CORE_GAP),
                );
            let plate = Plate::new(
                at,
                at + Vec2::new(width, CORE_DEPTH),
                on_package,
                CORE_THICK,
            );
            laid.cores.push(plate);
            #[allow(clippy::cast_precision_loss)]
            let first = plate.centre.x - (siblings.len() - 1) as f32 * SIBLING_PITCH * 0.5;
            for (i, &number) in siblings.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let px = first + i as f32 * SIBLING_PITCH;
                laid.pyramids.push(Pyramid {
                    number,
                    base: Vec3::new(px, on_core, plate.centre.z),
                });
            }
        }
        x += size.x + PACKAGE_GAP;
    }
    laid.pyramids.sort_unstable_by_key(|p| p.number);
    if !laid.packages.is_empty() {
        let half = total * 0.5 + Vec2::splat(SLAB_MARGIN);
        laid.slab = Some(Plate::new(
            centre - half,
            centre + half,
            top - SLAB_THICK,
            SLAB_THICK,
        ));
    }
    laid
}

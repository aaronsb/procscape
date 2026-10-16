//! Which floors are busy (ADR-314 §2): with `levels auto`, crossings hump on a quiet floor,
//! and a busy floor's buses take flight levels instead. A floor is busy when its crossings
//! are dense along its trays or humps would stack into a washboard on one run; hysteresis
//! keeps a floor near the threshold from flipping between the two looks.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::{
    GAP, RAMP, Rail, Strand, floor_of,
    hops::{crossings, runs},
};

/// Crossings per unit of tray length at which a floor turns busy: one every five units.
/// Tuned on measured floors (ADR-314 §2 left 0.5 as a guess): the demo and dense fixtures'
/// floors stay at 0.10 or less, and every floor of a live capture that crosses at all sits
/// at 0.28 or more, where humps on a quiet floor ran into the bands beside them.
pub const BUSY_AT: f32 = 0.2;
/// Crossings per unit of tray length below which a busy floor turns quiet again: about the
/// same ratio below [`BUSY_AT`] as ADR-314's 0.3 below 0.5.
pub const QUIET_BELOW: f32 = 0.12;
/// Humps on one run, within [`WASHBOARD_RUN`] of its length, that make a washboard. Hops
/// close enough to merge into one hump, as over the lanes of one tray, count once.
const WASHBOARD_HUMPS: usize = 3;
/// The length of run a washboard's humps fall within, centre to centre: half a cell.
const WASHBOARD_RUN: f32 = 4.8;

/// One floor's traffic on its tray plane, as humps would draw it, and its mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traffic {
    /// Floor index.
    pub floor: u32,
    /// Crossings humps would draw on its plane.
    pub crossings: usize,
    /// Its trays' length.
    pub ink: f32,
    /// The most humps any one run would draw within [`WASHBOARD_RUN`] of its length: a
    /// washboard at [`WASHBOARD_HUMPS`].
    pub peak: usize,
    /// Whether its buses take flight levels.
    pub busy: bool,
}

impl Traffic {
    /// Whether one run would hump into a washboard.
    #[must_use]
    pub fn washboard(&self) -> bool {
        self.peak >= WASHBOARD_HUMPS
    }

    /// Crossings per unit of tray length.
    #[must_use]
    pub fn density(&self) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let crossings = self.crossings as f32;
        if self.ink > 0.0 {
            crossings / self.ink
        } else if self.crossings > 0 {
            f32::INFINITY
        } else {
            0.0
        }
    }
}

/// Whether a floor of `density` crossings per unit of tray, washboarding or not, is busy,
/// given whether it was busy in the last pass.
fn busy(density: f32, washboard: bool, was_busy: bool) -> bool {
    washboard || density >= BUSY_AT || (was_busy && density >= QUIET_BELOW)
}

/// A run's floor, and the span along it each of its hops would raise.
type Hops = (u32, Vec<(f32, f32)>);

/// Each floor's traffic, from `strands` laid on their floors' tray planes (no levels, before
/// humps) and their trays' `rails`, with its mode: `was_busy` holds the floors the last pass
/// found busy, and a floor seen for the first time starts quiet.
pub(super) fn measure(
    strands: &[Strand],
    rails: &[Rail],
    was_busy: &BTreeSet<u32>,
) -> Vec<Traffic> {
    fn entry(floors: &mut BTreeMap<u32, Traffic>, floor: u32) -> &mut Traffic {
        floors.entry(floor).or_insert(Traffic {
            floor,
            crossings: 0,
            ink: 0.0,
            peak: 0,
            busy: false,
        })
    }
    let mut floors: BTreeMap<u32, Traffic> = BTreeMap::new();
    // Each tray has two rails, each as long as the tray.
    for rail in rails {
        entry(&mut floors, floor_of(rail.centre.y)).ink += rail.size.x.max(rail.size.z) * 0.5;
    }
    let runs = runs(strands);
    // Where each run along z is crossed, along it: the span each hop would raise.
    let mut hops: HashMap<(usize, usize), Hops> = HashMap::new();
    for (z, x) in crossings(&runs) {
        let half = x.width * 0.5 + GAP;
        hops.entry((z.strand, z.from))
            .or_insert((floor_of(z.y), Vec::new()))
            .1
            .push((x.at - half, x.at + half));
    }
    for (floor, mut spans) in hops.into_values() {
        let t = entry(&mut floors, floor);
        t.crossings += spans.len();
        // Hops close together merge into one hump, as `hops::raise` draws them.
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut humps: Vec<(f32, f32)> = Vec::new();
        for (lo, hi) in spans {
            match humps.last_mut() {
                Some(last) if lo <= last.1 + 2.0 * RAMP => last.1 = last.1.max(hi),
                _ => humps.push((lo, hi)),
            }
        }
        let centres: Vec<f32> = humps.iter().map(|(lo, hi)| (lo + hi) * 0.5).collect();
        for (k, c) in centres.iter().enumerate() {
            let within = centres[k..].partition_point(|e| e - c <= WASHBOARD_RUN);
            t.peak = t.peak.max(within);
        }
    }
    floors
        .into_values()
        .map(|t| Traffic {
            busy: busy(t.density(), t.washboard(), was_busy.contains(&t.floor)),
            ..t
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_turn_busy_at_the_threshold_and_quiet_only_below_the_lower_one() {
        // A quiet floor turns busy at 0.2, not before.
        assert!(!busy(0.19, false, false));
        assert!(busy(0.2, false, false));
        // A busy floor stays busy between the two thresholds, and turns quiet below 0.12.
        assert!(busy(0.15, false, true));
        assert!(busy(0.12, false, true));
        assert!(!busy(0.11, false, true));
        // A washboard makes a floor busy whatever its density.
        assert!(busy(0.0, true, false));
        assert!(busy(0.1, true, true));
    }

    #[test]
    fn should_measure_a_floors_density_from_its_crossings_and_ink() {
        let t = |crossings, ink| Traffic {
            floor: 0,
            crossings,
            ink,
            peak: 0,
            busy: false,
        };
        assert!((t(3, 12.0).density() - 0.25).abs() < 1e-6);
        assert!(t(0, 0.0).density().abs() < 1e-6);
        assert!(t(1, 0.0).density().is_infinite());
    }
}

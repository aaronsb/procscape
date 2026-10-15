//! The landscape's strata (ADR-308): height between strata orders
//! objects from data at rest below to leaving the host above.
//!
//! Heights are in floor pitches ([`FLOOR_HEIGHT`], 18). The ground holds the floors, 0 to
//! the top of its highest floor's objects. Each stratum below it is a slab two pitches lower
//! than the one above, so a band of [`OBJECT_BAND`] keeps at least a pitch of clear air above
//! it. Above the ground stand the horizon, three pitches above the highest floor, and the sky
//! deck two pitches higher still.
//!
//! The horizon and the deck are held rather than recomputed: [`Horizon`] takes its floor
//! from each full layout and moves only when a newcomer would stand within
//! [`HORIZON_CLEARANCE`] of it.

use crate::FLOOR_HEIGHT;

/// Height of a stratum's band of objects: one tower cap.
pub const OBJECT_BAND: f32 = 16.0;
/// Distance between the strata below the ground: a band and at least a pitch of air.
pub const STRATUM_PITCH: f32 = 2.0 * FLOOR_HEIGHT;
/// Pitches from the highest floor up to the horizon.
const HORIZON_PITCHES: f32 = 3.0;
/// Pitches from the horizon up to the sky deck.
const DECK_PITCHES: f32 = 2.0;
/// A newcomer whose band would reach this close to the horizon moves it.
pub const HORIZON_CLEARANCE: f32 = 2.0;

/// One level of the landscape, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stratum {
    /// Parties off the host: remote endpoints in clouds on the deck.
    Sky,
    /// Interfaces that carry data off the host.
    Horizon,
    /// Processes, on today's floor and its stacked floors.
    Ground,
    /// Volatile state every process draws on.
    Machine,
    /// Data at rest on block devices.
    Storage,
    /// Data that outlives the disks.
    Bedrock,
}

impl Stratum {
    /// Every stratum, top to bottom.
    pub const ALL: [Self; 6] = [
        Self::Sky,
        Self::Horizon,
        Self::Ground,
        Self::Machine,
        Self::Storage,
        Self::Bedrock,
    ];

    /// The stratum's name, as the legend and its label show it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Sky => "sky",
            Self::Horizon => "horizon",
            Self::Ground => "ground",
            Self::Machine => "machine",
            Self::Storage => "storage",
            Self::Bedrock => "bedrock",
        }
    }

    /// What will stand in the stratum, in a few words.
    #[must_use]
    pub fn holds(self) -> &'static str {
        match self {
            Self::Sky => "remote endpoints",
            Self::Horizon => "network interfaces",
            Self::Ground => "processes",
            Self::Machine => "cores, memory, device nodes",
            Self::Storage => "disks, filesystems",
            Self::Bedrock => "firmware, EFI variables, TPM",
        }
    }

    /// The height of the stratum's boundary when the horizon is held at floor `held`
    /// ([`Horizon::floor`]): the deck for the sky, the horizon's plane, the ground's floor,
    /// and the top of each slab below the ground.
    #[must_use]
    pub fn level(self, held: u32) -> f32 {
        let top = held as f32 * FLOOR_HEIGHT;
        match self {
            Self::Sky => top + (HORIZON_PITCHES + DECK_PITCHES) * FLOOR_HEIGHT,
            Self::Horizon => top + HORIZON_PITCHES * FLOOR_HEIGHT,
            Self::Ground => 0.0,
            Self::Machine => -STRATUM_PITCH,
            Self::Storage => -2.0 * STRATUM_PITCH,
            Self::Bedrock => -3.0 * STRATUM_PITCH,
        }
    }
}

/// The top of the ground's band when its highest floor is `floor`: that floor's height and
/// a band of objects on it.
#[must_use]
pub fn ground_top(floor: u32) -> f32 {
    floor as f32 * FLOOR_HEIGHT + OBJECT_BAND
}

/// The floor the horizon and the sky deck are set from. A full layout sets it to the
/// layout's highest floor; a newcomer raises it only when its band would come within
/// [`HORIZON_CLEARANCE`] of the horizon, and then by a pitch per floor it climbs, so the
/// horizon and every cloud on the deck stay put while the ground grows by a floor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Horizon {
    floor: u32,
}

impl Horizon {
    /// Held at a full layout's highest floor.
    #[must_use]
    pub fn laid_out(highest: u32) -> Self {
        Self { floor: highest }
    }

    /// The floor the strata above the ground are measured from.
    #[must_use]
    pub fn floor(self) -> u32 {
        self.floor
    }

    /// The horizon's height.
    #[must_use]
    pub fn height(self) -> f32 {
        Stratum::Horizon.level(self.floor)
    }

    /// The sky deck's height.
    #[must_use]
    pub fn deck(self) -> f32 {
        Stratum::Sky.level(self.floor)
    }

    /// Takes in a newcomer standing on `floor`; whether the horizon moved.
    pub fn admit(&mut self, floor: u32) -> bool {
        let before = self.floor;
        while self.height() - ground_top(floor) <= HORIZON_CLEARANCE {
            self.floor += 1;
        }
        self.floor != before
    }
}

#[cfg(test)]
// Every height here is a whole number, exact in f32, so the expectations compare exactly.
#[allow(clippy::float_cmp)]
mod tests {
    use super::*;

    fn levels(held: u32) -> Vec<(&'static str, f32)> {
        Stratum::ALL
            .iter()
            .map(|s| (s.name(), s.level(held)))
            .collect()
    }

    #[test]
    fn should_set_the_bands_from_the_highest_floor_and_the_floor_pitch() {
        assert_eq!(
            levels(0),
            [
                ("sky", 90.0),
                ("horizon", 54.0),
                ("ground", 0.0),
                ("machine", -36.0),
                ("storage", -72.0),
                ("bedrock", -108.0),
            ]
        );
        // A ground of two floors (F = 1).
        assert_eq!(
            levels(1),
            [
                ("sky", 108.0),
                ("horizon", 72.0),
                ("ground", 0.0),
                ("machine", -36.0),
                ("storage", -72.0),
                ("bedrock", -108.0),
            ]
        );
        assert_eq!(levels(8)[0..2], [("sky", 234.0), ("horizon", 198.0)]);
    }

    #[test]
    fn should_keep_a_band_and_a_pitch_of_air_between_strata() {
        assert_eq!(ground_top(0), 16.0);
        assert_eq!(ground_top(1), 34.0);
        // The horizon stands 38 above the ground's top, whatever the floor.
        for f in [0, 1, 5] {
            assert_eq!(Stratum::Horizon.level(f) - ground_top(f), 38.0);
        }
        // Below the ground: a band of 16, then 20 of air to the slab above.
        assert_eq!(Stratum::Machine.level(0) + OBJECT_BAND, -20.0);
        assert_eq!(Stratum::Storage.level(0) + OBJECT_BAND, -56.0);
        assert_eq!(Stratum::Bedrock.level(0) + OBJECT_BAND, -92.0);
    }

    #[test]
    fn should_hold_the_horizon_while_a_newcomer_adds_one_floor() {
        let mut h = Horizon::laid_out(3);
        assert_eq!((h.height(), h.deck()), (108.0, 144.0));
        assert!(!h.admit(0));
        assert!(!h.admit(3));
        assert!(
            !h.admit(4),
            "one floor up still stands 20 below the horizon"
        );
        assert_eq!(h.height() - ground_top(4), 20.0);
        assert_eq!((h.floor(), h.height(), h.deck()), (3, 108.0, 144.0));
    }

    #[test]
    fn should_move_the_horizon_when_a_newcomer_comes_within_two_of_it() {
        let mut h = Horizon::laid_out(3);
        // Two floors up, the newcomer's band would end 2 below the horizon.
        assert_eq!(h.height() - ground_top(5), 2.0);
        assert!(h.admit(5));
        assert_eq!((h.floor(), h.height(), h.deck()), (4, 126.0, 162.0));
        // Then by a pitch per floor added.
        assert!(h.admit(7));
        assert_eq!((h.floor(), h.height(), h.deck()), (6, 162.0, 198.0));
    }

    #[test]
    fn should_take_each_full_layout_floor_afresh_even_when_it_is_lower() {
        let mut h = Horizon::laid_out(3);
        h.admit(9);
        assert_eq!(h.floor(), 8);
        let h = Horizon::laid_out(1);
        assert_eq!((h.floor(), h.height(), h.deck()), (1, 72.0, 108.0));
    }
}

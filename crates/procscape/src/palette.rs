//! Colors from SPEC §6, §8 and §13, and the strata frame's steel (ADR-308).

use std::collections::HashMap;

use bevy::color::Color;
use procscape_layout::Family;
use procscape_protocol::ProcessId;

use crate::{cards::Mark, faceted::Pattern};

/// Scene background (SPEC §13).
pub const BACKGROUND: Color = Color::srgb_u8(0x03, 0x09, 0x0e);

/// The dark sky straight overhead (ADR-316): darker than the background, so the sky deepens
/// upward from the horizon.
pub const SKY_ZENITH: Color = Color::srgb_u8(0x01, 0x03, 0x06);

/// The dark sky just above the horizon's glow (ADR-316).
pub const SKY_LOW: Color = Color::srgb_u8(0x04, 0x0c, 0x13);

/// The peak of the dark sky's lit band at the horizon (ADR-316): lighter than the sky so the
/// skyline reads against it, darker than the grid so the horizon's outline reads on it.
pub const SKY_BAND: Color = Color::srgb_u8(0x0c, 0x21, 0x2c);

/// Floor surface albedo; lit by the sun and the fill it lands just above the background.
pub const FLOOR: Color = Color::srgb_u8(0x02, 0x06, 0x09);

/// Grid lines on the floor.
pub const GRID: Color = Color::srgb_u8(0x1c, 0x3c, 0x4c);

/// Category colors in the order of SPEC §6.
pub const CATEGORIES: [Color; 13] = [
    Color::srgb_u8(0xff, 0x5f, 0xa8), // graphics
    Color::srgb_u8(0xf5, 0xb8, 0x4a), // storage
    Color::srgb_u8(0xa9, 0x8b, 0xff), // memory
    Color::srgb_u8(0x4f, 0xa8, 0xff), // network
    Color::srgb_u8(0xff, 0x8f, 0x4d), // devices
    Color::srgb_u8(0xff, 0x7a, 0x7a), // security
    Color::srgb_u8(0x3f, 0xd9, 0xb0), // message bus
    Color::srgb_u8(0xd6, 0xe6, 0x5a), // media
    Color::srgb_u8(0x93, 0xa4, 0xb8), // kernel core
    Color::srgb_u8(0xd8, 0xde, 0xe6), // services
    Color::srgb_u8(0x7e, 0xe0, 0x7e), // shell & dev
    Color::srgb_u8(0x8b, 0xe9, 0xfd), // apps
    Color::srgb_u8(0xbe, 0xf6, 0xe8), // other
];

/// The neutral for what no category classifies: the strata frame's labels and plates
/// (ADR-308).
pub const STEEL: Color = Color::srgb_u8(0x9a, 0xa6, 0xb2);

/// A beam's line and fan: the sky's steel, as its collar, endpoints and clouds are (the
/// off-host lines' record, ADR-315).
pub const BEAM: Color = STEEL;

/// Slabs under stacked floors: a shade above the floor so they read against it.
pub const SLAB: Color = Color::srgb_u8(0x10, 0x26, 0x33);

/// The outline around the selected tower (SPEC §15), the pale green of the reference's.
pub const SELECTION: Color = Color::srgb_u8(0xd1, 0xff, 0xce);

/// Each mark's pattern (SPEC §3.1); unmarked memory is plain.
#[must_use]
pub fn mark_pattern(mark: Mark) -> Pattern {
    match mark {
        Mark::None => Pattern::Solid,
        Mark::WriteExec => Pattern::Diagonal,
        Mark::Deleted => Pattern::Crosshatch,
        Mark::Shared => Pattern::Dots,
        Mark::Cage => Pattern::Vertical,
    }
}

/// How far a family's ramp reaches either side of the base brightness (SPEC §8).
const RAMP: f32 = 1.0 / 6.0;

/// Each family member's shade: members in PID order step evenly from `−1/6` (toward black)
/// to `+1/6` (toward white), so identical towers read as a sequence (SPEC §8). Processes
/// outside a family are absent, at shade 0.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn family_shades(families: &[Family]) -> HashMap<ProcessId, f32> {
    let mut shades = HashMap::new();
    for family in families.iter().filter(|f| f.members.len() >= 2) {
        let mut members = family.members.clone();
        members.sort_unstable();
        let last = (members.len() - 1) as f32;
        for (i, id) in members.into_iter().enumerate() {
            shades.insert(id, RAMP * (2.0 * i as f32 / last - 1.0));
        }
    }
    shades
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(pid: u32, start_ticks: u64) -> ProcessId {
        ProcessId { pid, start_ticks }
    }

    #[test]
    fn should_ramp_a_family_by_pid_whatever_its_order_or_start_times() {
        // Listed out of order, with start times that would order them differently.
        let family = Family {
            category: 0,
            name: "worker".into(),
            members: vec![id(30, 1), id(10, 5), id(40, 2), id(20, 9)],
        };
        let shades = family_shades(&[family]);
        for (member, eighteenths) in [
            (id(10, 5), -3.0),
            (id(20, 9), -1.0),
            (id(30, 1), 1.0),
            (id(40, 2), 3.0),
        ] {
            let got = shades[&member];
            assert!((got - eighteenths / 18.0).abs() < 1e-6, "{member:?}: {got}");
        }
    }

    #[test]
    fn should_pattern_each_mark_its_own_way_and_leave_plain_memory_plain() {
        assert_eq!(mark_pattern(Mark::None), Pattern::Solid);
        let patterns = Mark::ALL.map(mark_pattern);
        assert_eq!(
            patterns,
            [
                Pattern::Diagonal,
                Pattern::Crosshatch,
                Pattern::Dots,
                Pattern::Vertical
            ]
        );
    }
}

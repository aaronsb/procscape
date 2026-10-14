//! Colors from SPEC §6, §8 and §13.

use std::collections::HashMap;

use bevy::color::Color;
use procscape_layout::Family;
use procscape_protocol::ProcessId;

/// Scene background (SPEC §13).
pub const BACKGROUND: Color = Color::srgb_u8(0x03, 0x09, 0x0e);

/// Floor surface albedo; lit by the key light it lands just above the background.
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

/// Slabs under stacked floors: a shade above the floor so they read against it.
pub const SLAB: Color = Color::srgb_u8(0x10, 0x26, 0x33);

/// How far a family's ramp reaches either side of the base brightness (SPEC §8).
const RAMP: f32 = 1.0 / 6.0;

/// Each family member's brightness: members in PID order step evenly from `1 − 1/6` to
/// `1 + 1/6`, so identical towers read as a sequence (SPEC §8). Processes outside a family
/// are absent and keep brightness 1.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn family_shades(families: &[Family]) -> HashMap<ProcessId, f32> {
    let mut shades = HashMap::new();
    for family in families {
        let mut members = family.members.clone();
        members.sort_unstable();
        let last = members.len().saturating_sub(1).max(1) as f32;
        for (i, id) in members.into_iter().enumerate() {
            shades.insert(id, 1.0 + RAMP * (2.0 * i as f32 / last - 1.0));
        }
    }
    shades
}

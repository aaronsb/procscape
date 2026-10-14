//! Colors from SPEC §6 and §13.

use bevy::color::Color;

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

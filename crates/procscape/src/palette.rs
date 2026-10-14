//! Colors from SPEC §6, §8 and §13.

use std::collections::HashMap;

use bevy::color::{Color, LinearRgba};
use procscape_layout::Family;
use procscape_protocol::{ProcessId, classify::Role};

use crate::faceted::Pattern;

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

/// The outline around the selected tower (SPEC §15), the pale green of the reference's.
pub const SELECTION: Color = Color::srgb_u8(0xd1, 0xff, 0xce);

/// Each role's pattern (SPEC §3.1). The three file-backed roles, whose teals sit close
/// together, each get their own; heap, stack and guard read apart by hue alone.
#[must_use]
pub fn role_pattern(role: Role) -> Pattern {
    match role {
        Role::Code | Role::Heap | Role::Stack | Role::Guard => Pattern::Solid,
        Role::Writable => Pattern::Diagonal,
        Role::ReadOnly => Pattern::Dots,
        Role::Shared => Pattern::Crosshatch,
        Role::Kernel => Pattern::Vertical,
    }
}

/// Linear luminance below which a pattern is drawn lighter than its face, not darker.
pub(crate) const DARK_FACE: f32 = 0.06;
/// How much darker a pattern is than a face that is not dark.
pub(crate) const INK_DARKER: f32 = 0.6;
/// How much lighter a pattern is than a dark face.
pub(crate) const INK_LIGHTER: f32 = 1.9;

/// A pattern's ink on a face of `face` color: the face scaled darker, or lighter on a dark
/// face, so its hue and saturation hold. `faceted.wesl` applies the same rule.
#[must_use]
pub fn ink(face: LinearRgba) -> LinearRgba {
    let luminance = 0.2126 * face.red + 0.7152 * face.green + 0.0722 * face.blue;
    let k = if luminance < DARK_FACE {
        INK_LIGHTER
    } else {
        INK_DARKER
    };
    LinearRgba::new(
        (face.red * k).min(1.0),
        (face.green * k).min(1.0),
        (face.blue * k).min(1.0),
        face.alpha,
    )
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
    fn should_give_the_three_file_backed_roles_their_own_patterns() {
        let file_backed = [Role::Code, Role::Writable, Role::ReadOnly].map(role_pattern);
        assert_eq!(
            file_backed,
            [Pattern::Solid, Pattern::Diagonal, Pattern::Dots]
        );
        assert_eq!(role_pattern(Role::Shared), Pattern::Crosshatch);
        assert_eq!(role_pattern(Role::Kernel), Pattern::Vertical);
    }

    #[test]
    fn should_shade_ink_darker_on_a_light_face_and_lighter_on_a_dark_one_keeping_hue() {
        let light = LinearRgba::new(0.4, 0.2, 0.1, 1.0);
        let on_light = ink(light);
        assert!((on_light.red - 0.24).abs() < 1e-6);
        assert!(
            (on_light.red / on_light.green - 2.0).abs() < 1e-5,
            "hue held"
        );
        let dark = LinearRgba::new(0.05, 0.02, 0.01, 1.0);
        let on_dark = ink(dark);
        assert!(on_dark.red > dark.red && on_dark.green > dark.green);
        assert!((on_dark.red / on_dark.green - 2.5).abs() < 1e-5, "hue held");
        let bright = ink(LinearRgba::new(0.03, 0.9, 0.0, 1.0));
        assert!(bright.green <= 1.0, "never past white");
    }
}

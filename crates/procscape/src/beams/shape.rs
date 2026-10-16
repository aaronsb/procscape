//! A beam's form (ADR-304 decision 6, ADR-305 §4): where its riser stands in its cell, how
//! wide it is for its count, its centreline from the tower's +z face to the horizon, and the
//! collar it ends in.
//!
//! The riser spot is fixed in the cell's own coordinates rather than measured from the tower,
//! beyond the widest selection box (3.6 from the cell's centre) and ADR-303's terminals (to
//! 5.4), short of the row tray on the cell's edge (6.5): two rows of twelve, floor k taking
//! spot k, so the floors of one cell column never share one. A riser's wide face looks toward
//! +z, its width along x, so a beam at its widest (0.6 by 0.2) fits its spot's 0.8 by 0.3.
//!
//! A band's width stays horizontal through a climb, and a climb bends flatwise, so the riser's
//! width lies across the heading of the last level leg: to face +z the riser is entered along
//! +z. The stub therefore leaves the face along +z, runs along x at a turn and a climb short of
//! the spot's depth, and turns into +z for the last of it, where it bends up. Where that run
//! along x passes over the terminal row, in front of a wide tower, and mid-height would not
//! clear the row's tallest end-piece, the stub still leaves the face at mid-height and climbs
//! in its slot, where no end-piece stands, before it runs over the row.

use bevy::prelude::*;

use crate::{
    routes::{BAND_HEIGHT, BAND_WIDTH, TURN_RADIUS},
    sweep::FLATWISE_RADIUS,
    terminals::scale,
};

/// The first row of riser spots, from the cell's centre toward +z.
pub const SPOT_Z: f32 = 5.65;
/// How far the second row stands behind the first.
pub const SPOT_ROW: f32 = 0.3;
/// The first spot of a row, from the cell's centre along x.
pub const SPOT_X0: f32 = -4.4;
/// Distance between neighbouring spots of a row.
pub const SPOT_DX: f32 = 0.8;
/// Spots in a row.
const ROW_SPOTS: u32 = 12;
/// Spots in a cell: a block taller than this shares them (ADR-304's consequences).
const CELL_SPOTS: u32 = 2 * ROW_SPOTS;
/// The space between the terminal row's last end-piece and the beam's slot: ADR-303's
/// spacing between neighbouring terminals.
pub const SLOT_SPACING: f32 = 0.3;
/// How far short of the spot's depth the stub runs along x: room for the turn into +z and
/// the climb after it, each at its full radius.
pub const JOG: f32 = TURN_RADIUS + FLATWISE_RADIUS;
/// The clearance the stub keeps over the terminal row's end-pieces: ADR-303's gap from every
/// band.
const CLEAR: f32 = 0.1;
/// A collar's side: a square frame lying in the horizon's plane.
pub const COLLAR: f32 = 1.2;
/// The width of a collar's bars, which leaves an opening of 0.7 for a beam of at most 0.6.
pub const COLLAR_BAR: f32 = 0.25;
/// A collar's thickness.
pub const COLLAR_THICK: f32 = 0.15;

/// A beam's width for `count` off-host sockets: a band's 0.3, a step for each doubling by
/// ADR-303's rule, at most 0.6.
#[must_use]
pub fn width(count: u32) -> f32 {
    BAND_WIDTH * scale(count)
}

/// A beam's depth for `count` sockets, growing with its width: 0.1 to 0.2.
#[must_use]
pub fn depth(count: u32) -> f32 {
    BAND_HEIGHT * scale(count)
}

/// The riser spot of floor `floor` in the cell centred at `centre` (x, z).
#[must_use]
pub fn riser_spot(centre: Vec2, floor: u32) -> Vec2 {
    let k = floor % CELL_SPOTS;
    #[allow(clippy::cast_precision_loss)]
    let (along, row) = ((k % ROW_SPOTS) as f32, (k / ROW_SPOTS) as f32);
    centre + Vec2::new(SPOT_X0 + SPOT_DX * along, SPOT_Z + SPOT_ROW * row)
}

/// The tower a beam rises beside, as its stub needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    /// Centre of the tower's base, on its floor, which is its cell's centre.
    pub at: Vec3,
    /// Its floor.
    pub floor: u32,
    /// Half the width of its selection box.
    pub half: f32,
    /// Top of its selection box above its floor.
    pub top: f32,
}

/// The terminal row standing in front of a tower, as the stub needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// The x of its +x end.
    pub end: f32,
    /// The z of its far side, away from the tower.
    pub far: f32,
    /// The height of its tallest end-piece's top above the floor.
    pub top: f32,
}

/// The x at which the stub leaves the face: the slot past the +x end of the terminal row, or
/// the face's middle with no terminals in front of it.
#[must_use]
pub fn slot_x(stand: Stand, row: Option<Row>, count: u32) -> f32 {
    row.map_or(stand.at.x, |r| r.end + SLOT_SPACING + width(count) * 0.5)
}

/// The height above its floor the stub runs along x at: the face's mid-height, or, where that
/// run passes over the terminal row and the tower is too short for mid-height to clear it,
/// [`CLEAR`] over the row's tallest end-piece. The run, swept to the beam's width, spans x from
/// its spot to the slot, which lies past the row's +x end, so it passes over the row exactly
/// when it reaches back past that end and lies no farther out than the row's far side.
#[must_use]
pub fn level(stand: Stand, row: Option<Row>, count: u32) -> f32 {
    let mid = stand.top * 0.5;
    let Some(r) = row else {
        return mid;
    };
    let spot = riser_spot(stand.at.xz(), stand.floor);
    let half = width(count) * 0.5;
    let over = spot.x - half < r.end + CLEAR && r.far + CLEAR > spot.y - JOG - half;
    if over {
        mid.max(r.top + CLEAR + depth(count) * 0.5)
    } else {
        mid
    }
}

/// The beam's centreline: out of the +z face at mid-height at `exit` and along +z; climbing,
/// where `level` stands above mid-height, a climb's radius out from the face, in the slot;
/// along x at `level` a [`JOG`] short of its spot's depth, along +z into the spot, and up to
/// `top`. With the exit already over the spot it runs straight along +z into it.
#[must_use]
pub fn centreline(stand: Stand, exit: f32, level: f32, top: f32) -> Vec<Vec3> {
    let spot = riser_spot(stand.at.xz(), stand.floor);
    let (mid, y) = (stand.at.y + stand.top * 0.5, stand.at.y + level);
    let face = stand.at.z + stand.half;
    let mut line = vec![Vec3::new(exit, mid, face)];
    if (y - mid).abs() > 1e-3 {
        let z = face + FLATWISE_RADIUS;
        line.push(Vec3::new(exit, mid, z));
        line.push(Vec3::new(exit, y, z));
    }
    if (exit - spot.x).abs() > 1e-3 {
        line.push(Vec3::new(exit, y, spot.y - JOG));
        line.push(Vec3::new(spot.x, y, spot.y - JOG));
    }
    line.push(Vec3::new(spot.x, y, spot.y));
    line.push(Vec3::new(spot.x, top, spot.y));
    line
}

/// A collar's four bars around the riser at `spot` (x, z), lying on the plane at `level`:
/// each bar's centre and size.
#[must_use]
pub fn collar_bars(spot: Vec2, level: f32) -> [(Vec3, Vec3); 4] {
    let (s, b) = (COLLAR * 0.5, COLLAR_BAR * 0.5);
    let y = level + COLLAR_THICK * 0.5;
    let across = Vec3::new(COLLAR, COLLAR_THICK, COLLAR_BAR);
    let along = Vec3::new(COLLAR_BAR, COLLAR_THICK, COLLAR);
    [
        (Vec3::new(spot.x, y, spot.y - s + b), across),
        (Vec3::new(spot.x, y, spot.y + s - b), across),
        (Vec3::new(spot.x - s + b, y, spot.y), along),
        (Vec3::new(spot.x + s - b, y, spot.y), along),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    fn stand() -> Stand {
        Stand {
            at: Vec3::new(10.0, 0.0, 20.0),
            floor: 0,
            half: 1.4,
            top: 8.3,
        }
    }

    #[test]
    fn should_step_the_width_with_each_doubling_from_0_3_to_0_6() {
        let widths: Vec<f32> = [1, 2, 3, 4, 7, 8, 15, 16, 37, 1000]
            .into_iter()
            .map(width)
            .collect();
        let want = [0.3, 0.375, 0.375, 0.45, 0.45, 0.525, 0.525, 0.6, 0.6, 0.6];
        for (got, want) in widths.iter().zip(want) {
            assert!(near(*got, want), "{widths:?}");
        }
        assert!(near(depth(1), 0.1) && near(depth(16), 0.2));
        // At its widest it fits its spot: 0.8 along x, 0.3 along z.
        assert!(width(u32::MAX) < SPOT_DX && depth(u32::MAX) < SPOT_ROW);
    }

    #[test]
    fn should_fix_the_spot_in_the_cell_two_rows_of_twelve_floor_k_taking_spot_k() {
        let centre = Vec2::new(10.0, 20.0);
        let at = |floor| riser_spot(centre, floor) - centre;
        assert!(at(0).distance(Vec2::new(-4.4, 5.65)) < 1e-4);
        assert!(at(11).distance(Vec2::new(4.4, 5.65)) < 1e-4);
        assert!(at(12).distance(Vec2::new(-4.4, 5.95)) < 1e-4);
        assert!(at(23).distance(Vec2::new(4.4, 5.95)) < 1e-4);
        assert_eq!(at(24), at(0), "a block past 24 floors shares them");
        // Beyond the widest selection box and the terminals, short of the row tray.
        for floor in 0..24 {
            let z = at(floor).y;
            assert!(z - depth(16) * 0.5 > 5.4 && z + depth(16) * 0.5 < 6.5);
        }
    }

    #[test]
    fn should_leave_the_face_at_mid_height_past_the_terminal_row_and_rise_at_the_spot() {
        let row = Some(Row {
            end: 12.4,
            far: 23.2,
            top: 0.8,
        });
        let line = centreline(
            stand(),
            slot_x(stand(), row, 4),
            level(stand(), row, 4),
            72.15,
        );
        let spot = riser_spot(Vec2::new(10.0, 20.0), 0);
        // The slot: the row's end, ADR-303's spacing, and half the beam (0.45 wide at 4).
        let exit = 12.4 + 0.3 + 0.225;
        assert_eq!(line.len(), 5);
        assert!(
            line[0].distance(Vec3::new(exit, 4.15, 21.4)) < 1e-4,
            "{line:?}"
        );
        // Level along +z, then along x, short of the spot's depth.
        assert!(near(line[1].x, exit) && near(line[1].y, 4.15));
        assert!(near(line[1].z, spot.y - 0.7));
        assert!(near(line[2].x, spot.x) && near(line[2].z, spot.y - 0.7));
        // Along +z into the spot, so the climb leaves the riser's wide face toward +z.
        assert!(line[3].distance(Vec3::new(spot.x, 4.15, spot.y)) < 1e-4);
        assert!(line[4].distance(Vec3::new(spot.x, 72.15, spot.y)) < 1e-4);
        let last_level = (line[3] - line[2]).normalize();
        assert!(last_level.distance(Vec3::Z) < 1e-4);
    }

    #[test]
    fn should_run_at_mid_height_unless_its_run_along_x_passes_over_a_taller_terminal_row() {
        // Mid-height of a selection box 8.3 tall.
        assert!(near(level(stand(), None, 1), 4.15));
        // Floor 0's spot is at x 5.6, z 25.65, so the run along x lies at z 24.95, and at 16
        // sockets reaches 0.3 to either side: a row ending at x 11 and reaching z 24.65 lies
        // under it.
        let row = |top, end, far| Some(Row { end, far, top });
        assert!(
            near(level(stand(), row(2.4, 11.0, 24.65), 16), 4.15),
            "a tall tower clears it"
        );
        let mut short = stand();
        short.top = 1.65;
        // Over a box 2.4 tall: the gap of 0.1 and half the beam's 0.2 depth.
        assert!(near(level(short, row(2.4, 11.0, 24.65), 16), 2.6));
        assert!(
            near(level(short, row(0.4, 11.0, 24.65), 16), 0.825),
            "a low row leaves it at mid-height"
        );
        assert!(
            near(level(short, row(2.4, 11.0, 24.4), 16), 0.825),
            "a row short of the run in z leaves it at mid-height"
        );
        assert!(
            near(level(short, row(2.4, 5.1, 24.65), 16), 0.825),
            "a row ending short of the spot in x leaves it at mid-height"
        );
    }

    #[test]
    fn should_leave_a_short_tower_at_mid_height_and_climb_in_its_slot_to_clear_its_row() {
        let mut short = stand();
        short.top = 1.65;
        let row = Some(Row {
            end: 11.0,
            far: 24.65,
            top: 2.4,
        });
        let exit = slot_x(short, row, 16);
        let line = centreline(short, exit, level(short, row, 16), 72.15);
        let spot = riser_spot(Vec2::new(10.0, 20.0), 0);
        assert_eq!(line.len(), 7, "{line:?}");
        // On the face at mid-height, below the tower's top.
        assert!(line[0].distance(Vec3::new(exit, 0.825, 21.4)) < 1e-4);
        // A climb's radius out, up in the slot to clear the row, and on along +z.
        assert!(line[1].distance(Vec3::new(exit, 0.825, 21.6)) < 1e-4);
        assert!(line[2].distance(Vec3::new(exit, 2.6, 21.6)) < 1e-4);
        assert!(line[3].distance(Vec3::new(exit, 2.6, spot.y - JOG)) < 1e-4);
        assert!(line[4].distance(Vec3::new(spot.x, 2.6, spot.y - JOG)) < 1e-4);
        assert!(line[5].distance(Vec3::new(spot.x, 2.6, spot.y)) < 1e-4);
        assert!(line[6].distance(Vec3::new(spot.x, 72.15, spot.y)) < 1e-4);
        // Room on the leg after the climb for its bend back to level and the turn along x.
        assert!(line[3].z - line[2].z >= FLATWISE_RADIUS + TURN_RADIUS);
    }

    #[test]
    fn should_leave_the_face_middle_without_terminals_and_run_straight_over_its_spot() {
        assert!(near(slot_x(stand(), None, 37), 10.0));
        let mut up = stand();
        up.floor = 1;
        up.at.y = 18.0;
        let spot = riser_spot(Vec2::new(10.0, 20.0), 1);
        let line = centreline(up, spot.x, level(up, None, 1), 90.0);
        assert_eq!(line.len(), 3, "{line:?}");
        assert!(line[0].distance(Vec3::new(spot.x, 22.15, 21.4)) < 1e-4);
    }

    #[test]
    fn should_ring_the_riser_with_a_square_collar_on_the_horizon() {
        let bars = collar_bars(Vec2::new(5.6, 25.65), 72.0);
        let (lo, hi) = bars.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), (c, s)| (lo.min(*c - *s * 0.5), hi.max(*c + *s * 0.5)),
        );
        assert!(lo.distance(Vec3::new(5.0, 72.0, 25.05)) < 1e-4, "{lo}");
        assert!(hi.distance(Vec3::new(6.2, 72.15, 26.25)) < 1e-4, "{hi}");
        // The opening clears the widest beam.
        assert!(COLLAR - 2.0 * COLLAR_BAR > width(u32::MAX));
    }
}

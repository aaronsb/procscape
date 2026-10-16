//! A beam's form (ADR-304 decision 6 as PR #108's record amends it, ADR-305 §4): where its
//! riser stands in its cell, how wide its line is for its count, its path from the tower's +z face
//! to the horizon, the collar it passes through, and the curve on to each endpoint.
//!
//! The riser spot is fixed in the cell's own coordinates rather than measured from the tower,
//! beyond the widest selection box (3.6 from the cell's centre) and ADR-303's terminals (to
//! 5.4), short of the row tray on the cell's edge (6.5): two rows of twelve, floor k taking
//! spot k, so the floors of one cell column never share one.
//!
//! A beam is a line of constant width on screen, so it has no width axis to keep through a
//! climb: its stub leaves the +z face at mid-height in the slot past the terminal row, runs
//! along +z to its spot's depth, then along x to the spot, and rises straight from there. The
//! run along x lies at the spot's depth, 5.65 or 5.95 from the cell's centre, beyond the
//! terminals of a narrow tower; in front of a wide tower a large end-piece reaches past it,
//! and where the run passes over a taller end-piece the stub climbs in its slot, where no
//! end-piece stands, to [`CLEAR`] over the row's tallest end-piece, as on main since PR #101.

use bevy::prelude::*;

use crate::{sweep::FLATWISE_RADIUS, terminals::scale};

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
/// The clearance the stub keeps over the terminal row's end-pieces: ADR-303's gap from every
/// band.
pub const CLEAR: f32 = 0.1;
/// How far out from the face the stub climbs in its slot: a climb's radius, as on main.
const CLIMB_OUT: f32 = FLATWISE_RADIUS;
/// A collar's side: a square frame lying in the horizon's plane.
pub const COLLAR: f32 = 1.2;
/// The width of a collar's bars, which leaves an opening of 0.7 for a beam of at most 0.6.
pub const COLLAR_BAR: f32 = 0.25;
/// A collar's thickness.
pub const COLLAR_THICK: f32 = 0.15;
/// A beam's line width on screen for one connection, in pixels; it steps with each doubling
/// of its count by ADR-303's rule, to twice this.
pub const LINE_PX: f32 = 1.5;
/// A fan curve's width on screen, in pixels.
pub const FAN_PX: f32 = 1.5;
/// How much wider a selected process's beam and fan are drawn, in pixels.
pub const CHOSEN_PX: f32 = 1.0;
/// Straight segments each fan curve is drawn with.
pub const FAN_SEGMENTS: usize = 16;

/// A beam's line width on screen for `count` connections off the host: [`LINE_PX`], a step
/// for each doubling, at most twice that.
#[must_use]
pub fn width_px(count: u32) -> f32 {
    LINE_PX * scale(count)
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

/// The x at which the stub leaves the face: the slot past the +x end of the terminal row
/// drawn in front of it, or the face's middle with no terminals there.
#[must_use]
pub fn slot_x(stand: Stand, row: Option<Row>) -> f32 {
    row.map_or(stand.at.x, |r| r.end + SLOT_SPACING)
}

/// The height above its floor the stub runs along x at: the face's mid-height, or, where that
/// run passes over the terminal row and the tower is too short for mid-height to clear it,
/// [`CLEAR`] over the row's tallest end-piece. The run spans x from its spot to the slot,
/// which lies past the row's +x end, so it passes over the row exactly when its spot lies
/// short of the row's end and the row reaches out to the spot's depth.
#[must_use]
pub fn level(stand: Stand, row: Option<Row>) -> f32 {
    let mid = stand.top * 0.5;
    let Some(r) = row else {
        return mid;
    };
    let spot = riser_spot(stand.at.xz(), stand.floor);
    let over = spot.x < r.end + CLEAR && r.far + CLEAR > spot.y;
    if over { mid.max(r.top + CLEAR) } else { mid }
}

/// The beam's path: out of the +z face at mid-height at `exit`; where `level` stands above
/// mid-height, a climb's radius out from the face and up in the slot; along +z to its spot's
/// depth, along x to the spot, and straight up to `top`. With the exit already over the spot
/// it runs along +z straight into it.
#[must_use]
pub fn centreline(stand: Stand, exit: f32, level: f32, top: f32) -> Vec<Vec3> {
    let spot = riser_spot(stand.at.xz(), stand.floor);
    let (mid, y) = (stand.at.y + stand.top * 0.5, stand.at.y + level);
    let face = stand.at.z + stand.half;
    let mut line = vec![Vec3::new(exit, mid, face)];
    if (y - mid).abs() > 1e-3 {
        let z = face + CLIMB_OUT;
        line.push(Vec3::new(exit, mid, z));
        line.push(Vec3::new(exit, y, z));
    }
    if (exit - spot.x).abs() > 1e-3 {
        line.push(Vec3::new(exit, y, spot.y));
    }
    line.push(Vec3::new(spot.x, y, spot.y));
    line.push(Vec3::new(spot.x, top, spot.y));
    line
}

/// The fan curve from the collar's centre `from` to an endpoint's vertex `to`: a cubic whose
/// control points lie a third of the rise above `from` and a third below `to`, so it leaves
/// the collar straight up and meets the endpoint from straight below, drawn as
/// [`FAN_SEGMENTS`] straight segments.
#[must_use]
pub fn fan(from: Vec3, to: Vec3) -> Vec<Vec3> {
    let third = Vec3::Y * (to.y - from.y) / 3.0;
    let (p1, p2) = (from + third, to - third);
    (0..=FAN_SEGMENTS)
        .map(|k| {
            #[allow(clippy::cast_precision_loss)]
            let t = k as f32 / FAN_SEGMENTS as f32;
            let u = 1.0 - t;
            from * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + to * (t * t * t)
        })
        .collect()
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
    fn should_step_the_line_width_with_each_doubling_from_1_5_to_3_px() {
        let widths: Vec<f32> = [1, 2, 3, 4, 7, 8, 15, 16, 37, 1000]
            .into_iter()
            .map(width_px)
            .collect();
        let want = [1.5, 1.875, 1.875, 2.25, 2.25, 2.625, 2.625, 3.0, 3.0, 3.0];
        for (got, want) in widths.iter().zip(want) {
            assert!(near(*got, want), "{widths:?}");
        }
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
            assert!(z > 5.4 && z < 6.5);
        }
    }

    #[test]
    fn should_run_along_z_to_the_spots_depth_then_along_x_and_rise() {
        let row = Some(Row {
            end: 12.4,
            far: 23.2,
            top: 0.8,
        });
        let exit = slot_x(stand(), row);
        assert!(near(exit, 12.7), "the row's end and ADR-303's spacing");
        let line = centreline(stand(), exit, level(stand(), row), 72.15);
        let spot = riser_spot(Vec2::new(10.0, 20.0), 0);
        assert_eq!(line.len(), 4, "{line:?}");
        assert!(line[0].distance(Vec3::new(exit, 4.15, 21.4)) < 1e-4);
        assert!(
            line[1].distance(Vec3::new(exit, 4.15, spot.y)) < 1e-4,
            "+z first"
        );
        assert!(
            line[2].distance(Vec3::new(spot.x, 4.15, spot.y)) < 1e-4,
            "then x"
        );
        assert!(
            line[3].distance(Vec3::new(spot.x, 72.15, spot.y)) < 1e-4,
            "then up"
        );
        // Its run along x lies beyond the terminals, which reach 5.4 from the cell's centre.
        assert!(line[1].z - 20.0 > 5.4);
    }

    #[test]
    fn should_leave_the_face_middle_without_terminals_and_run_straight_over_its_spot() {
        assert!(near(slot_x(stand(), None), 10.0));
        let mut up = stand();
        up.floor = 1;
        up.at.y = 18.0;
        let spot = riser_spot(Vec2::new(10.0, 20.0), 1);
        let line = centreline(up, spot.x, level(up, None), 90.0);
        assert_eq!(line.len(), 3, "{line:?}");
        assert!(line[0].distance(Vec3::new(spot.x, 22.15, 21.4)) < 1e-4);
    }

    #[test]
    fn should_climb_in_its_slot_where_its_run_along_x_passes_over_a_taller_end_piece() {
        // Floor 0's spot is at x 5.6, z 25.65: a row ending at x 11 and reaching z 26.05 (a
        // large end-piece in front of a wide tower) lies under the run along x.
        let mut short = stand();
        short.top = 1.65;
        let row = |top, end, far| Some(Row { end, far, top });
        assert!(
            near(level(short, row(2.4, 11.0, 26.05)), 2.5),
            "0.1 over 2.4"
        );
        assert!(
            near(level(stand(), row(2.4, 11.0, 26.05)), 4.15),
            "a tall tower clears it"
        );
        assert!(
            near(level(short, row(0.4, 11.0, 26.05)), 0.825),
            "a low row"
        );
        assert!(
            near(level(short, row(2.4, 11.0, 25.4)), 0.825),
            "short of the spot's depth"
        );
        assert!(
            near(level(short, row(2.4, 5.4, 26.05)), 0.825),
            "short of the spot in x"
        );
        let r = row(2.4, 11.0, 26.05);
        let exit = slot_x(short, r);
        let line = centreline(short, exit, level(short, r), 72.15);
        let spot = riser_spot(Vec2::new(10.0, 20.0), 0);
        assert_eq!(line.len(), 6, "{line:?}");
        assert!(
            line[0].distance(Vec3::new(exit, 0.825, 21.4)) < 1e-4,
            "on the face"
        );
        assert!(
            line[1].distance(Vec3::new(exit, 0.825, 21.6)) < 1e-4,
            "a climb out"
        );
        assert!(
            line[2].distance(Vec3::new(exit, 2.5, 21.6)) < 1e-4,
            "up in its slot"
        );
        assert!(line[3].distance(Vec3::new(exit, 2.5, spot.y)) < 1e-4);
        assert!(line[4].distance(Vec3::new(spot.x, 2.5, spot.y)) < 1e-4);
    }

    #[test]
    fn should_leave_the_collar_straight_up_and_meet_the_endpoint_from_below() {
        let (from, to) = (Vec3::new(0.0, 54.15, 5.65), Vec3::new(30.0, 90.0, -12.0));
        let curve = fan(from, to);
        assert_eq!(curve.len(), FAN_SEGMENTS + 1);
        assert!(curve[0].distance(from) < 1e-4 && curve[FAN_SEGMENTS].distance(to) < 1e-3);
        let leaving = (curve[1] - curve[0]).normalize();
        let arriving = (curve[FAN_SEGMENTS] - curve[FAN_SEGMENTS - 1]).normalize();
        assert!(leaving.y > 0.9, "{leaving}");
        assert!(arriving.y > 0.9, "{arriving}");
        // Monotone in height: never dips below the collar or above the endpoint.
        assert!(curve.windows(2).all(|w| w[1].y >= w[0].y - 1e-4));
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
    }
}

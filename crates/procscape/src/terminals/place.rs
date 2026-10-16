//! Where a process's terminals stand (ADR-303 decision 2): in a row across its tower's +z
//! face, each on its stubs, kept clear of every band and rail on the floor in front of it.
//! Placement runs after routing, in time linear in the number of terminals: the routed bands
//! and rails are bucketed by floor and grid cell once, and each terminal looks only at the
//! cells in front of it.

use std::collections::HashMap;

use bevy::prelude::*;
use procscape_layout::FLOOR_HEIGHT;

use super::{Shape, Terminal, scale};
use crate::routes::{
    BAND_WIDTH, Kind, LEVEL_PITCH, LIFT, MAX_LEVELS, Routing, TRUNK_HEIGHT, width_of,
};

/// How far a stub reaches out of the face before it bends down (ADR-301's port stub).
const STUB: f32 = 0.4;

/// Where an end-piece's far side stands from the face when a floor run fits within it; a
/// deeper end-piece stands just past the stub and its bend instead, its far side up to 2.3
/// from the face at its largest.
const REACH: f32 = 1.8;

/// Space between neighbouring terminals in a row.
const SPACING: f32 = 0.3;

/// The clearance kept from every band and rail.
const GAP: f32 = 0.1;

/// Distance between side-by-side stubs' centrelines: ADR-301's band pitch.
const PITCH: f32 = 0.34;

/// The tower a row of terminals stands in front of, as placement needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    /// Centre of the tower's base, on its floor.
    pub at: Vec3,
    /// Half the width of the selection box.
    pub half: f32,
    /// Top of the selection box above the floor.
    pub top: f32,
}

/// One placed terminal: its end-piece's centre at its base and size, its stubs' centrelines
/// with their kinds, and whether it sits on its stub against the face.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// The end-piece's base centre.
    pub base: Vec3,
    /// The end-piece's width, height and depth, scaled by its count.
    pub size: Vec3,
    /// Each stub's kind and centreline.
    pub stubs: Vec<(Option<Kind>, Vec<Vec3>)>,
    /// No room on the floor: the end-piece sits at the stub's end, at port height.
    pub against_face: bool,
}

/// Bands and rails on the floor, bucketed so a terminal looks only at what lies near it.
#[derive(Default, Debug)]
pub struct Obstacles {
    cells: HashMap<(u32, i32, i32), Vec<usize>>,
    boxes: Vec<Rect3>,
}

/// An axis-aligned footprint on one floor.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect3 {
    floor: u32,
    lo: Vec2,
    hi: Vec2,
}

/// The side of an obstacle grid cell.
const CELL: f32 = 2.0;
/// How high above its floor a band still counts as on it: the top of the flight-level stack
/// (ADR-314 §2) and a trunk's thickness, about 3.85, well under a floor's height. Humps rise
/// far less.
#[allow(clippy::cast_precision_loss)]
const ON_FLOOR: f32 = LIFT + (MAX_LEVELS - 1) as f32 * LEVEL_PITCH + TRUNK_HEIGHT;

#[allow(clippy::cast_possible_truncation)]
fn cell(v: f32) -> i32 {
    (v / CELL).floor() as i32
}

/// The floor a height lies on, when it lies within [`ON_FLOOR`] above one.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn floor_of(y: f32) -> Option<u32> {
    let f = (y / FLOOR_HEIGHT).floor().max(0.0);
    (y - f * FLOOR_HEIGHT < ON_FLOOR).then_some(f as u32)
}

impl Obstacles {
    /// Every band segment and rail of `routing` that lies on a floor.
    #[must_use]
    pub fn new(routing: &Routing) -> Self {
        let mut out = Self::default();
        for strand in &routing.strands {
            for (w, &count) in strand.points.windows(2).zip(&strand.counts) {
                let (Some(f0), Some(f1)) = (floor_of(w[0].y), floor_of(w[1].y)) else {
                    continue;
                };
                if f0 != f1 {
                    continue;
                }
                let half = width_of(count) * 0.5;
                let (a, b) = (w[0].xz(), w[1].xz());
                out.add(f0, a.min(b) - half, a.max(b) + half);
            }
        }
        for rail in &routing.rails {
            if let Some(f) = floor_of(rail.centre.y) {
                let half = rail.size.xz() * 0.5;
                out.add(f, rail.centre.xz() - half, rail.centre.xz() + half);
            }
        }
        out
    }

    fn add(&mut self, floor: u32, lo: Vec2, hi: Vec2) {
        let i = self.boxes.len();
        self.boxes.push(Rect3 { floor, lo, hi });
        for x in cell(lo.x)..=cell(hi.x) {
            for z in cell(lo.y)..=cell(hi.y) {
                self.cells.entry((floor, x, z)).or_default().push(i);
            }
        }
    }

    /// The nearest z in front of `face` at which something on `floor` within the x span
    /// `x0..x1` begins, looking no farther than `far`: `face` itself when something reaches
    /// out past the face from behind it.
    fn nearest(&self, floor: u32, x0: f32, x1: f32, face: f32, far: f32) -> f32 {
        let mut nearest = far;
        for x in cell(x0)..=cell(x1) {
            for z in cell(face)..=cell(far) {
                for &i in self
                    .cells
                    .get(&(floor, x, z))
                    .map_or(&[][..], Vec::as_slice)
                {
                    let b = &self.boxes[i];
                    let begins = b.lo.y.max(face);
                    if b.hi.y > face && b.lo.x < x1 && b.hi.x > x0 && begins < nearest {
                        nearest = begins;
                    }
                }
            }
        }
        nearest
    }
}

/// Lays a process's terminals in a row across its tower's +z face, centred on it, each on
/// its stubs, kept [`GAP`] clear of every band and rail in front of the face.
#[must_use]
pub fn place(
    face: Face,
    floor: u32,
    terminals: &[&Terminal],
    obstacles: &Obstacles,
) -> Vec<Placed> {
    let widths: Vec<f32> = terminals
        .iter()
        .map(|t| {
            let piece = t.class.shape().size().x * scale(t.count);
            let stubs = stubs_span(t.stubs.len());
            piece.max(stubs)
        })
        .collect();
    let row = widths.iter().sum::<f32>() + SPACING * widths.len().saturating_sub(1) as f32;
    let front = face.at.z + face.half;
    let port = face.at.y + face.top * 0.5;
    let mut left = face.at.x - row * 0.5;
    let mut out = Vec::with_capacity(terminals.len());
    for (t, w) in terminals.iter().zip(widths) {
        let x = left + w * 0.5;
        left += w + SPACING;
        let size = t.class.shape().size() * scale(t.count);
        // The floor run starts past the stub's reach and its bend down; an end-piece large
        // enough to leave no run within REACH stands just past that instead.
        let near_wanted = front + STUB + BAND_WIDTH;
        let wanted_far = (front + REACH).max(near_wanted + size.z);
        let limit = obstacles.nearest(
            floor,
            x - w * 0.5 - GAP,
            x + w * 0.5 + GAP,
            front,
            wanted_far + GAP,
        ) - GAP;
        let far = wanted_far.min(limit);
        let (base_z, against_face) = if far - size.z >= near_wanted - 1e-4 {
            (far - size.z * 0.5, false)
        } else {
            (front + STUB + size.z * 0.5, true)
        };
        let base = if against_face {
            Vec3::new(x, port - size.y * 0.5, base_z)
        } else {
            Vec3::new(x, face.at.y, base_z)
        };
        // The stub enters a ball or a cloud to its middle and stops at a box's near face.
        let end = match t.class.shape() {
            Shape::DashedBox => base_z - size.z * 0.5,
            Shape::Ball | Shape::Cloud => base_z,
        };
        let offsets = stub_offsets(t.stubs.len());
        let stubs = t
            .stubs
            .iter()
            .zip(offsets)
            .map(|(&kind, dx)| {
                let sx = x + dx;
                let line = if against_face {
                    vec![
                        Vec3::new(sx, port, front),
                        Vec3::new(sx, port, end.max(front + STUB)),
                    ]
                } else {
                    let floor_y = face.at.y + LIFT;
                    vec![
                        Vec3::new(sx, port, front),
                        Vec3::new(sx, port, front + STUB),
                        Vec3::new(sx, floor_y, front + STUB),
                        Vec3::new(sx, floor_y, end),
                    ]
                };
                (kind, line)
            })
            .collect();
        out.push(Placed {
            base,
            size,
            stubs,
            against_face,
        });
    }
    out
}

/// The width `n` stubs take side by side.
fn stubs_span(n: usize) -> f32 {
    n.saturating_sub(1) as f32 * PITCH + BAND_WIDTH
}

/// Each of `n` stubs' offset from its terminal's centre, at the band pitch.
fn stub_offsets(n: usize) -> impl Iterator<Item = f32> {
    (0..n).map(move |i| (i as f32 - (n as f32 - 1.0) * 0.5) * PITCH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terminals::Class;

    fn face() -> Face {
        Face {
            at: Vec3::ZERO,
            half: 1.4,
            top: 8.3,
        }
    }

    fn terminal(class: Class, count: u32, stubs: Vec<Option<Kind>>) -> Terminal {
        Terminal {
            class,
            count,
            stubs,
            label: String::new(),
        }
    }

    #[test]
    fn should_stand_a_row_in_front_of_the_face_in_class_order() {
        let all = [
            terminal(
                Class::Listening,
                7,
                vec![Some(Kind::Unix), Some(Kind::Inet)],
            ),
            terminal(Class::Unpaired, 4, vec![Some(Kind::Unix), Some(Kind::Inet)]),
            terminal(Class::Unplaced, 4, vec![None]),
        ];
        let row: Vec<&Terminal> = all.iter().collect();
        let placed = place(face(), 0, &row, &Obstacles::default());
        // Ball 1.2, box 1.2 and cloud 1.8 wide, 0.3 apart: a row 4.8 wide, centred.
        let xs: Vec<f32> = placed.iter().map(|p| p.base.x).collect();
        for (x, want) in xs.iter().zip([-1.8, -0.3, 1.5]) {
            assert!((x - want).abs() < 1e-4, "−x to +x, centred: {xs:?}");
        }
        for p in &placed {
            // Each stands for 4 to 7 sockets, at scale 1.5 and 1.2 deep: its near side
            // keeps the stub's reach and a band width from the face (1.4 + 0.7), so its far
            // side stands 1.9 out, past the 1.8 a one-socket end-piece keeps to.
            let far = p.base.z + p.size.z * 0.5;
            assert!(!p.against_face);
            assert!((far - 3.3).abs() < 1e-4, "far side: {far}");
            for (_, line) in &p.stubs {
                assert_eq!(
                    line[0],
                    Vec3::new(line[0].x, 4.15, 1.4),
                    "out of the face at mid-height"
                );
                assert!((line[2].y - LIFT).abs() < 1e-6, "down to the floor");
            }
        }
        // The listening ball (7 sockets: scale 1.5) and its two stubs.
        assert_eq!(placed[0].size, Vec3::splat(1.2));
        assert_eq!(placed[0].stubs.len(), 2);
    }

    #[test]
    fn should_shorten_the_floor_run_where_a_band_comes_closer_and_sit_on_the_stub_without_room() {
        let one = terminal(Class::Unpaired, 1, vec![Some(Kind::Pipe)]);
        let band_at = |z: f32| {
            let mut o = Obstacles::default();
            o.add(0, Vec2::new(-10.0, z), Vec2::new(10.0, z + 0.3));
            o
        };
        // Nothing in the way: the far side 1.8 out from the face.
        let free = &place(face(), 0, &[&one], &Obstacles::default())[0];
        assert!((free.base.z + 0.4 - 3.2).abs() < 1e-4, "{:?}", free.base);
        // A band 3.0 from the centre, 1.6 out from the face: the far side keeps 0.1 off it.
        let placed = &place(face(), 0, &[&one], &band_at(3.0))[0];
        let far = placed.base.z + placed.size.z * 0.5;
        assert!((far - 2.9).abs() < 1e-4, "{far}");
        assert!(!placed.against_face);
        assert!(
            (placed.stubs[0].1[3].z - 2.1).abs() < 1e-4,
            "into the box's near face"
        );
        // Another floor's band is no obstacle.
        let elsewhere = &place(face(), 1, &[&one], &band_at(3.0))[0];
        assert!((elsewhere.base.z + 0.4 - 3.2).abs() < 1e-4);
        // A band 0.5 out from the face leaves no room on the floor.
        let tight = &place(face(), 0, &[&one], &band_at(1.9))[0];
        assert!(tight.against_face);
        assert_eq!(tight.stubs[0].1.len(), 2, "a straight stub out of the face");
    }

    #[test]
    fn should_leave_no_floor_run_where_a_band_reaches_out_past_the_face_from_behind_it() {
        let one = terminal(Class::Unpaired, 1, vec![Some(Kind::Pipe)]);
        // A band along z from behind the tower's centre to 4.6 in front of its face, under
        // the terminal's stub.
        let mut across = Obstacles::default();
        across.add(0, Vec2::new(-0.15, -1.0), Vec2::new(0.15, 6.0));
        let placed = &place(face(), 0, &[&one], &across)[0];
        assert!(placed.against_face, "{placed:?}");
        // Beside the terminal, it is no obstacle.
        let mut aside = Obstacles::default();
        aside.add(0, Vec2::new(3.0, -1.0), Vec2::new(3.3, 6.0));
        assert!(!place(face(), 0, &[&one], &aside)[0].against_face);
    }

    #[test]
    fn should_keep_clear_of_a_bus_cruising_at_a_flight_level() {
        // A bus along x at level 4, 2.15 above the floor, 1.6 out from the face.
        let y = LIFT + 4.0 * LEVEL_PITCH;
        let routing = Routing {
            strands: vec![crate::routes::Strand {
                points: vec![Vec3::new(-10.0, y, 3.15), Vec3::new(10.0, y, 3.15)],
                counts: vec![1],
                radii: Vec::new(),
                reversed: false,
                candidate: false,
                group: (Kind::Unix, 0),
                relation: 0,
                level: 4,
            }],
            ..Routing::default()
        };
        let one = terminal(Class::Unpaired, 1, vec![Some(Kind::Pipe)]);
        let placed = &place(face(), 0, &[&one], &Obstacles::new(&routing))[0];
        // The box's far side stops GAP short of the band's near edge at 3.0.
        let far = placed.base.z + placed.size.z * 0.5;
        assert!((far - 2.9).abs() < 1e-4, "{far}");
    }

    #[test]
    fn should_reach_at_most_2_3_from_the_face_for_the_largest_end_piece() {
        // From sixteen sockets an end-piece is twice its size, 1.6 deep: its near side keeps
        // the stub's reach (0.4) and a band width (0.3) from the face.
        for class in Class::ALL {
            let big = terminal(class, 16, vec![Some(Kind::Unix)]);
            let placed = &place(face(), 0, &[&big], &Obstacles::default())[0];
            let far = placed.base.z + placed.size.z * 0.5 - 1.4;
            assert!((far - 2.3).abs() < 1e-4, "{class:?}: {far}");
        }
    }
}

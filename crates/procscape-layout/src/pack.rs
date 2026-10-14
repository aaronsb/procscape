//! Rectangles of laid-out towers and how they pack into rows (SPEC §5).

use procscape_protocol::ProcessId;

use crate::{CELL, Key, Point, STAGGER};

/// A tower's place within a part: cell centre and floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Process.
    pub id: ProcessId,
    /// Cell centre.
    pub at: Point,
    /// Floor index.
    pub floor: u32,
}

/// The slot grid of one leaf group on one floor: slot `i` sits in column `i % columns`, row
/// `i / columns`, each row shifted by the stagger. Newcomers to the group take its free slots.
#[derive(Clone, Debug, PartialEq)]
pub struct Lattice {
    /// Which processes belong here.
    pub key: Key,
    /// Floor index.
    pub floor: u32,
    /// Centre of slot 0.
    pub origin: Point,
    /// Distance between neighbouring slot centres.
    pub pitch: Point,
    /// Slots per row.
    pub columns: u32,
    /// Slots laid out when the group was built; slots past it extend the far edge.
    pub laid_out: u32,
    /// Members in slot order at layout time.
    pub members: Vec<ProcessId>,
}

impl Lattice {
    /// Centre of slot `i`.
    #[must_use]
    pub fn slot(&self, i: u32) -> Point {
        let (col, row) = (i % self.columns, i / self.columns);
        Point {
            x: self.origin.x + col as f32 * self.pitch.x + row as f32 * STAGGER,
            y: self.origin.y + row as f32 * self.pitch.y,
        }
    }
}

/// A laid-out rectangle `[0, width] × [0, height]` and what stands in it.
#[derive(Clone, Debug, Default)]
pub struct Part {
    /// Extent along x.
    pub width: f32,
    /// Extent along y (depth).
    pub height: f32,
    /// Busiest socket hub inside; packs balance busy parts toward the middle.
    pub peers: u32,
    /// Towers.
    pub placed: Vec<Placed>,
    /// Slot grids of the leaf groups inside.
    pub lattices: Vec<Lattice>,
}

impl Part {
    /// One tower in one cell.
    pub fn leaf(id: ProcessId, peers: u32) -> Self {
        Self {
            width: CELL.x,
            height: CELL.y,
            peers,
            placed: vec![Placed {
                id,
                at: Point {
                    x: CELL.x / 2.0,
                    y: CELL.y / 2.0,
                },
                floor: 0,
            }],
            lattices: Vec::new(),
        }
    }

    /// Moves everything inside by `(dx, dy)` and up by `floors`.
    pub fn shift(&mut self, dx: f32, dy: f32, floors: u32) {
        for p in &mut self.placed {
            p.at.x += dx;
            p.at.y += dy;
            p.floor += floors;
        }
        for l in &mut self.lattices {
            l.origin.x += dx;
            l.origin.y += dy;
            l.floor += floors;
        }
    }

    /// Moves `other`'s contents into this part.
    pub fn absorb(&mut self, other: Self) {
        self.placed.extend(other.placed);
        self.lattices.extend(other.lattices);
    }
}

/// How a pack arranges its parts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    /// Children of one parent: busiest part toward the middle, rows centred, and fewer than
    /// [`BRANCH_WRAP_MIN`] parts stay on one row.
    Branches,
    /// Leaves and root trees: rows left-aligned and staggered.
    Rows,
}

/// Branch packs with fewer parts than this never wrap.
pub const BRANCH_WRAP_MIN: usize = 6;
/// The narrowest row a wrapping pack aims for.
const MIN_ROW: f32 = 40.0;
/// Row width target as a multiple of the square root of the packed area.
const ROW_FACTOR: f32 = 1.4;

/// The row width a pack of `parts` wraps at.
pub fn row_target(parts: &[Part], gap: f32, style: Style) -> f32 {
    if style == Style::Branches && parts.len() < BRANCH_WRAP_MIN {
        return f32::INFINITY;
    }
    let area: f32 = parts
        .iter()
        .map(|p| (p.width + gap) * (p.height + gap))
        .sum();
    let widest = parts.iter().map(|p| p.width).fold(0.0, f32::max);
    (ROW_FACTOR * area.sqrt()).max(MIN_ROW).max(widest)
}

/// Puts the busiest part (more than one socket peer) in the middle and the others on
/// whichever side is narrower, first come first served.
fn balance(parts: Vec<Part>) -> Vec<Part> {
    let Some(hub) = parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.peers > 1)
        .max_by(|(i, a), (j, b)| a.peers.cmp(&b.peers).then(j.cmp(i)))
        .map(|(i, _)| i)
    else {
        return parts;
    };
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let (mut left_w, mut right_w) = (0.0, 0.0);
    let mut centre = None;
    for (i, p) in parts.into_iter().enumerate() {
        if i == hub {
            centre = Some(p);
        } else if left_w <= right_w {
            left_w += p.width;
            left.push(p);
        } else {
            right_w += p.width;
            right.push(p);
        }
    }
    left.reverse();
    left.into_iter().chain(centre).chain(right).collect()
}

/// Packs parts into rows `gap` apart and returns the combined part.
pub fn pack(parts: Vec<Part>, gap: f32, style: Style) -> Part {
    let parts = if style == Style::Branches {
        balance(parts)
    } else {
        parts
    };
    let target = row_target(&parts, gap, style);

    let mut rows: Vec<Vec<Part>> = Vec::new();
    let mut row_width = 0.0;
    for part in parts {
        match rows.last_mut() {
            Some(row) if row_width + gap + part.width <= target => {
                row_width += gap + part.width;
                row.push(part);
            }
            _ => {
                row_width = part.width;
                rows.push(vec![part]);
            }
        }
    }
    let widths: Vec<f32> = rows
        .iter()
        .map(|r| r.iter().map(|p| p.width).sum::<f32>() + gap * (r.len() - 1) as f32)
        .collect();
    let widest = widths.iter().copied().fold(0.0, f32::max);

    let mut out = Part::default();
    let mut y = 0.0;
    for (index, (row, row_width)) in rows.into_iter().zip(widths).enumerate() {
        let mut x = match style {
            Style::Branches => (widest - row_width) / 2.0,
            Style::Rows => STAGGER * index as f32,
        };
        let height = row.iter().map(|p| p.height).fold(0.0, f32::max);
        for mut part in row {
            out.peers = out.peers.max(part.peers);
            part.shift(x, y, 0);
            x += part.width + gap;
            out.width = out.width.max(x - gap);
            out.absorb(part);
        }
        y += height + gap;
    }
    out.height = (y - gap).max(0.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaves(n: u32) -> Vec<Part> {
        (0..n)
            .map(|pid| {
                Part::leaf(
                    ProcessId {
                        pid,
                        start_ticks: 0,
                    },
                    0,
                )
            })
            .collect()
    }

    #[test]
    fn should_wrap_rows_at_the_target_width() {
        // 40 leaves at gap 6: area 40 × 15.6 × 19, target 1.4 × √area ≈ 152.4, so 9 per row.
        let parts = leaves(40);
        let target = row_target(&parts, 6.0, Style::Rows);
        assert!((target - 152.43).abs() < 0.1, "{target}");
        let packed = pack(parts, 6.0, Style::Rows);
        let first_row = packed.placed.iter().filter(|p| p.at.y < 13.0).count();
        assert_eq!(first_row, 10, "(152.4 + 6) / 15.6 = 10 cells");
    }

    #[test]
    fn should_keep_short_branch_packs_on_one_row() {
        let packed = pack(leaves(5), 6.0, Style::Branches);
        assert!(packed.placed.iter().all(|p| (p.at.y - 6.5).abs() < 1e-3));
        assert!((packed.width - (5.0 * 9.6 + 4.0 * 6.0)).abs() < 1e-3);
    }

    #[test]
    fn should_stagger_rows_of_leaves() {
        let packed = pack(leaves(40), 6.0, Style::Rows);
        let second_row_first = packed
            .placed
            .iter()
            .filter(|p| p.at.y > 13.0 && p.at.y < 30.0)
            .map(|p| p.at.x)
            .fold(f32::INFINITY, f32::min);
        assert!((second_row_first - (4.8 + STAGGER)).abs() < 1e-3);
    }

    #[test]
    fn should_put_the_busiest_part_in_the_middle() {
        let mut parts = leaves(5);
        parts[0].peers = 9;
        let order: Vec<u32> = pack(parts, 6.0, Style::Branches)
            .placed
            .iter()
            .map(|p| p.id.pid)
            .collect();
        assert_eq!(order[2], 0, "{order:?}");
    }

    #[test]
    fn should_place_lattice_slots_with_pitch_and_stagger() {
        let lattice = Lattice {
            key: Key::default(),
            floor: 0,
            origin: Point { x: 4.8, y: 6.5 },
            pitch: Point { x: 15.6, y: 19.0 },
            columns: 3,
            laid_out: 0,
            members: Vec::new(),
        };
        assert_eq!(
            lattice.slot(4),
            Point {
                x: 4.8 + 15.6 + STAGGER,
                y: 25.5
            }
        );
    }
}

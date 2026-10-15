//! Sweeps a bus's cross-section along its centreline (SPEC §9, ADR-301): each corner becomes
//! one curve, in-plane where the band turns on the floor and flatwise where it climbs, and
//! the band's wide side stays horizontal, so it never twists.
//!
//! The faceted shader draws an edge wherever a UV coordinate meets 0 or 1. A band's wide
//! faces carry `u` across their width and a constant `v`, its narrow faces the reverse, so
//! only the band's four long edges and its end caps are drawn, never a seam along it.

use bevy::math::Vec3;

/// Mesh buffers in the layout Bevy's mesh attributes take.
#[derive(Default, Debug)]
pub struct MeshData {
    /// Vertex positions.
    pub positions: Vec<[f32; 3]>,
    /// Vertex normals.
    pub normals: Vec<[f32; 3]>,
    /// Vertex UVs (see the module docs).
    pub uvs: Vec<[f32; 2]>,
    /// Triangle indices.
    pub indices: Vec<u32>,
}

/// Centreline radius of a turn on the floor: five band thicknesses.
const IN_PLANE_RADIUS: f32 = 0.5;
/// Centreline radius of a bend that climbs: a drop, a riser or a hump.
const FLATWISE_RADIUS: f32 = 0.2;
/// Straight pieces each curve is drawn with.
const WEDGES: u16 = 5;

/// The centreline as samples of position and unit tangent, with each corner of `points`
/// replaced by an arc. An arc never takes more than half of either segment beside it, so
/// two corners on one short segment do not overlap.
fn samples(points: &[Vec3]) -> Vec<(Vec3, Vec3)> {
    let n = points.len();
    if n < 2 {
        return Vec::new();
    }
    let dir = |i: usize| (points[i + 1] - points[i]).normalize();
    let mut out = vec![(points[0], dir(0))];
    for i in 1..n - 1 {
        let (p, d0, d1) = (points[i], dir(i - 1), dir(i));
        let cos = d0.dot(d1).clamp(-1.0, 1.0);
        let angle = cos.acos();
        if angle < 1e-3 {
            continue;
        }
        let on_floor = d0.y.abs() < 1e-3 && d1.y.abs() < 1e-3;
        let wanted = if on_floor {
            IN_PLANE_RADIUS
        } else {
            FLATWISE_RADIUS
        };
        let half_tan = (angle * 0.5).tan();
        let room = 0.5
            * points[i]
                .distance(points[i - 1])
                .min(points[i].distance(points[i + 1]));
        let t = (wanted * half_tan).min(room);
        let radius = t / half_tan;
        let across = (d1 - d0 * cos).normalize();
        let centre = p - d0 * t + across * radius;
        for k in 0..=WEDGES {
            let a = angle * f32::from(k) / f32::from(WEDGES);
            let (sin, cos) = a.sin_cos();
            out.push((
                centre + (d0 * sin - across * cos) * radius,
                (d0 * cos + across * sin).normalize(),
            ));
        }
    }
    out.push((points[n - 1], dir(n - 2)));
    out
}

/// The band's frame at each sample: across its width (always horizontal) and up through its
/// thickness. A vertical tangent keeps the previous width axis, which is what makes a bend
/// that climbs flatwise.
fn frames(samples: &[(Vec3, Vec3)]) -> Vec<(Vec3, Vec3)> {
    let mut width = Vec3::Z;
    samples
        .iter()
        .map(|&(_, t)| {
            let w = Vec3::Y.cross(t);
            if w.length_squared() > 1e-8 {
                width = w.normalize();
            }
            (width, t.cross(width).normalize())
        })
        .collect()
}

impl MeshData {
    fn vertex(&mut self, p: Vec3, normal: Vec3, uv: [f32; 2]) -> u32 {
        let index = u32::try_from(self.positions.len()).unwrap_or(u32::MAX);
        self.positions.push(p.to_array());
        self.normals.push(normal.to_array());
        self.uvs.push(uv);
        index
    }

    /// The quad `a b c d`, wound so it faces along `normal`.
    fn quad(&mut self, [a, b, c, d]: [u32; 4], normal: Vec3) {
        let at = |i: u32| Vec3::from_array(self.positions[i as usize]);
        let facing = (at(b) - at(a)).cross(at(c) - at(a)).dot(normal) >= 0.0;
        if facing {
            self.indices.extend([a, b, c, a, c, d]);
        } else {
            self.indices.extend([a, c, b, a, d, c]);
        }
    }

    /// Appends a band `width` wide and `height` thick swept along `points`, corners rounded,
    /// with both ends capped.
    pub fn sweep(&mut self, points: &[Vec3], width: f32, height: f32) {
        let samples = samples(points);
        if samples.len() < 2 {
            return;
        }
        let frames = frames(&samples);
        let (hw, hh) = (width * 0.5, height * 0.5);
        // Each long face: which way it faces, and its two edges as offsets in the frame.
        for face in 0..4 {
            let mut prev: Option<(u32, u32, Vec3)> = None;
            for (&(p, _), &(w, n)) in samples.iter().zip(&frames) {
                let (normal, e0, e1, uv0, uv1) = match face {
                    0 => (n, -w * hw + n * hh, w * hw + n * hh, [0.0, 0.5], [1.0, 0.5]),
                    1 => (
                        -n,
                        -w * hw - n * hh,
                        w * hw - n * hh,
                        [0.0, 0.5],
                        [1.0, 0.5],
                    ),
                    2 => (w, w * hw - n * hh, w * hw + n * hh, [0.5, 0.0], [0.5, 1.0]),
                    _ => (
                        -w,
                        -w * hw - n * hh,
                        -w * hw + n * hh,
                        [0.5, 0.0],
                        [0.5, 1.0],
                    ),
                };
                let a = self.vertex(p + e0, normal, uv0);
                let b = self.vertex(p + e1, normal, uv1);
                if let Some((pa, pb, pn)) = prev {
                    self.quad([pa, pb, b, a], pn + normal);
                }
                prev = Some((a, b, normal));
            }
        }
        for (i, outward) in [(0, -1.0), (samples.len() - 1, 1.0)] {
            let ((p, t), (w, n)) = (samples[i], frames[i]);
            let normal = t * outward;
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
            let ids = corners.map(|(sw, sn): (f32, f32)| {
                self.vertex(
                    p + w * (sw * hw) + n * (sn * hh),
                    normal,
                    [(sw + 1.0) * 0.5, (sn + 1.0) * 0.5],
                )
            });
            self.quad(ids, normal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) -> bool {
        a.distance(b) < 1e-4
    }

    #[test]
    fn should_round_a_floor_turn_with_its_radius_and_meet_both_legs_tangentially() {
        let points = [
            Vec3::ZERO,
            Vec3::new(4.0, 0.0, 0.0),
            Vec3::new(4.0, 0.0, 4.0),
        ];
        let s = samples(&points);
        let arc = &s[1..s.len() - 1];
        assert_eq!(arc.len(), usize::from(WEDGES) + 1);
        assert!(near(arc[0].0, Vec3::new(3.5, 0.0, 0.0)), "{:?}", arc[0]);
        assert!(near(arc[0].1, Vec3::X));
        let last = arc[arc.len() - 1];
        assert!(near(last.0, Vec3::new(4.0, 0.0, 0.5)), "{last:?}");
        assert!(near(last.1, Vec3::Z));
        let centre = Vec3::new(3.5, 0.0, 0.5);
        for (p, _) in arc {
            assert!((p.distance(centre) - IN_PLANE_RADIUS).abs() < 1e-4);
        }
    }

    #[test]
    fn should_keep_the_wide_side_horizontal_through_a_drop() {
        let points = [
            Vec3::new(0.0, 4.0, 0.0),
            Vec3::new(1.0, 4.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(3.0, 0.0, 0.0),
        ];
        let s = samples(&points);
        for (w, n) in frames(&s) {
            assert!(w.y.abs() < 1e-5, "width axis stays horizontal: {w:?}");
            assert!(near(w, Vec3::NEG_Z), "and never turns: {w:?}");
            assert!(n.dot(w).abs() < 1e-5);
        }
    }

    #[test]
    fn should_not_let_two_corners_on_a_short_segment_overlap() {
        let points = [
            Vec3::ZERO,
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.4),
            Vec3::new(4.0, 0.0, 0.4),
        ];
        let s = samples(&points);
        let z: Vec<f32> = s.iter().map(|(p, _)| p.z).collect();
        assert!(z.windows(2).all(|w| w[1] >= w[0] - 1e-5), "{z:?}");
    }

    #[test]
    fn should_build_four_long_faces_and_two_caps_facing_outward() {
        let mut mesh = MeshData::default();
        mesh.sweep(&[Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0)], 0.3, 0.1);
        assert_eq!(mesh.positions.len(), 4 * 2 * 2 + 2 * 4);
        assert_eq!(mesh.indices.len(), (4 + 2) * 6);
        let centre = Vec3::new(1.0, 0.0, 0.0);
        for tri in mesh.indices.chunks(3) {
            let [a, b, c] =
                [tri[0], tri[1], tri[2]].map(|i| Vec3::from_array(mesh.positions[i as usize]));
            let facing = (b - a).cross(c - a);
            assert!(
                facing.dot((a + b + c) / 3.0 - centre) > 0.0,
                "wound outward"
            );
        }
    }
}

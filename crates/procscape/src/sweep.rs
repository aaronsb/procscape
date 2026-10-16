//! Sweeps a bus's cross-section along its centreline (SPEC §9, ADR-301): each corner becomes
//! one curve, in-plane where the band turns on the floor and flatwise where it climbs, and
//! the band's wide side stays horizontal, so it never twists.
//!
//! The faceted shader draws an edge wherever a UV coordinate meets 0 or 1. A band's wide
//! faces carry `u` across their width and a constant `v`, its narrow faces the reverse, so
//! only the band's four long edges and its end caps are drawn, never a seam along it. The
//! second UV channel carries, on the wide faces, how many buses the band holds, which the
//! shader rules them into, and the distance along the band in band widths, which the shader
//! lays a single band's pattern along; the narrow faces and caps carry no lanes and no
//! pattern. The vertex color carries where the single-band stretch a wide face lies in
//! starts and ends along the band, so no direction mark crosses into a trunk or past an end.
//! The distance is measured on the centreline, so a pattern is squeezed on the
//! inside of a bend and stretched on the outside.

use bevy::math::Vec3;

use crate::routes::{TURN_RADIUS, height_of, width_of};

/// Mesh buffers in the layout Bevy's mesh attributes take.
#[derive(Default, Debug)]
pub struct MeshData {
    /// Vertex positions.
    pub positions: Vec<[f32; 3]>,
    /// Vertex normals.
    pub normals: Vec<[f32; 3]>,
    /// Vertex UVs (see the module docs).
    pub uvs: Vec<[f32; 2]>,
    /// Second UVs: the lanes to rule across a wide face, then the distance along the band
    /// in band widths; narrow faces and caps carry zero lanes, and caps no distance.
    pub lanes: Vec<[f32; 2]>,
    /// Vertex colors, which carry the distance along at which the single-band stretch a
    /// wide face lies in starts (red) and ends (green), in band widths, so the shader can leave
    /// out a direction mark that would cross into a trunk or past an end (ADR-302). Alpha is
    /// one, so the material's own alpha holds; the material starts its base color from this
    /// color before the shader replaces it, which only screen-space ambient occlusion reads.
    pub stretches: Vec<[f32; 4]>,
    /// Triangle indices.
    pub indices: Vec<u32>,
}

/// Centreline radius of a bend that climbs: a drop, a riser or a hump.
pub(crate) const FLATWISE_RADIUS: f32 = 0.2;
/// Straight pieces each curve is drawn with.
const WEDGES: u16 = 5;
// At least two, so a corner (under 180°) turns less than 90° between samples, which
// `frames` relies on to keep the width axis's side.
const _: () = assert!(WEDGES >= 2);
/// How far a band takes to change width where its count changes, half each side.
const TAPER: f32 = 0.3;

/// A point on the swept centreline: where, which way, and the band there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sample {
    pub(crate) at: Vec3,
    pub(crate) tangent: Vec3,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) lanes: u32,
    /// Distance along the centreline from its start, measured in the band's own width as
    /// it goes, so it keeps rising through a taper.
    pub(crate) along: f32,
    /// On an arc, the unit direction from here to its centre, and its radius. Kept as a
    /// direction rather than the centre's position, which far out on the floor would lose
    /// the precision a tight bend needs.
    pub(crate) bend: Option<(Vec3, f32)>,
}

impl Sample {
    /// The band's four long edges here, given its frame: across `w` and up `n`, in the
    /// order (−w, −n), (+w, −n), (+w, +n), (−w, +n). On a bend tighter than the band, an
    /// edge that would pass the bend's axis stops on it, so the inner side pivots about the
    /// axis instead of folding back on itself.
    pub(crate) fn corners(&self, w: Vec3, n: Vec3) -> [Vec3; 4] {
        let (hw, hh) = (self.width * 0.5, self.height * 0.5);
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(sw, sn): (f32, f32)| {
            let offset = w * (sw * hw) + n * (sn * hh);
            let Some((inward, radius)) = self.bend else {
                return self.at + offset;
            };
            let reach = offset.dot(inward);
            self.at + offset - inward * (reach - radius).max(0.0)
        })
    }
}

/// How far along each leg corner `i` of `points` wants to reach (its tangent length), before
/// legs are shared out: a bend's `radius × tan(angle / 2)`, a taper's half length.
fn wanted_reach(points: &[Vec3], radii: &[f32], i: usize) -> f32 {
    let (d0, d1) = (
        (points[i] - points[i - 1]).normalize(),
        (points[i + 1] - points[i]).normalize(),
    );
    let angle = d0.dot(d1).clamp(-1.0, 1.0).acos();
    if angle < 1e-3 {
        return TAPER * 0.5;
    }
    let on_floor = d0.y.abs() < 1e-3 && d1.y.abs() < 1e-3;
    let given = radii.get(i).copied().unwrap_or(0.0);
    let radius = if given > 0.0 {
        given
    } else if on_floor {
        TURN_RADIUS
    } else {
        FLATWISE_RADIUS
    };
    radius * (angle * 0.5).tan()
}

/// Each corner's reach once every leg is shared between the corners at its ends: where two
/// want more than the leg holds, both shrink in proportion, so neither overlaps the other.
fn reaches(points: &[Vec3], radii: &[f32]) -> Vec<f32> {
    let n = points.len();
    let mut want = vec![0.0; n];
    for (i, w) in want
        .iter_mut()
        .enumerate()
        .take(n.saturating_sub(1))
        .skip(1)
    {
        *w = wanted_reach(points, radii, i);
    }
    let mut got = want.clone();
    for i in 0..n.saturating_sub(1) {
        let (a, b) = (want[i], want[i + 1]);
        let leg = points[i].distance(points[i + 1]);
        if a + b > leg {
            let scale = leg / (a + b);
            got[i] = got[i].min(a * scale);
            got[i + 1] = got[i + 1].min(b * scale);
        }
    }
    got
}

/// The centreline as samples, each corner of `points` replaced by an arc and each change of
/// count by a short taper, every leg shared between the corners at its ends (see
/// [`reaches`]). `counts[i]` is the buses on the segment from point `i`, and `radii[i]` the
/// radius for point `i`'s corner if non-zero.
pub(crate) fn samples(points: &[Vec3], counts: &[u32], radii: &[f32]) -> Vec<Sample> {
    samples_scaled(points, counts, radii, 1.0)
}

/// [`samples`] for a band whose cross-section is `scale` times the one its counts give: a
/// beam's, which grows with its sockets but stays one band (ADR-305 §4).
fn samples_scaled(points: &[Vec3], counts: &[u32], radii: &[f32], scale: f32) -> Vec<Sample> {
    let len = points.len();
    if len < 2 {
        return Vec::new();
    }
    let dir = |i: usize| (points[i + 1] - points[i]).normalize();
    let count = |i: usize| counts.get(i).copied().unwrap_or(1);
    let sample = |at, tangent, c: u32| Sample {
        at,
        tangent,
        width: width_of(c) * scale,
        height: height_of(c) * scale,
        lanes: c,
        along: 0.0,
        bend: None,
    };
    let reach = reaches(points, radii);
    let mut out = vec![sample(points[0], dir(0), count(0))];
    for i in 1..len - 1 {
        let (corner, d0, d1) = (points[i], dir(i - 1), dir(i));
        let (c0, c1) = (count(i - 1), count(i));
        let t = reach[i];
        let cos = d0.dot(d1).clamp(-1.0, 1.0);
        let angle = cos.acos();
        if angle < 1e-3 {
            // A straight join where the count changes: taper across it.
            out.push(sample(corner - d0 * t, d0, c0));
            out.push(sample(corner + d0 * t, d0, c1));
            continue;
        }
        let radius = t / (angle * 0.5).tan();
        let across = (d1 - d0 * cos).normalize();
        let centre = corner - d0 * t + across * radius;
        for k in 0..=WEDGES {
            let f = f32::from(k) / f32::from(WEDGES);
            let (sin, cos) = (angle * f).sin_cos();
            let mut s = sample(
                centre + (d0 * sin - across * cos) * radius,
                (d0 * cos + across * sin).normalize(),
                if f < 0.5 { c0 } else { c1 },
            );
            s.width = (width_of(c0) + (width_of(c1) - width_of(c0)) * f) * scale;
            s.height = (height_of(c0) + (height_of(c1) - height_of(c0)) * f) * scale;
            s.bend = Some(((across * cos - d0 * sin).normalize(), radius));
            out.push(s);
        }
    }
    out.push(sample(points[len - 1], dir(len - 2), count(len - 2)));
    for i in 1..out.len() {
        let (a, b) = (out[i - 1], out[i]);
        out[i].along = a.along + b.at.distance(a.at) * 2.0 / (a.width + b.width);
    }
    out
}

/// The band's frame at each sample: across its width (always horizontal) and up through its
/// thickness. A vertical tangent keeps the previous width axis, which is what makes a bend
/// that climbs flatwise. The width axis also keeps its side from one sample to the next: a
/// band that doubles back over a climb, as where a port's tray lies between its drop and
/// its face, heads one way before the climb and the other way after it, and taking its side
/// afresh from the heading there would turn the band over between two samples. Consecutive
/// non-vertical samples turn less than 90° (see `WEDGES`), so on a band that never doubles
/// back the nearer side is always the heading's own, and the axis is `Y × tangent` there.
/// The exception is a heading that turns 90° across a vertical leg, an edgewise twist the
/// sweep cannot express (#86): there either side is as near, and float noise picks one.
pub(crate) fn frames(samples: &[Sample]) -> Vec<(Vec3, Vec3)> {
    let mut width: Option<Vec3> = None;
    samples
        .iter()
        .map(|s| {
            let w = Vec3::Y.cross(s.tangent);
            if w.length_squared() > 1e-8 {
                let w = w.normalize();
                width = Some(match width {
                    Some(last) if w.dot(last) < 0.0 => -w,
                    _ => w,
                });
            }
            let width = *width.get_or_insert(Vec3::Z);
            (width, s.tangent.cross(width).normalize())
        })
        .collect()
}

impl MeshData {
    fn vertex(
        &mut self,
        p: Vec3,
        normal: Vec3,
        uv: [f32; 2],
        lanes: u32,
        along: f32,
        [start, end]: [f32; 2],
    ) -> u32 {
        let index = u32::try_from(self.positions.len()).unwrap_or(u32::MAX);
        self.positions.push(p.to_array());
        self.normals.push(normal.to_array());
        self.uvs.push(uv);
        #[allow(clippy::cast_precision_loss)]
        self.lanes.push([lanes as f32, along]);
        self.stretches.push([start, end, 0.0, 1.0]);
        index
    }

    /// The quad `a b c d`, wound so it faces along `normal`. The winding comes from the
    /// diagonals, whose cross product is the quad's area even where two of its corners meet,
    /// as on the inside of a bend that pivots.
    fn quad(&mut self, [a, b, c, d]: [u32; 4], normal: Vec3) {
        let at = |i: u32| Vec3::from_array(self.positions[i as usize]);
        let facing = (at(c) - at(a)).cross(at(d) - at(b)).dot(normal) >= 0.0;
        if facing {
            self.indices.extend([a, b, c, a, c, d]);
        } else {
            self.indices.extend([a, c, b, a, d, c]);
        }
    }

    /// Appends a band swept along `points`, corners rounded and both ends capped, each
    /// segment as wide and thick as the buses it carries (`counts[i]` from point `i`), and
    /// each corner rounded with `radii[i]` where that is set.
    pub fn sweep(&mut self, points: &[Vec3], counts: &[u32], radii: &[f32]) {
        self.sweep_scaled(points, counts, radii, 1.0);
    }

    /// [`MeshData::sweep`] with the cross-section `scale` times the one the counts give, and
    /// the distance along still measured in the band's own width, so its pattern and marks
    /// grow with it.
    pub fn sweep_scaled(&mut self, points: &[Vec3], counts: &[u32], radii: &[f32], scale: f32) {
        let samples = samples_scaled(points, counts, radii, scale);
        if samples.len() < 2 {
            return;
        }
        let frames = frames(&samples);
        // Each quad's single-band stretch: the run of quads around it that carry one bus,
        // from its first sample's distance along to its last's. A quad's count is the larger
        // of its two ends', as the faces rule it.
        let count = |q: usize| samples[q].lanes.max(samples[q + 1].lanes);
        let mut stretch = vec![[0.0, 0.0]; samples.len() - 1];
        let mut q = 0;
        while q < stretch.len() {
            let mut end = q;
            while end + 1 < stretch.len() && (count(end + 1) == 1) == (count(q) == 1) {
                end += 1;
            }
            for slot in &mut stretch[q..=end] {
                *slot = [samples[q].along, samples[end + 1].along];
            }
            q = end + 1;
        }
        // Each long face: which way it faces, the two corners that are its edges, their UVs,
        // and whether it is a wide face the shader rules into lanes. A wide face's u rises
        // along its normal × the tangent, so the two read alike from outside and a pattern
        // leans the same way whichever is up, as it is after a band doubles back.
        for face in 0..4 {
            let mut prev: Option<(u32, u32, Vec3)> = None;
            for (k, (s, &(w, n))) in samples.iter().zip(&frames).enumerate() {
                let c = s.corners(w, n);
                let (normal, p0, p1, uv0, uv1, wide) = match face {
                    0 => (n, c[3], c[2], [0.0, 0.5], [1.0, 0.5], true),
                    1 => (-n, c[0], c[1], [1.0, 0.5], [0.0, 0.5], true),
                    2 => (w, c[1], c[2], [0.5, 0.0], [0.5, 1.0], false),
                    _ => (-w, c[0], c[3], [0.5, 0.0], [0.5, 1.0], false),
                };
                // Each quad holds one lane count, the larger of its two ends', so the shader
                // never rules a fan of lines across a taper, and a band swept either way
                // rules a taper alike. Where the counts differ, a sample starts two quads.
                let lanes = |s: &Sample| if wide { s.lanes } else { 0 };
                let at = |k: usize| samples.get(k).map(lanes);
                let closing = k.checked_sub(1).and_then(at).map(|l| l.max(lanes(s)));
                let set_out = at(k + 1).map(|l| l.max(lanes(s)));
                let mut ends = None;
                if let (Some(count), Some((pa, pb, pn))) = (closing, prev) {
                    let a = self.vertex(p0, normal, uv0, count, s.along, stretch[k - 1]);
                    let b = self.vertex(p1, normal, uv1, count, s.along, stretch[k - 1]);
                    self.quad([pa, pb, b, a], pn + normal);
                    ends = Some((count, a, b));
                }
                prev = set_out.map(|count| match ends {
                    Some((closed, a, b)) if closed == count => (a, b, normal),
                    _ => (
                        self.vertex(p0, normal, uv0, count, s.along, stretch[k]),
                        self.vertex(p1, normal, uv1, count, s.along, stretch[k]),
                        normal,
                    ),
                });
            }
        }
        for (i, outward) in [(0, -1.0), (samples.len() - 1, 1.0)] {
            let (s, (w, n)) = (samples[i], frames[i]);
            let normal = s.tangent * outward;
            let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            let mut ids = [0; 4];
            for ((id, p), uv) in ids.iter_mut().zip(s.corners(w, n)).zip(uvs) {
                *id = self.vertex(p, normal, uv, 0, 0.0, [0.0, 0.0]);
            }
            self.quad(ids, normal);
        }
    }
}

/// Each step between two samples of the band swept along `points` where a long edge steps
/// backwards along the band: a fold. Bands lie hundreds of units out, where f32 keeps about
/// 1e-4, so a step counts only past 1e-3; a fold steps back by centimetres.
#[cfg(test)]
pub(crate) fn fold_steps(points: &[Vec3], counts: &[u32], radii: &[f32]) -> Vec<(usize, Vec3)> {
    let s = samples(points, counts, radii);
    let f = frames(&s);
    s.windows(2)
        .zip(f.windows(2))
        .enumerate()
        .filter(|(_, (s, f))| {
            let (a, b) = (s[0].corners(f[0].0, f[0].1), s[1].corners(f[1].0, f[1].1));
            let ahead = s[0].tangent + s[1].tangent;
            a.iter().zip(&b).any(|(a, b)| (*b - *a).dot(ahead) < -1e-3)
        })
        .map(|(k, (s, _))| (k, s[0].at))
        .collect()
}

/// Every triangle of `mesh` with real area whose winding faces away from its vertices'
/// normals, so it would be culled.
#[cfg(test)]
pub(crate) fn backwards(mesh: &MeshData) -> Vec<[u32; 3]> {
    let at = |i: u32| Vec3::from_array(mesh.positions[i as usize]);
    let normal = |i: u32| Vec3::from_array(mesh.normals[i as usize]);
    mesh.indices
        .chunks(3)
        .map(|t| [t[0], t[1], t[2]])
        .filter(|&[a, b, c]| {
            let facing = (at(b) - at(a)).cross(at(c) - at(a));
            facing.length() > 1e-6 && facing.dot(normal(a) + normal(b) + normal(c)) < 0.0
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routes::{BAND_HEIGHT, BAND_WIDTH, TRUNK_HEIGHT, trunk_width};

    fn near(a: Vec3, b: Vec3) -> bool {
        a.distance(b) < 1e-4
    }

    fn folds(points: &[Vec3], counts: &[u32], radii: &[f32]) -> bool {
        !fold_steps(points, counts, radii).is_empty()
    }

    /// A name, then a band's points, counts and radii.
    type Case = (String, Vec<Vec3>, Vec<u32>, Vec<f32>);

    #[test]
    fn should_wind_every_face_outward_on_bends_of_any_tightness_either_way() {
        let turn = |side: f32| {
            [
                Vec3::ZERO,
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 2.0 * side),
            ]
        };
        let drop = |down: f32| {
            [
                Vec3::new(0.0, 2.0, 0.0),
                Vec3::new(1.0, 2.0, 0.0),
                Vec3::new(1.0, 2.0 - 2.0 * down, 0.0),
                Vec3::new(3.0, 2.0 - 2.0 * down, 0.0),
            ]
        };
        let mut cases: Vec<Case> = Vec::new();
        for side in [1.0, -1.0] {
            for (count, radius) in [(1, 0.1), (1, BAND_WIDTH * 0.5), (1, 0.3), (30, 0.0)] {
                cases.push((
                    format!("turn {side} count {count} radius {radius}"),
                    turn(side).to_vec(),
                    vec![count; 2],
                    vec![0.0, radius, 0.0],
                ));
            }
            cases.push((
                format!("drop {side}"),
                drop(side).to_vec(),
                vec![30; 3],
                vec![0.0, 0.02, 0.02, 0.0],
            ));
        }
        for (name, points, counts, radii) in cases {
            let mut mesh = MeshData::default();
            mesh.sweep(&points, &counts, &radii);
            assert!(
                backwards(&mesh).is_empty(),
                "{name}: {:?}",
                backwards(&mesh)
            );
        }
    }

    #[test]
    fn should_keep_a_band_face_up_where_it_doubles_back_over_a_climb() {
        // A port whose tray lies between its drop and its face: the floor run heads away
        // from the face, climbs, and the stub heads back into it, both bends flatwise.
        // Into a port and out of one, facing either way, with a long and a short floor run.
        let mut cases: Vec<Case> = Vec::new();
        for face in [1.0, -1.0] {
            for run in [1.0, 0.1] {
                let into = vec![
                    Vec3::new(-face * 3.0, 0.15, 3.0),
                    Vec3::new(-face * 3.0, 0.15, 0.0),
                    Vec3::new(-face * 3.0 - face * run, 0.15, 0.0),
                    Vec3::new(-face * 3.0 - face * run, 5.0, 0.0),
                    Vec3::new(-face * 3.0 - face * run + face * 0.4, 5.0, 0.0),
                ];
                let mut out = into.clone();
                out.reverse();
                for (way, points) in [("into", into), ("out of", out)] {
                    cases.push((
                        format!("{way} a port facing {face}, run {run}"),
                        points,
                        vec![1; 4],
                        Vec::new(),
                    ));
                }
            }
        }
        let mut torn = Vec::new();
        for (name, points, counts, radii) in cases {
            let f = frames(&samples(&points, &counts, &radii));
            let reversed: Vec<usize> = (1..f.len())
                .filter(|&k| f[k].0.dot(f[k - 1].0) < 0.0)
                .collect();
            let mut mesh = MeshData::default();
            mesh.sweep(&points, &counts, &radii);
            let culled = backwards(&mesh).len();
            if !reversed.is_empty() || culled > 0 {
                torn.push(format!(
                    "{name}: width axis reverses at samples {reversed:?}, {culled} triangles face inward"
                ));
            }
        }
        assert!(torn.is_empty(), "{torn:#?}");
    }

    #[test]
    fn should_take_the_width_axis_from_the_heading_on_a_band_that_never_doubles_back() {
        let cases: [(&str, Vec<Vec3>); 3] = [
            (
                "floor U-turn",
                vec![
                    Vec3::ZERO,
                    Vec3::new(3.0, 0.0, 0.0),
                    Vec3::new(3.0, 0.0, 3.0),
                    Vec3::new(0.0, 0.0, 3.0),
                ],
            ),
            (
                "S-jog",
                vec![
                    Vec3::ZERO,
                    Vec3::new(3.0, 0.0, 0.0),
                    Vec3::new(3.0, 0.0, 2.0),
                    Vec3::new(6.0, 0.0, 2.0),
                ],
            ),
            (
                "riser keeping its heading",
                vec![
                    Vec3::new(-3.0, 0.0, 0.0),
                    Vec3::ZERO,
                    Vec3::new(0.0, 18.0, 0.0),
                    Vec3::new(3.0, 18.0, 0.0),
                ],
            ),
        ];
        for (name, points) in cases {
            let s = samples(&points, &vec![1; points.len() - 1], &[]);
            for (k, (sample, (w, _))) in s.iter().zip(frames(&s)).enumerate() {
                let heading = Vec3::Y.cross(sample.tangent);
                if heading.length_squared() > 1e-8 {
                    assert!(
                        w.distance(heading.normalize()) < 1e-5,
                        "{name}, sample {k}: {w:?} against {heading:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn should_lay_u_across_the_upward_face_alike_before_and_after_a_band_doubles_back() {
        // The hairpin into a port: the floor run heads -x·face, climbs, and the stub heads
        // +x·face. Whichever wide face is up, its u rises along Y × tangent on both, so an
        // asymmetric pattern leans the same way on either side of the climb.
        for face in [1.0_f32, -1.0] {
            let points = [
                Vec3::new(-face * 3.0, 0.15, 3.0),
                Vec3::new(-face * 3.0, 0.15, 0.0),
                Vec3::new(-face * 4.0, 0.15, 0.0),
                Vec3::new(-face * 4.0, 5.0, 0.0),
                Vec3::new(-face * 3.6, 5.0, 0.0),
            ];
            let mut mesh = MeshData::default();
            mesh.sweep(&points, &[1; 4], &[]);
            let at = |i: usize| Vec3::from_array(mesh.positions[i]);
            let mut checked = [0, 0];
            // Each long face's two edges at a sample are pushed as a pair.
            for i in (0..mesh.positions.len() - 1).step_by(2) {
                let (a, b) = (i, i + 1);
                let up = mesh.normals[a][1] > 0.99 && mesh.normals[b][1] > 0.99;
                let across = at(b) - at(a);
                let wide = (mesh.uvs[a][1] - 0.5).abs() < 1e-6;
                // Pairs lying across an x-heading band: the floor run and the stub.
                if !up || !wide || across.x.abs() > 1e-4 || across.z.abs() < 0.1 {
                    continue;
                }
                let stub = at(a).y > 2.5;
                let heading = Vec3::X * if stub { face } else { -face };
                let du = mesh.uvs[b][0] - mesh.uvs[a][0];
                assert!(
                    du * across.dot(Vec3::Y.cross(heading)) > 0.0,
                    "facing {face}, {}: u falls along Y × tangent at {:?}",
                    if stub { "stub" } else { "floor run" },
                    at(a)
                );
                checked[usize::from(stub)] += 1;
            }
            assert!(
                checked[0] > 0 && checked[1] > 0,
                "facing {face}: no upward face found on {checked:?}"
            );
        }
    }

    #[test]
    fn should_pivot_the_inside_of_a_bend_tighter_than_the_band_instead_of_folding_it() {
        let turn = [
            Vec3::ZERO,
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 2.0),
        ];
        // A single band at a tight radius, and a wide trunk at the usual one.
        assert!(!folds(&turn, &[1, 1], &[0.0, 0.05, 0.0]));
        assert!(!folds(&turn, &[30, 30], &[]));
        let drop = [
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(1.0, 2.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(3.0, 0.0, 0.0),
        ];
        assert!(!folds(&drop, &[30, 30, 30], &[0.0, 0.02, 0.02, 0.0]));
        // The inner edge pivots on the bend's axis: the corner's vertical line.
        let s = samples(&turn, &[1, 1], &[0.0, 0.05, 0.0]);
        let f = frames(&s);
        let (inward, radius) = s[2].bend.unwrap();
        let centre = s[2].at + inward * radius;
        let inner = s[2].corners(f[2].0, f[2].1);
        assert!(
            inner
                .iter()
                .any(|p| Vec3::new(p.x - centre.x, 0.0, p.z - centre.z).length() < 1e-4),
            "{inner:?}"
        );
    }

    #[test]
    fn should_round_a_floor_turn_with_its_radius_and_meet_both_legs_tangentially() {
        let points = [
            Vec3::ZERO,
            Vec3::new(4.0, 0.0, 0.0),
            Vec3::new(4.0, 0.0, 4.0),
        ];
        let s = samples(&points, &[1, 1], &[]);
        let arc = &s[1..s.len() - 1];
        assert_eq!(arc.len(), usize::from(WEDGES) + 1);
        assert!(near(arc[0].at, Vec3::new(3.5, 0.0, 0.0)), "{:?}", arc[0]);
        assert!(near(arc[0].tangent, Vec3::X));
        let last = arc[arc.len() - 1];
        assert!(near(last.at, Vec3::new(4.0, 0.0, 0.5)), "{last:?}");
        assert!(near(last.tangent, Vec3::Z));
        let centre = Vec3::new(3.5, 0.0, 0.5);
        for s in arc {
            assert!((s.at.distance(centre) - TURN_RADIUS).abs() < 1e-4);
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
        for (w, n) in frames(&samples(&points, &[1, 1, 1], &[])) {
            assert!(w.y.abs() < 1e-5, "width axis stays horizontal: {w:?}");
            assert!(near(w, Vec3::NEG_Z), "and never turns: {w:?}");
            assert!(n.dot(w).abs() < 1e-5);
        }
    }

    #[test]
    fn should_scale_a_beams_cross_section_and_keep_its_riser_facing_z() {
        // A beam's centreline: out of a face along +z, along x, into its spot along +z, up.
        let points = [
            Vec3::new(1.5, 4.0, 1.3),
            Vec3::new(1.5, 4.0, 4.95),
            Vec3::new(-4.4, 4.0, 4.95),
            Vec3::new(-4.4, 4.0, 5.65),
            Vec3::new(-4.4, 20.0, 5.65),
        ];
        let mut mesh = MeshData::default();
        mesh.sweep_scaled(&points, &[1; 4], &[], 2.0);
        // Above the climb's bend, the riser's cross-section: width along x, thickness along z.
        let riser: Vec<Vec3> = mesh
            .positions
            .iter()
            .map(|p| Vec3::from_array(*p))
            .filter(|p| p.y > 5.0)
            .collect();
        assert!(!riser.is_empty());
        let (lo, hi) = riser.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        assert!(((hi.x - lo.x) - 0.6).abs() < 1e-4, "x-span {}", hi.x - lo.x);
        assert!(((hi.z - lo.z) - 0.2).abs() < 1e-4, "z-span {}", hi.z - lo.z);
        // The distance along is in the band's own width, so twice as wide is half as far.
        let at = |scale| {
            samples_scaled(&points, &[1; 4], &[], scale)
                .last()
                .map_or(0.0, |s| s.along)
        };
        assert!(
            (at(2.0) * 2.0 - at(1.0)).abs() < 1e-3,
            "{} {}",
            at(2.0),
            at(1.0)
        );
    }

    #[test]
    fn should_share_a_short_leg_between_the_corners_at_its_ends() {
        let points = [
            Vec3::ZERO,
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.4),
            Vec3::new(4.0, 0.0, 0.4),
        ];
        let z: Vec<f32> = samples(&points, &[1, 1, 1], &[])
            .iter()
            .map(|s| s.at.z)
            .collect();
        assert!(z.windows(2).all(|w| w[1] >= w[0] - 1e-5), "{z:?}");
    }

    #[test]
    fn should_taper_a_trunk_where_a_bus_leaves_it() {
        let points = [
            Vec3::ZERO,
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(4.0, 0.0, 0.0),
        ];
        let s = samples(&points, &[8, 7], &[]);
        assert_eq!(s.len(), 4, "the join tapers between two samples: {s:?}");
        assert!((s[1].at.x - (2.0 - TAPER * 0.5)).abs() < 1e-5);
        assert_eq!((s[1].lanes, s[2].lanes), (8, 7));
        assert!((s[1].width - trunk_width(8)).abs() < 1e-6);
        assert!((s[2].width - trunk_width(7)).abs() < 1e-6);
        assert!((s[0].height - TRUNK_HEIGHT).abs() < 1e-6);
    }

    #[test]
    fn should_draw_a_single_bus_as_the_plain_band_with_no_lanes() {
        let mut mesh = MeshData::default();
        mesh.sweep(&[Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0)], &[1], &[]);
        assert_eq!(mesh.positions.len(), 4 * 2 * 2 + 2 * 4);
        assert_eq!(mesh.indices.len(), (4 + 2) * 6);
        let ruled = mesh.lanes.iter().filter(|l| l[0] > 1.5).count();
        assert_eq!(ruled, 0, "one bus is never ruled");
        let ys: Vec<f32> = mesh.positions.iter().map(|p| p[1]).collect();
        let thickness =
            ys.iter().fold(f32::MIN, |a, &b| a.max(b)) - ys.iter().fold(f32::MAX, |a, &b| a.min(b));
        assert!((thickness - BAND_HEIGHT).abs() < 1e-5);
        let zs: Vec<f32> = mesh.positions.iter().map(|p| p[2]).collect();
        let width =
            zs.iter().fold(f32::MIN, |a, &b| a.max(b)) - zs.iter().fold(f32::MAX, |a, &b| a.min(b));
        assert!((width - BAND_WIDTH).abs() < 1e-5);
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

    #[test]
    fn should_lay_the_pattern_along_the_band_in_band_widths_through_a_taper() {
        let points = [
            Vec3::ZERO,
            Vec3::new(3.0, 0.0, 0.0),
            Vec3::new(3.0, 0.0, 3.0),
            Vec3::new(6.0, 0.0, 3.0),
        ];
        let s = samples(&points, &[8, 8, 1], &[]);
        assert!(s[0].along.abs() < 1e-6);
        assert!(
            s.windows(2).all(|w| w[1].along > w[0].along),
            "rises through every bend and taper: {s:?}"
        );
        // Each straight counts one per its own width travelled: the trunk's first, the
        // single band's last.
        let step = |a: Sample, b: Sample| (b.along - a.along, a.at.distance(b.at));
        let (along, run) = step(s[0], s[1]);
        assert!((along * trunk_width(8) - run).abs() < 1e-4, "{along} {run}");
        let (along, run) = step(s[s.len() - 2], s[s.len() - 1]);
        assert!((along * BAND_WIDTH - run).abs() < 1e-4, "{along} {run}");
        let mut mesh = MeshData::default();
        mesh.sweep(&points, &[8, 8, 1], &[]);
        let end = s[s.len() - 1].along;
        assert!(
            mesh.lanes
                .iter()
                .any(|l| l[0] > 0.5 && (l[1] - end).abs() < 1e-4),
            "wide faces carry it"
        );
    }

    #[test]
    fn should_count_a_straight_taper_by_its_mean_width() {
        let points = [
            Vec3::ZERO,
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(4.0, 0.0, 0.0),
        ];
        let s = samples(&points, &[8, 1], &[]);
        let (a, b) = (s[1], s[2]);
        let expected = a.at.distance(b.at) * 2.0 / (trunk_width(8) + BAND_WIDTH);
        assert!((b.along - a.along - expected).abs() < 1e-5, "{s:?}");
    }

    #[test]
    fn should_give_lanes_to_wide_faces_only_so_narrow_faces_and_caps_go_unpatterned() {
        let mut mesh = MeshData::default();
        mesh.sweep(
            &[
                Vec3::ZERO,
                Vec3::new(3.0, 0.0, 0.0),
                Vec3::new(3.0, 0.0, 3.0),
            ],
            &[1, 1],
            &[],
        );
        // Wide faces hold v at 0.5; narrow faces hold u at 0.5; caps sit at the corners.
        for (uv, l) in mesh.uvs.iter().zip(&mesh.lanes) {
            let wide = (uv[1] - 0.5).abs() < 1e-6;
            assert_eq!(l[0] > 0.5, wide, "{uv:?} {l:?}");
        }
    }

    #[test]
    fn should_bound_each_single_band_stretch_where_it_meets_a_trunk() {
        let points = [
            Vec3::ZERO,
            Vec3::new(4.0, 0.0, 0.0),
            Vec3::new(8.0, 0.0, 0.0),
            Vec3::new(12.0, 0.0, 0.0),
        ];
        let s = samples(&points, &[1, 3, 1], &[]);
        let mut mesh = MeshData::default();
        mesh.sweep(&points, &[1, 3, 1], &[]);
        let end = s[s.len() - 1].along;
        let single: Vec<[f32; 4]> = mesh
            .lanes
            .iter()
            .zip(&mesh.stretches)
            .filter(|(l, _)| (l[0] - 1.0).abs() < 1e-6)
            .map(|(_, c)| *c)
            .collect();
        // The single stretches end where the trunk's taper begins, and start where it ends.
        let first = s.iter().find(|x| x.lanes == 3).unwrap().along;
        let last = s.iter().rev().find(|x| x.lanes == 3).unwrap().along;
        assert!(
            single
                .iter()
                .any(|c| c[0].abs() < 1e-5 && c[1] < first + 1e-5)
        );
        assert!(
            single
                .iter()
                .any(|c| c[0] > last - 1e-5 && (c[1] - end).abs() < 1e-5)
        );
        assert!(
            single
                .iter()
                .all(|c| c[1] <= first + 1e-5 || c[0] >= last - 1e-5),
            "no single stretch spans the trunk: {single:?}"
        );
        assert_eq!(mesh.stretches.len(), mesh.positions.len());
    }

    #[test]
    fn should_rule_only_a_trunks_wide_faces() {
        let mut mesh = MeshData::default();
        mesh.sweep(&[Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0)], &[5], &[]);
        let ruled = mesh
            .lanes
            .iter()
            .filter(|l| (l[0] - 5.0).abs() < 1e-6)
            .count();
        assert_eq!(ruled, 2 * 2 * 2, "top and bottom faces' vertices");
    }
}

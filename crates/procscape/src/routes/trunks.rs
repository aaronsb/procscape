//! Trunks (ADR-301): where buses of one group share a centreline, each segment learns how
//! many it carries.

use bevy::math::Vec3;
use std::collections::HashMap;

use super::{EPS, Group, Strand, simplify};

/// Splits every segment where buses of its group join or leave the same centreline, and
/// gives each piece the count of buses running along it.
pub(super) fn count_shared(strands: &mut [Strand]) {
    // Collinear segments, keyed by group, direction and line; each as (strand, segment,
    // from, to) in distance along the direction.
    type Key = (Group, [i32; 3], [i32; 3]);
    let quantize = |v: Vec3, scale: f32| {
        #[allow(clippy::cast_possible_truncation)]
        let q = |c: f32| (c * scale).round() as i32;
        [q(v.x), q(v.y), q(v.z)]
    };
    let mut lines: HashMap<Key, Vec<(usize, usize, f32, f32)>> = HashMap::new();
    for (s, strand) in strands.iter().enumerate() {
        for (k, w) in strand.points.windows(2).enumerate() {
            let mut d = (w[1] - w[0]).normalize();
            let first = [d.x, d.y, d.z].into_iter().find(|c| c.abs() > 1e-4);
            if first.is_some_and(|c| c < 0.0) {
                d = -d;
            }
            let foot = w[0] - d * w[0].dot(d);
            let (a, b) = (w[0].dot(d), w[1].dot(d));
            lines
                .entry((strand.group, quantize(d, 1000.0), quantize(foot, 1000.0)))
                .or_default()
                .push((s, k, a, b));
        }
    }
    // strand -> segment -> the cut points inside it, with the count after each.
    let mut cuts: HashMap<(usize, usize), Vec<(f32, u32)>> = HashMap::new();
    let mut first: HashMap<(usize, usize), u32> = HashMap::new();
    for members in lines.values().filter(|m| m.len() > 1) {
        let mut ends: Vec<f32> = members.iter().flat_map(|m| [m.2, m.3]).collect();
        ends.sort_by(f32::total_cmp);
        ends.dedup_by(|a, b| (*a - *b).abs() < EPS);
        let count_at = |t: f32| {
            let n = members
                .iter()
                .filter(|m| m.2.min(m.3) - EPS <= t && t <= m.2.max(m.3) + EPS)
                .count();
            u32::try_from(n).unwrap_or(u32::MAX)
        };
        for &(s, k, a, b) in members {
            let forward = b >= a;
            let mut inside: Vec<f32> = ends
                .iter()
                .copied()
                .filter(|&t| t > a.min(b) + EPS && t < a.max(b) - EPS)
                .collect();
            if !forward {
                inside.reverse();
            }
            let step = if forward { EPS * 10.0 } else { -EPS * 10.0 };
            first.insert((s, k), count_at(a + step));
            cuts.insert(
                (s, k),
                inside
                    .into_iter()
                    .map(|t| (t, count_at(t + step)))
                    .collect(),
            );
        }
    }
    for (s, strand) in strands.iter_mut().enumerate() {
        let mut points = vec![strand.points[0]];
        let mut counts = Vec::new();
        for (k, w) in strand.points.windows(2).enumerate() {
            let d = (w[1] - w[0]).normalize();
            let sign = if [d.x, d.y, d.z].into_iter().find(|c| c.abs() > 1e-4) < Some(0.0) {
                -1.0
            } else {
                1.0
            };
            counts.push(first.get(&(s, k)).copied().unwrap_or(1));
            for &(t, n) in cuts.get(&(s, k)).map_or(&[][..], Vec::as_slice) {
                // `t` is along the canonical direction, which is `d` or its reverse.
                let along = t * sign - w[0].dot(d);
                points.push(w[0] + d * along);
                counts.push(n);
            }
            points.push(w[1]);
        }
        (strand.points, strand.counts) = simplify(points, Some(counts));
    }
}

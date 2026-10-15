//! Ports (ADR-301): where each bus plugs into its tower's face.

use procscape_protocol::ProcessId;
use std::collections::HashMap;

use super::{BAND_WIDTH, Endpoint, GAP, Group, PITCH, Route, side_by_side, span, trunk_width};

/// The routes plugging into one tower face with one group: each as (route, end, heading),
/// heading being how far along z its other end lies.
#[derive(Default)]
pub(super) struct Bundle {
    pub(super) members: Vec<(usize, usize, f32)>,
}

impl Bundle {
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn mean_heading(&self) -> f32 {
        let sum: f32 = self.members.iter().map(|m| m.2).sum();
        sum / self.members.len().max(1) as f32
    }
}

/// Places ports: per tower face, at mid-height, from the middle out, one bundle per group
/// ordered by the direction its routes head so bands leave without crossing. A bundle below
/// `trunk_at` lays its buses side by side; a larger one shares one port as a trunk.
pub(super) fn place_ports(
    towers: &HashMap<ProcessId, Endpoint>,
    routes: &[Route],
    trunk_at: usize,
) -> HashMap<(usize, usize), (f32, f32)> {
    let mut faces: HashMap<(ProcessId, bool), HashMap<Group, Bundle>> = HashMap::new();
    for (i, r) in routes.iter().enumerate() {
        for (end, e, other) in [(0, &r.a, &r.b), (1, &r.b, &r.a)] {
            let heading = towers[&other.tower].at.z - towers[&e.tower].at.z;
            faces
                .entry((e.tower, e.side > 0.0))
                .or_default()
                .entry(r.group)
                .or_default()
                .members
                .push((i, end, heading));
        }
    }
    let mut ports = HashMap::new();
    for ((tower, _), groups) in faces {
        let t = &towers[&tower];
        let mut bundles: Vec<(Group, Bundle)> = groups.into_iter().collect();
        bundles.sort_by(|a, b| {
            a.1.mean_heading()
                .total_cmp(&b.1.mean_heading())
                .then(a.0.cmp(&b.0))
        });
        let trunked = |b: &Bundle| b.members.len() >= trunk_at;
        let widths: Vec<f32> = bundles
            .iter()
            .map(|(_, b)| {
                if trunked(b) {
                    trunk_width(u32::try_from(b.members.len()).unwrap_or(u32::MAX))
                } else {
                    side_by_side(b.members.len())
                }
            })
            .collect();
        let mut near = t.at.z - span(&widths) * 0.5;
        for ((_, bundle), w) in bundles.iter_mut().zip(&widths) {
            bundle.members.sort_by(|a, b| a.2.total_cmp(&b.2));
            let whole = trunked(bundle);
            for (k, &(route, end, _)) in bundle.members.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let z = if whole {
                    near + w * 0.5
                } else {
                    near + BAND_WIDTH * 0.5 + k as f32 * PITCH
                };
                ports.insert((route, end), (z, t.top * 0.5));
            }
            near += w + GAP;
        }
    }
    ports
}

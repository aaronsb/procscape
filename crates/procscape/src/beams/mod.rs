//! Beams (ADR-305 §4, ADR-304 decision 6): a process's connections off the host rise from its
//! tower to the horizon as one band, ending in a collar labelled with their count.
//!
//! Each process whose ends (ADR-200) count off-host sockets gets one beam: a stub out of its
//! tower's +z face at mid-height, in the slot past the +x end of ADR-303's terminal row, level
//! over the row to its riser spot, fixed in the cell's front ([`shape`]); then a riser up to
//! the horizon held by the strata frame. It is one swept band of a bus's cross-section in the
//! tower's bus colour with the network kind's dots and ADR-302's two-way marks, its width
//! stepping with the count by ADR-303's doubling rule from 0.3 to 0.6. At the horizon it
//! passes through a collar: a steel square frame lying in the horizon's plane. A beam whose
//! count falls to none holds its last count for [`crate::terminals::LINGER_SECONDS`], and a
//! process that exits takes its beam at once.
//!
//! Until ADR-202 reads remote endpoints, `off_host` counts sockets: a beam is a single band
//! that ends at its collar, with no lanes and no fan above it.
//!
//! Beams are not routed: like ADR-304's hairlines they are strings, placed after the
//! terminals and exempt from the buses' rule against overlap. A beam's riser stands in its
//! cell's front strip, which ADR-301's trays leave clear at its own floor; where a busy tray on
//! a floor above reaches into that strip, the riser passes through its bands.

use std::collections::HashMap;

use bevy::prelude::*;
use procscape_protocol::ProcessId;

use crate::{
    strata::{HeldHorizon, hold_horizon},
    terminals::{SocketEnds, TerminalsPlaced},
    towers::{FeedApplied, Tower},
};

mod draw;
mod hold;
pub mod shape;

#[cfg(test)]
use draw::BeamPart;
use draw::follow;
use hold::Rising;
use shape::{COLLAR, COLLAR_THICK};

/// A beam as drawn, for its label ([`crate::labels`]), for picking ([`crate::select`]) and for
/// its inspector ([`crate::inspector`]).
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnBeam {
    /// The process.
    pub id: ProcessId,
    /// The count it is drawn at: the last scan's, or the count it holds after it emptied.
    pub count: u32,
    /// Its collar's label, `off host ×N`: ADR-303's gateway count, moved to the collar by
    /// ADR-304.
    pub text: String,
    /// The process's category, which colours it.
    pub category: usize,
    /// Its centreline, from the tower's face to the horizon.
    pub line: Vec<Vec3>,
    /// Its width and depth across the riser.
    pub size: Vec2,
}

impl DrawnBeam {
    /// The foot of its riser, where the stub bends up: where its inspector's hairline meets
    /// it.
    #[must_use]
    pub fn foot(&self) -> Vec3 {
        self.line[self.line.len() - 2]
    }

    /// The riser's top, flush with its collar's.
    #[must_use]
    pub fn top(&self) -> Vec3 {
        self.line[self.line.len() - 1]
    }

    /// Its riser's box, from its lowest corner to its highest.
    #[must_use]
    pub fn riser(&self) -> (Vec3, Vec3) {
        let half = Vec3::new(self.size.x, 0.0, self.size.y) * 0.5;
        (self.foot() - half, self.top() + half)
    }

    /// Its collar's box.
    #[must_use]
    pub fn collar(&self) -> (Vec3, Vec3) {
        let half = Vec3::new(COLLAR, 0.0, COLLAR) * 0.5;
        (
            self.top() - half - Vec3::Y * COLLAR_THICK,
            self.top() + half,
        )
    }

    /// Its whole box: stub, riser and collar.
    #[must_use]
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let reach = Vec3::splat(self.size.x * 0.5);
        self.line.iter().fold(self.collar(), |(lo, hi), p| {
            (lo.min(*p - reach), hi.max(*p + reach))
        })
    }
}

/// Every drawn beam, by process.
#[derive(Resource, Default, Debug)]
pub struct DrawnBeams(pub Vec<DrawnBeam>);

/// Builds the beams from the ends and draws them.
pub struct BeamPlugin;

impl Plugin for BeamPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SocketEnds>()
            .init_resource::<HeldHorizon>()
            .init_resource::<Rising>()
            .init_resource::<DrawnBeams>()
            .add_systems(
                Update,
                (track, follow)
                    .chain()
                    .after(FeedApplied)
                    .after(hold_horizon)
                    .after(TerminalsPlaced),
            );
    }
}

/// Keeps the beams to draw in step with the ends and the clock, and drops at once the beam of
/// a process whose tower goes. Ends that arrive before their tower are kept; drawing places
/// them once it stands.
fn track(
    time: Res<Time>,
    ends: Res<SocketEnds>,
    towers: Query<(Entity, &Tower), Changed<Tower>>,
    mut removed: RemovedComponents<Tower>,
    mut whose: Local<HashMap<Entity, ProcessId>>,
    mut rising: ResMut<Rising>,
) {
    for (entity, tower) in &towers {
        whose.insert(entity, tower.id);
    }
    let now = time.elapsed_secs_f64();
    let held = rising.bypass_change_detection();
    let mut changed = false;
    if ends.is_changed() {
        changed |= held.update(&ends.0, now);
    }
    changed |= held.expire(now);
    let gone: Vec<ProcessId> = removed.read().filter_map(|e| whose.remove(&e)).collect();
    if !gone.is_empty() {
        changed |= held.retain_processes(|id| !gone.contains(&id));
    }
    if changed {
        rising.set_changed();
    }
}

#[cfg(test)]
mod tests;

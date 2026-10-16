//! Beams (ADR-305 §4, ADR-304 decision 6 as PR #108's record amends it): a process's
//! connections off the host drawn as one light steel line, rising from its tower through a
//! collar at the horizon and fanning out from there in one curve per endpoint it reaches
//! (ADR-202).
//!
//! Each process whose ends (ADR-200) count off-host sockets gets one beam: a stub out of its
//! tower's +z face at mid-height, in the slot past the +x end of ADR-303's terminal row, along
//! +z to its riser spot's depth and along x to the spot, fixed in the cell's front
//! ([`shape`]), climbing in its slot first where that run would pass over a taller end-piece;
//! then a riser straight up to the horizon held by the strata frame, through a
//! collar, a steel square frame lying in the horizon's plane and labelled `off host ×N`. Above
//! the collar each endpoint the process reaches gets a cubic curve, leaving the collar
//! straight up and meeting the endpoint's vertex in its cloud from straight below.
//!
//! The line is steel, the colour of the collar, the endpoints and the clouds it leads to, in
//! [`crate::palette::BEAM`]; a selected process's beam turns the selection colour. It has a
//! constant width on screen, 1.5 px for one connection stepping by ADR-303's doubling rule to
//! 3 px, and each fan curve 1.5 px; selected, both are 1 px wider. It carries no band,
//! pattern, marks or lanes: every connection off the host is a two-way socket, so a mark would say the same on
//! every line. A beam whose count falls to none holds its last count and endpoints for
//! [`crate::terminals::LINGER_SECONDS`], and a process that exits takes its beam at once.
//!
//! Beams are not routed: like ADR-304's hairlines they are strings, placed after the
//! terminals and exempt from the buses' rule against overlap. They are depth-tested and cast
//! no shadow.

use std::collections::HashMap;

use bevy::prelude::*;
use procscape_protocol::ProcessId;

use crate::{
    sky::SkyLaid,
    strata::{HeldHorizon, hold_horizon},
    terminals::{SocketEnds, TerminalsPlaced},
    towers::{FeedApplied, Tower},
};

mod draw;
mod hold;
pub mod shape;

#[cfg(test)]
use draw::{BeamLines, BeamPart};
use draw::{follow, setup};
use hold::Rising;
use shape::{COLLAR, COLLAR_THICK};

/// One fan curve: the endpoint it reaches and its points, from the collar's centre to the
/// endpoint's vertex.
#[derive(Clone, Debug, PartialEq)]
pub struct Fan {
    /// The endpoint's id in the table.
    pub endpoint: u32,
    /// Its points.
    pub curve: Vec<Vec3>,
}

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
    /// The process's category, which colours its collar's label.
    pub category: usize,
    /// Its stub and riser, from the tower's face to the horizon.
    pub line: Vec<Vec3>,
    /// Its line's width on screen, in pixels, for its count.
    pub width_px: f32,
    /// One curve per endpoint it reaches whose vertex is drawn.
    pub fans: Vec<Fan>,
}

impl DrawnBeam {
    /// The foot of its riser, where the stub turns up: where its inspector's hairline meets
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

    /// Its collar's box.
    #[must_use]
    pub fn collar(&self) -> (Vec3, Vec3) {
        let half = Vec3::new(COLLAR, 0.0, COLLAR) * 0.5;
        (
            self.top() - half - Vec3::Y * COLLAR_THICK,
            self.top() + half,
        )
    }

    /// The box its inspector keeps off: its stub, riser and collar.
    #[must_use]
    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.line
            .iter()
            .fold(self.collar(), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
    }

    /// Every polyline it draws: its stub and riser, then each fan curve.
    pub fn polylines(&self) -> impl Iterator<Item = &[Vec3]> {
        std::iter::once(self.line.as_slice()).chain(self.fans.iter().map(|f| f.curve.as_slice()))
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
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (track, follow)
                    .chain()
                    .after(FeedApplied)
                    .after(hold_horizon)
                    .after(TerminalsPlaced)
                    .after(SkyLaid),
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

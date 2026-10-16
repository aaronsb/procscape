//! Terminals (ADR-303, SPEC §9): sockets that form no bus, drawn as one shape per process
//! and class in front of the tower's +z face, a face buses never use.
//!
//! A process's [`Ends`] count its sockets by class. Each class with sockets gets one
//! terminal: a short stub band per kind, in that kind's bus pattern, out of the face at
//! mid-height, down to the floor and out to the class's end-piece. A listening port ends in
//! a faceted ball, a peer that exists out of sight in a box drawn only in dashed edges, and
//! sockets whose network namespace could not be read in a grey translucent cloud. An
//! end-piece grows a step with each doubling of its count, and a class that empties holds
//! its last count for [`LINGER_SECONDS`] so a socket gone for one scan does not blink.
//!
//! Off-host connections get no shape here: ADR-304 decision 6 replaces ADR-303's edge gateway
//! with a beam rising from the tower to the horizon ([`crate::beams`]), whose stub leaves the
//! face in the slot past the +x end of this row. The details panel and the legend count them.
//!
//! Terminals are placed after routing, in time linear in their number, and keep a band's
//! gap from every band and rail in front of the face: where one comes closer the floor run
//! shortens, and with no room on the floor the end-piece sits on the stub's end against the
//! face. They never enter the routing pass.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use procscape_protocol::{Ends, ProcessId};

use crate::{buses, towers::Tower};

mod ball;
mod class;
mod draw;
mod linger;
mod place;

pub(crate) use ball::ball_mesh;
use class::Shape;
pub use class::{Class, Terminal, scale, terminals};
pub use draw::{CLOUD_GREY, TerminalStats};
use draw::{Clearance, Drawn, follow, setup};
pub use linger::LINGER_SECONDS;
use linger::Lingering;

/// Every process's ends that have something to say; the feed sets them.
#[derive(Resource, Default, Debug, PartialEq)]
pub struct SocketEnds(pub HashMap<ProcessId, Ends>);

/// The off-host connections of every process, for the legend: ADR-303's gateway would have
/// carried this count; each process's own stands on its beam's collar.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffHost {
    /// Connections to other machines.
    pub connections: u64,
}

impl OffHost {
    fn of(ends: &HashMap<ProcessId, Ends>) -> Self {
        let mut out = Self::default();
        for e in ends.values() {
            out.connections += u64::from(e.off_host);
        }
        out
    }
}

/// A terminal as drawn, for its label ([`crate::labels`]), for picking ([`crate::select`]) and
/// for its inspector ([`crate::inspector`]).
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnTerminal {
    /// The process.
    pub id: ProcessId,
    /// Its class.
    pub class: Class,
    /// The count it is drawn at: the last scan's, or the count it holds while its class empties.
    pub count: u32,
    /// Its label's text.
    pub text: String,
    /// The process's category, which colours it.
    pub category: usize,
    /// Its end-piece's base centre.
    pub base: Vec3,
    /// Its end-piece's width, height and depth.
    pub size: Vec3,
}

impl DrawnTerminal {
    /// The centre of its end-piece's top: where its label and its inspector's hairline meet it.
    #[must_use]
    pub fn top(&self) -> Vec3 {
        self.base + Vec3::Y * self.size.y
    }

    /// Its end-piece's box, from its lowest corner to its highest.
    #[must_use]
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let half = Vec3::new(self.size.x, 0.0, self.size.z) * 0.5;
        (self.base - half, self.top() + half)
    }
}

/// Every drawn terminal, by process and in row order.
#[derive(Resource, Default, Debug)]
pub struct DrawnTerminals(pub Vec<DrawnTerminal>);

/// The system set that keeps the terminals and places their rows; what stands beside a row,
/// a beam's stub, runs after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct TerminalsPlaced;

/// Builds the terminals from the ends and draws them.
pub struct TerminalPlugin;

impl Plugin for TerminalPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SocketEnds>()
            .init_resource::<OffHost>()
            .init_resource::<Lingering>()
            .init_resource::<DrawnTerminals>()
            .init_resource::<TerminalStats>()
            .init_resource::<Clearance>()
            .init_resource::<Drawn>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (track, follow)
                    .chain()
                    .after(buses::BusesRouted)
                    .in_set(TerminalsPlaced),
            );
    }
}

/// Keeps the terminals to draw in step with the ends and the clock, and drops at once the
/// terminals of a process whose tower goes. Ends that arrive before their tower are kept;
/// drawing places them once it stands.
fn track(
    time: Res<Time>,
    ends: Res<SocketEnds>,
    towers: Query<(Entity, &Tower), Changed<Tower>>,
    mut removed: RemovedComponents<Tower>,
    mut whose: Local<HashMap<Entity, ProcessId>>,
    mut lingering: ResMut<Lingering>,
    mut off_host: ResMut<OffHost>,
) {
    for (entity, tower) in &towers {
        whose.insert(entity, tower.id);
    }
    let now = time.elapsed_secs_f64();
    let held = lingering.bypass_change_detection();
    let mut changed = false;
    if ends.is_changed() {
        changed |= held.update(&ends.0, now);
        off_host.set_if_neq(OffHost::of(&ends.0));
    }
    changed |= held.expire(now);
    let gone: HashSet<ProcessId> = removed.read().filter_map(|e| whose.remove(&e)).collect();
    if !gone.is_empty() {
        changed |= held.retain_processes(|id| !gone.contains(&id));
    }
    if changed {
        lingering.set_changed();
    }
}

#[cfg(test)]
mod tests;

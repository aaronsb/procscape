//! The beams to draw (ADR-305's common rules): each process with off-host connections has one,
//! at its count and endpoints in the last scan; one whose count falls to zero holds its last
//! count and endpoints for [`LINGER_SECONDS`], so a connection gone for one scan does not
//! blink, and a process that exits takes its beam at once.

use std::collections::{BTreeMap, HashMap};

use bevy::prelude::Resource;
use procscape_protocol::{EndpointCount, Ends, ProcessId};

use crate::terminals::LINGER_SECONDS;

/// A beam kept for drawing: its count, the endpoints it reaches, and since when its process
/// has had none off the host.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    count: u32,
    endpoints: Vec<EndpointCount>,
    emptied: Option<f64>,
}

/// The beams to draw, each holding its last count for [`LINGER_SECONDS`] after its process's
/// off-host connections fall to none.
#[derive(Resource, Default, Debug)]
pub struct Rising {
    held: BTreeMap<ProcessId, Held>,
}

impl Rising {
    /// Takes the current ends at time `now`: a process with off-host connections takes its
    /// count and endpoints; one without starts its linger. Whether any count or endpoint
    /// drawn changed.
    pub fn update(&mut self, ends: &HashMap<ProcessId, Ends>, now: f64) -> bool {
        let mut changed = false;
        for (&id, e) in ends {
            if e.off_host == 0 {
                continue;
            }
            let next = Held {
                count: e.off_host,
                endpoints: e.endpoints.clone(),
                emptied: None,
            };
            changed |= self
                .held
                .get(&id)
                .is_none_or(|h| (h.count, &h.endpoints) != (next.count, &next.endpoints));
            self.held.insert(id, next);
        }
        for (id, held) in &mut self.held {
            let rising = ends.get(id).is_some_and(|e| e.off_host > 0);
            if !rising && held.emptied.is_none() {
                held.emptied = Some(now);
            }
        }
        changed
    }

    /// Drops every beam whose process has had no off-host connections for
    /// [`LINGER_SECONDS`]; whether any went.
    pub fn expire(&mut self, now: f64) -> bool {
        let before = self.held.len();
        self.held
            .retain(|_, h| h.emptied.is_none_or(|t| now - t < LINGER_SECONDS));
        self.held.len() != before
    }

    /// Drops at once the beams of processes that are gone; whether any went.
    pub fn retain_processes(&mut self, alive: impl Fn(ProcessId) -> bool) -> bool {
        let before = self.held.len();
        self.held.retain(|id, _| alive(*id));
        self.held.len() != before
    }

    /// Whether `id` has a beam to draw.
    #[must_use]
    pub fn holds(&self, id: ProcessId) -> bool {
        self.held.contains_key(&id)
    }

    /// Each beam to draw and its count, by process.
    pub fn shown(&self) -> impl Iterator<Item = (ProcessId, u32)> + '_ {
        self.held.iter().map(|(id, h)| (*id, h.count))
    }

    /// The endpoints `id`'s beam reaches, as last counted.
    #[must_use]
    pub fn endpoints(&self, id: ProcessId) -> &[EndpointCount] {
        self.held.get(&id).map_or(&[], |h| &h.endpoints)
    }
}

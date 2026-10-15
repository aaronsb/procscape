//! The terminals to draw (ADR-303 decision 6): each class holds its last count for
//! [`LINGER_SECONDS`] after it empties, so a socket gone for one scan does not blink, and a
//! process that exits takes its terminals at once.

use std::collections::{BTreeMap, HashMap, HashSet};

use bevy::prelude::Resource;
use procscape_protocol::{Ends, ProcessId};

use super::{Class, Terminal, terminals};

/// How long a terminal whose class empties keeps its last count before it goes.
pub const LINGER_SECONDS: f64 = 5.0;

/// A terminal kept for drawing: as it last stood, and since when its class has been empty.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    terminal: Terminal,
    emptied: Option<f64>,
}

/// The terminals to draw, each class holding its last count for [`LINGER_SECONDS`] after it
/// empties.
#[derive(Resource, Default, Debug)]
pub struct Lingering {
    held: BTreeMap<(ProcessId, Class), Held>,
}

impl Lingering {
    /// Takes the current ends at time `now`: present classes take their counts; an absent
    /// one starts its linger. Whether anything drawn changed.
    pub fn update(&mut self, ends: &HashMap<ProcessId, Ends>, now: f64) -> bool {
        let mut seen = HashSet::new();
        let mut changed = false;
        for (&id, e) in ends {
            for terminal in terminals(e) {
                seen.insert((id, terminal.class));
                let next = Held {
                    terminal,
                    emptied: None,
                };
                let key = (id, next.terminal.class);
                if self.held.get(&key) != Some(&next) {
                    changed |= self.held.get(&key).map(|h| &h.terminal) != Some(&next.terminal);
                    self.held.insert(key, next);
                }
            }
        }
        for (key, held) in &mut self.held {
            if !seen.contains(key) && held.emptied.is_none() {
                held.emptied = Some(now);
            }
        }
        changed
    }

    /// Drops every terminal whose class has been empty for [`LINGER_SECONDS`]; whether any
    /// went.
    pub fn expire(&mut self, now: f64) -> bool {
        let before = self.held.len();
        self.held
            .retain(|_, h| h.emptied.is_none_or(|t| now - t < LINGER_SECONDS));
        self.held.len() != before
    }

    /// Drops at once the terminals of processes that are gone; whether any went.
    pub fn retain_processes(&mut self, alive: impl Fn(ProcessId) -> bool) -> bool {
        let before = self.held.len();
        self.held.retain(|(id, _), _| alive(*id));
        self.held.len() != before
    }

    /// Whether `id` has a terminal to draw.
    #[must_use]
    pub fn holds(&self, id: ProcessId) -> bool {
        self.held
            .range((id, Class::Listening)..=(id, Class::Unplaced))
            .next()
            .is_some()
    }

    /// Each terminal to draw, by process and in row order.
    pub fn shown(&self) -> impl Iterator<Item = (ProcessId, &Terminal)> {
        self.held.iter().map(|((id, _), h)| (*id, &h.terminal))
    }
}

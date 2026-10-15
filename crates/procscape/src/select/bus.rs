//! The bus slot: which bus is selected, where it was clicked, and how the selection follows
//! the buses as they are routed again.
//!
//! A bus is selected at the point on its centreline the click was nearest, where its panel's
//! hairline ends. A click on a stretch carrying several buses, as a trunk does, holds them all
//! until one is chosen from the panel's list ([`BusSelection::held`]).

use bevy::prelude::*;

use crate::{
    buses::lines::{self, BusLine, BusLines},
    routes::{BusKey, Kind},
};

/// The selected bus, beside whatever process is selected.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct SelectedBus(pub Option<BusSelection>);

/// A selected bus, and the point on it that its panel is tied to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BusSelection {
    /// The relation it draws.
    pub key: BusKey,
    /// The point on its centreline as drawn that the click was nearest: the hairline's end.
    pub at: Vec3,
    /// Whether this bus was chosen, by its ends or from a list, rather than met by a click.
    /// A click on a stretch carrying several buses selects them all until one is chosen.
    pub chosen: bool,
}

impl BusSelection {
    /// The bus `key` met by a click at `at`.
    #[must_use]
    pub fn clicked(key: BusKey, at: Vec3) -> Self {
        Self {
            key,
            at,
            chosen: false,
        }
    }

    /// The buses this selection holds, by their index in `buses`: the chosen one, or every
    /// one the clicked stretch carries; none once its bus is no longer routed.
    #[must_use]
    pub fn held(&self, buses: &BusLines) -> Vec<usize> {
        let Some(i) = buses.find(self.key) else {
            return Vec::new();
        };
        if self.chosen {
            vec![i]
        } else {
            lines::carried(&buses.0, i, self.at).1
        }
    }
}

/// The bus between the processes `p` and `q` in either order, of `kind` or else the first,
/// tied at the middle of its route.
pub(crate) fn bus_between(
    buses: &[BusLine],
    p: u32,
    q: u32,
    kind: Option<Kind>,
) -> Option<BusSelection> {
    let line = buses.iter().find(|l| {
        let (a, b) = (l.key.a.pid, l.key.b.pid);
        ((a, b) == (p, q) || (a, b) == (q, p)) && kind.is_none_or(|k| k == l.key.kind)
    })?;
    Some(BusSelection {
        key: line.key,
        at: lines::middle(line),
        chosen: true,
    })
}

/// Keeps the selected bus on its route as the buses are routed again: its tie moves to the
/// nearest point of its new centreline, and the selection clears once it is no longer routed.
pub(super) fn follow_bus(mut selected: ResMut<SelectedBus>, buses: Res<BusLines>) {
    let Some(current) = selected.0 else {
        return;
    };
    let next = buses.find(current.key).map(|i| BusSelection {
        at: lines::nearest(&buses.0[i], current.at),
        ..current
    });
    selected.set_if_neq(SelectedBus(next));
}

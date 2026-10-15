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
    /// Which selection this is: each click on a bus, and each selection by its ends, takes a
    /// new number, while choosing from the list and following the routing keep it. What
    /// belongs to one selection, such as the panel's filter and the side it stands on, is
    /// kept by this number rather than by where the tie stands, which moves.
    pub click: u32,
}

impl BusSelection {
    /// The bus `key` met by a click at `at`.
    #[must_use]
    pub fn clicked(key: BusKey, at: Vec3) -> Self {
        Self {
            key,
            at,
            chosen: false,
            click: 0,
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
            lines::carried(&buses.0, i, self.at)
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
        click: 0,
    })
}

/// The buses the selected bus held against the routing it was last settled on: recorded the
/// moment a bus is selected, against the routing the click was made on, and again each time
/// the selection follows a new routing, so a selection made in the frame the buses are routed
/// again is followed from what it held when made.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub(super) struct HeldBuses(Vec<BusKey>);

impl HeldBuses {
    /// The buses `selection` holds on `buses`.
    pub(super) fn of(selection: Option<BusSelection>, buses: &BusLines) -> Self {
        Self(selection.map_or_else(Vec::new, |s| {
            s.held(buses).iter().map(|&i| buses.0[i].key).collect()
        }))
    }
}

/// Keeps the selection on what was selected as the buses are routed again, from the buses it
/// held before.
pub(super) fn follow_bus(
    mut selected: ResMut<SelectedBus>,
    buses: Res<BusLines>,
    mut held: ResMut<HeldBuses>,
) {
    let Some(current) = selected.0 else {
        held.set_if_neq(HeldBuses::default());
        return;
    };
    if buses.is_changed() {
        selected.set_if_neq(SelectedBus(rerouted(current, &buses, &held.0)));
    }
    held.set_if_neq(HeldBuses::of(selected.0, &buses));
}

/// How far a bus may have moved from the point a click tied it at and still be taken for the
/// same stretch: further than a lane's shift, nearer than the next tray.
const STAYED: f32 = 1.0;

/// Where `current` stands once the buses are routed again as `buses`, `held` being the buses
/// it held before. A chosen bus is followed wherever it now runs, its tie moved to the
/// nearest point of its centreline, until it is no longer routed. A clicked stretch stays
/// where it was clicked: while its bus still runs there it keeps it, and when that bus has
/// gone or moved away, it passes to the nearest bus it held that still runs there. It clears
/// only when none does.
fn rerouted(current: BusSelection, buses: &BusLines, held: &[BusKey]) -> Option<BusSelection> {
    let tie = |i: usize| lines::nearest(&buses.0[i], current.at);
    if let Some(i) = buses.find(current.key) {
        let at = tie(i);
        if current.chosen || at.distance(current.at) < STAYED {
            return Some(BusSelection { at, ..current });
        }
    } else if current.chosen {
        return None;
    }
    held.iter()
        .filter(|&&key| key != current.key)
        .filter_map(|&key| buses.find(key).map(|i| (key, tie(i))))
        .filter(|(_, at)| at.distance(current.at) < STAYED)
        .min_by(|a, b| {
            a.1.distance(current.at)
                .total_cmp(&b.1.distance(current.at))
        })
        .map(|(key, at)| BusSelection { key, at, ..current })
}

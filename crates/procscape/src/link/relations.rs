//! The relations and ends mirrored from the collector (ADR-200), and what of them the scene
//! is sent: every relation as a bus, only when what routing sees changes, and the ends when
//! any change.

use procscape_protocol::{
    Bridge, Endpoint, Ends, ProcessId, Relation, RelationKind, sky::MAX_ENDPOINTS,
};

use super::Mirror;
use crate::{
    routes::{self, Kind},
    sky::SkyTable,
    towers::FeedEvent,
};

/// The bus kind a relation's kind is drawn as.
pub(super) fn kind(kind: RelationKind) -> Kind {
    match kind {
        RelationKind::Unix => Kind::Unix,
        RelationKind::Pipe => Kind::Pipe,
        RelationKind::Inet => Kind::Inet,
        RelationKind::Shared => Kind::Shared,
    }
}

/// A relation as routing sees it: its ends in the collector's order, so a pipe's writer is
/// `a` (ADR-302), its kind, and whether it was inferred.
fn bus(relation: &Relation) -> routes::Relation {
    routes::Relation {
        a: relation.a,
        b: relation.b,
        kind: kind(relation.kind),
        candidate: relation.candidate,
    }
}

impl Mirror {
    /// Takes a snapshot's relations and ends in place of the mirrored ones.
    pub(super) fn take_relations(
        &mut self,
        relations: Vec<Relation>,
        ends: Vec<(ProcessId, Ends)>,
    ) {
        self.relations = relations.into_iter().map(|r| (r.key(), r)).collect();
        self.ends = ends.into_iter().filter(|(_, e)| !e.is_empty()).collect();
        self.ends_stale = true;
    }

    /// Takes a snapshot's endpoint table and bridges in place of the mirrored ones.
    pub(super) fn take_sky(&mut self, endpoints: Vec<Endpoint>, bridges: Vec<Bridge>) {
        let endpoints = endpoints.into_iter().take(MAX_ENDPOINTS).collect();
        self.sky = SkyTable::new(endpoints, bridges);
        self.sky_stale = true;
    }

    /// Applies a delta's endpoints entered and ended and bridges changed and gone.
    pub(super) fn apply_sky(
        &mut self,
        endpoints: Vec<Endpoint>,
        ended: &[u32],
        bridges: Vec<Bridge>,
        bridges_ended: &[u32],
    ) {
        let sky = &mut self.sky;
        self.sky_stale |= !endpoints.is_empty()
            || !ended.is_empty()
            || !bridges.is_empty()
            || !bridges_ended.is_empty();
        // Entered before ended: an id in both was entered and ended within the tick. The
        // table holds at most what the collector's may, so a stream that broke that promise
        // cannot grow it without bound.
        for e in endpoints {
            if sky.endpoints.len() < MAX_ENDPOINTS || sky.endpoints.contains_key(&e.id) {
                sky.endpoints.insert(e.id, e.key);
            }
        }
        for id in ended {
            sky.endpoints.remove(id);
        }
        sky.bridges.retain(|b| {
            !bridges_ended.contains(&b.index) && !bridges.iter().any(|n| n.index == b.index)
        });
        sky.bridges.extend(bridges);
        sky.bridges.sort_unstable_by_key(|b| b.index);
    }

    /// The endpoint table and bridges, when they changed since they were last sent; sent
    /// before the ends that name them.
    pub(super) fn sky_changed(&mut self) -> Option<FeedEvent> {
        std::mem::take(&mut self.sky_stale).then(|| FeedEvent::Sky(self.sky.clone()))
    }

    /// The buses and the ends, each when it differs from what was last sent on this
    /// connection, and both the first time. A relation whose end the mirror no longer holds
    /// is left out: the collector ends it in the same delta, so this only guards a stream
    /// that broke that promise.
    pub(super) fn relations_changed(&mut self) -> [Option<FeedEvent>; 2] {
        let buses: Vec<routes::Relation> = self
            .relations
            .values()
            .filter(|r| self.processes.contains_key(&r.a) && self.processes.contains_key(&r.b))
            .map(bus)
            .collect();
        let buses = (self.buses.as_ref() != Some(&buses)).then(|| {
            self.buses = Some(buses.clone());
            FeedEvent::Relations(buses)
        });
        let ends = std::mem::take(&mut self.ends_stale).then(|| {
            let mut ends: Vec<(ProcessId, Ends)> = self
                .ends
                .iter()
                .filter(|(id, _)| self.processes.contains_key(id))
                .map(|(id, e)| (*id, e.clone()))
                .collect();
            ends.sort_unstable_by_key(|(id, _)| *id);
            FeedEvent::Ends(ends)
        });
        [buses, ends]
    }
}

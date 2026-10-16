//! The relations and ends as last sent to viewers (ADR-200 decision 8): what a snapshot
//! carries, and the base each delta's relation changes are taken from.

use std::collections::{HashMap, HashSet};

use procscape_protocol::{Delta, Ends, FdState, ProcessId, Relation, RelationKey};

use crate::relations::{self, Caps};

/// The relations and ends as last sent (ADR-200 decision 8). A scan replaces them; between
/// scans they change only by removal, so every relation always joins two processes the
/// viewer holds.
#[derive(Debug, Default)]
pub struct Table {
    relations: HashMap<RelationKey, Relation>,
    /// Only ends with something to say; any other process's are the default.
    ends: HashMap<ProcessId, Ends>,
    /// The processes the last complete scan counted.
    complete: HashSet<ProcessId>,
}

impl Table {
    /// Ends every relation of a process that is `gone` (exited) or `withheld` (under
    /// `--conceal`, no longer the user's own), in this tick's delta. A gone process's ends
    /// go with it unsent; a withheld one's are cleared.
    pub fn remove(
        &mut self,
        gone: impl Fn(ProcessId) -> bool,
        withheld: impl Fn(ProcessId) -> bool,
        delta: &mut Delta,
    ) {
        let off = |p| gone(p) || withheld(p);
        self.relations.retain(|key, _| {
            let ended = off(key.a) || off(key.b);
            if ended {
                delta.relations_ended.push(*key);
            }
            !ended
        });
        self.complete.retain(|&id| !gone(id));
        self.ends.retain(|&id, _| {
            if gone(id) {
                return false;
            }
            let cleared = withheld(id);
            if cleared {
                delta.ends.push((id, Ends::default()));
            }
            !cleared
        });
    }

    /// A process whose descriptors are not yet read: started since the last scan, or its
    /// ends owed by a scan that could not produce them. Its ends say so and keep what they
    /// count, as the relations they count stand; sent only when that changes them.
    pub fn started(&mut self, id: ProcessId, delta: &mut Delta) {
        let ends = self.unread_ends(id);
        self.put_ends(id, ends, delta);
    }

    /// `id`'s ends as they stand, saying its descriptors are not yet read.
    fn unread_ends(&self, id: ProcessId) -> Ends {
        Ends {
            fds: FdState::NotYetRead,
            ..self.ends_of(id)
        }
    }

    /// Sets `id`'s ends to `new`, sending them when they differ from those last sent.
    fn put_ends(&mut self, id: ProcessId, new: Ends, delta: &mut Delta) {
        let old = self.ends.get(&id);
        if old.map_or(!new.is_empty(), |old| *old != new) {
            delta.ends.push((id, new.clone()));
        }
        if new.is_empty() {
            self.ends.remove(&id);
        } else {
            self.ends.insert(id, new);
        }
    }

    /// Replaces the table with a complete scan's findings, every live process's ends among
    /// them, sending what changed: relations new or changed, the keys of those that ended,
    /// and each process's ends that differ.
    pub fn replace(
        &mut self,
        relations: HashMap<RelationKey, Relation>,
        ends: impl IntoIterator<Item = (ProcessId, Ends)>,
        delta: &mut Delta,
    ) {
        let ends: Vec<(ProcessId, Ends)> = ends.into_iter().collect();
        self.complete = ends.iter().map(|(id, _)| *id).collect();
        self.apply(relations, ends, delta);
    }

    /// Puts `relations` in place of the table's and `ends` over those processes' ends,
    /// sending what changed.
    fn apply(
        &mut self,
        relations: HashMap<RelationKey, Relation>,
        ends: impl IntoIterator<Item = (ProcessId, Ends)>,
        delta: &mut Delta,
    ) {
        for (key, r) in &relations {
            if self.relations.get(key) != Some(r) {
                delta.relations.push(*r);
            }
        }
        let ended = self.relations.keys().filter(|k| !relations.contains_key(k));
        delta.relations_ended.extend(ended);
        self.relations = relations;
        for (id, new) in ends {
            self.put_ends(id, new, delta);
        }
    }

    /// Replaces the user's own part of the table with a pass over own processes alone,
    /// after a full pass ran out of operations. Relations between two own processes are
    /// replaced by `fresh`, which holds only such relations; every other relation, those
    /// with another user's end included, stays as the last complete scan left it, so the
    /// two sets share no key. The merged set is held to `caps` again, by the same ranking,
    /// so the table stays within what a snapshot may carry; each relation left out is
    /// counted at both its ends. Own processes' ends (`own_ends`) are sent fresh except,
    /// for a process the last complete scan counted, their unpaired counts: those depend
    /// on other users' holdings, which the own-only pass cannot see, so they stay as that
    /// scan counted them and are marked stale. A process that scan did not count takes the
    /// own-only pass's counts. Other users' ends stay as they were, except that those of
    /// `unread`, whose ends the scan owed and cannot produce, say their descriptors are not
    /// yet read; each process's ends, counts and descriptor state together, travel once.
    pub fn replace_own(
        &mut self,
        fresh: HashMap<RelationKey, Relation>,
        own_ends: impl IntoIterator<Item = (ProcessId, Ends)>,
        unread: &[ProcessId],
        own: impl Fn(ProcessId) -> bool,
        caps: Caps,
        delta: &mut Delta,
    ) {
        let mut relations = fresh;
        for (key, r) in &self.relations {
            if !(own(key.a) && own(key.b)) {
                relations.insert(*key, *r);
            }
        }
        let sent = &self.relations;
        let limited =
            relations::limit_relations(&mut relations, caps, &own, |k| sent.contains_key(k));
        let mut ends: HashMap<ProcessId, Ends> = own_ends
            .into_iter()
            .map(|(id, mut ends)| {
                if self.complete.contains(&id) {
                    ends.unpaired = self.ends_of(id).unpaired;
                    ends.unpaired_stale = true;
                }
                (id, ends)
            })
            .collect();
        for &id in unread {
            ends.insert(id, self.unread_ends(id));
        }
        for (id, n) in limited.left {
            let ends = ends.entry(id).or_insert_with(|| self.ends_of(id));
            ends.relations_left = ends.relations_left.saturating_add(n);
        }
        self.apply(relations, ends, delta);
    }

    /// The keys of every relation as last sent.
    pub fn keys(&self) -> HashSet<RelationKey> {
        self.relations.keys().copied().collect()
    }

    /// Every relation, sorted by key.
    pub fn relations(&self) -> Vec<Relation> {
        let mut out: Vec<Relation> = self.relations.values().copied().collect();
        out.sort_unstable_by_key(Relation::key);
        out
    }

    /// Every process's ends that say something, sorted by identity.
    pub fn ends(&self) -> Vec<(ProcessId, Ends)> {
        let mut out: Vec<(ProcessId, Ends)> =
            self.ends.iter().map(|(id, e)| (*id, e.clone())).collect();
        out.sort_unstable_by_key(|(id, _)| *id);
        out
    }

    /// Every process's ends that say something, unsorted.
    pub fn each_ends(&self) -> impl Iterator<Item = &Ends> {
        self.ends.values()
    }

    /// The ends sent for `id`.
    pub fn ends_of(&self, id: ProcessId) -> Ends {
        self.ends.get(&id).cloned().unwrap_or_default()
    }
}

/// Sorts what a tick's steps added to `delta` of relations, ends and endpoints, as they
/// travel. Each process's ends travel at most once per delta.
pub fn seal(delta: &mut Delta) {
    delta.relations.sort_unstable_by_key(Relation::key);
    delta.relations_ended.sort_unstable();
    delta.endpoints.sort_unstable_by_key(|e| e.id);
    delta.endpoints_ended.sort_unstable();
    // An id entered and ended in one tick was never named by an end the viewer holds: it
    // travels in neither list. The table never does this; this holds the line if it did.
    let entered: std::collections::HashSet<u32> = delta.endpoints.iter().map(|e| e.id).collect();
    let both: std::collections::HashSet<u32> = delta
        .endpoints_ended
        .iter()
        .copied()
        .filter(|id| entered.contains(id))
        .collect();
    debug_assert!(
        both.is_empty(),
        "endpoints entered and ended in one delta: {both:?}"
    );
    if !both.is_empty() {
        delta.endpoints.retain(|e| !both.contains(&e.id));
        delta.endpoints_ended.retain(|id| !both.contains(id));
    }
    delta.ends.sort_unstable_by_key(|(id, _)| *id);
    debug_assert!(
        delta.ends.windows(2).all(|w| w[0].0 != w[1].0),
        "a process's ends travel twice in one delta"
    );
}

#[cfg(test)]
mod tests {
    use procscape_protocol::RelationKind;

    use super::*;

    fn id(n: u32) -> ProcessId {
        ProcessId {
            pid: n,
            start_ticks: u64::from(n),
        }
    }

    fn relation(a: u32, b: u32, kind: RelationKind, count: u32) -> Relation {
        Relation {
            a: id(a),
            b: id(b),
            kind,
            count,
            candidate: false,
        }
    }

    fn table(relations: &[Relation], ends: &[(u32, Ends)]) -> Table {
        let mut table = Table::default();
        table.replace(
            relations.iter().map(|r| (r.key(), *r)).collect(),
            ends.iter().map(|(n, e)| (id(*n), e.clone())),
            &mut Delta::empty(0, 0),
        );
        table
    }

    fn listening(n: u32) -> Ends {
        Ends {
            listening: procscape_protocol::Listening { unix: n, inet: 0 },
            ..Ends::default()
        }
    }

    #[test]
    fn should_end_an_exited_processs_relations_in_the_tick_it_exits() {
        let unix = relation(1, 2, RelationKind::Unix, 1);
        let pipe = relation(3, 1, RelationKind::Pipe, 1);
        let kept = relation(3, 4, RelationKind::Pipe, 1);
        let mut table = table(&[unix, pipe, kept], &[(1, listening(1)), (3, listening(2))]);
        let mut delta = Delta::empty(0, 0);
        table.remove(|p| p == id(1), |_| false, &mut delta);
        seal(&mut delta);
        assert_eq!(delta.relations_ended, {
            let mut keys = vec![unix.key(), pipe.key()];
            keys.sort_unstable();
            keys
        });
        assert!(delta.ends.is_empty(), "an exited process's ends go unsent");
        assert_eq!(table.relations(), [kept]);
        assert_eq!(table.ends(), [(id(3), listening(2))]);
    }

    #[test]
    fn should_hold_a_fallback_merge_to_the_caps_own_relations_first() {
        // The last complete scan left 6 relations among other users' processes 10..13;
        // the own-only pass brings 5 between own processes 1..6. Merged under a total cap
        // of 8 and 3 per process and kind, the user's come first.
        let foreign: Vec<Relation> = (10..16)
            .map(|n| relation(n, n + 100, RelationKind::Unix, 2))
            .collect();
        let mut table = table(&foreign, &[]);
        let fresh: HashMap<RelationKey, Relation> = (1..6)
            .map(|n| relation(n, n + 1, RelationKind::Unix, 1))
            .map(|r| (r.key(), r))
            .collect();
        let own = |p: ProcessId| p.pid < 10;
        let caps = Caps {
            relations: 8,
            per_kind: 3,
            ..Caps::default()
        };
        let mut delta = Delta::empty(0, 0);
        table.replace_own(fresh, Vec::new(), &[], own, caps, &mut delta);
        let relations = table.relations();
        assert_eq!(relations.len(), 8, "the total cap holds after the merge");
        assert_eq!(
            relations.iter().filter(|r| own(r.a) && own(r.b)).count(),
            5,
            "every own relation is kept"
        );
        let left: u32 = table.ends().iter().map(|(_, e)| e.relations_left).sum();
        assert_eq!(
            left,
            2 * 3,
            "three foreign relations left out, at both ends"
        );
    }

    #[test]
    fn should_withhold_a_process_that_stops_being_the_users_own_at_once() {
        let unix = relation(1, 2, RelationKind::Unix, 1);
        let mut table = table(&[unix], &[(2, listening(1))]);
        let mut delta = Delta::empty(0, 0);
        table.remove(|_| false, |p| p == id(2), &mut delta);
        assert_eq!(delta.relations_ended, [unix.key()]);
        assert_eq!(
            delta.ends,
            [(id(2), Ends::default())],
            "its ends are cleared"
        );
        assert!(table.relations().is_empty() && table.ends().is_empty());
    }

    #[test]
    fn should_send_only_what_a_scan_changed() {
        let same = relation(1, 2, RelationKind::Unix, 1);
        let growing = relation(1, 3, RelationKind::Unix, 1);
        let ending = relation(2, 3, RelationKind::Shared, 1);
        let mut table = table(
            &[same, growing, ending],
            &[(1, listening(1)), (2, listening(1))],
        );
        let grown = Relation {
            count: 2,
            ..growing
        };
        let fresh = relation(4, 1, RelationKind::Pipe, 1);
        let relations = [same, grown, fresh].map(|r| (r.key(), r)).into();
        let mut delta = Delta::empty(0, 0);
        table.replace(
            relations,
            [
                (id(1), listening(1)),
                (id(2), Ends::default()),
                (id(3), Ends::not_yet_read()),
            ],
            &mut delta,
        );
        seal(&mut delta);
        let mut changed = vec![grown, fresh];
        changed.sort_unstable_by_key(Relation::key);
        assert_eq!(delta.relations, changed);
        assert_eq!(delta.relations_ended, [ending.key()]);
        assert_eq!(
            delta.ends,
            [(id(2), Ends::default()), (id(3), Ends::not_yet_read())]
        );
        assert_eq!(table.ends().len(), 2, "an empty one is dropped");
    }

    #[test]
    fn should_say_a_started_process_is_not_yet_read() {
        let mut table = Table::default();
        let mut delta = Delta::empty(0, 0);
        table.started(id(7), &mut delta);
        assert_eq!(delta.ends, [(id(7), Ends::not_yet_read())]);
        assert_eq!(
            table.ends_of(id(7)).fds,
            procscape_protocol::FdState::NotYetRead
        );
    }
}

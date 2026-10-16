//! The endpoint table as last sent (ADR-202 decision 2): one id per far end, shared by every
//! process connected to it, kept while any process's ends name it.
//!
//! A complete scan (or the own-only pass after a cut one) gives each process its connections
//! by endpoint key. The table keeps the ids of keys still in use and of those that ends left
//! standing still name, drops the rest, and enters new keys while it has room, the user's own
//! processes' first (ADR-201). Each process then carries its endpoints as ids with counts,
//! the busiest first, at most [`MAX_ENDPOINTS_PER_PROCESS`], and counts the rest, those past
//! that cap and those the full table could not enter, as left. Between scans an endpoint
//! leaves in the tick that the last ends naming it go, as a process exits or, under
//! `--conceal`, stops being the user's own; so every id an [`Ends`] names is in the table
//! once a delta is applied.

use std::collections::{BTreeMap, HashMap, HashSet};

use procscape_protocol::{
    Delta, Endpoint, EndpointCount, EndpointKey, Ends, ProcessId,
    sky::{MAX_ENDPOINTS, MAX_ENDPOINTS_PER_PROCESS},
};

/// One process's connections by endpoint key, and whether it is wholly the user's own.
pub type Counted<'a> = (ProcessId, bool, &'a HashMap<EndpointKey, u32>);

/// The endpoint table.
#[derive(Debug)]
pub struct EndpointTable {
    by_key: HashMap<EndpointKey, u32>,
    by_id: BTreeMap<u32, EndpointKey>,
    /// The next id to try.
    next: u32,
    /// Most entries.
    cap: usize,
}

impl Default for EndpointTable {
    fn default() -> Self {
        Self::with_cap(MAX_ENDPOINTS)
    }
}

impl EndpointTable {
    /// An empty table of at most `cap` entries.
    #[must_use]
    pub fn with_cap(cap: usize) -> Self {
        Self {
            by_key: HashMap::new(),
            by_id: BTreeMap::new(),
            next: 0,
            cap,
        }
    }

    /// Every entry, sorted by id.
    pub fn endpoints(&self) -> Vec<Endpoint> {
        self.by_id
            .iter()
            .map(|(&id, &key)| Endpoint { id, key })
            .collect()
    }

    /// Entries held.
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    /// The key of entry `id`.
    pub fn key(&self, id: u32) -> Option<EndpointKey> {
        self.by_id.get(&id).copied()
    }

    /// Drops entry `id`, sending its ending.
    fn drop_id(&mut self, id: u32, delta: &mut Delta) {
        if let Some(key) = self.by_id.remove(&id) {
            self.by_key.remove(&key);
            delta.endpoints_ended.push(id);
        }
    }

    /// Drops every entry `keep` refuses, sending each ending.
    fn retain(&mut self, keep: impl Fn(u32, &EndpointKey) -> bool, delta: &mut Delta) {
        let gone: Vec<u32> = self
            .by_id
            .iter()
            .filter(|(id, key)| !keep(**id, key))
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            self.drop_id(id, delta);
        }
    }

    /// Enters `key` under a fresh id, sending it, when there is room.
    fn enter(&mut self, key: EndpointKey, delta: &mut Delta) -> Option<u32> {
        if self.by_id.len() >= self.cap {
            return None;
        }
        // Ids are kept while in use and never reused at once: the next free one past the
        // last given, wrapping, of which a table this small always has one.
        while self.by_id.contains_key(&self.next) {
            self.next = self.next.wrapping_add(1);
        }
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        self.by_id.insert(id, key);
        self.by_key.insert(key, id);
        delta.endpoints.push(Endpoint { id, key });
        Some(id)
    }

    /// Takes a pass's connections by endpoint key for the processes in `counted`, keeping
    /// besides the ids that ends left `standing` still name. Returns each of those
    /// processes' endpoints, sorted by count and then id and at most
    /// [`MAX_ENDPOINTS_PER_PROCESS`], with how many distinct endpoints were left out.
    pub fn assign(
        &mut self,
        counted: &[Counted<'_>],
        standing: &HashSet<u32>,
        delta: &mut Delta,
    ) -> HashMap<ProcessId, (Vec<EndpointCount>, u32)> {
        // Every key in use, with whether an own process uses it and its connections in all.
        let mut used: HashMap<EndpointKey, (bool, u64)> = HashMap::new();
        for &(_, own, keys) in counted {
            for (key, &n) in keys {
                let entry = used.entry(*key).or_default();
                entry.0 |= own;
                entry.1 += u64::from(n);
            }
        }
        self.retain(
            |id, key| used.contains_key(key) || standing.contains(&id),
            delta,
        );
        let mut fresh: Vec<(EndpointKey, bool, u64)> = used
            .iter()
            .filter(|(key, _)| !self.by_key.contains_key(key))
            .map(|(key, &(own, n))| (*key, own, n))
            .collect();
        fresh.sort_unstable_by_key(|&(key, own, n)| (!own, std::cmp::Reverse(n), key));
        for (key, ..) in fresh {
            if self.enter(key, delta).is_none() {
                break;
            }
        }
        counted
            .iter()
            .map(|&(id, _, keys)| {
                let mut list: Vec<EndpointCount> = keys
                    .iter()
                    .filter_map(|(key, &count)| {
                        Some(EndpointCount {
                            id: *self.by_key.get(key)?,
                            count,
                        })
                    })
                    .collect();
                let unentered = keys.len() - list.len();
                list.sort_unstable_by_key(|e| (std::cmp::Reverse(e.count), e.id));
                let past = list.len().saturating_sub(MAX_ENDPOINTS_PER_PROCESS);
                list.truncate(MAX_ENDPOINTS_PER_PROCESS);
                let left = u32::try_from(unentered + past).unwrap_or(u32::MAX);
                (id, (list, left))
            })
            .collect()
    }

    /// Drops every entry no ends in `ends` name, sending each ending: between scans, after
    /// the ends of exited and withheld processes went.
    pub fn prune<'a>(&mut self, ends: impl IntoIterator<Item = &'a Ends>, delta: &mut Delta) {
        let named = named(ends);
        self.retain(|id, _| named.contains(&id), delta);
    }
}

/// Every endpoint id `ends` name.
pub fn named<'a>(ends: impl IntoIterator<Item = &'a Ends>) -> HashSet<u32> {
    ends.into_iter()
        .flat_map(|e| e.endpoints.iter().map(|c| c.id))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};

    use procscape_protocol::{Role, Transport};

    use super::*;

    fn id(n: u32) -> ProcessId {
        ProcessId {
            pid: n,
            start_ticks: u64::from(n),
        }
    }

    fn key(last: u8, port: u16) -> EndpointKey {
        EndpointKey {
            role: Role::Service,
            transport: Transport::Tcp,
            addr: IpAddr::V4(Ipv4Addr::new(203, 0, 113, last)),
            port,
        }
    }

    fn counts(pairs: &[(EndpointKey, u32)]) -> HashMap<EndpointKey, u32> {
        pairs.iter().copied().collect()
    }

    fn ids(table: &EndpointTable) -> Vec<u32> {
        table.endpoints().iter().map(|e| e.id).collect()
    }

    #[test]
    fn should_share_one_id_among_processes_and_keep_it_across_scans() {
        let mut table = EndpointTable::default();
        let a = counts(&[(key(7, 443), 2)]);
        let b = counts(&[(key(7, 443), 1), (key(8, 80), 1)]);
        let mut delta = Delta::empty(0, 0);
        let got = table.assign(
            &[(id(1), true, &a), (id(2), true, &b)],
            &HashSet::new(),
            &mut delta,
        );
        let shared = got[&id(1)].0[0].id;
        assert!(got[&id(2)].0.iter().any(|e| e.id == shared), "{got:?}");
        assert_eq!(delta.endpoints.len(), 2);
        assert_eq!(table.key(shared), Some(key(7, 443)));

        // The next scan keeps the id and sends nothing new for it.
        let mut delta = Delta::empty(1, 0);
        let got = table.assign(&[(id(2), true, &b)], &HashSet::new(), &mut delta);
        assert!(delta.endpoints.is_empty() && delta.endpoints_ended.is_empty());
        assert!(got[&id(2)].0.iter().any(|e| e.id == shared));
    }

    #[test]
    fn should_drop_an_endpoint_no_connection_uses_and_never_reuse_its_id_at_once() {
        let mut table = EndpointTable::default();
        let a = counts(&[(key(7, 443), 1)]);
        table.assign(
            &[(id(1), true, &a)],
            &HashSet::new(),
            &mut Delta::empty(0, 0),
        );
        let old = ids(&table);
        let b = counts(&[(key(9, 443), 1)]);
        let mut delta = Delta::empty(1, 0);
        table.assign(&[(id(1), true, &b)], &HashSet::new(), &mut delta);
        assert_eq!(delta.endpoints_ended, old);
        assert_eq!(delta.endpoints.len(), 1);
        assert_ne!(delta.endpoints[0].id, old[0], "a new key takes a new id");
        assert_eq!(table.len(), 1);
    }

    #[test]
    fn should_keep_what_standing_ends_name() {
        let mut table = EndpointTable::default();
        let theirs = counts(&[(key(7, 443), 1)]);
        let got = table.assign(
            &[(id(9), false, &theirs)],
            &HashSet::new(),
            &mut Delta::empty(0, 0),
        );
        let standing: HashSet<u32> = got[&id(9)].0.iter().map(|e| e.id).collect();
        // An own-only pass that does not see process 9 keeps its endpoint.
        let mine = counts(&[(key(8, 22), 1)]);
        let mut delta = Delta::empty(1, 0);
        table.assign(&[(id(1), true, &mine)], &standing, &mut delta);
        assert!(delta.endpoints_ended.is_empty());
        assert_eq!(table.len(), 2);
    }

    #[test]
    fn should_enter_the_users_own_endpoints_first_when_the_table_is_full() {
        let mut table = EndpointTable::with_cap(3);
        let theirs = counts(&[(key(1, 1), 50), (key(2, 1), 40), (key(3, 1), 30)]);
        let mine = counts(&[(key(4, 1), 1), (key(5, 1), 1)]);
        let mut delta = Delta::empty(0, 0);
        let got = table.assign(
            &[(id(9), false, &theirs), (id(1), true, &mine)],
            &HashSet::new(),
            &mut delta,
        );
        assert_eq!(table.len(), 3);
        assert_eq!(got[&id(1)].0.len(), 2, "both own endpoints entered");
        assert_eq!(got[&id(1)].1, 0);
        let theirs_got = &got[&id(9)];
        assert_eq!(
            theirs_got.0.len(),
            1,
            "the busiest of theirs fills the last place"
        );
        assert_eq!(table.key(theirs_got.0[0].id), Some(key(1, 1)));
        assert_eq!(theirs_got.1, 2, "the two not entered are counted left");
    }

    #[test]
    fn should_cap_a_process_at_64_endpoints_the_busiest_first() {
        let mut table = EndpointTable::default();
        let many: HashMap<EndpointKey, u32> = (0..100u16)
            .map(|n| (key(1, 1000 + n), u32::from(n) + 1))
            .collect();
        let got = table.assign(
            &[(id(1), true, &many)],
            &HashSet::new(),
            &mut Delta::empty(0, 0),
        );
        let (list, left) = &got[&id(1)];
        assert_eq!(list.len(), MAX_ENDPOINTS_PER_PROCESS);
        assert_eq!(*left, 100 - 64);
        assert_eq!(list[0].count, 100, "the busiest first");
        assert!(list.windows(2).all(|w| w[0].count >= w[1].count));
        assert_eq!(
            table.len(),
            100,
            "the table holds every one; the process carries 64"
        );
    }

    #[test]
    fn should_hold_at_most_its_cap() {
        let mut table = EndpointTable::default();
        let many: HashMap<EndpointKey, u32> = (0..5000u16).map(|n| (key(2, n), 1)).collect();
        let got = table.assign(
            &[(id(1), true, &many)],
            &HashSet::new(),
            &mut Delta::empty(0, 0),
        );
        assert_eq!(table.len(), MAX_ENDPOINTS);
        assert_eq!(got[&id(1)].1, 5000 - 64, "past the 64 and not entered");
    }

    #[test]
    fn should_prune_what_no_ends_name() {
        let mut table = EndpointTable::default();
        let a = counts(&[(key(7, 443), 1), (key(8, 443), 1)]);
        let got = table.assign(
            &[(id(1), true, &a)],
            &HashSet::new(),
            &mut Delta::empty(0, 0),
        );
        let ends = Ends {
            endpoints: got[&id(1)].0[..1].to_vec(),
            ..Ends::default()
        };
        let mut delta = Delta::empty(1, 0);
        table.prune([&ends], &mut delta);
        assert_eq!(delta.endpoints_ended.len(), 1);
        assert_eq!(ids(&table), [ends.endpoints[0].id]);
        table.prune([], &mut delta);
        assert_eq!(table.len(), 0);
    }
}

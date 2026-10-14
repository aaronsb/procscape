//! Positions kept stable between full layouts (SPEC §5, stable placement).
//!
//! A full layout runs on the first snapshot, after a resync, and on Rearrange. Between those
//! nobody moves: an exited process frees its spot, and a newcomer takes the first free slot of
//! its own leaf group (holes first, then past the group's far edge), on that group's floor and
//! at its pitch. Only when it has no group, or its group is boxed in, does it take the nearest
//! free spot behind its parent; it then counts as outside its block until the next Rearrange.

use std::collections::{HashMap, HashSet};

use procscape_protocol::ProcessId;

use crate::{CELL, Key, Lattice, Node, Point, STAGGER, Spot, Tree};

/// How many slots past a group's edge a newcomer tries before giving up on the group.
const EXTEND_TRIES: u32 = 64;
/// Largest ring searched around a parent.
const MAX_RING: i32 = 200;

/// Occupancy hash cell: one tower cell.
fn bucket(at: Point, floor: u32) -> (u32, i32, i32) {
    #[allow(clippy::cast_possible_truncation)]
    (
        floor,
        (at.x / CELL.x).floor() as i32,
        (at.y / CELL.y).floor() as i32,
    )
}

/// One floor of a stacked block above the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UpperFloor {
    /// Floor index, at least 1.
    pub floor: u32,
    /// Smallest tower centre on it.
    pub lo: Point,
    /// Largest tower centre on it.
    pub hi: Point,
}

/// Every tower's spot and the leaf groups newcomers join.
#[derive(Default)]
pub struct Placement {
    spots: HashMap<ProcessId, Spot>,
    lattices: Vec<Lattice>,
    groups: HashMap<Key, Vec<usize>>,
    /// Lattice and slot of each member.
    slots: HashMap<ProcessId, (usize, u32)>,
    /// Occupied slots per lattice.
    taken: Vec<HashSet<u32>>,
    occupancy: HashMap<(u32, i32, i32), Vec<ProcessId>>,
    outside: HashSet<ProcessId>,
}

impl Placement {
    /// Lays out every process from scratch.
    #[must_use]
    pub fn full(nodes: &[Node]) -> Self {
        let forest = Tree::new(nodes).forest();
        let mut placement = Self::default();
        for lattice in forest.lattices {
            let index = placement.lattices.len();
            let mut taken = HashSet::new();
            for (slot, &id) in (0..).zip(&lattice.members) {
                placement.slots.insert(id, (index, slot));
                taken.insert(slot);
            }
            placement.taken.push(taken);
            placement
                .groups
                .entry(lattice.key.clone())
                .or_default()
                .push(index);
            placement.lattices.push(lattice);
        }
        for p in &forest.placed {
            // A slot-grid member stands exactly at its slot centre, the same point a later
            // newcomer given that slot is placed at; the packer's own sum can differ from it
            // by float rounding.
            let spot = placement.slots.get(&p.id).map_or(
                Spot {
                    at: p.at,
                    floor: p.floor,
                },
                |&(l, i)| {
                    let lattice = &placement.lattices[l];
                    debug_assert_eq!(
                        p.floor, lattice.floor,
                        "a member stands on its grid's floor"
                    );
                    Spot {
                        at: lattice.slot(i),
                        floor: lattice.floor,
                    }
                },
            );
            placement.occupy(p.id, spot);
        }
        placement
    }

    /// Where a process stands.
    #[must_use]
    pub fn spot(&self, id: ProcessId) -> Option<Spot> {
        self.spots.get(&id).copied()
    }

    /// Every placed process and its spot.
    pub fn spots(&self) -> impl Iterator<Item = (ProcessId, Spot)> + '_ {
        self.spots.iter().map(|(&id, &s)| (id, s))
    }

    /// Processes placed outside their own block since the last full layout.
    #[must_use]
    pub fn outside(&self) -> usize {
        self.outside.len()
    }

    /// Smallest and largest tower centre on the floor plan.
    #[must_use]
    pub fn bounds(&self) -> (Point, Point) {
        let mut lo = Point {
            x: f32::INFINITY,
            y: f32::INFINITY,
        };
        let mut hi = Point {
            x: f32::NEG_INFINITY,
            y: f32::NEG_INFINITY,
        };
        for s in self.spots.values() {
            lo.x = lo.x.min(s.at.x);
            lo.y = lo.y.min(s.at.y);
            hi.x = hi.x.max(s.at.x);
            hi.y = hi.y.max(s.at.y);
        }
        if self.spots.is_empty() {
            (Point::default(), Point::default())
        } else {
            (lo, hi)
        }
    }

    /// Each floor of a stacked block above the ground, as the extent of the slots taken on
    /// it, in block order. Towers placed outside their block are not part of any.
    #[must_use]
    pub fn upper_floors(&self) -> Vec<UpperFloor> {
        self.lattices
            .iter()
            .zip(&self.taken)
            .filter(|(lattice, taken)| lattice.floor > 0 && !taken.is_empty())
            .map(|(lattice, taken)| {
                let mut points = taken.iter().map(|&i| lattice.slot(i));
                let first = points.next().unwrap_or_default();
                let (lo, hi) = points.fold((first, first), |(lo, hi), p| {
                    (
                        Point {
                            x: lo.x.min(p.x),
                            y: lo.y.min(p.y),
                        },
                        Point {
                            x: hi.x.max(p.x),
                            y: hi.y.max(p.y),
                        },
                    )
                });
                UpperFloor {
                    floor: lattice.floor,
                    lo,
                    hi,
                }
            })
            .collect()
    }

    fn occupy(&mut self, id: ProcessId, spot: Spot) {
        self.spots.insert(id, spot);
        self.occupancy
            .entry(bucket(spot.at, spot.floor))
            .or_default()
            .push(id);
    }

    /// Whether a tower centred at `at` on `floor` would overlap another tower's cell.
    fn is_free(&self, at: Point, floor: u32) -> bool {
        let (f, bx, by) = bucket(at, floor);
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(ids) = self.occupancy.get(&(f, bx + dx, by + dy)) else {
                    continue;
                };
                for id in ids {
                    let other = self.spots[id].at;
                    if (other.x - at.x).abs() < CELL.x - 1e-3
                        && (other.y - at.y).abs() < CELL.y - 1e-3
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Removes a process and frees its spot and slot.
    pub fn remove(&mut self, id: ProcessId) {
        if let Some(spot) = self.spots.remove(&id)
            && let Some(ids) = self.occupancy.get_mut(&bucket(spot.at, spot.floor))
        {
            ids.retain(|&i| i != id);
        }
        if let Some((lattice, slot)) = self.slots.remove(&id) {
            self.taken[lattice].remove(&slot);
        }
        self.outside.remove(&id);
    }

    /// The groups a newcomer may join, most specific first; each is its floors' lattices.
    fn candidate_groups(&self, node: &Node) -> Vec<&[usize]> {
        let family = Some(node.family.clone());
        let category = Some(node.category);
        [
            (category, family.clone()),
            (category, None),
            (None, family),
            (None, None),
        ]
        .into_iter()
        .filter_map(|(category, family)| {
            self.groups
                .get(&Key {
                    parent: node.parent,
                    category,
                    family,
                })
                .map(Vec::as_slice)
        })
        .collect()
    }

    /// A free slot in one group: holes first, then past the edge of each floor, emptiest
    /// floor first. Slots past the edge that were freed are reused before new ones.
    fn slot_in(&self, group: &[usize]) -> Option<(usize, u32, Spot)> {
        let spot_of = |l: usize, i: u32| Spot {
            at: self.lattices[l].slot(i),
            floor: self.lattices[l].floor,
        };
        let free = |l: usize, i: u32| {
            let s = spot_of(l, i);
            (!self.taken[l].contains(&i) && self.is_free(s.at, s.floor)).then_some((l, i, s))
        };
        for &l in group {
            if let Some(found) = (0..self.lattices[l].laid_out).find_map(|i| free(l, i)) {
                return Some(found);
            }
        }
        let mut floors = group.to_vec();
        floors.sort_by_key(|&l| self.taken[l].len());
        floors.into_iter().find_map(|l| {
            let from = self.lattices[l].laid_out;
            let to = from + u32::try_from(self.taken[l].len()).unwrap_or(u32::MAX) + EXTEND_TRIES;
            (from..to).find_map(|i| free(l, i))
        })
    }

    /// The nearest free spot behind `anchor`, searching rings outward.
    fn near(&self, anchor: Point, floor: u32) -> Spot {
        for ring in 0..=MAX_RING {
            for dy in 0..=ring {
                for dx in -ring..=ring {
                    if dx.abs() != ring && dy != ring {
                        continue;
                    }
                    #[allow(clippy::cast_precision_loss)]
                    let at = Point {
                        x: anchor.x + dx as f32 * CELL.x + dy as f32 * STAGGER,
                        y: anchor.y + dy as f32 * CELL.y,
                    };
                    if self.is_free(at, floor) {
                        return Spot { at, floor };
                    }
                }
            }
        }
        // Every ring full: step past the far edge until a cell is free.
        let (_, hi) = self.bounds();
        let mut at = Point {
            x: hi.x + CELL.x,
            y: anchor.y,
        };
        while !self.is_free(at, floor) {
            at.x += CELL.x;
        }
        Spot { at, floor }
    }

    /// Places a process that arrived since the last full layout; places already-known ones
    /// nowhere new. Returns its spot.
    pub fn place(&mut self, node: &Node) -> Spot {
        if let Some(spot) = self.spot(node.id) {
            return spot;
        }
        let found = self
            .candidate_groups(node)
            .into_iter()
            .find_map(|group| self.slot_in(group));
        if let Some((lattice, slot, spot)) = found {
            self.taken[lattice].insert(slot);
            self.slots.insert(node.id, (lattice, slot));
            self.occupy(node.id, spot);
            return spot;
        }
        let spot = if let Some(parent) = node.parent.and_then(|p| self.spot(p)) {
            let behind = Point {
                x: parent.at.x,
                y: parent.at.y + CELL.y,
            };
            self.near(behind, parent.floor)
        } else {
            let (lo, hi) = self.bounds();
            let beyond = Point {
                x: hi.x + CELL.x,
                y: lo.y,
            };
            self.near(beyond, 0)
        };
        self.outside.insert(node.id);
        self.occupy(node.id, spot);
        spot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn id(pid: u32) -> ProcessId {
        ProcessId {
            pid,
            start_ticks: u64::from(pid),
        }
    }

    fn node(pid: u32, parent: Option<u32>, name: &str, category: usize) -> Node {
        let family = name.split('/').next().unwrap_or(name).to_owned();
        Node {
            id: id(pid),
            parent: parent.map(id),
            name: name.to_owned(),
            category,
            family,
            peers: 0,
        }
    }

    /// Deterministic `SplitMix64` stream for generated trees.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut x = self.0;
            x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            x ^ (x >> 31)
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n.max(1)
        }
    }

    /// A machine-shaped tree: kthreadd with many kernel workers, init with nested services.
    #[allow(clippy::cast_possible_truncation)]
    fn machine(seed: u64, n: u32) -> Vec<Node> {
        let mut rng = Rng(seed);
        let families = [
            "kworker",
            "ksoftirqd",
            "migration",
            "chrome",
            "zsh",
            "node",
            "dbus",
        ];
        let mut nodes = vec![node(1, None, "systemd", 9), node(2, None, "kthreadd", 8)];
        for pid in 3..n {
            let parent = if rng.below(3) == 0 {
                2
            } else {
                1 + rng.below(u64::from(pid - 1)) as u32
            };
            let family = families[rng.below(families.len() as u64) as usize];
            let name = format!("{family}/{pid}");
            nodes.push(node(pid, Some(parent), &name, rng.below(13) as usize));
        }
        nodes
    }

    /// No two towers on one floor closer than a cell in both directions.
    fn assert_no_overlap(p: &Placement) {
        let spots: Vec<(ProcessId, Spot)> = p.spots().collect();
        for (i, (a, sa)) in spots.iter().enumerate() {
            for (b, sb) in &spots[i + 1..] {
                let apart = sa.floor != sb.floor
                    || (sa.at.x - sb.at.x).abs() >= CELL.x - 1e-3
                    || (sa.at.y - sb.at.y).abs() >= CELL.y - 1e-3;
                assert!(apart, "{a:?} at {sa:?} overlaps {b:?} at {sb:?}");
            }
        }
    }

    #[test]
    fn should_report_each_upper_floor_of_a_stacked_block_around_its_towers() {
        let mut nodes = vec![node(1, None, "kthreadd", 8)];
        nodes.extend((0..30).map(|i| node(10 + i, Some(1), &format!("kworker/{i}"), 8)));
        let placement = Placement::full(&nodes);
        let floors = placement.upper_floors();
        assert_eq!(
            floors.iter().map(|f| f.floor).collect::<Vec<_>>(),
            [1, 2, 3],
            "30 leaves stack onto 4 floors"
        );
        for (id, spot) in placement.spots().filter(|(_, s)| s.floor > 0) {
            let f = floors.iter().find(|f| f.floor == spot.floor).unwrap();
            assert!(
                (f.lo.x - 1e-3..=f.hi.x + 1e-3).contains(&spot.at.x)
                    && (f.lo.y - 1e-3..=f.hi.y + 1e-3).contains(&spot.at.y),
                "{id:?} at {spot:?} outside {f:?}"
            );
        }
    }

    #[test]
    fn should_place_a_parent_in_front_of_its_children() {
        let nodes = vec![
            node(1, None, "systemd", 9),
            node(10, Some(1), "zsh", 10),
            node(11, Some(1), "node", 10),
        ];
        let p = Placement::full(&nodes);
        let parent = p.spot(id(1)).unwrap();
        for child in [10, 11] {
            let c = p.spot(id(child)).unwrap();
            assert!(
                (c.at.y - parent.at.y - CELL.y).abs() < 1e-3,
                "one row behind"
            );
        }
        let (a, b) = (p.spot(id(10)).unwrap().at.x, p.spot(id(11)).unwrap().at.x);
        assert!(
            (parent.at.x - a.midpoint(b)).abs() < 1e-3,
            "centred over its children"
        );
    }

    #[test]
    fn should_put_kthreadd_first_among_roots() {
        let nodes = vec![node(1, None, "systemd", 9), node(2, None, "kthreadd", 8)];
        let p = Placement::full(&nodes);
        assert!(p.spot(id(2)).unwrap().at.x < p.spot(id(1)).unwrap().at.x);
    }

    #[test]
    fn should_split_large_mixed_groups_into_category_cubes_and_stack_them() {
        let mut nodes = vec![node(2, None, "kthreadd", 8)];
        for pid in 3..203 {
            let (name, category) = if pid % 2 == 0 {
                ("kworker", 8)
            } else {
                ("kswapd", 2)
            };
            nodes.push(node(pid, Some(2), &format!("{name}/{pid}"), category));
        }
        let p = Placement::full(&nodes);
        let floors: HashSet<u32> = p.spots().map(|(_, s)| s.floor).collect();
        assert_eq!(
            floors.len(),
            6,
            "100 workers per cube stack onto ⌊∛264⌋ = 6 floors"
        );
        assert_eq!(p.groups.len(), 2, "one group per category");
        assert_no_overlap(&p);
    }

    #[test]
    fn should_give_families_of_three_their_own_block() {
        let mut nodes = vec![node(1, None, "systemd", 9)];
        for (pid, name) in (10..).zip(["dbus", "zsh/1", "zsh/2", "zsh/3", "node"]) {
            nodes.push(node(pid, Some(1), name, 10));
        }
        let p = Placement::full(&nodes);
        let families: HashSet<Option<String>> = p.groups.keys().map(|k| k.family.clone()).collect();
        assert_eq!(families, HashSet::from([Some("zsh".to_owned()), None]));
    }

    #[test]
    fn should_lay_out_the_same_whatever_the_input_order() {
        let nodes = machine(7, 400);
        let mut reversed = nodes.clone();
        reversed.reverse();
        let (a, b) = (Placement::full(&nodes), Placement::full(&reversed));
        for n in &nodes {
            assert_eq!(a.spot(n.id), b.spot(n.id), "{:?}", n.id);
        }
    }

    #[test]
    fn should_never_overlap_on_generated_machines() {
        for seed in 0..20 {
            let p = Placement::full(&machine(seed, 300));
            assert_no_overlap(&p);
        }
    }

    #[test]
    fn should_keep_survivors_and_seat_newcomers_in_their_group() {
        let nodes = machine(3, 500);
        let mut p = Placement::full(&nodes);
        let before: HashMap<ProcessId, Spot> = p.spots().collect();

        // A few exit; newcomers join existing parents' leaf groups.
        for pid in [40, 41, 42] {
            p.remove(id(pid));
        }
        // New processes start childless, so they copy members of existing leaf groups.
        let leaves: Vec<&Node> = nodes
            .iter()
            .filter(|n| p.slots.contains_key(&n.id))
            .collect();
        let mut placed_inside = 0;
        for pid in 1000..1060 {
            let template = leaves[(pid as usize * 7) % leaves.len()];
            let newcomer = Node {
                id: id(pid),
                ..template.clone()
            };
            p.place(&newcomer);
            if p.slots.contains_key(&newcomer.id) {
                placed_inside += 1;
            }
        }
        for (id, spot) in before {
            if ![40, 41, 42].contains(&id.pid) {
                assert_eq!(p.spot(id), Some(spot), "{id:?} moved");
            }
        }
        assert_eq!((placed_inside, p.outside()), (60, 0));
        assert_no_overlap(&p);
    }

    #[test]
    fn should_reuse_a_freed_slot_for_the_next_newcomer_of_the_group() {
        let nodes = machine(5, 300);
        let mut p = Placement::full(&nodes);
        let (&leaver, &(lattice, _)) = p.slots.iter().next().unwrap();
        let template = nodes.iter().find(|n| n.id == leaver).unwrap().clone();
        let freed = p.spot(leaver).unwrap();
        p.remove(leaver);
        let spot = p.place(&Node {
            id: id(9999),
            ..template
        });
        assert_eq!(spot, freed);
        assert_eq!(p.slots[&id(9999)].0, lattice);
    }

    #[test]
    fn should_extend_the_most_specific_group_before_a_looser_one() {
        // systemd's leaves: a zsh family block of 3 and a pool of 2 others.
        let mut nodes = vec![node(1, None, "systemd", 9)];
        for (pid, name) in (10..).zip(["zsh/1", "zsh/2", "zsh/3", "dbus", "cron"]) {
            nodes.push(node(pid, Some(1), name, 10));
        }
        let mut p = Placement::full(&nodes);
        p.place(&node(50, Some(1), "zsh/4", 10));
        let (lattice, _) = p.slots[&id(50)];
        assert_eq!(p.lattices[lattice].key.family.as_deref(), Some("zsh"));
    }

    #[test]
    fn should_seat_a_newcomer_without_a_group_behind_its_parent() {
        // systemd's only child has children, so systemd has no leaf group.
        let nodes = vec![
            node(1, None, "systemd", 9),
            node(10, Some(1), "sshd", 3),
            node(11, Some(10), "zsh", 10),
        ];
        let mut p = Placement::full(&nodes);
        let parent = p.spot(id(1)).unwrap();
        let spot = p.place(&node(20, Some(1), "cron", 9));
        assert_eq!(p.outside(), 1);
        assert_eq!(spot.floor, parent.floor);
        assert!(
            spot.at.y >= parent.at.y + CELL.y - 1e-3,
            "behind the parent"
        );
        assert_no_overlap(&p);
    }

    #[test]
    fn should_match_lattice_slots_to_where_the_packer_put_members() {
        // Members stand at their slot centres, so check the grid against the packer's own
        // positions: a grid that disagreed would move members off their packed spots.
        let nodes = machine(11, 400);
        let forest = Tree::new(&nodes).forest();
        let packed: HashMap<ProcessId, Spot> = forest
            .placed
            .iter()
            .map(|p| {
                (
                    p.id,
                    Spot {
                        at: p.at,
                        floor: p.floor,
                    },
                )
            })
            .collect();
        for lattice in &forest.lattices {
            for (i, member) in (0..).zip(&lattice.members) {
                let placed = packed[member];
                let expected = lattice.slot(i);
                assert!(
                    (placed.at.x - expected.x).abs() < 1e-3
                        && (placed.at.y - expected.y).abs() < 1e-3
                        && placed.floor == lattice.floor,
                    "{member:?}: placed {placed:?}, slot {expected:?} on floor {}",
                    lattice.floor
                );
            }
        }
    }

    #[test]
    fn should_lay_out_a_reference_sized_machine_quickly() {
        let nodes = machine(1, 1070);
        let started = Instant::now();
        let p = Placement::full(&nodes);
        let elapsed = started.elapsed();
        assert_eq!(p.spots().count(), nodes.len());
        // Generous bound: a release build takes well under 10 ms; this only catches blowups.
        assert!(elapsed.as_millis() < 500, "full layout took {elapsed:?}");
    }
}

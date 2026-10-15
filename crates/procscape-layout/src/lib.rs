//! The floor plan of the process tree (SPEC §5).
//!
//! [`Placement::full`] lays out every process: each parent stands in front of its
//! children's block; childless children form a leaf block that splits into category
//! sub-cubes and family blocks and stacks onto floors when large; root trees wrap into
//! staggered rows. Every leaf group remembers its slot grid ([`Lattice`]), so between full
//! layouts [`Placement::place`] can put a newcomer into its own group without moving anyone.
//!
//! Coordinates follow the spec: `x` across, `y` in depth (children toward `+y`), and a
//! floor index; the viewer maps them into its own axes. Positions are tower centres.

#![forbid(unsafe_code)]
// Geometry turns counts and indices into f32 positions throughout.
#![allow(clippy::cast_precision_loss)]

mod pack;
mod placement;
mod strata;

use std::collections::HashMap;

use procscape_protocol::ProcessId;

pub use pack::Lattice;
pub use placement::{Placement, UpperFloor};
pub use strata::{HORIZON_CLEARANCE, Horizon, OBJECT_BAND, STRATUM_PITCH, Stratum, ground_top};

use pack::{Part, Style, pack};

/// A point on a floor.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Point {
    /// Across.
    pub x: f32,
    /// Depth.
    pub y: f32,
}

/// Where a tower stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Tower centre on its floor.
    pub at: Point,
    /// Floor index; floors are [`FLOOR_HEIGHT`] apart.
    pub floor: u32,
}

/// The cell one tower occupies: neighbour pitch along x and y (SPEC §5).
pub const CELL: Point = Point { x: 9.6, y: 13.0 };
/// Height between stacked floors.
pub const FLOOR_HEIGHT: f32 = 18.0;
/// Sideways shift of each successive row of leaves or root trees.
pub const STAGGER: f32 = 2.2;
/// Gap between siblings, family blocks and leaves on a single floor.
const SIBLING_GAP: f32 = 6.0;
/// Gap between category sub-cubes, between leaves on stacked floors, and between roots.
const WIDE_GAP: f32 = 18.0;
/// A leaf group this large splits by category and stacks onto floors.
const CUBE_MIN: usize = 24;
/// Siblings sharing a family name get their own block from this many.
const FAMILY_MIN: usize = 3;

/// One process as the layout sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Identity.
    pub id: ProcessId,
    /// Parent, if it is also in the layout.
    pub parent: Option<ProcessId>,
    /// `comm` name; `kthreadd` is placed first among roots.
    pub name: String,
    /// Category index; sub-cubes are ordered by it.
    pub category: usize,
    /// Family name (SPEC §6).
    pub family: String,
    /// Distinct confirmed socket peers; busy hubs are balanced toward the middle.
    pub peers: u32,
}

/// The leaf group a process belongs to: its parent, and its category and family when the
/// group was split by them.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct Key {
    /// Parent of the group.
    pub parent: Option<ProcessId>,
    /// Category, when the group is one category's sub-cube.
    pub category: Option<usize>,
    /// Family, when the group is one family's block.
    pub family: Option<String>,
}

/// The tree with children sorted by rank and roots ordered for layout.
struct Tree<'a> {
    nodes: HashMap<ProcessId, &'a Node>,
    children: HashMap<ProcessId, Vec<ProcessId>>,
    roots: Vec<ProcessId>,
}

impl<'a> Tree<'a> {
    /// Ranks by identity, drops parent links that leave the set or form a cycle, and puts
    /// `kthreadd` first among the roots.
    fn new(input: &'a [Node]) -> Self {
        let nodes: HashMap<ProcessId, &Node> = input.iter().map(|n| (n.id, n)).collect();
        let mut ranked: Vec<&Node> = nodes.values().copied().collect();
        ranked.sort_unstable_by_key(|n| n.id);

        let mut parent_of: HashMap<ProcessId, ProcessId> = ranked
            .iter()
            .filter_map(|n| {
                let p = n.parent?;
                (p != n.id && nodes.contains_key(&p)).then_some((n.id, p))
            })
            .collect();
        // Break any cycle at its lowest-ranked member.
        for n in &ranked {
            let mut seen = vec![n.id];
            let mut at = n.id;
            while let Some(&p) = parent_of.get(&at) {
                if let Some(start) = seen.iter().position(|&s| s == p) {
                    let lowest = *seen[start..].iter().min().unwrap_or(&p);
                    parent_of.remove(&lowest);
                    break;
                }
                seen.push(p);
                at = p;
            }
        }

        let mut children: HashMap<ProcessId, Vec<ProcessId>> = HashMap::new();
        let mut roots = Vec::new();
        for n in &ranked {
            match parent_of.get(&n.id) {
                Some(&p) => children.entry(p).or_default().push(n.id),
                None => roots.push(n.id),
            }
        }
        roots.sort_by_key(|id| (nodes[id].name != "kthreadd", *id));
        Self {
            nodes,
            children,
            roots,
        }
    }

    fn kids(&self, id: ProcessId) -> &[ProcessId] {
        self.children.get(&id).map_or(&[], Vec::as_slice)
    }

    /// A process and everything under it.
    fn build(&self, id: ProcessId) -> Part {
        let node = self.nodes[&id];
        let kids = self.kids(id);
        if kids.is_empty() {
            return Part::leaf(id, node.peers);
        }
        // Children with children are their own subtrees; childless ones form one leaf
        // block standing where the first of them would.
        let mut blocks = Vec::new();
        let mut leaves = Vec::new();
        let mut leaf_slot = None;
        for &kid in kids {
            if self.kids(kid).is_empty() {
                leaf_slot.get_or_insert(blocks.len());
                leaves.push(kid);
            } else {
                blocks.push(self.build(kid));
            }
        }
        if let Some(slot) = leaf_slot {
            blocks.insert(slot, self.leaf_block(id, &leaves));
        }
        let mut below = pack(blocks, SIBLING_GAP, Style::Branches);
        let width = below.width.max(CELL.x);
        below.shift((width - below.width) / 2.0, CELL.y, 0);

        let mut part = Part::leaf(id, node.peers);
        part.placed[0].at.x = width / 2.0;
        part.width = width;
        part.height = below.height + CELL.y;
        part.peers = part.peers.max(below.peers);
        part.absorb(below);
        part
    }

    /// The childless children of `parent`: by category when large and mixed, then by family.
    fn leaf_block(&self, parent: ProcessId, leaves: &[ProcessId]) -> Part {
        let mut categories: Vec<usize> = leaves.iter().map(|id| self.nodes[id].category).collect();
        categories.sort_unstable();
        categories.dedup();
        if leaves.len() < CUBE_MIN || categories.len() == 1 {
            let category = (categories.len() == 1).then(|| categories[0]);
            return self.family_block(parent, category, leaves);
        }
        let cubes = categories
            .into_iter()
            .map(|c| {
                let members: Vec<ProcessId> = leaves
                    .iter()
                    .copied()
                    .filter(|id| self.nodes[id].category == c)
                    .collect();
                self.family_block(parent, Some(c), &members)
            })
            .collect();
        pack(cubes, WIDE_GAP, Style::Branches)
    }

    /// A leaf group split into a block per family of [`FAMILY_MIN`] or more and one for the rest.
    fn family_block(
        &self,
        parent: ProcessId,
        category: Option<usize>,
        leaves: &[ProcessId],
    ) -> Part {
        let key = |family: Option<String>| Key {
            parent: Some(parent),
            category,
            family,
        };
        let mut families: Vec<(&str, Vec<ProcessId>)> = Vec::new();
        for &id in leaves {
            let family = self.nodes[&id].family.as_str();
            match families.iter_mut().find(|(f, _)| *f == family) {
                Some((_, members)) => members.push(id),
                None => families.push((family, vec![id])),
            }
        }
        let (big, rest): (Vec<_>, Vec<_>) = families
            .into_iter()
            .partition(|(_, m)| m.len() >= FAMILY_MIN);
        if big.is_empty() {
            return self.stack(&key(None), leaves);
        }
        if big.len() == 1 && rest.is_empty() {
            return self.stack(&key(Some(big[0].0.to_owned())), leaves);
        }
        let pool: Vec<ProcessId> = rest.into_iter().flat_map(|(_, m)| m).collect();
        let mut blocks: Vec<Part> = big
            .into_iter()
            .map(|(family, members)| self.stack(&key(Some(family.to_owned())), &members))
            .collect();
        if !pool.is_empty() {
            blocks.push(self.stack(&key(None), &pool));
        }
        pack(blocks, SIBLING_GAP, Style::Branches)
    }

    /// A leaf group on one floor, or on several floors when it reaches [`CUBE_MIN`].
    fn stack(&self, key: &Key, leaves: &[ProcessId]) -> Part {
        let floors = floors_for(leaves.len());
        let gap = if floors > 1 { WIDE_GAP } else { SIBLING_GAP };
        let per_floor = leaves.len().div_ceil(floors as usize).max(1);
        let mut out = Part::default();
        for (floor, slice) in (0..).zip(leaves.chunks(per_floor)) {
            let parts: Vec<Part> = slice
                .iter()
                .map(|&id| Part::leaf(id, self.nodes[&id].peers))
                .collect();
            let target = pack::row_target(&parts, gap, Style::Rows);
            let pitch = Point {
                x: CELL.x + gap,
                y: CELL.y + gap,
            };
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let columns = (((target + gap) / pitch.x).floor() as u32).max(1);
            let mut level = pack(parts, gap, Style::Rows);
            level.shift(0.0, 0.0, floor);
            level.lattices.push(Lattice {
                key: key.clone(),
                floor,
                origin: Point {
                    x: CELL.x / 2.0,
                    y: CELL.y / 2.0,
                },
                pitch,
                columns,
                laid_out: u32::try_from(slice.len()).unwrap_or(u32::MAX),
                members: slice.to_vec(),
            });
            out.width = out.width.max(level.width);
            out.height = out.height.max(level.height);
            out.peers = out.peers.max(level.peers);
            out.absorb(level);
        }
        out
    }

    /// Every root tree, packed into staggered rows and centred on the origin.
    fn forest(&self) -> Part {
        let trees = self.roots.iter().map(|&id| self.build(id)).collect();
        let mut forest = pack(trees, WIDE_GAP, Style::Rows);
        forest.shift(-forest.width / 2.0, -forest.height / 2.0, 0);
        forest
    }
}

/// Childless siblings sharing a family name and category (SPEC §8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    /// Category index.
    pub category: usize,
    /// Family name.
    pub name: String,
    /// Members ordered by identity.
    pub members: Vec<ProcessId>,
}

/// A family's parent, category and name.
type FamilyKey<'a> = (ProcessId, usize, &'a str);

/// Every family of at least three: childless siblings with the same family name and
/// category. Ordered by parent, then category, then name, so the list compares equal
/// whenever membership is unchanged.
#[must_use]
pub fn families(nodes: &[Node]) -> Vec<Family> {
    let tree = Tree::new(nodes);
    let mut groups: HashMap<FamilyKey, Vec<ProcessId>> = HashMap::new();
    for (&parent, kids) in &tree.children {
        for &kid in kids {
            if tree.kids(kid).is_empty() {
                let node = tree.nodes[&kid];
                groups
                    .entry((parent, node.category, node.family.as_str()))
                    .or_default()
                    .push(kid);
            }
        }
    }
    let mut out: Vec<(FamilyKey, Vec<ProcessId>)> = groups
        .into_iter()
        .filter(|(_, members)| members.len() >= FAMILY_MIN)
        .collect();
    out.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    out.into_iter()
        .map(|((_, category, name), mut members)| {
            members.sort_unstable();
            Family {
                category,
                name: name.to_owned(),
                members,
            }
        })
        .collect()
}

/// Floors for a leaf group of `n`: ⌊∛(n · cell / floor²)⌋ with the stacked cell
/// `(9.6 + 18) × (13 + 18)` and floor pitch 18, at least one; below [`CUBE_MIN`], one.
#[must_use]
pub fn floors_for(n: usize) -> u32 {
    if n < CUBE_MIN {
        return 1;
    }
    let cell = (CELL.x + WIDE_GAP) * (CELL.y + WIDE_GAP);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let floors = (n as f32 * cell / (FLOOR_HEIGHT * FLOOR_HEIGHT))
        .cbrt()
        .floor() as u32;
    floors.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_stack_onto_floors_by_the_cube_root_rule() {
        assert_eq!(floors_for(23), 1);
        assert_eq!(floors_for(24), 3);
        assert_eq!(floors_for(300), 9);
    }

    fn node(pid: u32, parent: Option<u32>, name: &str) -> Node {
        let id = |pid: u32| ProcessId {
            pid,
            start_ticks: u64::from(pid),
        };
        Node {
            id: id(pid),
            parent: parent.map(id),
            name: name.to_owned(),
            category: usize::from(name.starts_with('k')),
            family: name.split('/').next().unwrap_or(name).to_owned(),
            peers: 0,
        }
    }

    #[test]
    fn should_group_three_or_more_childless_siblings_by_family_and_category() {
        let nodes = vec![
            node(1, None, "init"),
            node(2, Some(1), "kworker/0"),
            node(3, Some(1), "kworker/1"),
            node(4, Some(1), "kworker/2"),
            // A kworker with a child is not a leaf, so not a member.
            node(5, Some(1), "kworker/3"),
            node(6, Some(5), "child"),
            node(7, Some(1), "agetty/1"),
            node(8, Some(1), "agetty/2"),
        ];
        let families = families(&nodes);
        assert_eq!(families.len(), 1, "{families:?}");
        assert_eq!(families[0].name, "kworker");
        assert_eq!(
            families[0]
                .members
                .iter()
                .map(|m| m.pid)
                .collect::<Vec<_>>(),
            [2, 3, 4]
        );
    }

    #[test]
    fn should_split_a_family_name_across_categories() {
        let mut nodes = vec![node(1, None, "init")];
        // `node` puts names starting with k in category 1, the rest in 0.
        for (pid, name) in [
            (2, "kx/0"),
            (3, "kx/1"),
            (4, "kx/2"),
            (5, "x/0"),
            (6, "x/1"),
        ] {
            nodes.push(Node {
                family: "x".into(),
                ..node(pid, Some(1), name)
            });
        }
        let families = families(&nodes);
        assert_eq!(
            families.len(),
            1,
            "only the category with three members: {families:?}"
        );
        assert_eq!(families[0].category, 1);
    }
}

//! Family hulls (SPEC §8): a translucent solid around each cluster of a family's towers.
//!
//! The layout names the families (childless siblings sharing a family name and category,
//! three or more). Here each family splits into spatial clusters, so a stray member never
//! stretches a hull, and every cluster of three or more gets a prism: the convex hull of its
//! members' footprints padded by [`PAD`], from the lowest member's floor to the highest
//! lid plus [`PAD`]. Ragged rows give it slanted faces. The fill is faint and the edges
//! stronger, both in the family's category color.
//!
//! Hulls are rebuilt when the families change or a member tower arrives, leaves, moves or
//! changes height noticeably; that is rare, so the few hull meshes are simply replaced.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use procscape_layout::{FLOOR_HEIGHT, Family};

use crate::{palette, towers::Tower};

/// Padding around the members' towers.
const PAD: f32 = 2.0;
/// Two members belong to one cluster when this close across, in depth, and in floors.
const REACH_ACROSS: f32 = 30.0;
const REACH_DEEP: f32 = 34.0;
const REACH_FLOORS: u32 = 1;
/// Fewest members a cluster needs to get a hull.
const CLUSTER_MIN: usize = 3;
/// Fill and edge opacity.
const FILL_ALPHA: f32 = 0.05;
const EDGE_ALPHA: f32 = 0.4;

/// The families of the current layout; the feed sets it, the hulls follow it.
#[derive(Resource, Default, PartialEq)]
pub struct Families(pub Vec<Family>);

/// Marks a hull entity.
#[derive(Component)]
struct Hull;

/// One fill and one edge material per category.
#[derive(Resource)]
struct HullMaterials {
    fill: Vec<Handle<StandardMaterial>>,
    edge: Vec<Handle<StandardMaterial>>,
}

/// Keeps a hull around each cluster of each family.
pub struct HullPlugin;

impl Plugin for HullPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Families>()
            .add_systems(Startup, load_materials)
            .add_systems(PostUpdate, follow_families);
    }
}

fn load_materials(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let mut material = |color: Color, alpha: f32| {
        materials.add(StandardMaterial {
            base_color: color.with_alpha(alpha),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            double_sided: true,
            cull_mode: None,
            ..default()
        })
    };
    let fill = palette::CATEGORIES
        .iter()
        .map(|&c| material(c, FILL_ALPHA))
        .collect();
    let edge = palette::CATEGORIES
        .iter()
        .map(|&c| material(c, EDGE_ALPHA))
        .collect();
    commands.insert_resource(HullMaterials { fill, edge });
}

/// A member tower as the hulls see it.
#[derive(Clone, Copy, Debug)]
struct Member {
    /// Centre on the floor plan, Bevy `(x, z)`.
    at: Vec2,
    floor: u32,
    width: f32,
    height: f32,
}

/// Splits members into clusters of towers within reach of one another (single linkage).
fn clusters(members: &[Member]) -> Vec<Vec<usize>> {
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    let mut root: Vec<usize> = (0..members.len()).collect();
    for i in 0..members.len() {
        for j in i + 1..members.len() {
            let (a, b) = (members[i], members[j]);
            let d = (a.at - b.at).abs();
            if d.x <= REACH_ACROSS && d.y <= REACH_DEEP && a.floor.abs_diff(b.floor) <= REACH_FLOORS
            {
                let (ra, rb) = (find(&mut root, i), find(&mut root, j));
                root[ra] = rb;
            }
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..members.len() {
        let r = find(&mut root, i);
        groups.entry(r).or_default().push(i);
    }
    let mut out: Vec<Vec<usize>> = groups.into_values().collect();
    out.sort_unstable();
    out
}

/// The convex hull of `points`, counter-clockwise seen from above, without collinear
/// points (Andrew's monotone chain).
fn convex_hull(mut points: Vec<Vec2>) -> Vec<Vec2> {
    points.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a - o).perp_dot(b - o);
    let mut hull: Vec<Vec2> = Vec::with_capacity(points.len() * 2);
    for pass in [false, true] {
        let start = hull.len();
        let ordered: Box<dyn Iterator<Item = &Vec2>> = if pass {
            Box::new(points.iter().rev())
        } else {
            Box::new(points.iter())
        };
        for &p in ordered {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0
            {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    hull
}

/// The outline and vertical extent of one cluster's hull.
#[derive(Clone, Debug, PartialEq)]
struct Prism {
    outline: Vec<Vec2>,
    bottom: f32,
    top: f32,
}

#[allow(clippy::cast_precision_loss)]
fn prism(members: &[Member]) -> Prism {
    let mut corners = Vec::with_capacity(members.len() * 4);
    let (mut bottom, mut top) = (f32::INFINITY, f32::NEG_INFINITY);
    for m in members {
        let r = m.width * 0.5 + PAD;
        corners.extend([
            m.at + Vec2::new(-r, -r),
            m.at + Vec2::new(r, -r),
            m.at + Vec2::new(r, r),
            m.at + Vec2::new(-r, r),
        ]);
        let base = m.floor as f32 * FLOOR_HEIGHT;
        bottom = bottom.min(base);
        top = top.max(base + m.height + PAD);
    }
    Prism {
        outline: convex_hull(corners),
        // Just above the floor, so the hull's foot never fights it for depth.
        bottom: bottom + 0.03,
        top,
    }
}

impl Prism {
    /// The translucent body: side walls and a top cap. Its foot stands on the floor, so it
    /// has no bottom cap to flicker against the floor.
    fn fill(&self) -> Mesh {
        let n = self.outline.len();
        let mut positions = Vec::with_capacity(n * 4 + n);
        let mut normals = Vec::with_capacity(positions.capacity());
        let mut indices = Vec::with_capacity(n * 6 + n * 3);
        for (i, &a) in self.outline.iter().enumerate() {
            let b = self.outline[(i + 1) % n];
            let out = (b - a).perp().normalize_or_zero();
            let normal = [out.y, 0.0, -out.x];
            let base = u32::try_from(positions.len()).unwrap_or(0);
            for (p, y) in [
                (a, self.bottom),
                (b, self.bottom),
                (b, self.top),
                (a, self.top),
            ] {
                positions.push([p.x, y, p.y]);
                normals.push(normal);
            }
            indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        let cap = u32::try_from(positions.len()).unwrap_or(0);
        for &p in &self.outline {
            positions.push([p.x, self.top, p.y]);
            normals.push([0.0, 1.0, 0.0]);
        }
        for i in 1..u32::try_from(n).unwrap_or(0).saturating_sub(1) {
            indices.extend([cap, cap + i + 1, cap + i]);
        }
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(indices))
    }

    /// The edges: the outline at the foot and at the top, and a riser at every corner.
    fn edges(&self) -> Mesh {
        let n = self.outline.len();
        let mut positions = Vec::with_capacity(n * 6);
        for (i, &a) in self.outline.iter().enumerate() {
            let b = self.outline[(i + 1) % n];
            for y in [self.bottom, self.top] {
                positions.push([a.x, y, a.y]);
                positions.push([b.x, y, b.y]);
            }
            positions.push([a.x, self.bottom, a.y]);
            positions.push([a.x, self.top, a.y]);
        }
        Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    }
}

/// Every hull of every family, from the towers standing now.
fn prisms(
    families: &[Family],
    towers: &HashMap<procscape_protocol::ProcessId, Member>,
) -> Vec<(usize, Prism)> {
    let mut out = Vec::new();
    for family in families {
        let members: Vec<Member> = family
            .members
            .iter()
            .filter_map(|id| towers.get(id).copied())
            .collect();
        for cluster in clusters(&members) {
            if cluster.len() >= CLUSTER_MIN {
                let picked: Vec<Member> = cluster.iter().map(|&i| members[i]).collect();
                out.push((family.category, prism(&picked)));
            }
        }
    }
    out
}

/// Rebuilds the hulls when the families or their towers change.
#[allow(clippy::too_many_arguments)]
fn follow_families(
    mut commands: Commands,
    families: Res<Families>,
    materials: Option<Res<HullMaterials>>,
    mut meshes: ResMut<Assets<Mesh>>,
    changed: Query<(), Changed<Tower>>,
    mut removed: RemovedComponents<Tower>,
    towers: Query<&Tower>,
    existing: Query<Entity, With<Hull>>,
) {
    let left = removed.read().count() > 0;
    if !families.is_changed() && changed.is_empty() && !left {
        return;
    }
    let Some(materials) = materials else { return };
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let standing: HashMap<_, _> = towers
        .iter()
        .map(|t| {
            (
                t.id,
                Member {
                    at: Vec2::new(t.at.at.x, t.at.at.y),
                    floor: t.at.floor,
                    width: t.width,
                    height: t.height,
                },
            )
        })
        .collect();
    for (category, prism) in prisms(&families.0, &standing) {
        for (mesh, material) in [
            (prism.fill(), &materials.fill[category]),
            (prism.edges(), &materials.edge[category]),
        ] {
            commands.spawn((
                Hull,
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(material.clone()),
                Transform::IDENTITY,
                NotShadowCaster,
                NotShadowReceiver,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(x: f32, y: f32, floor: u32) -> Member {
        Member {
            at: Vec2::new(x, y),
            floor,
            width: 2.0,
            height: 8.0,
        }
    }

    #[test]
    fn should_leave_a_stray_member_out_of_its_familys_cluster() {
        let members = [
            member(0.0, 0.0, 0),
            member(15.6, 0.0, 0),
            member(31.2, 0.0, 0),
            // One floor up, over the first: same cluster.
            member(0.0, 0.0, 1),
            // Far across the plan: its own cluster.
            member(200.0, 0.0, 0),
            // Two floors up: out of reach.
            member(0.0, 0.0, 3),
        ];
        assert_eq!(clusters(&members), vec![vec![0, 1, 2, 3], vec![4], vec![5]]);
    }

    #[test]
    fn should_wrap_ragged_rows_in_a_convex_outline() {
        let hull = convex_hull(vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(4.0, 0.0),
            Vec2::new(2.0, 1.0),
            Vec2::new(4.0, 4.0),
            Vec2::new(1.0, 3.0),
            Vec2::new(2.0, 0.0),
        ]);
        assert_eq!(
            hull,
            [
                Vec2::new(0.0, 0.0),
                Vec2::new(4.0, 0.0),
                Vec2::new(4.0, 4.0),
                Vec2::new(1.0, 3.0),
            ]
        );
    }

    #[test]
    fn should_pad_the_prism_around_the_members_and_over_the_tallest_lid() {
        let p = prism(&[
            member(0.0, 0.0, 0),
            member(10.0, 0.0, 0),
            member(5.0, 8.0, 1),
        ]);
        let (lo, hi) = p
            .outline
            .iter()
            .fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), &v| {
                (lo.min(v), hi.max(v))
            });
        assert_eq!(lo, Vec2::new(-3.0, -3.0));
        assert_eq!(hi, Vec2::new(13.0, 11.0));
        assert!((p.top - (FLOOR_HEIGHT + 8.0 + PAD)).abs() < 1e-5);
        assert!((p.bottom - 0.03).abs() < 1e-5);
    }
}

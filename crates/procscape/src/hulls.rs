//! Family hulls (SPEC §8): a translucent solid around each cluster of a family's towers.
//!
//! The layout names the families (childless siblings sharing a family name and category,
//! three or more). Here each family splits into spatial clusters, so a stray member never
//! stretches a hull, and every cluster of three or more gets a prism: the convex hull of its
//! members' footprints padded by [`PAD`], from the lowest member's floor to the highest
//! lid plus [`PAD`]. Ragged rows give it slanted faces. The fill is faint and the edges
//! stronger, both in the family's category color.
//!
//! A hull is replaced only when its own prism changes: its family's membership changes, or
//! a member arrives, leaves, moves or changes size noticeably. Like the slabs, a hull takes
//! its new shape at once on Rearrange while the towers glide there.

use std::collections::{HashMap, HashSet};

use bevy::{
    asset::RenderAssetUsages,
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use procscape_layout::{FLOOR_HEIGHT, Family};
use procscape_protocol::ProcessId;

use crate::{
    palette,
    scene::Fill,
    towers::{FeedApplied, Tower},
};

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
            .init_resource::<HullLabels>()
            .add_systems(Startup, load_materials)
            .add_systems(Update, follow_families.after(FeedApplied));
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

/// The convex hull of `points` without collinear points (Andrew's monotone chain), in
/// counter-clockwise order with x to the right and depth upward. Seen from above in Bevy,
/// where depth runs toward the viewer, the same order is clockwise.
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
            // Outward for this winding: the edge direction turned a quarter clockwise.
            let edge = (b - a).normalize_or_zero();
            let normal = [edge.y, 0.0, -edge.x];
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

/// One hull: its family's category, its label, and its shape.
#[derive(Clone, Debug, PartialEq)]
struct Shape {
    category: usize,
    /// `family ×N` (SPEC §8).
    label: String,
    prism: Prism,
    /// The towers it wraps.
    members: Vec<ProcessId>,
}

impl Shape {
    /// Where the label stands: over the middle of the hull's top.
    #[allow(clippy::cast_precision_loss)]
    fn anchor(&self) -> Vec3 {
        let outline = &self.prism.outline;
        let centre = outline.iter().copied().sum::<Vec2>() / outline.len().max(1) as f32;
        Vec3::new(centre.x, self.prism.top, centre.y)
    }
}

/// Every hull of every family, from the towers standing now.
fn prisms(families: &[Family], towers: &HashMap<ProcessId, Member>) -> Vec<Shape> {
    let mut out = Vec::new();
    for family in families {
        let (ids, members): (Vec<ProcessId>, Vec<Member>) = family
            .members
            .iter()
            .filter_map(|id| Some((*id, *towers.get(id)?)))
            .unzip();
        for cluster in clusters(&members) {
            if cluster.len() >= CLUSTER_MIN {
                let picked: Vec<Member> = cluster.iter().map(|&i| members[i]).collect();
                out.push(Shape {
                    category: family.category,
                    label: format!("{} ×{}", family.name, picked.len()),
                    prism: prism(&picked),
                    members: cluster.iter().map(|&i| ids[i]).collect(),
                });
            }
        }
    }
    out
}

/// Marks a family cluster's own fill light: it belongs to the cluster, not its hull mesh.
#[derive(Component)]
pub struct ClusterLight;

/// A shadowless light at the cluster's middle, ranged to reach its members.
#[allow(clippy::cast_precision_loss)]
fn cluster_light(shape: &Shape, fill: &Fill) -> impl Bundle {
    let outline = &shape.prism.outline;
    let (lo, hi) = outline.iter().fold(
        (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    );
    let centre = (lo + hi) * 0.5;
    let half_height = (shape.prism.top - shape.prism.bottom) * 0.5;
    let reach = ((hi - lo) * 0.5).length().hypot(half_height);
    let range = reach + 4.0;
    let color = Color::WHITE.mix(&palette::CATEGORIES[shape.category], fill.tint);
    (
        ClusterLight,
        PointLight {
            color,
            intensity: crate::fill::lumens(fill.clusters, range * 0.5),
            range,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(centre.x, shape.prism.bottom + half_height, centre.y),
    )
}

/// The hulls standing now.
#[derive(Default)]
struct Drawn {
    /// Each hull and its fill and edge entities, and its cluster's light.
    hulls: Vec<(Shape, Vec<Entity>)>,
    /// Every tower in a family, hulled or not: a stray that moves may join a cluster.
    family_members: HashSet<ProcessId>,
}

/// What the labels need from the hulls: one label per hull, and which towers stand inside
/// one, since those show their own labels only up close (SPEC §8). A family member outside
/// every hull (a stray, or one of a cluster too small for a hull) keeps its own label.
#[derive(Resource, Default)]
pub struct HullLabels {
    /// Text, anchor and category of each hull's label.
    pub labels: Vec<(String, Vec3, usize)>,
    /// Towers inside a hull.
    pub hulled: HashSet<ProcessId>,
}

/// Brings the hulls up to date when the families change, a member tower changes, or a
/// tower leaves. Hulls whose prism is unchanged keep their entities; only the others are
/// replaced. It runs in Update after the feed, so a new hull is placed and made visible in
/// the frame it appears, never leaving a frame without it.
#[allow(clippy::too_many_arguments)]
fn follow_families(
    mut commands: Commands,
    families: Res<Families>,
    materials: Option<Res<HullMaterials>>,
    mut meshes: ResMut<Assets<Mesh>>,
    changed: Query<&Tower, Changed<Tower>>,
    mut removed: RemovedComponents<Tower>,
    towers: Query<&Tower>,
    mut drawn: Local<Drawn>,
    mut published: ResMut<HullLabels>,
    fill: Option<Res<Fill>>,
) {
    let left = removed.read().count() > 0;
    if families.is_changed() {
        drawn.family_members = families
            .0
            .iter()
            .flat_map(|f| f.members.iter().copied())
            .collect();
    }
    let touched = changed.iter().any(|t| drawn.family_members.contains(&t.id));
    if !families.is_changed() && !touched && !left {
        return;
    }
    let Some(materials) = materials else { return };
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
    let mut old = std::mem::take(&mut drawn.hulls);
    for shape in prisms(&families.0, &standing) {
        if let Some(i) = old.iter().position(|(s, _)| *s == shape) {
            drawn.hulls.push(old.swap_remove(i));
            continue;
        }
        let category = shape.category;
        let entities = [
            (shape.prism.fill(), &materials.fill[category]),
            (shape.prism.edges(), &materials.edge[category]),
        ]
        .map(|(mesh, material)| {
            commands
                .spawn((
                    Hull,
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(material.clone()),
                    Transform::IDENTITY,
                    NotShadowCaster,
                    NotShadowReceiver,
                ))
                .id()
        });
        let mut entities = entities.to_vec();
        if let Some(fill) = fill.as_deref()
            && fill.clusters > 0.0
        {
            entities.push(commands.spawn(cluster_light(&shape, fill)).id());
        }
        drawn.hulls.push((shape, entities));
    }
    for (_, entities) in old {
        for entity in entities {
            commands.entity(entity).despawn();
        }
    }
    published.labels.clear();
    published.labels.extend(
        drawn
            .hulls
            .iter()
            .map(|(s, _)| (s.label.clone(), s.anchor(), s.category)),
    );
    published.hulled.clear();
    published.hulled.extend(
        drawn
            .hulls
            .iter()
            .flat_map(|(s, _)| s.members.iter().copied()),
    );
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

    #[test]
    fn should_make_a_square_of_members_standing_on_one_spot() {
        let p = prism(&[member(5.0, 5.0, 0); 3]);
        assert_eq!(p.outline.len(), 4, "{:?}", p.outline);
    }

    #[test]
    fn should_face_every_wall_outward() {
        let p = prism(&[
            member(0.0, 0.0, 0),
            member(20.0, 0.0, 0),
            member(10.0, 20.0, 0),
        ]);
        let centre = p.outline.iter().copied().sum::<Vec2>() / p.outline.len() as f32;
        let mesh = p.fill();
        let (
            Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)),
            Some(bevy::mesh::VertexAttributeValues::Float32x3(normals)),
        ) = (
            mesh.attribute(Mesh::ATTRIBUTE_POSITION),
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL),
        )
        else {
            panic!("positions and normals");
        };
        for (p, n) in positions.iter().zip(normals).filter(|(_, n)| n[1] == 0.0) {
            let away = Vec2::new(p[0], p[2]) - centre;
            assert!(
                away.dot(Vec2::new(n[0], n[2])) > 0.0,
                "wall at {p:?} faces {n:?}"
            );
        }
    }

    fn tower(pid: u32, x: f32, height: f32) -> Tower {
        Tower {
            id: ProcessId {
                pid,
                start_ticks: u64::from(pid),
            },
            at: procscape_layout::Spot {
                at: procscape_layout::Point { x, y: 0.0 },
                floor: 0,
            },
            category: 0,
            width: 2.0,
            height,
        }
    }

    fn hull_entities(app: &mut App) -> Vec<Entity> {
        let mut hulls: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<Hull>>()
            .iter(app.world())
            .collect();
        hulls.sort_unstable();
        hulls
    }

    #[test]
    fn should_keep_a_hull_unless_its_own_members_change() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .add_plugins(HullPlugin);
        let members: Vec<Entity> = (0..3)
            .map(|i| {
                app.world_mut()
                    .spawn(tower(i + 1, i as f32 * 15.0, 8.0))
                    .id()
            })
            .collect();
        let stranger = app.world_mut().spawn(tower(99, 500.0, 8.0)).id();
        app.insert_resource(Families(vec![Family {
            category: 0,
            name: "kworker".into(),
            members: (1..=3)
                .map(|pid| ProcessId {
                    pid,
                    start_ticks: u64::from(pid),
                })
                .collect(),
        }]));
        app.update();
        let first = hull_entities(&mut app);
        assert_eq!(first.len(), 2, "one fill and one edge");

        // A tower outside the family grows, then leaves: the hull stays as it is.
        app.world_mut().get_mut::<Tower>(stranger).unwrap().height = 15.0;
        app.update();
        app.world_mut().despawn(stranger);
        app.update();
        assert_eq!(hull_entities(&mut app), first);

        // A member grows: the hull is replaced to cover it.
        app.world_mut().get_mut::<Tower>(members[1]).unwrap().height = 15.0;
        app.update();
        let grown = hull_entities(&mut app);
        assert_eq!(grown.len(), 2);
        assert!(grown.iter().all(|e| !first.contains(e)));
    }

    fn hull_app(towers: &[Tower], families: Vec<Family>) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .add_plugins(HullPlugin);
        for &t in towers {
            app.world_mut().spawn(t);
        }
        app.insert_resource(Families(families));
        app.update();
        app
    }

    fn family(pids: &[u32]) -> Family {
        Family {
            category: 0,
            name: "agetty".into(),
            members: pids
                .iter()
                .map(|&pid| ProcessId {
                    pid,
                    start_ticks: u64::from(pid),
                })
                .collect(),
        }
    }

    #[test]
    fn should_publish_only_the_towers_inside_a_hull_and_clear_with_the_families() {
        // Three together and a stray far away: only the three are hulled.
        let towers = [
            tower(1, 0.0, 8.0),
            tower(2, 15.0, 8.0),
            tower(3, 30.0, 8.0),
            tower(4, 400.0, 8.0),
        ];
        let mut app = hull_app(&towers, vec![family(&[1, 2, 3, 4])]);
        let labels = app.world().resource::<HullLabels>();
        let mut hulled: Vec<u32> = labels.hulled.iter().map(|id| id.pid).collect();
        hulled.sort_unstable();
        assert_eq!(hulled, [1, 2, 3]);
        assert_eq!(labels.labels.len(), 1);
        assert_eq!(labels.labels[0].0, "agetty ×3");

        app.insert_resource(Families(Vec::new()));
        app.update();
        let labels = app.world().resource::<HullLabels>();
        assert!(labels.labels.is_empty() && labels.hulled.is_empty());
        assert!(hull_entities(&mut app).is_empty());
    }
}

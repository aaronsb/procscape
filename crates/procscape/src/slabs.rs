//! Slabs under stacked floors (SPEC §13, floor surfaces per floor level).
//!
//! A stacked block's upper floors would otherwise read as towers floating in the air. Each
//! floor of a block above the ground, as the layout reports it, gets a thin slab under its
//! towers' cells.

use bevy::{light::NotShadowCaster, mesh::MeshTag, prelude::*};
use procscape_layout::{CELL, FLOOR_HEIGHT, UpperFloor};

use crate::{
    faceted::{self, Faceted},
    palette,
    towers::FeedApplied,
};

/// Slab thickness.
const THICKNESS: f32 = 0.3;

/// The upper floors of the current layout; the feed sets it, the slabs follow it.
#[derive(Resource, Default, PartialEq)]
pub struct UpperFloors(pub Vec<UpperFloor>);

/// Marks a slab entity.
#[derive(Component)]
struct Slab;

/// Keeps one slab under each upper floor.
pub struct SlabPlugin;

impl Plugin for SlabPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UpperFloors>()
            .add_systems(Update, follow_floors.after(FeedApplied));
    }
}

/// The slab under one upper floor, covering its towers' cells.
fn transform(floor: &UpperFloor) -> Transform {
    let half = Vec2::new(CELL.x, CELL.y) * 0.5;
    let lo = Vec2::new(floor.lo.x, floor.lo.y) - half;
    let hi = Vec2::new(floor.hi.x, floor.hi.y) + half;
    #[allow(clippy::cast_precision_loss)]
    let top = floor.floor as f32 * FLOOR_HEIGHT - 0.02;
    let centre = (lo + hi) * 0.5;
    let size = hi - lo;
    Transform::from_xyz(centre.x, top - THICKNESS * 0.5, centre.y)
        .with_scale(Vec3::new(size.x, THICKNESS, size.y))
}

/// Rebuilds the slabs when the upper floors change: after a full layout, or when a
/// newcomer extends a floor. That is rare, so the few slabs are simply replaced. It runs in
/// Update after the feed, so new slabs are visible in the frame the old ones go.
fn follow_floors(
    mut commands: Commands,
    faceted: Res<Faceted>,
    floors: Res<UpperFloors>,
    existing: Query<Entity, With<Slab>>,
) {
    if !floors.is_changed() {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let [r, g, b, _] = palette::SLAB.to_srgba().to_u8_array();
    for floor in &floors.0 {
        commands.spawn((
            Slab,
            Mesh3d(faceted.cube.clone()),
            MeshMaterial3d(faceted.slab.clone()),
            MeshTag::new(faceted::tag_value([r, g, b], 0)),
            transform(floor),
            // A translucent slab would otherwise throw a fully opaque shadow, since the
            // shadow pass ignores alpha blending (#83).
            NotShadowCaster,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use procscape_layout::Point;

    /// A slab is translucent, so it casts no shadow: the shadow pass would draw it solid.
    #[test]
    fn should_spawn_slabs_that_cast_no_shadow() {
        let mut app = App::new();
        app.insert_resource(UpperFloors(vec![UpperFloor {
            floor: 1,
            lo: Point { x: 0.0, y: 0.0 },
            hi: Point { x: 9.6, y: 13.0 },
        }]))
        .insert_resource(Faceted {
            cube: Handle::default(),
            solid: Handle::default(),
            lid: Handle::default(),
            join: Handle::default(),
            slab: Handle::default(),
        })
        .add_systems(Update, follow_floors);
        app.update();
        let world = app.world_mut();
        let slabs: Vec<_> = world
            .query_filtered::<Has<NotShadowCaster>, With<Slab>>()
            .iter(world)
            .collect();
        assert_eq!(slabs, [true]);
    }

    #[test]
    fn should_cover_the_cells_of_a_floor_just_under_its_towers() {
        let t = transform(&UpperFloor {
            floor: 2,
            lo: Point { x: 0.0, y: 0.0 },
            hi: Point { x: 19.2, y: 26.0 },
        });
        let near = |a: Vec3, b: Vec3| (a - b).abs().max_element() < 1e-4;
        assert!(near(t.scale, Vec3::new(28.8, THICKNESS, 39.0)), "{t:?}");
        let top = 2.0 * FLOOR_HEIGHT - 0.02;
        assert!(
            near(t.translation, Vec3::new(9.6, top - THICKNESS * 0.5, 13.0)),
            "{t:?}"
        );
    }
}

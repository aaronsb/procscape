//! The one square pyramid mesh every core shares, for the faceted material (SPEC §13).
//!
//! The material darkens a face's edges where its `u` is 0 or 1 or its `v` is 0 or 1, which a
//! triangle cannot carry on all three sides. So each face is fanned from its centre into one
//! triangle per side: the side runs along `v = 0`, from `u = 0` to `u = 1`, and the centre
//! stands at `(0.5, 1)`. With the top edge hidden ([`crate::faceted::HIDE_TOP`]) only the
//! face's own sides are darkened.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// A square pyramid with a unit base centred on the origin at y = 0 and its apex at y = 1.
#[must_use]
#[allow(clippy::many_single_char_names)] // the base's four corners, and a side's two ends
pub fn pyramid() -> Mesh {
    let (a, b, c, d) = (
        Vec3::new(-0.5, 0.0, -0.5),
        Vec3::new(0.5, 0.0, -0.5),
        Vec3::new(0.5, 0.0, 0.5),
        Vec3::new(-0.5, 0.0, 0.5),
    );
    let apex = Vec3::Y;
    let faces: [&[Vec3]; 5] = [
        &[d, c, apex],
        &[c, b, apex],
        &[b, a, apex],
        &[a, d, apex],
        &[a, b, c, d],
    ];
    // The solid's centre, inside every face.
    let inside = Vec3::new(0.0, 0.25, 0.0);
    let (mut positions, mut normals, mut uvs) = (Vec::new(), Vec::new(), Vec::new());
    for corners in faces {
        #[allow(clippy::cast_precision_loss)]
        let centre = corners.iter().sum::<Vec3>() / corners.len() as f32;
        let mut ring = corners.to_vec();
        let normal = (ring[1] - ring[0]).cross(ring[2] - ring[0]).normalize();
        if normal.dot(centre - inside) < 0.0 {
            ring.reverse();
        }
        let normal = (ring[1] - ring[0]).cross(ring[2] - ring[0]).normalize();
        for (i, &p) in ring.iter().enumerate() {
            let q = ring[(i + 1) % ring.len()];
            positions.extend([p, q, centre].map(|v| v.to_array()));
            normals.extend([normal.to_array(); 3]);
            uvs.extend([[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]]);
        }
    }
    let count = u32::try_from(positions.len()).expect("a few dozen vertices");
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32((0..count).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    #[test]
    fn should_wind_every_triangle_outward_with_its_side_along_v_zero() {
        let mesh = pyramid();
        let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("uvs");
        };
        // Four sides of three triangles and a base of four.
        assert_eq!(p.len(), 3 * (4 * 3 + 4));
        let inside = Vec3::new(0.0, 0.25, 0.0);
        for (tri, uv) in p.chunks(3).zip(uv.chunks(3)) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(tri[i]));
            assert!(
                (b - a).cross(c - a).dot((a + b + c) / 3.0 - inside) > 0.0,
                "{tri:?} faces inward"
            );
            assert_eq!(uv, [[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]]);
        }
        let top = p.iter().map(|v| v[1]).fold(f32::MIN, f32::max);
        assert!((top - 1.0).abs() < f32::EPSILON, "the apex stands at 1");
    }
}

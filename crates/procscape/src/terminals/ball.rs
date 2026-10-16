//! The listening ball's mesh, also the cloud's lobes: a once-subdivided icosahedron whose
//! facets and edges show in the faceted shader.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

/// The twelve corners of an icosahedron on the unit sphere.
fn icosahedron() -> (Vec<Vec3>, Vec<[usize; 3]>) {
    let t = f32::midpoint(1.0, 5.0_f32.sqrt());
    let corners = [
        (-1.0, t, 0.0),
        (1.0, t, 0.0),
        (-1.0, -t, 0.0),
        (1.0, -t, 0.0),
        (0.0, -1.0, t),
        (0.0, 1.0, t),
        (0.0, -1.0, -t),
        (0.0, 1.0, -t),
        (t, 0.0, -1.0),
        (t, 0.0, 1.0),
        (-t, 0.0, -1.0),
        (-t, 0.0, 1.0),
    ]
    .map(|(x, y, z)| Vec3::new(x, y, z).normalize());
    let faces = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    (corners.to_vec(), faces)
}

/// An icosahedron subdivided once: 80 triangles on the unit sphere.
fn icosphere() -> (Vec<Vec3>, Vec<[usize; 3]>) {
    let (mut points, faces) = icosahedron();
    let mut middles: HashMap<(usize, usize), usize> = HashMap::new();
    let mut middle = |a: usize, b: usize, points: &mut Vec<Vec3>| {
        *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
            points.push(((points[a] + points[b]) * 0.5).normalize());
            points.len() - 1
        })
    };
    let mut out = Vec::with_capacity(faces.len() * 4);
    for [a, b, c] in faces {
        let (ab, bc, ca) = (
            middle(a, b, &mut points),
            middle(b, c, &mut points),
            middle(c, a, &mut points),
        );
        out.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
    }
    (points, out)
}

/// Kuhn's augmenting step: gives triangle `t` an edge, taking one from another triangle
/// when that one can move to another of its own.
fn augment(t: usize, edges: &[[usize; 3]], owner: &mut [Option<usize>], seen: &mut [bool]) -> bool {
    for &e in &edges[t] {
        if seen[e] {
            continue;
        }
        seen[e] = true;
        if owner[e].is_none_or(|o| augment(o, edges, owner, seen)) {
            owner[e] = Some(t);
            return true;
        }
    }
    false
}

/// For each triangle, the one edge (as its index 0..3, edge `k` running from corner `k` to
/// corner `k + 1`) whose line it leaves undrawn, chosen so every edge of the mesh is drawn by
/// at least one of its two triangles: a matching of triangles to distinct edges.
fn undrawn_edges(faces: &[[usize; 3]]) -> Vec<usize> {
    let key = |f: &[usize; 3], k: usize| {
        let (a, b) = (f[k], f[(k + 1) % 3]);
        (a.min(b), a.max(b))
    };
    let mut edge_ids: HashMap<(usize, usize), usize> = HashMap::new();
    let edges: Vec<[usize; 3]> = faces
        .iter()
        .map(|f| {
            [0, 1, 2].map(|k| {
                let n = edge_ids.len();
                *edge_ids.entry(key(f, k)).or_insert(n)
            })
        })
        .collect();
    // Kuhn's augmenting paths: each triangle takes an edge no other triangle has taken.
    let mut owner: Vec<Option<usize>> = vec![None; edge_ids.len()];
    for t in 0..faces.len() {
        let mut seen = vec![false; owner.len()];
        augment(t, &edges, &mut owner, &mut seen);
    }
    let mut undrawn = vec![0; faces.len()];
    for (e, o) in owner.iter().enumerate() {
        if let Some(t) = *o {
            undrawn[t] = edges[t].iter().position(|&x| x == e).unwrap_or(0);
        }
    }
    undrawn
}

/// The listening ball and the cloud's lobes: a once-subdivided icosahedron of unit diameter,
/// flat-shaded so its facets show. The faceted shader darkens edges where a UV coordinate
/// meets 0; each triangle puts the corner opposite its undrawn edge at (0, 0), so its other
/// two edges lie on u = 0 and v = 0 and are drawn.
pub(crate) fn ball_mesh() -> Mesh {
    let (points, faces) = icosphere();
    let undrawn = undrawn_edges(&faces);
    let mut positions = Vec::with_capacity(faces.len() * 3);
    let mut normals = Vec::with_capacity(faces.len() * 3);
    let mut uvs = Vec::with_capacity(faces.len() * 3);
    for (f, &skip) in faces.iter().zip(&undrawn) {
        let [a, b, c] = f.map(|i| points[i] * 0.5);
        let normal = (b - a).cross(c - a).normalize();
        // Edge `skip` runs from corner `skip` to `skip + 1`; the third corner is opposite.
        let opposite = (skip + 2) % 3;
        for (k, p) in [a, b, c].into_iter().enumerate() {
            positions.push(p.to_array());
            normals.push(normal.to_array());
            uvs.push(if k == opposite {
                [0.0, 0.0]
            } else if k == skip {
                [1.0, 0.0]
            } else {
                [0.0, 1.0]
            });
        }
    }
    let count = u32::try_from(positions.len()).unwrap_or(u32::MAX);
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

    #[test]
    fn should_draw_every_edge_of_the_ball() {
        let (_, faces) = icosphere();
        assert_eq!(faces.len(), 80);
        let undrawn = undrawn_edges(&faces);
        let mut drawn: HashMap<(usize, usize), u32> = HashMap::new();
        for (f, &skip) in faces.iter().zip(&undrawn) {
            for k in 0..3 {
                let (a, b) = (f[k], f[(k + 1) % 3]);
                *drawn.entry((a.min(b), a.max(b))).or_default() += u32::from(k != skip);
            }
        }
        assert_eq!(drawn.len(), 120);
        assert!(
            drawn.values().all(|&n| n >= 1),
            "an edge neither side draws"
        );
    }
}

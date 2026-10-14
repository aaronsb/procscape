//! The two-tone faceted material (SPEC §13) and the one box mesh every card, lid and slab
//! shares.
//!
//! Each box is an entity with the shared mesh, one of a few shared materials, and a
//! [`MeshTag`] carrying its color and edge flags, so Bevy draws all boxes of a material as
//! one instanced batch however many colors they show.

use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

/// A lit material whose color comes from each instance's tag, with darkened edges.
pub type FacetedMaterial = ExtendedMaterial<StandardMaterial, Facets>;

/// Edge parameters (see `faceted.wesl`).
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct Facets {
    /// Edge color as a fraction of the face color, edge width in pixels, the face size in
    /// pixels below which edges fade out, and padding.
    #[uniform(100)]
    params: Vec4,
}

impl Default for Facets {
    fn default() -> Self {
        Self {
            params: Vec4::new(0.45, 1.5, 8.0, 0.0),
        }
    }
}

impl MaterialExtension for Facets {
    fn fragment_shader() -> ShaderRef {
        "embedded://procscape/faceted.wesl".into()
    }
}

/// Hides the bottom edge of a box's side faces: a stripe with another stripe below it.
pub const HIDE_BOTTOM: u32 = 1 << 24;
/// Hides the top edge of a box's side faces.
pub const HIDE_TOP: u32 = 1 << 25;

/// The tag value for a box of sRGB color `rgb` with edge `flags`.
#[must_use]
pub fn tag_value([r, g, b]: [u8; 3], flags: u32) -> u32 {
    flags | u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
}

/// The shared box mesh and materials.
#[derive(Resource)]
pub struct Faceted {
    /// A unit box centred on the origin.
    pub cube: Handle<Mesh>,
    /// Opaque cards.
    pub solid: Handle<FacetedMaterial>,
    /// Lids: glossier than cards.
    pub lid: Handle<FacetedMaterial>,
    /// The translucent join of a broken card.
    pub join: Handle<FacetedMaterial>,
    /// Slabs under stacked floors.
    pub slab: Handle<FacetedMaterial>,
}

/// Registers the material and builds the shared assets.
pub struct FacetedPlugin;

impl Plugin for FacetedPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "faceted.wesl");
        app.add_plugins(MaterialPlugin::<FacetedMaterial>::default());
        let cube = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(unit_box());
        let mut materials = app.world_mut().resource_mut::<Assets<FacetedMaterial>>();
        let mut add = |base: StandardMaterial| {
            materials.add(ExtendedMaterial {
                base,
                extension: Facets::default(),
            })
        };
        let faceted = Faceted {
            cube,
            solid: add(StandardMaterial {
                perceptual_roughness: 0.35,
                ..default()
            }),
            lid: add(StandardMaterial {
                perceptual_roughness: 0.2,
                ..default()
            }),
            join: add(StandardMaterial {
                base_color: Color::srgba(1.0, 1.0, 1.0, 0.3),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.35,
                ..default()
            }),
            slab: add(StandardMaterial {
                base_color: Color::srgba(1.0, 1.0, 1.0, 0.55),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.9,
                reflectance: 0.05,
                ..default()
            }),
        };
        app.insert_resource(faceted);
    }
}

/// A unit box whose UVs run 0..1 across every face, with `v` rising upward on the four
/// side faces, which the edge shader relies on.
fn unit_box() -> Mesh {
    // Each face: its normal, then the in-face axes `u` and `v` with `u × v` along the
    // normal, so the two triangles wind counter-clockwise seen from outside.
    let faces = [
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
    ];
    let mut positions = Vec::with_capacity(24);
    let mut normals = Vec::with_capacity(24);
    let mut uvs = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (normal, u, v) in faces {
        let base = u32::try_from(positions.len()).expect("24 vertices");
        for (du, dv) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let p = (normal + u * (2.0 * du - 1.0) + v * (2.0 * dv - 1.0)) * 0.5;
            positions.push(p.to_array());
            normals.push(normal.to_array());
            uvs.push([du, dv]);
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_wind_every_face_outward() {
        let mesh = unit_box();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("indices");
        };
        for tri in indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(p[tri[i] as usize]));
            let centre = (a + b + c) / 3.0;
            assert!(
                (b - a).cross(c - a).dot(centre) > 0.0,
                "{tri:?} faces inward"
            );
        }
    }

    #[test]
    fn should_pack_color_and_flags_into_the_tag() {
        assert_eq!(tag_value([0x12, 0x34, 0x56], HIDE_TOP), 0x0212_3456);
    }
}

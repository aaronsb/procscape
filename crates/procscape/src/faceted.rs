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
/// Where a box's [`Pattern`] sits in its tag.
const PATTERN_SHIFT: u32 = 26;

/// A pattern drawn over a box's faces in its own contrasting ink, marking memory worth
/// singling out (SPEC §3.1). Its density is fixed in world units, and it fades to the plain
/// color where it would be too small to see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pattern {
    /// No pattern.
    #[default]
    Solid,
    /// Stripes rising at 45°.
    Diagonal,
    /// A square grid of dots.
    Dots,
    /// Stripes at both 45° angles.
    Crosshatch,
    /// Upright stripes.
    Vertical,
}

impl Pattern {
    /// The pattern's ink as sRGB bytes: a color from outside the card colors' families, so
    /// the pattern reads from afar. `faceted.wesl` holds the same table.
    #[must_use]
    pub fn ink(self) -> [u8; 3] {
        match self {
            Self::Solid => [0, 0, 0],
            Self::Diagonal => [0xff, 0xb0, 0x20],
            Self::Dots => [0xf2, 0xf2, 0xf2],
            Self::Crosshatch => [0xff, 0x40, 0x60],
            Self::Vertical => [0x9f, 0xe8, 0xff],
        }
    }

    /// The pattern's bits in a tag; `faceted.wesl` reads them with the same numbering.
    #[must_use]
    pub fn bits(self) -> u32 {
        let index = match self {
            Self::Solid => 0,
            Self::Diagonal => 1,
            Self::Dots => 2,
            Self::Crosshatch => 3,
            Self::Vertical => 4,
        };
        index << PATTERN_SHIFT
    }
}

/// Where a bus's [`Arrows`] sit in its tag.
const ARROWS_SHIFT: u32 = 29;

/// Marks along a single band showing which way its data runs, as `ArchiMate`'s arrowheads
/// (ADR-302): toward the end its distance along rises to. They are drawn in a pale tone of
/// the bus's color at a fixed offset and spacing from the band's origin, and not on trunks,
/// whose buses may run either way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Arrows {
    /// No marks: the relation has no direction.
    #[default]
    None,
    /// Filled arrowheads pointing the way the data runs: `ArchiMate`'s flow.
    OneWay,
    /// Pairs of filled arrowheads pointing apart: `ArchiMate`'s two-way access.
    TwoWay,
}

impl Arrows {
    /// The marks' bits in a tag; `faceted.wesl` reads them with the same numbering.
    #[must_use]
    pub fn bits(self) -> u32 {
        let index = match self {
            Self::None => 0,
            Self::OneWay => 1,
            Self::TwoWay => 2,
        };
        index << ARROWS_SHIFT
    }
}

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

    #[test]
    fn should_keep_pattern_bits_apart_from_color_and_edge_flags() {
        let all = [
            Pattern::Solid,
            Pattern::Diagonal,
            Pattern::Dots,
            Pattern::Crosshatch,
            Pattern::Vertical,
        ];
        for (i, p) in all.iter().enumerate() {
            assert_eq!(p.bits() & (0xff_ffff | HIDE_BOTTOM | HIDE_TOP), 0, "{p:?}");
            assert_eq!(
                p.bits() >> PATTERN_SHIFT,
                u32::try_from(i).unwrap(),
                "{p:?}"
            );
            assert!(
                p.bits() >> PATTERN_SHIFT < 8,
                "fits the shader's three bits"
            );
        }
    }

    #[test]
    fn should_keep_arrow_bits_apart_from_everything_else_in_the_tag() {
        let taken = 0xff_ffff | HIDE_BOTTOM | HIDE_TOP | 7 << PATTERN_SHIFT;
        for (i, a) in [Arrows::None, Arrows::OneWay, Arrows::TwoWay]
            .iter()
            .enumerate()
        {
            assert_eq!(a.bits() & taken, 0, "{a:?}");
            assert_eq!(a.bits() >> ARROWS_SHIFT, u32::try_from(i).unwrap(), "{a:?}");
            assert!(a.bits() >> ARROWS_SHIFT < 4, "fits the shader's two bits");
        }
    }

    #[test]
    fn should_match_the_shader_on_the_pattern_bits_and_inks() {
        let shader = include_str!("faceted.wesl");
        let inks = [
            Pattern::Solid,
            Pattern::Diagonal,
            Pattern::Dots,
            Pattern::Crosshatch,
            Pattern::Vertical,
        ]
        .map(|p| {
            let [r, g, b] = p.ink();
            format!("vec3<f32>({r}.0, {g}.0, {b}.0)")
        })
        .join(", ");
        for line in [
            format!("const PATTERN_SHIFT: u32 = {PATTERN_SHIFT}u;"),
            format!("const INKS: array<vec3<f32>, 5> = array<vec3<f32>, 5>({inks});"),
            "case 1u: {\n            return band(q.x - q.y, STRIPE, aa);".to_owned(),
            "case 2u: {\n            let d = length(fract(q + 0.5) - 0.5);".to_owned(),
            "case 3u: {\n            return max(band(q.x + q.y, HATCH, aa)".to_owned(),
            "case 4u: {\n            return band(q.x, STRIPE".to_owned(),
            // Diagonals rise on every side, and patterns hold to their box.
            "return vec2<f32>(-sign(normal.x) * offset.z, offset.y);".to_owned(),
            "return vec2<f32>(sign(normal.z) * offset.x, offset.y);".to_owned(),
            "face_plane(in.world_position.xyz - centre, in.world_normal)".to_owned(),
            format!("const ARROWS_SHIFT: u32 = {ARROWS_SHIFT}u;"),
            // ADR-302: arrowheads point the way the distance along rises, pairs point apart,
            // and marks sit from the band's origin and never overrun its far end.
            "case 1u: {\n            return arrowhead(p.x, t);".to_owned(),
            "case 2u: {\n            return min(arrowhead(p.x, t - ARROW_GAP), arrowhead(p.x, -t - ARROW_GAP));"
                .to_owned(),
            "let centre = ARROW_OFFSET + index * ARROW_PERIOD;".to_owned(),
            "if centre - reach < stretch.x || centre + reach > stretch.y {\n        return FAR;"
                .to_owned(),
            "arrow_distance((tag >> ARROWS_SHIFT) & 3u, p, stretch)".to_owned(),
            "stretch = in.color.rg;".to_owned(),
            // A single band's pattern centres on its centre line.
            "q = select(q, vec2<f32>(in.uv.x - 0.5, in.uv_b.y), lanes < 1.5);".to_owned(),
        ] {
            assert!(shader.contains(&line), "faceted.wesl lacks {line:?}");
        }
    }
}

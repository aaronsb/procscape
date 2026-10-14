// Two-tone faceted solids (SPEC §13): each instance's color comes from its mesh tag, and
// the box's principal edges are darkened to a fixed fraction of the lit face color, a
// constant width in pixels at any zoom. Face diagonals never show.
//
// Tag layout: sRGB red, green, blue in bits 16-23, 8-15 and 0-7; bit 24 hides the bottom
// edge and bit 25 the top edge of side faces, for stripes stacked inside one card.
//
// The mesh's UVs run 0..1 across every face, with v rising upward on side faces.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_functions::get_tag,
};

struct Facets {
    // Edge color as a fraction of the face color.
    edge_shade: f32,
    // Edge width in pixels.
    edge_px: f32,
    // Faces narrower than this many pixels fade their edges out so they do not turn black.
    fade_px: f32,
    _pad: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> facets: Facets;

const HIDE_BOTTOM: u32 = 1u << 24u;
const HIDE_TOP: u32 = 1u << 25u;
const FAR: f32 = 1e6;

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

// Distance in pixels from the nearest visible edge along one face axis, and the face's size
// in pixels along it.
fn edge_distance(t: f32, hide_low: bool, hide_high: bool) -> vec2<f32> {
    let px = max(fwidth(t), 1e-6);
    let low = select(t / px, FAR, hide_low);
    let high = select((1.0 - t) / px, FAR, hide_high);
    return vec2<f32>(min(low, high), 1.0 / px);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    let tag = get_tag(in.instance_index);
    let srgb = vec3<f32>(
        f32((tag >> 16u) & 0xffu),
        f32((tag >> 8u) & 0xffu),
        f32(tag & 0xffu),
    ) / 255.0;
    pbr_input.material.base_color = vec4<f32>(srgb_to_linear(srgb), pbr_input.material.base_color.a);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);

    let side = abs(in.world_normal.y) < 0.5;
    let across = edge_distance(in.uv.x, false, false);
    let up = edge_distance(
        in.uv.y,
        side && (tag & HIDE_BOTTOM) != 0u,
        side && (tag & HIDE_TOP) != 0u,
    );
    // Along each axis, the edge weight fades out as the face shrinks toward a few pixels.
    let edge_across = (1.0 - smoothstep(facets.edge_px - 0.5, facets.edge_px + 0.5, across.x))
        * smoothstep(facets.fade_px * 0.5, facets.fade_px, across.y);
    let edge_up = (1.0 - smoothstep(facets.edge_px - 0.5, facets.edge_px + 0.5, up.x))
        * smoothstep(facets.fade_px * 0.5, facets.fade_px, up.y);
    let edge = max(edge_across, edge_up);
    out.color = vec4<f32>(out.color.rgb * mix(1.0, facets.edge_shade, edge), out.color.a);

    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}

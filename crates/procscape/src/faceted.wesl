// Two-tone faceted solids (SPEC §13): each instance's color comes from its mesh tag, and
// the box's principal edges are darkened to a fixed fraction of the lit face color, a
// constant width in pixels at any zoom. Face diagonals never show.
//
// Tag layout: sRGB red, green, blue in bits 16-23, 8-15 and 0-7; bit 24 hides the bottom
// edge and bit 25 the top edge of side faces, for stripes stacked inside one card; bits 26-28
// pick a pattern (faceted.rs `Pattern`).
//
// A box's pattern marks memory worth singling out. It is drawn in world units on the plane of
// each face, so a stretched box shows the same density as any other, in its own ink from outside
// the card colors' families so it reads from afar (faceted.rs `Pattern::ink`). It is
// antialiased, and fades to the plain color once one repeat spans only a few pixels.
//
// The mesh's UVs run 0..1 across every face, with v rising upward on side faces.
//
// A mesh with a second UV channel (a bus) carries in its x how many buses the face holds;
// a trunk's wide faces are ruled into that many lanes with lines like its edges. Its y is
// the distance along the band in band widths: a single band's pattern runs along it, one
// repeat across its width, centred on its centre line. The buses sharing a trunk each sweep
// its faces, counting their distance from different starts, so a trunk's pattern is drawn
// in world units on the face plane, like a box's, but from the world's origin (a bus keeps
// the identity transform), and every copy draws it alike. Where a trunk bends between
// level and upright, the projection switches partway round, leaving a short seam; the
// pattern also changes phase where a band leaves its trunk. Either way it is inked in a
// lighter tone of the bus's own color. Narrow faces and caps carry zero lanes and no
// pattern.
//
// Bits 29-30 of a bus's tag pick its direction marks (faceted.rs `Arrows`, ADR-302): filled
// arrowheads as ArchiMate draws them, pointing the way the distance along rises, or pairs
// pointing apart, in a pale tone of the bus's color on ground cleared of its pattern. They
// sit at a fixed offset and spacing from the band's origin, where its distance along is
// zero; one that would cross out of its single-band stretch, whose start and end along the
// band the vertex color's red and green carry, is left out. A trunk carries none.

import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_functions::{get_tag, get_world_from_local},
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
const PATTERN_SHIFT: u32 = 26u;
const ARROWS_SHIFT: u32 = 29u;
// All in band widths: the first direction mark's centre from the band's origin, and the
// spacing of the rest; an arrowhead's length and the width of its base; how far each head
// of a two-way mark sits from the mark's centre; and the clear ground around a head.
const ARROW_OFFSET: f32 = 2.0;
const ARROW_PERIOD: f32 = 8.0;
const ARROW_LENGTH: f32 = 0.8;
const ARROW_BASE: f32 = 0.7;
const ARROW_GAP: f32 = 0.55;
const ARROW_CLEAR: f32 = 0.15;
// One repeat of a pattern, in world units.
const PERIOD: f32 = 0.4;
// Half the width of a stripe, and the radius of a dot, as fractions of a repeat.
const STRIPE: f32 = 0.16;
const HATCH: f32 = 0.1;
const DOT: f32 = 0.22;
// A pattern is fully drawn above this many pixels per repeat and gone below half of it.
const PATTERN_PX: f32 = 6.0;
// Each pattern's ink as sRGB bytes, indexed by pattern, as in faceted.rs `Pattern::ink`.
const INKS: array<vec3<f32>, 5> = array<vec3<f32>, 5>(vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(255.0, 176.0, 32.0), vec3<f32>(242.0, 242.0, 242.0), vec3<f32>(255.0, 64.0, 96.0), vec3<f32>(159.0, 232.0, 255.0));
const FAR: f32 = 1e6;
// How far a bus's pattern ink is drawn from its color toward white, as buses.rs `TINT`,
// and how far its direction marks are.
const BUS_TINT: f32 = 0.35;
const ARROW_TINT: f32 = 0.8;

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

// Coverage of a band of half-width `half` around each whole value of `t`, which changes by
// `aa` per pixel.
fn band(t: f32, half: f32, aa: f32) -> f32 {
    let d = abs(fract(t + 0.5) - 0.5);
    return 1.0 - smoothstep(half - aa, half + aa, d);
}

// How much of this point the pattern covers, at `q` in repeats on the face plane or, on a
// single band, across and along it; `q` changes by `fw` per pixel. Derivatives are taken by
// the caller, outside this branch, since a pattern is chosen per instance.
fn pattern_coverage(kind: u32, q: vec2<f32>, fw: vec2<f32>) -> f32 {
    let aa = max(0.5 * (fw.x + fw.y), 1e-5);
    switch kind {
        case 1u: {
            return band(q.x - q.y, STRIPE, aa);
        }
        case 2u: {
            let d = length(fract(q + 0.5) - 0.5);
            return 1.0 - smoothstep(DOT - aa, DOT + aa, d);
        }
        case 3u: {
            return max(band(q.x + q.y, HATCH, aa), band(q.x - q.y, HATCH, aa));
        }
        case 4u: {
            return band(q.x, STRIPE, max(0.5 * fw.x, 1e-5));
        }
        default: {
            return 0.0;
        }
    }
}

// Signed distance, near enough, from a filled arrowhead centred at the origin and pointing
// along +t; negative inside. `x` runs across the band.
fn arrowhead(x: f32, t: f32) -> f32 {
    let slope = ARROW_LENGTH / (ARROW_BASE * 0.5);
    let side = (t - ARROW_LENGTH * 0.5 + abs(x) * slope) / sqrt(1.0 + slope * slope);
    return max(side, -ARROW_LENGTH * 0.5 - t);
}

// Signed distance from the nearest direction mark at `p` in band widths (across from the
// band's centre line, and along from its origin), within a single-band stretch from
// `stretch.x` to `stretch.y` along. A mark sits at ARROW_OFFSET and every ARROW_PERIOD after
// it, unless it would cross out of the stretch.
fn arrow_distance(arrows: u32, p: vec2<f32>, stretch: vec2<f32>) -> f32 {
    let index = max(round((p.y - ARROW_OFFSET) / ARROW_PERIOD), 0.0);
    let centre = ARROW_OFFSET + index * ARROW_PERIOD;
    let reach = select(ARROW_LENGTH * 0.5, ARROW_GAP + ARROW_LENGTH * 0.5, arrows == 2u);
    if centre - reach < stretch.x || centre + reach > stretch.y {
        return FAR;
    }
    let t = p.y - centre;
    switch arrows {
        case 1u: {
            return arrowhead(p.x, t);
        }
        case 2u: {
            return min(arrowhead(p.x, t - ARROW_GAP), arrowhead(p.x, -t - ARROW_GAP));
        }
        default: {
            return FAR;
        }
    }
}

// The point's position on its face's plane, from the box's centre: across runs rightward as
// seen facing a side (along cross(+Y, normal)) and up runs upward; a top face uses x and z.
// Anchored to the box, a pattern moves with its tower and centres on every thin stripe; with
// across taken that way, diagonals rise the same way on every side.
fn face_plane(offset: vec3<f32>, normal: vec3<f32>) -> vec2<f32> {
    if abs(normal.y) > 0.5 {
        return offset.xz;
    }
    if abs(normal.x) > abs(normal.z) {
        return vec2<f32>(-sign(normal.x) * offset.z, offset.y);
    }
    return vec2<f32>(sign(normal.z) * offset.x, offset.y);
}

// A pattern's ink, linear.
fn ink(kind: u32) -> vec3<f32> {
    var inks = INKS;
    return srgb_to_linear(inks[min(kind, 4u)] / 255.0);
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
    // Lane lines across a trunk: at each whole step of u times its lane count. The
    // derivatives are taken here, outside any branch on the count.
    var lanes = 1.0;
    @if(VERTEX_UVS_B) {
        lanes = in.uv_b.x;
    }
    // Every lane line stays drawn however far away: as the lanes close up, each line
    // thins to a quarter of the space between them, so a trunk reads as ruled, never solid.
    let lane_t = in.uv.x * lanes;
    let lane_px = max(fwidth(lane_t), 1e-6);
    let lane_d = abs(fract(lane_t + 0.5) - 0.5) / lane_px;
    let lane_half = clamp(0.25 / lane_px, 0.35, facets.edge_px * 0.5);
    let ruled = select(0.0, 1.0, lanes > 1.5)
        * (1.0 - smoothstep(lane_half - 0.5, lane_half + 0.5, lane_d));
    // Direction marks on a single band, on ground cleared of the pattern, fading out with
    // distance as a pattern does.
    var marked = 0.0;
    var cleared = 0.0;
    var stretch = vec2<f32>(0.0, 0.0);
    @if(VERTEX_COLORS) {
        stretch = in.color.rg;
    }
    @if(VERTEX_UVS_B) {
        let p = vec2<f32>(in.uv.x - 0.5, in.uv_b.y);
        let pw = fwidth(p);
        let aa = max(0.5 * (pw.x + pw.y), 1e-5);
        let mark_px = 1.0 / max(max(pw.x, pw.y), 1e-6);
        let single = select(0.0, 1.0, lanes > 0.5 && lanes < 1.5)
            * smoothstep(PATTERN_PX * 0.5, PATTERN_PX, mark_px);
        let d = arrow_distance((tag >> ARROWS_SHIFT) & 3u, p, stretch);
        marked = (1.0 - smoothstep(-aa, aa, d)) * single;
        cleared = (1.0 - smoothstep(ARROW_CLEAR - aa, ARROW_CLEAR + aa, d)) * single;
    }
    let edge = max(max(edge_across, edge_up), ruled);

    // The pattern stops short of the darkened edges, so they stay one clean line.
    let base = srgb_to_linear(srgb);
    let centre = get_world_from_local(in.instance_index)[3].xyz;
    var q = face_plane(in.world_position.xyz - centre, in.world_normal) / PERIOD;
    var patterned = 1.0;
    @if(VERTEX_UVS_B) {
        q = select(q, vec2<f32>(in.uv.x - 0.5, in.uv_b.y), lanes < 1.5);
        patterned = select(0.0, 1.0, lanes > 0.5);
    }
    let fw = fwidth(q);
    let repeat_px = 1.0 / max(max(fw.x, fw.y), 1e-6);
    let shown = smoothstep(PATTERN_PX * 0.5, PATTERN_PX, repeat_px) * patterned;
    let kind = (tag >> PATTERN_SHIFT) & 7u;
    let coverage = pattern_coverage(kind, q, fw) * shown * (1.0 - max(edge, cleared));
    var pattern_ink = ink(kind);
    @if(VERTEX_UVS_B) {
        pattern_ink = mix(base, vec3<f32>(1.0), BUS_TINT);
    }
    let marks = marked * (1.0 - edge);
    let face = mix(mix(base, pattern_ink, coverage), mix(base, vec3<f32>(1.0), ARROW_TINT), marks);
    pbr_input.material.base_color = vec4<f32>(face, pbr_input.material.base_color.a);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = vec4<f32>(out.color.rgb * mix(1.0, facets.edge_shade, edge), out.color.a);

    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}

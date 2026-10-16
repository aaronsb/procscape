// The sky behind the landscape (ADR-316): a gradient drawn at infinite depth, so it shows only
// where nothing else is drawn and never hides, shades or catches a pick on anything.
//
// The mesh is a unit sphere whose positions are directions from the eye. Each is projected as a
// point at infinity (w = 0), so with the camera's infinite reversed-z projection it lands at
// depth 0, the far end: behind everything, wherever the camera goes.
//
// The lit band sits where the held horizon's plane meets a wall standing at the floor's far
// reach from the eye: the eye's distance to the floor's centre plus the floor's half-diagonal.
// Seen from below the horizon the band lies above the eye's level, seen from above it lies
// below, and it follows the horizon when the horizon moves. Above the band the sky deepens
// from its low colour to the zenith; below it lies the ground colour, today's background.

import bevy_pbr::render::{
    forward_io::{Vertex, decompress_vertex},
    mesh_view_bindings::view,
};

struct Sky {
    // Linear colours: overhead, just above the glow, the band's peak, and below the band.
    zenith: vec4<f32>,
    low: vec4<f32>,
    band: vec4<f32>,
    ground: vec4<f32>,
    // The floor's centre (x, z) in the world's x and z, its half-diagonal, and the horizon's
    // height.
    frame: vec4<f32>,
    // How far the glow reaches above and below the band's centre, in radians, as e-folds.
    reach: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> sky: Sky;

const HALF_PI: f32 = 1.5707964;

struct SkyVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) direction: vec3<f32>,
}

@vertex
fn vertex(vertex_in: Vertex) -> SkyVertex {
    let direction = decompress_vertex(vertex_in, vertex_in.instance_index).position;
    var out: SkyVertex;
    out.position = view.clip_from_world * vec4(direction, 0.0);
    out.direction = direction;
    return out;
}

@fragment
fn fragment(in: SkyVertex) -> @location(0) vec4<f32> {
    let d = normalize(in.direction);
    let eye = view.world_position;
    let wall = length(eye.xz - sky.frame.xy) + sky.frame.z;
    let band_at = atan2(sky.frame.w - eye.y, wall);
    let elevation = asin(clamp(d.y, -1.0, 1.0));
    let off = elevation - band_at;
    var colour: vec3<f32>;
    if off >= 0.0 {
        let up = clamp(off / max(HALF_PI - band_at, 1e-3), 0.0, 1.0);
        let base = mix(sky.low.rgb, sky.zenith.rgb, smoothstep(0.0, 1.0, up));
        colour = mix(base, sky.band.rgb, exp(-off / sky.reach.x));
    } else {
        colour = mix(sky.ground.rgb, sky.band.rgb, exp(off / sky.reach.y));
    }
    return vec4(colour, 1.0);
}

// RT MODE's composite: the offscreen frame to the screen, with screen-space
// god rays marched from each pixel toward the sun. Rays gather light from
// bright sky pixels only (the depth buffer is still at its far clear value
// there; the sky pass does not write depth), so terrain and models block
// them. With `strength` 0 the frame is copied unchanged.

struct Params {
    // The sun's place in 0..1 screen coordinates (y down).
    sun: vec2<f32>,
    strength: f32,
    _pad: f32,
}

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var<uniform> p: Params;

const STEPS: i32 = 48;
const DENSITY: f32 = 0.95;
const DECAY: f32 = 0.965;
const THRESHOLD: f32 = 0.55;
const TINT: vec3<f32> = vec3<f32>(1.0, 0.88, 0.62);

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let q = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(q * 2.0 - 1.0, 0.0, 1.0);
}

fn light_at(uv: vec2<f32>, dims: vec2<f32>) -> f32 {
    if any(uv < vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0)) {
        return 0.0;
    }
    let px = vec2<i32>(uv * dims);
    if textureLoad(depth, px, 0) < 0.99999 {
        return 0.0;
    }
    let c = textureLoad(scene, px, 0).rgb;
    let luma = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    return max(luma - THRESHOLD, 0.0) / (1.0 - THRESHOLD);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(pos.xy);
    var c = textureLoad(scene, px, 0);
    if p.strength > 0.0 {
        let dims = vec2<f32>(textureDimensions(scene));
        let uv = pos.xy / dims;
        let step = (p.sun - uv) * (DENSITY / f32(STEPS));
        var at = uv;
        var weight = 1.0;
        var sum = 0.0;
        for (var i = 0; i < STEPS; i++) {
            at += step;
            sum += light_at(at, dims) * weight;
            weight *= DECAY;
        }
        c = vec4<f32>(c.rgb + TINT * (sum / f32(STEPS)) * p.strength, c.a);
    }
    return c;
}

// RT MODE's composite: the offscreen frame to the screen, with screen-space
// god rays marched from each pixel toward the sun. Rays gather light from
// bright sky pixels only (the depth buffer is still at its far clear value
// there; the sky pass does not write depth), so terrain and models block
// them. With `strength` 0 the frame is copied unchanged.
//
// The weather look follows: drifting fog and dust haze placed by each
// pixel's depth, and rain streaks in screen space. With fog, dust and rain
// all 0 nothing of it runs.

struct Params {
    // The sun's place in 0..1 screen coordinates (y down).
    sun: vec2<f32>,
    strength: f32,
    // The animation clock, seconds.
    time: f32,
    eye: vec3<f32>,
    // How far the frame draws: the fog's length scale.
    reach: f32,
    fog_rgb: vec3<f32>,
    fog: f32,
    rain: f32,
    dust: f32,
    _pad: vec2<f32>,
    inv_view_proj: mat4x4<f32>,
}

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var<uniform> p: Params;

const STEPS: i32 = 48;
const DENSITY: f32 = 0.95;
const DECAY: f32 = 0.965;
const THRESHOLD: f32 = 0.55;
const TINT: vec3<f32> = vec3<f32>(1.0, 0.88, 0.62);

const DUST_RGB: vec3<f32> = vec3<f32>(0.78, 0.64, 0.45);

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

// Two octaves of noise over the ground, drifting with `wind` (units/s).
fn haze(world_xz: vec2<f32>, wind: vec2<f32>) -> f32 {
    let q = (world_xz + wind * p.time) / max(p.reach * 0.45, 1.0);
    return 0.65 * value_noise(q) + 0.35 * value_noise(q * 2.7 + 5.3);
}

// A pixel's world position from its depth.
fn world_at(px: vec2<f32>, dims: vec2<f32>, z: f32) -> vec3<f32> {
    let ndc = vec4<f32>(px.x / dims.x * 2.0 - 1.0, 1.0 - px.y / dims.y * 2.0, z, 1.0);
    let w = p.inv_view_proj * ndc;
    return w.xyz / w.w;
}

// The scene colour under fog and dust: the haze thickens with distance and
// with the drifting noise, and the sky stays as it is.
fn weathered(c: vec3<f32>, px: vec2<f32>, dims: vec2<f32>, z: f32) -> vec3<f32> {
    if z >= 0.99999 {
        return c;
    }
    let world = world_at(px, dims, z);
    let dist = length(world - p.eye);
    let near = 1.0 - exp(-dist / max(p.reach * 0.35, 1.0));
    var out = c;
    if p.fog > 0.0 {
        let k = clamp(p.fog * near * (0.35 + 1.1 * haze(world.xz, vec2<f32>(380.0, 140.0))), 0.0, 0.9);
        out = mix(out, p.fog_rgb, k);
    }
    if p.dust > 0.0 {
        let lum = dot(p.fog_rgb, vec3<f32>(0.299, 0.587, 0.114));
        let tint = DUST_RGB * clamp(0.25 + lum * 0.9, 0.0, 1.0);
        let k = clamp(p.dust * near * (0.3 + 1.2 * haze(world.xz * 1.7 + 40.0, vec2<f32>(900.0, 260.0))), 0.0, 0.9);
        out = mix(out, tint, k);
    }
    return out;
}

// Rain: thin slanted streaks falling in screen space, over a slightly
// darker, greyer frame.
fn rained(c: vec3<f32>, uv: vec2<f32>, dims: vec2<f32>) -> vec3<f32> {
    let grey = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    var out = mix(c, vec3<f32>(grey), 0.25 * p.rain) * (1.0 - 0.15 * p.rain);
    var streak = 0.0;
    for (var layer = 0; layer < 2; layer++) {
        let scale = 90.0 + 70.0 * f32(layer);
        let x = (uv.x + uv.y * 0.12) * scale * dims.x / dims.y;
        let col = floor(x);
        let h = hash(vec2<f32>(col, f32(layer) * 7.0));
        let speed = 1.2 + h * 1.4 + f32(layer) * 0.8;
        let y = fract(uv.y * (2.0 + h) * 1.6 + p.time * speed + h * 10.0);
        let along = smoothstep(0.78, 1.0, y) * (1.0 - smoothstep(0.97, 1.0, y));
        let across = 1.0 - smoothstep(0.08, 0.22, abs(fract(x) - 0.5));
        streak += step(1.0 - p.rain * 0.55, h) * along * across;
    }
    return out + vec3<f32>(0.62, 0.68, 0.78) * min(streak, 1.0) * 0.5 * p.rain;
}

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
    let dims0 = vec2<f32>(textureDimensions(scene));
    if p.fog > 0.0 || p.dust > 0.0 {
        c = vec4<f32>(weathered(c.rgb, pos.xy, dims0, textureLoad(depth, px, 0)), c.a);
    }
    if p.rain > 0.0 {
        c = vec4<f32>(rained(c.rgb, pos.xy / dims0, dims0), c.a);
    }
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

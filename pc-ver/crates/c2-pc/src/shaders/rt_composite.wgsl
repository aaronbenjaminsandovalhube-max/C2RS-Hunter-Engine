// RT MODE's composite: the offscreen frame to the screen, with screen-space
// god rays marched from each pixel toward the sun. Rays gather light from
// bright sky pixels only (the depth buffer is still at its far clear value
// there; the sky pass does not write depth), so terrain and models block
// them. With `strength` 0 the frame is copied unchanged.
//
// Phase 7, by tier (`rt::Tier`): contact shadows, a height fog marched or
// integrated in closed form with the sun's glow in it, and rays that grow
// with the fog's density. Each is off when its `cfg` entry is 0.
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
    view_proj: mat4x4<f32>,
    // Toward the sun, and its gain (0 at night).
    to_sun: vec3<f32>,
    sun_gain: f32,
    // Toward the shadow-casting body, and the contact shadows' strength.
    to_light: vec3<f32>,
    contact: f32,
    // x: contact steps, y: fog steps (0 the plain fog, 1 closed form), z:
    // rays grow with the fog.
    cfg: vec4<f32>,
    // x: the height fog's floor (world y), y: its scale height.
    height: vec4<f32>,
}

@group(0) @binding(0) var scene: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var<uniform> p: Params;

const STEPS: i32 = 48;
const DENSITY: f32 = 0.95;
const DECAY: f32 = 0.97;
const THRESHOLD: f32 = 0.4;
const TINT: vec3<f32> = vec3<f32>(1.0, 0.88, 0.62);

// How far a contact shadow reaches toward the light, world units, and how
// thick a hidden surface may be before the ray passes behind it.
const CONTACT_LEN: f32 = 200.0;
const CONTACT_THICK: f32 = 90.0;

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

// How much of the fog's colour a pixel gets, and the colour: the sky's, with
// the sun's glow added toward the sun by day.
fn fog_scatter(dir: vec3<f32>) -> vec3<f32> {
    let lobe = pow(max(dot(dir, p.to_sun), 0.0), 6.0);
    return min(p.fog_rgb + TINT * (0.15 + 0.85 * lobe) * p.sun_gain * 0.5, vec3<f32>(1.0));
}

// The fog's thickness at `at`: the drifting noise, thinning with height.
fn fog_sigma(at: vec3<f32>) -> f32 {
    let up = exp(clamp(-(at.y - p.height.x) / p.height.y, -6.0, 0.0));
    return p.fog * (0.35 + 1.1 * haze(at.xz, vec2<f32>(380.0, 140.0))) * up / max(p.reach * 0.35, 1.0);
}

// The fog over a ray of `dist` from the eye along `dir`, as the new colour of
// what is behind it (`c`) and, in w, how much of the fog there is. Closed form
// (one noise sample at the end, the height integrated exactly) or marched.
fn fog_over(c: vec3<f32>, dir: vec3<f32>, dist: f32, world: vec3<f32>, px: vec2<f32>) -> vec4<f32> {
    let glow = fog_scatter(dir);
    let steps = i32(p.cfg.y);
    var k: f32;
    if steps <= 1 {
        let a = dir.y / p.height.y;
        let base = exp(clamp(-(p.eye.y - p.height.x) / p.height.y, -6.0, 0.0));
        var along = dist;
        if abs(a) > 1.0e-5 {
            // Never thicker than level fog: the water draws no depth, so a ray
            // may end on the lake bed far below the floor.
            along = min((1.0 - exp(-a * dist)) / a, dist);
        }
        let tau = p.fog * (0.35 + 1.1 * haze(world.xz, vec2<f32>(380.0, 140.0))) * base * along / max(p.reach * 0.35, 1.0);
        k = 1.0 - exp(-tau);
    } else {
        let dt = dist / f32(steps);
        // Midpoint samples, the same for every pixel: a per-pixel random
        // offset left a fixed grain that grew with the fog's thickness.
        var tau = 0.0;
        for (var j = 0; j < steps; j++) {
            tau += fog_sigma(p.eye + dir * ((f32(j) + 0.5) * dt)) * dt;
        }
        k = 1.0 - exp(-tau);
    }
    k = clamp(k, 0.0, 0.9);
    return vec4<f32>(mix(c, glow, k), k);
}

// The scene colour under fog and dust: the haze thickens with distance and
// with the drifting noise, and the sky stays as it is. w: the fog's share
// (for the rays).
fn weathered(c: vec3<f32>, px: vec2<f32>, dims: vec2<f32>, z: f32) -> vec4<f32> {
    if z >= 0.99999 {
        return vec4<f32>(c, 0.0);
    }
    let world = world_at(px, dims, z);
    let dist = length(world - p.eye);
    let near = 1.0 - exp(-dist / max(p.reach * 0.35, 1.0));
    var out = c;
    var share = 0.0;
    if p.fog > 0.0 {
        if p.cfg.y > 0.5 {
            let f = fog_over(out, (world - p.eye) / max(dist, 0.001), dist, world, px);
            out = f.rgb;
            share = f.w;
        } else {
            let k = clamp(p.fog * near * (0.35 + 1.1 * haze(world.xz, vec2<f32>(380.0, 140.0))), 0.0, 0.9);
            out = mix(out, p.fog_rgb, k);
        }
    }
    if p.dust > 0.0 {
        let lum = dot(p.fog_rgb, vec3<f32>(0.299, 0.587, 0.114));
        let tint = DUST_RGB * clamp(0.25 + lum * 0.9, 0.0, 1.0);
        let k = clamp(p.dust * near * (0.3 + 1.2 * haze(world.xz * 1.7 + 40.0, vec2<f32>(900.0, 260.0))), 0.0, 0.9);
        out = mix(out, tint, k);
        share = max(share, k * 0.8);
    }
    return vec4<f32>(out, share);
}

// The widest step in distance from the eye between the pixel `spx` and its
// four neighbours (the sky counts as infinitely far). Large along silhouettes.
fn depth_step(spx: vec2<i32>, dims: vec2<f32>, range: f32) -> f32 {
    let top = vec2<i32>(dims) - vec2<i32>(1);
    var offs = array<vec2<i32>, 4>(vec2<i32>(-1, 0), vec2<i32>(1, 0), vec2<i32>(0, -1), vec2<i32>(0, 1));
    var widest = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = offs[k];
        let n = clamp(spx + o, vec2<i32>(0), top);
        let d = textureLoad(depth, n, 0);
        if d >= 0.99999 {
            return 1.0e9;
        }
        widest = max(widest, abs(length(world_at(vec2<f32>(n) + 0.5, dims, d) - p.eye) - range));
    }
    return widest;
}

// How much of the sun's (or the moon's) light a short march from `world`
// toward it finds hidden behind what the frame shows: small things the
// cascades miss. 0..1, fading with distance from the eye.
fn contact_shadow(world: vec3<f32>, px: vec2<f32>, dims: vec2<f32>) -> f32 {
    let steps = i32(p.cfg.x);
    let dist = length(world - p.eye);
    let fade = 1.0 - smoothstep(0.1 * p.reach, 0.35 * p.reach, dist);
    if fade <= 0.0 {
        return 0.0;
    }
    let jitter = hash(px + 0.5);
    let slack = 6.0 + dist * 0.012;
    // Along a silhouette (a bank, a bed's edge seen through the water, which
    // writes no depth) the march reads the wrong surface and the result
    // flickers as the view moves: fade it out over a depth jump.
    let edge = 0.02 * dist + 24.0;
    let own = 1.0 - smoothstep(edge, 2.0 * edge, depth_step(vec2<i32>(px), dims, dist));
    if own <= 0.0 {
        return 0.0;
    }
    var hit = 0.0;
    for (var k = 0; k < steps; k++) {
        let t = (f32(k) + 0.25 + 0.5 * jitter) / f32(steps);
        let at = world + p.to_light * (t * CONTACT_LEN);
        let clip = p.view_proj * vec4<f32>(at, 1.0);
        if clip.w <= 0.0 {
            break;
        }
        let uv = vec2<f32>(clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5);
        if any(uv < vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0)) {
            continue;
        }
        let spx = vec2<i32>(uv * dims);
        let d = textureLoad(depth, spx, 0);
        if d >= 0.99999 {
            continue;
        }
        let seen = world_at(vec2<f32>(spx) + 0.5, dims, d);
        let behind = length(at - p.eye) - length(seen - p.eye);
        if behind > slack && behind < slack + CONTACT_THICK {
            // An occluder's own edge is as unreliable as the pixel's.
            let r = length(seen - p.eye);
            let solid = 1.0 - smoothstep(edge, 2.0 * edge, depth_step(spx, dims, r));
            hit = max(hit, (1.0 - t) * solid);
        }
    }
    return hit * fade * own;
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
    let z = textureLoad(depth, px, 0);
    // How much fog lies over this pixel, for the rays.
    var fog_share = 0.0;
    if p.cfg.x > 0.5 && z < 0.99999 {
        let k = contact_shadow(world_at(pos.xy, dims0, z), pos.xy, dims0);
        c = vec4<f32>(c.rgb * (1.0 - p.contact * k), c.a);
    }
    if p.fog > 0.0 || p.dust > 0.0 {
        let w = weathered(c.rgb, pos.xy, dims0, z);
        c = vec4<f32>(w.rgb, c.a);
        fog_share = w.w;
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
        // The rays read stronger where the fog lies thick, and the sky's own
        // haze counts for it at the far end.
        var gain = 1.0;
        if p.cfg.z > 0.5 {
            gain = 0.75 + 1.6 * max(fog_share, select(0.0, 0.2 + 0.6 * p.fog, z >= 0.99999));
        }
        c = vec4<f32>(c.rgb + TINT * (sum / f32(STEPS)) * p.strength * gain, c.a);
    }
    return c;
}

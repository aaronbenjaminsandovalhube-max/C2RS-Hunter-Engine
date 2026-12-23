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
    // rays grow with the fog, w: SSAO sample count (0 off).
    cfg: vec4<f32>,
    // x: the height fog's floor (world y), y: its scale height, z: 1 where
    // the filmic tone map and the output dither run (`rt::Tier::tone_map`).
    height: vec4<f32>,
}

@group(0) @binding(0) var scene: texture_2d<f32>;
// The frame's depth, bound as float: GLSL has no `textureLoad` from a depth
// texture.
@group(0) @binding(1) var depth: texture_2d<f32>;
@group(0) @binding(2) var<uniform> p: Params;

const STEPS: i32 = 24;
const DENSITY: f32 = 0.95;
// Matches 0.97^48 over 24 steps: 0.97^2 = 0.9409.
const DECAY: f32 = 0.9409;
const THRESHOLD: f32 = 0.55;
const TINT: vec3<f32> = vec3<f32>(1.0, 0.88, 0.62);
// Soft-knee compression and additive cap for god rays so bright skyboxes keep
// visible shafts without blowing out to white.
const RAYS_COMPRESS: f32 = 1.5;
const RAYS_MAX_ADD: f32 = 0.38;

// How far a contact shadow reaches toward the light, world units, and how
// thick a hidden surface may be before the ray passes behind it.
const CONTACT_LEN: f32 = 200.0;
const CONTACT_THICK: f32 = 45.0;
// One terrain cell in world units (matches c2_core::CELL).
const CELL_SIZE: f32 = 256.0;
// Contact shadows fade out cleanly past ~20-25 cells so distant shallow-angle
// terrain does not suffer grazing depth-buffer misfires.
const CONTACT_FADE_NEAR: f32 = 8.0 * CELL_SIZE;
const CONTACT_FADE_FAR: f32 = 22.0 * CELL_SIZE;
// Extra depth-bias and thickness tolerance on shallow/grazing slopes.
const CONTACT_SLOPE_BIAS: f32 = 28.0;
const CONTACT_SLOPE_THICK: f32 = 35.0;
// Extra depth slack where the light grazes the surface: a ray leaves such a
// surface slowly, so the surface's own slope reads as an occluder.
const CONTACT_LIGHT_SLACK: f32 = 40.0;
// A hit nearer than this is the held weapon or the local legs (the near plane
// is 16 units), not the scene. Hits fade in between this and twice it.
const OCCLUDER_NEAR: f32 = 24.0;
// Contact rays fade out over this fraction of the screen from each edge.
const CONTACT_EDGE: f32 = 0.06;

// Depth-based screen-space ambient occlusion: world-space radius of contact
// creases (boots, dino feet, rocks, tree bases), cosine bias to ignore shallow
// terrain-triangle creases, strength multiplier, and darkening cap.
const AO_RADIUS: f32 = 110.0;
const AO_BIAS: f32 = 0.40;
// Added to AO_BIAS on steep faces (cliffs, banks), where depth noise along a
// flat face otherwise reads as a crease.
const AO_STEEP_BIAS: f32 = 0.30;
const AO_STRENGTH: f32 = 1.15;
const AO_MAX: f32 = 0.30;
const TWO_PI: f32 = 6.2831853;
const GOLDEN_ANGLE: f32 = 2.3999632;

// Subtle filmic tone mapping (Narkowicz 2015 ACES approximation blended with
// a soft-shouldered base to preserve SDR midtone/shadow contrast and cloud
// highlight detail) and 5-tap CAS.
const FILMIC_STRENGTH: f32 = 0.55;
const FILMIC_SHOULDER: f32 = 0.70;
const CAS_SHARPNESS: f32 = 0.25;
const CAS_MAX_DELTA: f32 = 0.08;

const DUST_RGB: vec3<f32> = vec3<f32>(0.78, 0.64, 0.45);

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

// Interleaved gradient noise (Jimenez 2014): low-discrepancy screen-space
// dither in [0, 1) to hide banding in the shorter god-ray march.
fn ign(px: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(px, vec2<f32>(0.06711056, 0.00583715))));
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

// A pixel's world position from its depth. `inv_view_proj` maps to offsets from
// the eye (`rt_look::RtLook`), so no large translation is rounded in f32.
fn world_at(px: vec2<f32>, dims: vec2<f32>, z: f32) -> vec3<f32> {
    let ndc = vec4<f32>(px.x / dims.x * 2.0 - 1.0, 1.0 - px.y / dims.y * 2.0, z, 1.0);
    let w = p.inv_view_proj * ndc;
    return p.eye + w.xyz / w.w;
}

// How much of the fog's colour a pixel gets, and the colour: the sky's, with
// the sun's glow added toward the sun by day.
fn fog_scatter(dir: vec3<f32>) -> vec3<f32> {
    let lobe = pow(max(dot(dir, p.to_sun), 0.0), 6.0);
    return min(p.fog_rgb + TINT * (0.15 + 0.85 * lobe) * p.sun_gain * 0.5, vec3<f32>(1.0));
}

// Soft upper-boundary feather for height fog: modulates the ceiling with
// subtle low-frequency world-space noise and applies a wide smoothstep falloff
// so the top of the fog bank dissolves organically when viewed from above.
fn height_fog_feather(at: vec3<f32>) -> f32 {
    let scale = max(p.height.y, 1.0);
    let q = (at.xz + vec2<f32>(120.0, 45.0) * p.time) / max(p.reach * 0.65, 512.0);
    let n = 0.65 * value_noise(q) + 0.35 * value_noise(q * 2.13 + vec2<f32>(11.7, 3.1));
    let top = p.height.x + scale * (2.6 + (n * 2.0 - 1.0) * 0.85);
    let fade_w = scale * 2.0;
    return 1.0 - smoothstep(top - fade_w * 0.5, top + fade_w * 0.5, at.y);
}

// The fog's thickness at `at`: the drifting noise, thinning with height.
fn fog_sigma(at: vec3<f32>) -> f32 {
    let scale = max(p.height.y, 1.0);
    let up = exp(clamp(-(at.y - p.height.x) / scale, -6.0, 0.0)) * height_fog_feather(at);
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
        let scale = max(p.height.y, 1.0);
        let a = dir.y / scale;
        let base = exp(clamp(-(p.eye.y - p.height.x) / scale, -6.0, 0.0));
        var along = dist;
        if abs(a) > 1.0e-5 {
            // Never thicker than level fog: the water draws no depth, so a ray
            // may end on the lake bed far below the floor.
            along = min((1.0 - exp(-a * dist)) / a, dist);
        }
        let above = smoothstep(p.height.x, p.height.x + scale, p.eye.y);
        let top_fade = mix(1.0, height_fog_feather(world), above);
        let tau = p.fog * (0.35 + 1.1 * haze(world.xz, vec2<f32>(380.0, 140.0))) * base * along * top_fade / max(p.reach * 0.35, 1.0);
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
            share = k;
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
        let d = textureLoad(depth, n, 0).r;
        if d >= 0.99999 {
            return 1.0e9;
        }
        widest = max(widest, abs(length(world_at(vec2<f32>(n) + 0.5, dims, d) - p.eye) - range));
    }
    return widest;
}

// Reconstruct a view-facing world-space surface normal from depth using the
// closest neighbor on each axis to avoid bleeding across silhouettes.
fn surface_normal(world: vec3<f32>, spx: vec2<i32>, dims: vec2<f32>, dist: f32) -> vec3<f32> {
    let top = vec2<i32>(dims) - vec2<i32>(1);
    let p_l = clamp(spx + vec2<i32>(-1, 0), vec2<i32>(0), top);
    let p_r = clamp(spx + vec2<i32>(1, 0), vec2<i32>(0), top);
    let p_u = clamp(spx + vec2<i32>(0, -1), vec2<i32>(0), top);
    let p_d = clamp(spx + vec2<i32>(0, 1), vec2<i32>(0), top);
    let z_l = textureLoad(depth, p_l, 0).r;
    let z_r = textureLoad(depth, p_r, 0).r;
    let z_u = textureLoad(depth, p_u, 0).r;
    let z_d = textureLoad(depth, p_d, 0).r;

    var dx = vec3<f32>(0.0);
    var has_x = false;
    let w_l = world_at(vec2<f32>(p_l) + 0.5, dims, z_l);
    let w_r = world_at(vec2<f32>(p_r) + 0.5, dims, z_r);
    let dl_ok = z_l < 0.99999;
    let dr_ok = z_r < 0.99999;
    if dl_ok && dr_ok {
        let dl = abs(length(w_l - p.eye) - dist);
        let dr = abs(length(w_r - p.eye) - dist);
        dx = select(w_r - world, world - w_l, dl < dr);
        has_x = true;
    } else if dr_ok {
        dx = w_r - world;
        has_x = true;
    } else if dl_ok {
        dx = world - w_l;
        has_x = true;
    }

    var dy = vec3<f32>(0.0);
    var has_y = false;
    let w_u = world_at(vec2<f32>(p_u) + 0.5, dims, z_u);
    let w_d = world_at(vec2<f32>(p_d) + 0.5, dims, z_d);
    let du_ok = z_u < 0.99999;
    let dd_ok = z_d < 0.99999;
    if du_ok && dd_ok {
        let du = abs(length(w_u - p.eye) - dist);
        let dd = abs(length(w_d - p.eye) - dist);
        dy = select(w_d - world, world - w_u, du < dd);
        has_y = true;
    } else if dd_ok {
        dy = w_d - world;
        has_y = true;
    } else if du_ok {
        dy = world - w_u;
        has_y = true;
    }

    if !has_x || !has_y {
        return vec3<f32>(0.0);
    }
    let raw = cross(dy, dx);
    let len = length(raw);
    if len < 1.0e-5 {
        return vec3<f32>(0.0);
    }
    var n = raw / len;
    if dot(n, p.eye - world) < 0.0 {
        n = -n;
    }
    return n;
}

// Lightweight depth-based SSAO (0..AO_MAX) using a golden-angle disc rotated
// by IGN dithering. Darkens contact creases regardless of direct sun light,
// with smooth distance range falloff to prevent halos across silhouettes.
fn ambient_occlusion(world: vec3<f32>, px: vec2<f32>, dims: vec2<f32>) -> f32 {
    let samples = i32(p.cfg.w);
    if samples <= 0 {
        return 0.0;
    }
    let dist = length(world - p.eye);
    let fade = 1.0 - smoothstep(0.08 * p.reach, 0.30 * p.reach, dist);
    if fade <= 0.0 {
        return 0.0;
    }
    let n = surface_normal(world, vec2<i32>(px), dims, dist);
    if dot(n, n) < 0.5 {
        return 0.0;
    }
    let top = vec2<i32>(dims) - vec2<i32>(1);
    // Steep faces (normal near horizontal) need a wider angle threshold, or
    // depth noise along the face darkens it into lines.
    let steep = 1.0 - smoothstep(0.35, 0.75, abs(n.y));
    let bias = AO_BIAS + AO_STEEP_BIAS * steep;
    // camera::projection has vertical half-angle tangent 0.6 (1 / 1.2 ≈ 0.8333).
    let r_px = clamp(AO_RADIUS / max(dist, 16.0) * (dims.y * 0.833333), 3.0, 28.0);
    let rot = ign(px) * TWO_PI;
    var occ = 0.0;
    for (var i = 0; i < samples; i++) {
        let f = (f32(i) + 0.5) / f32(samples);
        let angle = rot + f32(i) * GOLDEN_ANGLE;
        let rad = sqrt(f) * r_px;
        let off = vec2<f32>(cos(angle), sin(angle)) * rad;
        let spx = clamp(vec2<i32>(px + off), vec2<i32>(0), top);
        let sz = textureLoad(depth, spx, 0).r;
        if sz >= 0.99999 {
            continue;
        }
        // Cut-out foliage (scene alpha 0) and local first-person legs (0.75, see
        // model.wgsl fs_opaque_no_ao) do not cast SSAO; opaque surfaces write 1.
        if textureLoad(scene, spx, 0).a < 0.9 {
            continue;
        }
        let sw = world_at(vec2<f32>(spx) + 0.5, dims, sz);
        let v = sw - world;
        let v_len = length(v);
        if v_len < 1.0e-3 {
            continue;
        }
        let n_dot_v = dot(n, v / v_len);
        // Smooth angle threshold suppresses shallow terrain quad seams and
        // camera-move jitter while still grounding vertical contact corners.
        let angle_occ = smoothstep(bias, 1.0, n_dot_v);
        let range_w = 1.0 - smoothstep(AO_RADIUS * 0.35, AO_RADIUS * 1.8, v_len);
        occ += angle_occ * range_w;
    }
    return clamp((occ / f32(samples)) * AO_STRENGTH, 0.0, AO_MAX) * fade;
}

// Attenuation multiplier [0, 1] for screen-space shadows (SSAO and contact
// shadows) so they do not punch dark dashes through thick fog or baked
// distance haze (including fog-zone maps where `p.fog` is scaled down).
fn shadow_fog_atten(world: vec3<f32>, dist: f32) -> f32 {
    let fog_len = max(p.reach * 0.35, 1.0);
    let near = 1.0 - exp(-dist / fog_len);
    var thick = 0.0;
    if p.fog > 0.0 {
        let up = exp(clamp(-(world.y - p.height.x) / max(p.height.y, 1.0), -6.0, 0.0));
        // Weight above raw `p.fog` because fog-zone maps scale `p.fog` down
        // while terrain/models already have heavy fog baked in before this pass.
        thick = max(thick, clamp(p.fog * 2.0 * near * up, 0.0, 1.0));
    }
    if p.dust > 0.0 {
        thick = max(thick, clamp(p.dust * 1.5 * near, 0.0, 1.0));
    }
    let dist_fog = smoothstep(0.15 * p.reach, 0.50 * p.reach, dist);
    let combined = max(thick, dist_fog);
    return 1.0 - smoothstep(0.15, 0.70, combined);
}

// How much of the sun's (or the moon's) light a short march from `world`
// toward it finds hidden behind what the frame shows: small things the
// cascades miss. 0..1, fading with distance from the eye.
fn contact_shadow(world: vec3<f32>, px: vec2<f32>, dims: vec2<f32>) -> f32 {
    let steps = i32(p.cfg.x);
    let dist = length(world - p.eye);
    let fade_near = min(0.1 * p.reach, CONTACT_FADE_NEAR);
    let fade_far = min(0.35 * p.reach, CONTACT_FADE_FAR);
    let fade = 1.0 - smoothstep(fade_near, max(fade_far, fade_near + 1.0), dist);
    if fade <= 0.0 {
        return 0.0;
    }
    // Along a silhouette (a bank, a bed's edge seen through the water, which
    // writes no depth) the march reads the wrong surface and the result
    // flickers as the view moves: fade it out over a depth jump.
    let spx0 = vec2<i32>(px);
    let edge = 0.02 * dist + 24.0;
    let own = 1.0 - smoothstep(edge, 2.0 * edge, depth_step(spx0, dims, dist));
    if own <= 0.0 {
        return 0.0;
    }
    // Increase depth-bias and thickness tolerance on shallow/grazing slopes to
    // suppress distant terrain self-occlusion dashes.
    let n = surface_normal(world, spx0, dims, dist);
    let view_dir = (p.eye - world) / max(dist, 1.0e-4);
    let valid = dot(n, n) >= 0.5;
    let ndotv = select(0.0, max(dot(n, view_dir), 0.0), valid);
    let grazing = 1.0 - smoothstep(0.08, 0.35, ndotv);
    // A surface turned from the light is in its own shade, which the cascades
    // already hold: the march fades out as the light reaches it. Without a
    // normal the surface counts as lit.
    let ndl = select(1.0, dot(n, p.to_light), valid);
    let lit = smoothstep(0.0, 0.2, ndl);
    if lit <= 0.0 {
        return 0.0;
    }
    let light_graze = 1.0 - smoothstep(0.05, 0.4, ndl);
    // Interleaved gradient noise: a steadier step offset than a per-pixel hash.
    let jitter = ign(px);
    let slack = 6.0 + dist * 0.015 + grazing * CONTACT_SLOPE_BIAS + light_graze * CONTACT_LIGHT_SLACK;
    let thick = CONTACT_THICK + grazing * CONTACT_SLOPE_THICK;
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
        // Rays fade toward the screen edges rather than cutting off at them.
        let edge_w = smoothstep(0.0, CONTACT_EDGE, min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y)));
        let spx = vec2<i32>(uv * dims);
        let d = textureLoad(depth, spx, 0).r;
        if d >= 0.99999 {
            continue;
        }
        // Cut-out foliage (scene alpha 0) is too thin to shade the ground.
        if textureLoad(scene, spx, 0).a < 0.5 {
            continue;
        }
        let seen = world_at(vec2<f32>(spx) + 0.5, dims, d);
        let behind = length(at - p.eye) - length(seen - p.eye);
        if behind > slack && behind < slack + thick {
            // An occluder's own edge is as unreliable as the pixel's.
            let r = length(seen - p.eye);
            let solid = 1.0 - smoothstep(edge, 2.0 * edge, depth_step(spx, dims, r));
            // Held weapons and the local legs sit at the near plane: not the scene.
            let near_w = smoothstep(OCCLUDER_NEAR, 2.0 * OCCLUDER_NEAR, r);
            let thick_w = 1.0 - smoothstep(slack + thick * 0.45, slack + thick, behind);
            hit = max(hit, (1.0 - t) * solid * edge_w * near_w * thick_w);
        }
    }
    return hit * fade * own * lit;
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
    if textureLoad(depth, px, 0).r < 0.99999 {
        return 0.0;
    }
    let c = textureLoad(scene, px, 0).rgb;
    let luma = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    return max(luma - THRESHOLD, 0.0) / (1.0 - THRESHOLD);
}

// Narkowicz 2015 ACES filmic approximation, blended with a C1-continuous
// soft-shouldered base so highlights roll off smoothly and bright clouds
// retain detail without crushing shadows or washing out the palette.
fn filmic_tonemap(c: vec3<f32>) -> vec3<f32> {
    let x = max(c, vec3<f32>(0.0));
    let mapped = (x * (2.51 * x + 0.03)) / max(x * (2.43 * x + 0.59) + 0.14, vec3<f32>(1.0e-5));
    let over = max(x - vec3<f32>(FILMIC_SHOULDER), vec3<f32>(0.0));
    let room = 1.0 - FILMIC_SHOULDER;
    let soft_base = min(x, vec3<f32>(FILMIC_SHOULDER)) + over / (vec3<f32>(1.0) + over / room);
    return mix(
        clamp(soft_base, vec3<f32>(0.0), vec3<f32>(1.0)),
        clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)),
        FILMIC_STRENGTH,
    );
}

// The filmic tone map, at the tiers that run it (Standard and High); Low keeps
// the frame's own values.
fn tone_map(c: vec3<f32>) -> vec3<f32> {
    return select(c, filmic_tonemap(c), p.height.z > 0.5);
}

// 5-tap Contrast-Adaptive Sharpening (CAS) residual computed from the bound
// `scene` texture in filmic-mapped space, then added to the fully composited
// center pixel. Skipped on sky pixels and across sky silhouettes to avoid
// sharpening sky gradients or introducing edge halos.
fn apply_cas(composited: vec3<f32>, raw_c: vec3<f32>, px: vec2<i32>, dims: vec2<f32>, z: f32) -> vec3<f32> {
    if z >= 0.99999 {
        return clamp(composited, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    let top = max(vec2<i32>(dims) - vec2<i32>(1), vec2<i32>(0));
    let p_n = clamp(px + vec2<i32>(0, -1), vec2<i32>(0), top);
    let p_s = clamp(px + vec2<i32>(0, 1), vec2<i32>(0), top);
    let p_w = clamp(px + vec2<i32>(-1, 0), vec2<i32>(0), top);
    let p_e = clamp(px + vec2<i32>(1, 0), vec2<i32>(0), top);

    let sky_edge = textureLoad(depth, p_n, 0).r >= 0.99999
        || textureLoad(depth, p_s, 0).r >= 0.99999
        || textureLoad(depth, p_w, 0).r >= 0.99999
        || textureLoad(depth, p_e, 0).r >= 0.99999;
    if sky_edge {
        return clamp(composited, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    let cc = tone_map(raw_c);
    let a = tone_map(textureLoad(scene, p_n, 0).rgb);
    let b = tone_map(textureLoad(scene, p_w, 0).rgb);
    let d = tone_map(textureLoad(scene, p_e, 0).rgb);
    let e = tone_map(textureLoad(scene, p_s, 0).rgb);

    let mn = min(min(a, b), min(min(cc, d), e));
    let mx = max(max(a, b), max(max(cc, d), e));
    let amp = sqrt(clamp(min(mn, vec3<f32>(1.0) - mx) / max(mx, vec3<f32>(1.0e-5)), vec3<f32>(0.0), vec3<f32>(1.0)));

    let peak = -1.0 / mix(8.0, 5.0, clamp(CAS_SHARPNESS, 0.0, 1.0));
    let w = amp * peak;
    let denom = max(vec3<f32>(1.0) + 4.0 * w, vec3<f32>(1.0e-5));
    let delta = clamp(
        (w * (a + b + d + e - 4.0 * cc)) / denom,
        vec3<f32>(-CAS_MAX_DELTA),
        vec3<f32>(CAS_MAX_DELTA),
    );
    return clamp(composited + delta, vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(pos.xy);
    let raw_c = textureLoad(scene, px, 0);
    var c = raw_c;
    let dims0 = vec2<f32>(textureDimensions(scene));
    let z = textureLoad(depth, px, 0).r;
    // How much fog lies over this pixel, for the rays.
    var fog_share = 0.0;
    // Cut-out foliage (alpha 0, model.wgsl) takes no screen-space occlusion or
    // sharpening: its depth is thin leaves, not a surface.
    let cutout = raw_c.a < 0.5;
    if z < 0.99999 && !cutout && (p.cfg.w > 0.5 || p.cfg.x > 0.5) {
        let world = world_at(pos.xy, dims0, z);
        let fog_atten = shadow_fog_atten(world, length(world - p.eye));
        if fog_atten > 0.0 {
            if p.cfg.w > 0.5 {
                let ao = ambient_occlusion(world, pos.xy, dims0) * fog_atten;
                c = vec4<f32>(c.rgb * (1.0 - ao), c.a);
            }
            if p.cfg.x > 0.5 {
                let k = contact_shadow(world, pos.xy, dims0) * fog_atten;
                c = vec4<f32>(c.rgb * (1.0 - p.contact * k), c.a);
            }
        }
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
        let dither = ign(pos.xy);
        let step = (p.sun - uv) * (DENSITY / f32(STEPS));
        var at = uv + step * dither;
        var weight = pow(DECAY, dither);
        var sum = 0.0;
        for (var i = 0; i < STEPS; i++) {
            sum += light_at(at, dims) * weight;
            at += step;
            weight *= DECAY;
        }
        // The rays read stronger where the fog lies thick, and the sky's own
        // haze counts for it at the far end.
        var gain = 1.0;
        if p.cfg.z > 0.5 {
            gain = 0.75 + 1.2 * max(fog_share, select(0.0, 0.2 + 0.6 * p.fog, z >= 0.99999));
        }
        // Soft-knee compression with an additive cap and bright-sky attenuation
        // so shafts stay visible without blowing bright skyboxes out to white.
        let raw_rays = (sum / f32(STEPS)) * p.strength * gain;
        let ray_mag = min(raw_rays / (1.0 + raw_rays * RAYS_COMPRESS), RAYS_MAX_ADD);
        let base_luma = dot(c.rgb, vec3<f32>(0.299, 0.587, 0.114));
        let glare_atten = mix(1.0, 0.45, smoothstep(0.55, 1.0, base_luma));
        c = vec4<f32>(c.rgb + TINT * (ray_mag * glare_atten), c.a);
    }
    let mapped = tone_map(c.rgb);
    var sharpened = clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0));
    if !cutout {
        sharpened = apply_cas(mapped, raw_c.rgb, px, dims0, z);
    }
    // Tiny ±0.5/255 IGN dither to eliminate 8-bit banding in sky/sun gradients,
    // at the tiers that tone map.
    let out_dither = select(0.0, (ign(pos.xy) - 0.5) / 255.0, p.height.z > 0.5);
    let final_rgb = clamp(sharpened + vec3<f32>(out_dither), vec3<f32>(0.0), vec3<f32>(1.0));
    // Opaque on screen: the scene's alpha is the cut-out tag (model.wgsl).
    return vec4<f32>(final_rgb, 1.0);
}

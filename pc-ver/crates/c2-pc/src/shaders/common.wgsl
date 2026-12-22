struct Globals {
    view_proj: mat4x4<f32>,
    proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    fog_color: vec4<f32>,
    // x: fog start, y: fog end (world units), z: desaturated night 0..1
    // (PC option `desaturated_night`).
    fog: vec4<f32>,
    // x: night vision blend (0..1), y: time in seconds, z: brightness factor, w: ambient light
    misc: vec4<f32>,
    // xyz: dawn/day/night blend, w: dynamic-time stars enabled.
    daylight: vec4<f32>,
    // xyz: camera forward, w: flashlight mode (0 off, 1 broad, 2 narrow).
    torch: vec4<f32>,
    // xyz: what the water over the camera lets through of the ground's colour
    // (PC option `modern_water_tint`; ones otherwise), w: Overhauled
    // graphics' water look on (`pretty_water`).
    water: vec4<f32>,
    // xyz: direction to the sun (world), w: sky glow on (PC option
    // `modern_sky_glow`).
    sun: vec4<f32>,
    // xyz: direction to the moon, w: Overhauled graphics' look on
    // (`overhauled`).
    moon: vec4<f32>,
    // The water's mirror (PC option `pretty_water`). x: the water
    // level mirrored, y: on, zw: one over the frame's size in pixels.
    reflect: vec4<f32>,
    // Script mods' weather (c2-pc look.rs), all zero without one.
    // xyz: the sun's light on the world, a factor; w: on (1).
    lit: vec4<f32>,
    // xyz: the shadows', a factor; w: clouds over the whole sky, 0..1.
    shade: vec4<f32>,
    // The sky plane's colour and opacity, factors.
    sky_k: vec4<f32>,
    // x: the clouds' scroll in ms (0..131072), in place of the clock's.
    look: vec4<f32>,
};

// A script mod's weather is on (`g.lit` and the fields after it).
fn look_on() -> bool {
    return g.lit.w > 0.5;
}

@group(0) @binding(0) var<uniform> g: Globals;

// Overhauled graphics' look (c2-pc rt.rs: `Look`). Off, the shaders give the
// output they gave without it. Uniform, so derivatives are allowed under it.
fn overhauled() -> bool {
    return g.moon.w > 0.5;
}

// Its water look, which needs the Pretty water setting as well.
fn pretty_water() -> bool {
    return g.water.w > 0.5;
}

// RT MODE's cascaded shadow maps (`render/shadow_map.rs`); strength 0 (the
// default, and in the shadow passes themselves) leaves the light as it is.
struct Shadow {
    // Per cascade: world to the light's clip space (orthographic).
    vp: array<mat4x4<f32>, 3>,
    // x: how dark a full shadow is (0 off), y: one over the map's size,
    // z: how far from the middle of the last cascade the fade out starts.
    params: vec4<f32>,
    // xyz: toward the light.
    dir: vec4<f32>,
    // Per cascade: the depth bias (clip space) and the push toward the
    // light (world units).
    bias: vec4<f32>,
    push: vec4<f32>,
    // Per cascade: the depth range of the map and one texel, world units.
    range: vec4<f32>,
    texel: vec4<f32>,
    // Soft shadows (PCSS): x, y: blocker search and filter taps (0: four
    // fixed taps), z: the light's size as a tangent, w: widest filter, texels.
    pcss: vec4<f32>,
};

@group(0) @binding(3) var<uniform> shadow: Shadow;
@group(0) @binding(4) var shadow_map: texture_depth_2d_array;
@group(0) @binding(5) var shadow_cmp: sampler_comparison;
// Procedural 256x256 seamless grayscale micro-detail noise (generated on CPU at startup).
@group(0) @binding(6) var detail_tex: texture_2d<f32>;
@group(0) @binding(7) var detail_samp: sampler;
// `shadow_map` again, as plain floats: GLSL cannot `textureLoad` a depth
// texture, and the PCSS blocker search needs the stored depths.
@group(0) @binding(8) var shadow_depth: texture_2d_array<f32>;

// Distance fade for micro-detail texturing: full up to ~3m (200 world units),
// smoothly faded out by 15m (960 world units) to prevent distant shimmer.
const DETAIL_FADE_NEAR: f32 = 200.0;
const DETAIL_FADE_FAR: f32 = 960.0;
const DETAIL_TEXEL: f32 = 1.0 / 256.0;
// Grazing-angle fade (dot(N, V)): prevents distant/sloped terrain crawling.
const DETAIL_ANGLE_LO: f32 = 0.15;
const DETAIL_ANGLE_HI: f32 = 0.50;

struct DetailMod {
    rgb: vec3<f32>,
    light: f32,
};

// Samples the tiled seamless noise texture and uses its screen-space gradient
// to gently perturb the surface normal toward the sun before `surface_light()`.
// Overhauled graphics only; otherwise the colour and light pass unchanged.
// Note: `textureSample`, `dpdx`, and `dpdy` depend on no per-pixel condition
// so this helper stays valid in WGSL uniform control flow on all backends.
// `smooth_n` is the surface's own outward normal (the ground's); zero takes
// the triangle's, from the derivatives.
fn apply_detail(
    rgb: vec3<f32>,
    light: f32,
    world: vec3<f32>,
    uv: vec2<f32>,
    dist: f32,
    smooth_n: vec3<f32>,
) -> DetailMod {
    if (!overhauled()) {
        return DetailMod(rgb, light);
    }
    let d0 = textureSample(detail_tex, detail_samp, uv).r;
    let dx = textureSample(detail_tex, detail_samp, uv + vec2<f32>(DETAIL_TEXEL, 0.0)).r - d0;
    let dy = textureSample(detail_tex, detail_samp, uv + vec2<f32>(0.0, DETAIL_TEXEL)).r - d0;
    let dp1 = dpdx(world);
    let dp2 = dpdy(world);
    let duv1 = dpdx(uv);
    let duv2 = dpdy(uv);

    let fade = 1.0 - smoothstep(DETAIL_FADE_NEAR, DETAIL_FADE_FAR, dist);
    var grain = 1.0;
    var light_mod = 1.0;
    if (fade > 0.001) {
        let smoothed = has_normal(smooth_n);
        var n = select(cross(dp1, dp2), smooth_n, smoothed);
        let n_len = length(n);
        if (n_len > 1e-6) {
            n = n / n_len;
            let view_vec = g.cam_pos.xyz - world;
            // A triangle's normal may point either way; a supplied one is
            // outward already.
            if (!smoothed && dot(n, view_vec) < 0.0) {
                n = -n;
            }
            let view_len = length(view_vec);
            let ndotv = select(0.0, max(dot(n, view_vec / view_len), 0.0), view_len > 1e-5);
            let eff_fade = fade * smoothstep(DETAIL_ANGLE_LO, DETAIL_ANGLE_HI, ndotv);
            // Subtle albedo micro-variation centered at 1.0 (+/- ~6% at full strength).
            grain = 1.0 + (d0 - 0.5) * 0.12 * eff_fade;
            if (eff_fade > 0.001) {
                let det = duv1.x * duv2.y - duv1.y * duv2.x;
                if (abs(det) > 1e-8) {
                    let inv_det = 1.0 / det;
                    let t = (dp1 * duv2.y - dp2 * duv1.y) * inv_det;
                    let b = (dp2 * duv1.x - dp1 * duv2.x) * inv_det;
                    // Into the plane of `n`, so a smooth normal's tangents
                    // do not crease at triangle edges.
                    let tp = t - n * dot(n, t);
                    let bp = b - n * dot(n, b);
                    let tl = length(tp);
                    let bl = length(bp);
                    if (tl > 1e-6 && bl > 1e-6) {
                        let tu = tp / tl;
                        let bu = bp / bl;
                        let n_pert = normalize(n + (tu * dx + bu * dy) * (1.6 * eff_fade));
                        let sun_len = length(g.sun.xyz);
                        if (sun_len > 1e-4) {
                            let sun_dir = g.sun.xyz / sun_len;
                            let delta = dot(n_pert, sun_dir) - dot(n, sun_dir);
                            light_mod = clamp(1.0 + delta * 0.30, 0.90, 1.10);
                        }
                    }
                }
            }
        }
    }

    return DetailMod(clamp(rgb * grain, vec3<f32>(0.0), vec3<f32>(1.0)), light * light_mod);
}

// Whether a normal was supplied (zero: none).
fn has_normal(n: vec3<f32>) -> bool {
    return dot(n, n) > 0.25;
}

// Point `k` of `n` on a unit disc (a sunflower spiral turned by `rot`).
fn disc(k: i32, n: i32, rot: f32) -> vec2<f32> {
    let a = f32(k) * 2.3999632 + rot;
    return vec2<f32>(cos(a), sin(a)) * sqrt((f32(k) + 0.5) / f32(n));
}

// Four taps around `uv`, each already a 2x2 comparison.
fn four_taps(uv: vec2<f32>, z: f32, i: i32) -> f32 {
    let texel = shadow.params.y;
    var lit = 0.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2<f32>(select(-0.5, 0.5, (k & 1) == 1), select(-0.5, 0.5, (k & 2) == 2)) * texel;
        lit += textureSampleCompareLevel(shadow_map, shadow_cmp, uv + o, i, z);
    }
    return lit * 0.25;
}

// An angle from an integer hash of the point in 2-unit steps, on all three
// axes: stays put as the camera moves, and is as fine at the far side of the
// map and on a cliff as anywhere. The half step keeps level ground (heights
// in whole multiples of 64) away from a step's edge.
fn grain_angle(world: vec3<f32>) -> f32 {
    let q = bitcast<vec3<u32>>(vec3<i32>(floor(world * 0.5 + 0.5)));
    var h = (q.x * 1597334673u) ^ (q.y * 3812015801u) ^ (q.z * 2798796415u);
    h = (h ^ (h >> 16u)) * 2146121005u;
    h = h ^ (h >> 15u);
    return f32(h >> 8u) * (6.2831853 / 16777216.0);
}

// Percentage-closer soft shadows: the blockers' mean depth within a search
// disc sets how wide the filter is (a blocker far above the ground gives a wide
// penumbra, one touching it a sharp edge), then the filter is taken over that
// disc. The disc is turned by a hash of the point, so the grain holds still.
// A search that finds no blocker (it can step between sparse leaves) takes the
// four taps instead.
fn soft_lit(world: vec3<f32>, uv: vec2<f32>, z: f32, i: i32) -> f32 {
    let texel = shadow.params.y;
    let rot = grain_angle(world);
    let dims = vec2<f32>(textureDimensions(shadow_depth).xy);
    let top = vec2<i32>(dims) - vec2<i32>(1);
    let blockers = i32(shadow.pcss.x);
    let search = shadow.pcss.w;
    var sum = 0.0;
    var found = 0.0;
    for (var k = 0; k < blockers; k++) {
        let at = vec2<i32>((uv + disc(k, blockers, rot) * search * texel) * dims);
        let d = textureLoad(shadow_depth, clamp(at, vec2<i32>(0), top), i, 0).r;
        if (d < z) {
            sum += d;
            found += 1.0;
        }
    }
    if (found < 0.5) {
        return four_taps(uv, z, i);
    }
    let gap = (z - sum / found) * shadow.range[i];
    let width = clamp(gap * shadow.pcss.z / shadow.texel[i], 1.0, search);
    let taps = i32(shadow.pcss.y);
    var lit = 0.0;
    for (var k = 0; k < taps; k++) {
        lit += textureSampleCompareLevel(shadow_map, shadow_cmp, uv + disc(k, taps, rot + 1.7) * width * texel, i, z);
    }
    return lit / f32(taps);
}

// The narrowest band, in map UV, over which a cascade hands over to the next.
const CASCADE_BLEND: f32 = 0.05;

// How much of the sun's (or the moon's) light reaches `world`, 1 lit down to
// `1 - strength` in the shadow, from the first cascade that holds the point,
// blended into the next towards its edge. `n` is the surface's unit normal.
//
// The point is looked up pushed off the surface along `n`: by `push`, and on a
// slope to the light by up to `reach` texels more, which clears the depth a
// filter that wide sees on the surface itself (`reach * tan` of the slope
// along the light). The soft filter's search is `pcss.w` texels wide; half of
// it is enough, as a blocker on the receiver itself only narrows the filter.
// `abs` gives both sides of a leaf the same bias.
fn shadow_light(world: vec3<f32>, n: vec3<f32>) -> f32 {
    let strength = shadow.params.x;
    if (strength <= 0.0) {
        return 1.0;
    }
    let texel = shadow.params.y;
    let soft = shadow.pcss.y > 0.5;
    let ndotl = min(abs(dot(n, shadow.dir.xyz)), 1.0);
    let slope = sqrt(1.0 - ndotl * ndotl);
    let reach = select(1.0, max(shadow.pcss.w * 0.5, 1.0), soft);
    // Far enough in that the filter stays on the map.
    let edge = (shadow.pcss.w + 1.0) * texel;
    let band = max(edge, CASCADE_BLEND);
    // The shading so far, the weight not yet taken and the last shading read.
    var sum = 0.0;
    var left = 1.0;
    var last = 0.0;
    for (var i = 0; i < 3; i++) {
        let at = world + n * (shadow.push[i] + shadow.texel[i] * reach * slope);
        let c = shadow.vp[i] * vec4<f32>(at, 1.0);
        let uv = vec2<f32>(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5);
        let near_edge = min(uv, vec2<f32>(1.0) - uv);
        let inside = min(near_edge.x, near_edge.y) - edge;
        if (inside < 0.0 || c.z < 0.0 || c.z > 1.0) {
            continue;
        }
        let z = c.z - shadow.bias[i] * mix(2.0, 0.5, ndotl);
        var lit = 0.0;
        if (soft) {
            lit = soft_lit(world, uv, z, i);
        } else {
            lit = four_taps(uv, z, i);
        }
        var k = strength;
        var w = smoothstep(0.0, band, inside);
        if (i == 2) {
            let r = max(abs(c.x), abs(c.y));
            k *= 1.0 - smoothstep(shadow.params.z, 1.0, r);
            w = 1.0;
        }
        last = k * (1.0 - lit);
        sum += left * w * last;
        left *= 1.0 - w;
        if (left <= 0.0) {
            break;
        }
    }
    // With no further cascade to blend into, what was read stands.
    if (left < 1.0) {
        return 1.0 - sum / (1.0 - left);
    }
    return 1.0 - last;
}

// The world's colour faded into the distance fog. Desaturated night (PC
// option, the modernized Modder's Edition's night without night vision,
// terrain.frag / model.frag): 60% towards grey and half as bright, on the
// world only, before the fade (theirs after it), so the far ground still
// meets the sky.
fn fogged(rgb: vec3<f32>, dist: f32) -> vec3<f32> {
    var c = rgb;
    let night = g.fog.z;
    if (night > 0.0) {
        let grey = dot(c, vec3<f32>(0.299, 0.587, 0.114));
        c = mix(c, vec3<f32>(grey), 0.6 * night) * mix(1.0, 0.5, night);
    }
    let f = clamp((dist - g.fog.x) / max(g.fog.y - g.fog.x, 1.0), 0.0, 1.0);
    return mix(c, g.fog_color.rgb, f);
}

// Resources.cpp: BrightenTexture: each 5-bit channel * (OptBrightness + 128)
// >> 8, capped; at night B = G >> 3, R = G >> 3.
fn grade_texel(c0: vec3<f32>) -> vec3<f32> {
    let c = min(floor(round(c0 * 31.0) * g.misc.z + 0.001) / 31.0, vec3<f32>(1.0));
    let lo = floor(c.g * 31.0 / 8.0) / 31.0;
    return mix(c, vec3<f32>(lo, c.g, lo), g.misc.x);
}

fn texel(c: vec3<f32>) -> vec3<f32> {
    return grade_texel(c) * g.misc.w;
}

// A camera-mounted light: broad 20-cell (80m) or narrow 40-cell (160m) beam.
// Depth testing still occludes geometry; no additional shadow-map pass.
fn surface_light(c: vec3<f32>, light: f32, world: vec3<f32>) -> vec3<f32> {
    return surface_light_n(c, light, world, vec3<f32>(0.0));
}

// `surface_light` with the surface's own outward normal (the ground's); zero
// takes the triangle's, turned to the light's side so that it does not depend
// on where it is seen from.
fn surface_light_n(c: vec3<f32>, light: f32, world: vec3<f32>, smooth_n: vec3<f32>) -> vec3<f32> {
    // Screen-space derivatives must be evaluated in uniform control flow.
    let dp1 = dpdx(world);
    let dp2 = dpdy(world);
    var n = shadow.dir.xyz;
    if (has_normal(smooth_n)) {
        n = normalize(smooth_n);
    } else {
        let face = cross(dp1, dp2);
        let len = length(face);
        if (len > 1e-6) {
            n = face / len;
            if (dot(n, shadow.dir.xyz) < 0.0) {
                n = -n;
            }
        }
    }
    let offset = world - g.cam_pos.xyz;
    let dist = length(offset);
    let facing = dot(offset / max(dist, 0.001), g.torch.xyz);
    let narrow = g.torch.w > 1.5;
    let cone = smoothstep(select(0.88, 0.97, narrow), select(0.98, 0.995, narrow), facing);
    let falloff = 1.0 - smoothstep(select(1024.0, 2048.0, narrow), select(5120.0, 10240.0, narrow), dist);
    let beam = min(g.torch.w, 1.0) * cone * falloff;
    let lit = grade_texel(c) * max(light * shadow_light(world, n) * g.misc.w, beam);
    if (look_on()) {
        // A script's sun on everything lit.
        return lit * g.lit.xyz;
    }
    return lit;
}

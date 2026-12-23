// Textured models (characters, weapons, RSC objects), instanced.
// Light is a 0..1 multiplier, as D3DTBLEND_MODULATE with a grey vertex colour.

@group(1) @binding(0) var tex: texture_2d_array<f32>;
@group(1) @binding(1) var samp: sampler;
// The ground light, read through `ground_cell(x, y)` (dawn, day and night
// light of a map cell; objects only), which a prelude defines with its
// binding 2: the PC's model_data.wgsl (a texture), the headset's
// model_vr.wgsl (a storage buffer).

// A cell's light as the ground is drawn: never below 64 (Hunt2.cpp).
fn cell_light(x: i32, y: i32) -> f32 {
    let c = ground_cell(clamp(x, 0, 1023), clamp(y, 0, 1023));
    return max(64.0, dot(vec3<f32>(c), g.daylight.xyz));
}

// Game.cpp: GetLandLt2: the light at (x, z), bilinear between every other
// cell's (0..255).
fn ground_light(x: f32, z: f32) -> f32 {
    let xi = i32(max(x, 0.0));
    let zi = i32(max(z, 0.0));
    let cx = (xi / 512) * 2;
    let cy = (zi / 512) * 2;
    let dx = f32(xi % 512);
    let dy = f32(zi % 512);
    let h1 = cell_light(cx, cy);
    let h2 = cell_light(cx + 2, cy);
    let h3 = cell_light(cx + 2, cy + 2);
    let h4 = cell_light(cx, cy + 2);
    return ((h1 * (512.0 - dx) + h2 * dx) * (512.0 - dy) + (h4 * (512.0 - dx) + h3 * dx) * dy)
        / 512.0 / 512.0;
}

struct VIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    // CalcLights: per-vertex sun term for each quarter turn (0..255 units).
    @location(2) vlight: vec4<f32>,
    @location(3) offset: vec3<f32>,
    @location(4) turns: f32,
    @location(5) light: f32,
    @location(6) layer: u32,
    @location(7) dither: f32,
    // Crease-angle smoothed vertex normal in model space; zero falls back to flat dpdx/dpdy.
    @location(8) normal: vec3<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) light: f32,
    @location(2) @interpolate(flat) layer: u32,
    @location(3) dist: f32,
    @location(4) world: vec3<f32>,
    @location(5) @interpolate(flat) dither: f32,
    // Zone fog (fog_zones.wgsl: zone_fog).
    @location(6) zone: vec4<f32>,
    // A script mod's tint (rgb, strength; `layer_tint`).
    @location(7) @interpolate(flat) tint: vec4<f32>,
    // Rotated smooth vertex normal in world space; zero falls back to flat dpdx/dpdy.
    @location(8) normal: vec3<f32>,
};

// A character's tint from a script mod (c2-pc dinos.rs: `tinted_layer`),
// packed into its layer: bit 31 set, the layer in bits 0..11, red, green and
// blue in 4 bits each from bit 12, the strength in 7 bits from bit 24.
const TINTED: u32 = 0x80000000u;

fn layer_tint(layer: u32) -> vec4<f32> {
    if (layer < TINTED) {
        return vec4<f32>(0.0);
    }
    let rgb = vec3<f32>(vec3<u32>(layer >> 12u, layer >> 16u, layer >> 20u) & vec3<u32>(15u)) / 15.0;
    return vec4<f32>(rgb, f32((layer >> 24u) & 127u) / 127.0);
}

// The texel mixed toward a tint (none: as it is).
fn tinted(c: vec4<f32>, tint: vec4<f32>) -> vec4<f32> {
    if (tint.a > 0.0) {
        return vec4<f32>(mix(c.rgb, tint.rgb, tint.a), c.a);
    }
    return c;
}

fn transform(v: VIn) -> VOut {
    let a = v.turns * 1.5707964;
    let c = cos(a);
    let s = sin(a);
    let p = vec3<f32>(v.pos.x * c + v.pos.z * s, v.pos.y, -v.pos.x * s + v.pos.z * c) + v.offset;
    var o: VOut;
    o.clip = g.view_proj * vec4<f32>(p, 1.0);
    o.world = p;
    o.normal = vec3<f32>(v.normal.x * c + v.normal.z * s, v.normal.y, -v.normal.x * s + v.normal.z * c);
    o.uv = v.uv;
    // RenderModel: vertex colour = object light + VLight[VT][v]; a negative
    // light: ground-lit (CalcModelGroundLight: 128 + ground light - 128).
    let vt = u32(v.turns) & 3u;
    if (v.light < 0.0) {
        o.light = clamp(ground_light(p.x, p.z) / 255.0, 0.0, 1.0);
    } else {
        o.light = clamp(v.light + v.vlight[vt] / 255.0, 0.0, 1.0);
    }
    o.layer = v.layer;
    o.tint = layer_tint(v.layer);
    if (v.layer >= TINTED) {
        o.layer = v.layer & 0xfffu;
    }
    o.dither = v.dither;
    o.dist = distance(p, g.cam_pos.xyz);
    return o;
}

// renderd3d.cpp: RenderModel: a model's fog stops at 250 of 255
// (`vFogT` at least 5).
const MODEL_FOG_MAX: f32 = 250.0 / 255.0;

@vertex
fn vs(v: VIn) -> VOut {
    var o = transform(v);
    let f = zone_fog(o.world);
    o.zone = f * (min(f.a, MODEL_FOG_MAX) / max(f.a, 1e-6));
    return o;
}

// First-person weapon: squeeze depth toward the near plane so it always draws
// in front of the world (the original renders it with the z-buffer off) while
// still sorting its own faces correctly.
@vertex
fn vs_near(v: VIn) -> VOut {
    var o = transform(v);
    o.clip.z = o.clip.z * 0.02;
    return o;
}

// Advanced binoculars (render/outline.rs): the model shifted in one of
// eight directions (`dither`: 0..8), in a flat colour (`light`: 0 calm,
// 1 hostile). The shift is a share of the frame's height, so the rim
// keeps its width on screen at any distance or zoom.
const OUTLINE_WIDTH: f32 = 0.005;

@vertex
fn vs_outline(v: VIn) -> VOut {
    var o = transform(v);
    let a = floor(v.dither + 0.5) * 0.7853982;
    // proj[0][0] / proj[1][1]: height over width, for square steps.
    let aspect = g.proj[0][0] / g.proj[1][1];
    o.clip.x = o.clip.x + cos(a) * OUTLINE_WIDTH * aspect * o.clip.w;
    o.clip.y = o.clip.y + sin(a) * OUTLINE_WIDTH * o.clip.w;
    o.light = v.light;
    o.dither = 0.0;
    return o;
}

// Unlit and unfogged, so a rim shows at night and in the haze.
fn outline_colour(hostile: f32) -> vec4<f32> {
    return vec4<f32>(select(vec3<f32>(0.25, 1.0, 0.3), vec3<f32>(1.0, 0.15, 0.1), hostile > 0.5), 1.0);
}

@fragment
fn fs_outline(i: VOut) -> @location(0) vec4<f32> {
    return outline_colour(i.light);
}

@fragment
fn fs_outline_cutout(i: VOut) -> @location(0) vec4<f32> {
    if (textureSample(tex, samp, i.uv, i.layer).a < 0.5) {
        discard;
    }
    return outline_colour(i.light);
}

// 4x4 ordered (Bayer) dither threshold in 0..1 for a pixel: the bits of
// x ^ y and y interleaved, reversed.
fn bayer(p: vec2<f32>) -> f32 {
    let x = u32(p.x) & 3u;
    let y = u32(p.y) & 3u;
    let a = x ^ y;
    let v = ((a & 1u) << 3u) | ((y & 1u) << 2u) | (((a >> 1u) & 1u) << 1u) | ((y >> 1u) & 1u);
    return (f32(v) + 0.5) / 16.0;
}

// Instance::dither: a model handing over to its sprite (PC high-end view).
fn dithered_out(i: VOut) -> bool {
    if (i.dither == 0.0) {
        return false;
    }
    let t = bayer(i.clip.xy);
    return select(t >= -i.dither, (t < i.dither), (i.dither > 0.0));
}

// renderd3d.cpp: d3dFlushBuffer enables alpha testing only for the
// sfOpacity/sfTransparent batch. A shared texture key must not punch holes
// through unflagged solid faces (e.g. the Genesis Dilophosaurus crest).
@fragment
fn fs_opaque(i: VOut) -> @location(0) vec4<f32> {
    let c = tinted(textureSample(tex, samp, i.uv, i.layer), i.tint);
    let d = apply_detail(c.rgb, i.light, i.world, i.uv * 12.0, i.dist, i.normal);
    if (dithered_out(i)) {
        discard;
    }
    return vec4<f32>(fogged(zone_fogged(surface_light_n(d.rgb, d.light, i.world, i.normal), i.zone), i.dist), 1.0);
}

// Opaque geometry that casts screen-space contact shadows but not SSAO (local
// first-person legs). Scene alpha 0.75 sits between the cut-out tag (0) and the
// occluder tag (1): contact shadows accept it (threshold 0.5), SSAO skips it
// (threshold 0.9). The composite and screenshots force output alpha to 1.
@fragment
fn fs_opaque_no_ao(i: VOut) -> @location(0) vec4<f32> {
    let c = tinted(textureSample(tex, samp, i.uv, i.layer), i.tint);
    let d = apply_detail(c.rgb, i.light, i.world, i.uv * 12.0, i.dist, i.normal);
    if (dithered_out(i)) {
        discard;
    }
    return vec4<f32>(fogged(zone_fogged(surface_light_n(d.rgb, d.light, i.world, i.normal), i.zone), i.dist), 0.75);
}

@fragment
fn fs_cutout(i: VOut) -> @location(0) vec4<f32> {
    let c = tinted(textureSample(tex, samp, i.uv, i.layer), i.tint);
    let d = apply_detail(c.rgb, i.light, i.world, i.uv * 12.0, i.dist, i.normal);
    if (c.a < 0.5 || dithered_out(i)) {
        discard;
    }
    // Alpha 0 tags cut-out pixels in the frame (opaque faces write 1). The
    // pipeline does not blend; the composite and screenshots make it opaque.
    return vec4<f32>(fogged(zone_fogged(surface_light_n(d.rgb, d.light, i.world, i.normal), i.zone), i.dist), 0.0);
}

// Depth-only shadow pass for cutout faces: preserves alpha testing without a
// colour attachment.
@fragment
fn fs_shadow_cutout(i: VOut) {
    // Below the colour pass's 0.5, so thin foliage keeps casting from the
    // smaller mip levels.
    if (textureSample(tex, samp, i.uv, i.layer).a < 0.375) {
        discard;
    }
}

// sfTransparent faces: blended at the original's Direct3D alpha, 0x70 in
// the vertex colour times the texel's (`renderd3d.cpp`, `almask`; its 3dfx
// path used 0x80).
@fragment
fn fs_blend(i: VOut) -> @location(0) vec4<f32> {
    let c = tinted(textureSample(tex, samp, i.uv, i.layer), i.tint);
    let d = apply_detail(c.rgb, i.light, i.world, i.uv * 12.0, i.dist, i.normal);
    if (dithered_out(i)) {
        discard;
    }
    return vec4<f32>(fogged(zone_fogged(surface_light_n(d.rgb, d.light, i.world, i.normal), i.zone), i.dist), c.a * (112.0 / 255.0));
}

// Water rings (`RenderWCircles`): added on top (`D3DBLEND_ONE`); the fade is
// folded into the light.
@fragment
fn fs_add(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, i.uv, i.layer);
    return vec4<f32>(texel(c.rgb) * i.light * c.a, 1.0);
}

// VR's fragment entries and ground light for the PC's models (appended to
// common.wgsl and c2-pc's model.wgsl): `fs_opaque`, `fs_cutout` and
// `fs_blend` with the sRGB transfer undone, as in terrain_vr.wgsl.

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

// As `fs_opaque`: solid faces ignore the texture's key, so their black
// texels show.
@fragment
fn fs_opaque_vr(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, i.uv, i.layer);
    return vec4<f32>(to_linear(fogged(texel(c.rgb) * i.light, i.dist)), 1.0);
}

@fragment
fn fs_cutout_vr(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, i.uv, i.layer);
    if (c.a < 0.5) {
        discard;
    }
    return vec4<f32>(to_linear(fogged(texel(c.rgb) * i.light, i.dist)), 1.0);
}

@fragment
fn fs_blend_vr(i: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, i.uv, i.layer);
    return vec4<f32>(to_linear(fogged(texel(c.rgb) * i.light, i.dist)), c.a * 0.5);
}

// The PC's local fog volumes (`c2-pc/src/shaders/fog_zones.wgsl`) need
// bindings the headset's sets do not have; not drawn here yet.
fn zone_fog(p: vec3<f32>) -> vec4<f32> {
    return vec4<f32>(0.0);
}

fn zone_fogged(rgb: vec3<f32>, f: vec4<f32>) -> vec3<f32> {
    return rgb;
}

fn zone_glow(world: vec3<f32>, a: f32) -> vec3<f32> {
    return vec3<f32>(0.0);
}

fn zone_fog_under_water() -> bool {
    return false;
}

// model.wgsl's ground light in the headset: a storage buffer, one cell per
// word, dawn/day/night light in its low three bytes (the PC reads a texture,
// c2-pc model_data.wgsl).
@group(1) @binding(2) var<storage, read> ground: array<u32>;

fn ground_cell(x: i32, y: i32) -> vec3<u32> {
    let w = ground[min(u32(y * 1024 + x), arrayLength(&ground) - 1u)];
    return vec3<u32>(w & 255u, (w >> 8u) & 255u, (w >> 16u) & 255u);
}

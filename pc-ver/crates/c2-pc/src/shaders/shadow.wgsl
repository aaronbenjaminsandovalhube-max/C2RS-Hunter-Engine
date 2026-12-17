// Characters' shadows (renderd3d.cpp: RenderShadowClip): the posed model
// already laid on the ground by the CPU (c2_core::dino::shadow), in flat
// dark triangles, unfogged. render/shadow.rs uses the stencil so that
// where triangles overlap the ground darkens once.

struct VIn {
    // World space.
    @location(0) pos: vec3<f32>,
    // rgb: the model texture's first texel, a: the shadow's opacity.
    @location(1) color: vec4<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
};

// c2_core::dino::shadow::DEPTH_PULL: the same place on screen, tested as if
// 16/16.5 as far from the eye.
const DEPTH_PULL: f32 = 0.969697;
// c2_core::dino::shadow::TINT.
const TINT: f32 = 34.0 / 255.0;

@vertex
fn vs(v: VIn) -> VOut {
    var o: VOut;
    let p = g.cam_pos.xyz + (v.pos - g.cam_pos.xyz) * DEPTH_PULL;
    o.clip = g.view_proj * vec4<f32>(p, 1.0);
    o.color = v.color;
    return o;
}

// A script mod's shadows (c2-pc look.rs): what is left of the ground
// under one is that times their factor (its mean), their colour times it.
fn look_left(a: f32) -> f32 {
    let k = dot(g.shade.xyz, vec3<f32>(1.0 / 3.0));
    return clamp((1.0 - a) * k, 0.0, 1.0);
}

// One ordinary blended pass; the stencil admits a pixel's first triangle only.
@fragment
fn fs_plain(i: VOut) -> @location(0) vec4<f32> {
    if (look_on()) {
        return vec4<f32>(texel(i.color.rgb) * TINT * g.shade.xyz, 1.0 - look_left(i.color.a));
    }
    return vec4<f32>(texel(i.color.rgb) * TINT, i.color.a);
}

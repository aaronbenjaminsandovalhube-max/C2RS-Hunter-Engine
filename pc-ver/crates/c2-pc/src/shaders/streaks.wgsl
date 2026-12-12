// Script mods' rain and lightning (c2-pc render/streaks.rs): thin lines in
// the world, each a quad between two points, its width in screen units
// (two per frame height), so a streak keeps its look at any distance.

struct SIn {
    @builtin(vertex_index) vid: u32,
    @location(0) a: vec3<f32>,
    // The width at `a` and at `b`: a share of the frame's height times two.
    @location(1) wa: f32,
    @location(2) b: vec3<f32>,
    @location(3) wb: f32,
    @location(4) colour: vec4<f32>,
};

struct SOut {
    @builtin(position) clip: vec4<f32>,
    // x: 0 at `a` to 1 at `b`; y: -1 to 1 across.
    @location(0) at: vec2<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) dist: f32,
};

// The projection's near plane (camera.rs).
const NEAR: f32 = 16.0;

@vertex
fn vs(v: SIn) -> SOut {
    var k = array<vec2<f32>, 6>(vec2(0.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(0.0, -1.0), vec2(1.0, 1.0), vec2(0.0, 1.0));
    let c = k[v.vid];
    var o: SOut;
    var ca = g.view_proj * vec4<f32>(v.a, 1.0);
    var cb = g.view_proj * vec4<f32>(v.b, 1.0);
    if (ca.w < NEAR && cb.w < NEAR) {
        o.clip = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        return o;
    }
    // A streak through the near plane: the part in front of it.
    if (ca.w < NEAR) {
        ca = mix(ca, cb, (NEAR - ca.w) / (cb.w - ca.w));
    } else if (cb.w < NEAR) {
        cb = mix(cb, ca, (NEAR - cb.w) / (ca.w - cb.w));
    }
    // Across the line on the screen, square to the frame's pixels.
    let hw = g.proj[0][0] / g.proj[1][1];
    let na = ca.xy / ca.w;
    let nb = cb.xy / cb.w;
    var d = (nb - na) * vec2<f32>(1.0 / hw, 1.0);
    if (length(d) < 1e-6) {
        d = vec2<f32>(0.0, 1.0);
    }
    let across = normalize(vec2<f32>(-d.y, d.x)) * vec2<f32>(hw, 1.0);
    let p = mix(ca, cb, c.x);
    let w = mix(v.wa, v.wb, c.x) * 0.5;
    o.clip = vec4<f32>(p.xy + across * c.y * w * p.w, p.zw);
    o.at = c;
    o.colour = v.colour;
    o.dist = distance(mix(v.a, v.b, c.x), g.cam_pos.xyz);
    return o;
}

// Rain: lit as the world, in the distance fog, soft at its edges and
// fading toward its tail (`b`).
@fragment
fn fs_rain(i: SOut) -> @location(0) vec4<f32> {
    let edge = 1.0 - abs(i.at.y);
    let a = i.colour.a * edge * (1.0 - 0.7 * i.at.x);
    return vec4<f32>(fogged(texel(i.colour.rgb), i.dist), a);
}

// Lightning: light added to the frame, a bright core with a soft glow.
@fragment
fn fs_bolt(i: SOut) -> @location(0) vec4<f32> {
    let x = abs(i.at.y);
    let glow = exp(-x * x * 3.0) * 0.6 + select(0.0, 1.0, x < 0.2);
    return vec4<f32>(i.colour.rgb * i.colour.a * glow, 1.0);
}

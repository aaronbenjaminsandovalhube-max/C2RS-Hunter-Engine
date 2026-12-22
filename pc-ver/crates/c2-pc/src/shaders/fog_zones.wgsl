// Local fog volumes: the map's fog zones (`FogsMap`) and the `.RSC`'s fog
// list, Hunt2.cpp: CalcFogLevel (reference: c2_core::fog::Zones::level).
// Evaluated per vertex like the original's Direct3D vertex fog (the ground
// per map vertex, models per vertex where the original takes one point per
// model and a height gradient: CalcFogLevel_Gradient).

struct FogZones {
    // x: the camera's zone (0: the camera is in no fog, `CAMERAINFOG`),
    // y: zone fog on (the map has zones, the camera is not under water),
    // z: the sun's glow through the fog (PC option `modern_fog_glow`), 0 off,
    // w: 1 under water with the original's fog (PC option
    // `original_underwater_fog`): every point and the camera are in zone 0,
    // which then holds the water's fog (Hunt2.cpp: zone 127).
    frame: vec4<f32>,
    // Per zone: colour (0..1 RGB), the fog's top (world units).
    colour: array<vec4<f32>, 256>,
    // Per zone: x `Transp`, y `FLimit` (of 255), z 1 if the list has it.
    shape: array<vec4<f32>, 256>,
};

// `FogsMap`: 512x512 R8Uint (1x1 zero for none), read with `textureLoad`,
// which every driver allows in the vertex shader (Mesa's r600 has no
// vertex-stage storage buffers).
@group(0) @binding(1) var fog_cells: texture_2d<u32>;
@group(0) @binding(2) var<uniform> fog_zones: FogZones;

// The camera is under water with the original's fog on.
fn zone_fog_under_water() -> bool {
    return fog_zones.frame.w > 0.5;
}

fn fog_zone_at(x: f32, z: f32) -> u32 {
    if (x < 0.0 || z < 0.0) {
        return 0u;
    }
    let cx = u32(x) >> 9u;
    let cz = u32(z) >> 9u;
    if (cx >= 512u || cz >= 512u) {
        return 0u;
    }
    let c = vec2<u32>(cx, cz);
    if (any(c >= textureDimensions(fog_cells))) {
        return 0u;
    }
    let zone = textureLoad(fog_cells, c, 0).r;
    return select(0u, zone, fog_zones.shape[zone].z > 0.5);
}

// Subtle low-frequency world-space noise used to break up the otherwise flat
// horizontal top plane of a fog zone when viewed from above.
const FOG_TOP_NOISE_SCALE: f32 = 1.0 / 1024.0;
const FOG_TOP_NOISE_AMP: f32 = 96.0;
const FOG_TOP_FEATHER: f32 = 256.0;

fn fog_zone_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn fog_zone_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(fog_zone_hash(i), fog_zone_hash(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(fog_zone_hash(i + vec2<f32>(0.0, 1.0)), fog_zone_hash(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

// Two octaves of low-frequency noise in [-1, 1] over world XZ.
fn fog_zone_top_offset(xz: vec2<f32>) -> f32 {
    let q = xz * FOG_TOP_NOISE_SCALE;
    let n = 0.65 * fog_zone_noise(q) + 0.35 * fog_zone_noise(q * 2.13 + vec2<f32>(17.3, 9.2));
    return (n * 2.0 - 1.0) * FOG_TOP_NOISE_AMP;
}

// The zone fog between the camera and `p`: how much of it (a, 0..1) and its
// colour (green only at night, Resources.cpp: `fogRGB &= 0x00FF00` with
// OptDayNight 2) times that, so it interpolates between vertices.
fn zone_fog(p: vec3<f32>) -> vec4<f32> {
    let under = fog_zones.frame.w > 0.5;
    if (fog_zones.frame.y < 0.5 && !under) {
        return vec4<f32>(0.0);
    }
    let camera = u32(fog_zones.frame.x);
    let camera_in = camera != 0u || under;
    var zone = 0u;
    var point_in = true;
    if (!under) {
        zone = fog_zone_at(p.x, p.z);
        if (zone == 0u) {
            if (camera == 0u) {
                return vec4<f32>(0.0);
            }
            zone = camera;
            point_in = false;
        }
    }
    let c = fog_zones.colour[zone];
    let s = fog_zones.shape[zone];
    let eye = g.cam_pos.xyz;
    // Overhauled graphics: modulate the fog top with subtle low-frequency
    // world-space noise (skip when underwater so the original's flat water
    // plane is unchanged).
    let uneven = overhauled() && !under;
    var point_top = c.w;
    var eye_top = c.w;
    if (uneven) {
        point_top += fog_zone_top_offset(p.xz);
        eye_top += fog_zone_top_offset(eye.xz);
    }
    var d = distance(p, eye);
    var fla = (point_top - p.y) / 64.0;
    if (!point_in) {
        fla = min(fla, 0.0);
    }
    var flb = (eye_top - eye.y) / 64.0;
    if (!camera_in) {
        flb = min(flb, 0.0);
    }
    if (fla < 0.0 && flb < 0.0) {
        return vec4<f32>(0.0);
    }
    if (fla < 0.0) {
        d = d * flb / (flb - fla);
        fla = 0.0;
    }
    if (flb < 0.0) {
        d = d * fla / (fla - flb);
        flb = 0.0;
    }
    let t = max(s.x, 1.0);
    let fl = (fla + flb) * (d + t * 0.5) / t;
    // The water's colour is set each frame and stays as it is.
    let rgb = select(mix(c.rgb, vec3<f32>(0.0, c.g, 0.0), g.misc.x), c.rgb, under);
    var a = clamp(min(fl, s.y) / 255.0, 0.0, 1.0);
    // Feather the upper vertical boundary when looking down from above the fog
    // top so ridges do not see a razor-sharp horizontal lid. Inside the fog
    // looking up at peaks (`above` -> 0), keep the full intervening fog.
    if (uneven) {
        let above = smoothstep(eye_top - 128.0, eye_top + 64.0, eye.y);
        let top_feather = smoothstep(0.0, FOG_TOP_FEATHER, point_top - p.y);
        a *= mix(1.0, top_feather, above);
    }
    return vec4<f32>(rgb * a, a);
}

// The original's Direct3D vertex fog: towards the zone's colour by the
// vertex's amount, before the distance fade.
fn zone_fogged(rgb: vec3<f32>, f: vec4<f32>) -> vec3<f32> {
    return rgb * (1.0 - f.a) + f.rgb;
}

// Sun through fog (PC option `modern_fog_glow`, not in the original): the
// modernized Modder's Edition's forward-scatter (terrain.frag), a warm glow
// in the zone fog `a` at `world` when looking towards the sun, added after
// the zone's colour, on the ground only, as there.
fn zone_glow(world: vec3<f32>, a: f32) -> vec3<f32> {
    let strength = fog_zones.frame.z;
    if (strength <= 0.0 || a <= 0.01) {
        return vec3<f32>(0.0);
    }
    let view = normalize(world - g.cam_pos.xyz);
    let scatter = pow(max(dot(view, g.sun.xyz), 0.0), 8.0);
    return vec3<f32>(1.0, 0.85, 0.5) * scatter * strength * a;
}

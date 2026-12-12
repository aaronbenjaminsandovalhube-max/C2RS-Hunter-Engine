//! The Rust side of data the PC's shaders declare (`c2-pc/src/shaders`):
//! `Globals` and the map's records. The headset compiles those shaders, so
//! what it uploads must match them (`shader_data_tests.rs`).

use c2_core::area::{Area, TimeOfDay};
use glam::{Mat4, Vec3};

/// `Globals` in `common.wgsl`, field for field (`GlobalsData` in
/// `c2-pc/src/render.rs`). All floats, so `repr(C)` leaves no padding.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Globals {
    pub view_proj: [f32; 16],
    pub proj: [f32; 16],
    pub cam_pos: [f32; 4],
    pub fog_color: [f32; 4],
    /// Fog start, fog end, desaturated night.
    pub fog: [f32; 4],
    /// Night vision, seconds, brightness, ambient light.
    pub misc: [f32; 4],
    /// Dawn, day and night weights; stars.
    pub daylight: [f32; 4],
    /// Camera forward; flashlight mode.
    pub torch: [f32; 4],
    /// What the water over the camera lets through.
    pub water: [f32; 4],
    /// Direction to the sun; sky glow.
    pub sun: [f32; 4],
    /// Direction to the moon.
    pub moon: [f32; 4],
    /// The water's mirror: level, on, one over the frame's size.
    pub reflect: [f32; 4],
    /// Script mods' weather (the PC's `LookGlobals`): zero, so off.
    pub lit: [f32; 4],
    pub shade: [f32; 4],
    pub sky_k: [f32; 4],
    pub look: [f32; 4],
}

impl Globals {
    /// One eye's globals, as the PC writes them with its optional effects
    /// off: no stars, flashlight, night looks, water tint, sky glow or
    /// reflections (none of them are in VR). `fog_rgb` in gamma space, the
    /// fog ending `far` world units out.
    pub(crate) fn new(
        area: &Area,
        view: Mat4,
        proj: Mat4,
        eye: Vec3,
        fog_rgb: [f32; 3],
        far: f32,
        time_s: f32,
    ) -> Self {
        let [r, g, b] = fog_rgb;
        let [dawn, day, night] = area.time_weights();
        let forward = view.inverse().transform_vector3(Vec3::NEG_Z);
        let towards = |p: [f32; 3]| Vec3::from(p).normalize_or_zero().extend(0.0).to_array();
        Self {
            view_proj: (proj * view).to_cols_array(),
            proj: proj.to_cols_array(),
            cam_pos: eye.extend(1.0).to_array(),
            fog_color: [r, g, b, 1.0],
            fog: [far * 0.6, far, 0.0, 0.0],
            misc: [
                f32::from(u8::from(area.time.night_vision())),
                time_s,
                1.0,
                1.0,
            ],
            daylight: [dawn, day, night, 0.0],
            torch: forward.extend(0.0).to_array(),
            water: [1.0, 1.0, 1.0, 0.0],
            sun: towards(area.time.sun_pos()),
            moon: towards(TimeOfDay::Night.sun_pos()),
            reflect: [0.0; 4],
            lit: [0.0; 4],
            shade: [0.0; 4],
            sky_k: [0.0; 4],
            look: [0.0; 4],
        }
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut v = floats(&self.view_proj);
        for a in [
            &self.proj[..],
            &self.cam_pos,
            &self.fog_color,
            &self.fog,
            &self.misc,
            &self.daylight,
            &self.torch,
            &self.water,
            &self.sun,
            &self.moon,
            &self.reflect,
            &self.lit,
            &self.shade,
            &self.sky_k,
            &self.look,
        ] {
            v.extend(floats(a));
        }
        v
    }
}

pub(crate) fn floats(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_ne_bytes()).collect()
}

fn words(v: impl Iterator<Item = u32>) -> Vec<u8> {
    v.flat_map(u32::to_ne_bytes).collect()
}

/// Map cell `i`'s dawn, day and night light in a word's low three bytes.
fn light_levels(area: &Area, i: usize) -> u32 {
    let l = &area.map.light;
    u32::from(l[0][i]) | u32::from(l[1][i]) << 8 | u32::from(l[2][i]) << 16
}

/// `terrain.wgsl`'s map cells (`cell_at`: four words each, laid out there),
/// as `c2-pc render/terrain.rs` fills them.
pub(crate) fn terrain_cells(area: &Area) -> Vec<u8> {
    const SIZE: usize = c2_formats::map::MAP_SIZE;
    let m = &area.map;
    let light = area.light_map();
    let random = |x: usize, y: usize| {
        let r = area.random_map.get((y & 31) * 32 + (x & 31)).copied();
        r.unwrap_or(0).clamp(0, 1023) as u32
    };
    words((0..m.height.len()).flat_map(|i| {
        let (x, y) = (i % SIZE, i / SIZE);
        [
            u32::from(m.height[i])
                | u32::from(light[i]) << 8
                | u32::from(m.water[i]) << 16
                | u32::from(area.water_phase(x, y)) << 24,
            u32::from(m.texture1[i]) | u32::from(m.flags[i]) << 16,
            light_levels(area, i),
            random(x, y) | random(x + 7, y + 11) << 16,
        ]
    }))
}

/// The ground light under objects (`shaders/model_vr.wgsl: ground_cell`):
/// one word per map cell.
pub(crate) fn ground_light(area: &Area) -> Vec<u8> {
    words((0..area.map.height.len()).map(|i| light_levels(area, i)))
}

#[cfg(test)]
#[path = "shader_data_tests.rs"]
mod tests;

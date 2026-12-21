//! RT MODE's weather look in the composite pass (`shaders/rt_composite.wgsl`):
//! drifting fog, dust haze and rain, drawn over the finished frame. All three
//! at 0 leave the frame exactly as it was.

use glam::{Mat4, Vec3};

/// The fog RT MODE drifts across the map when nothing else sets it.
pub const MAP_FOG: f32 = 0.3;

/// What the composite draws of the weather this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RtLook {
    /// How thick the drifting fog is, 0..1.
    pub fog: f32,
    /// How hard it rains, 0..1.
    pub rain: f32,
    /// How thick the dust haze is, 0..1.
    pub dust: f32,
    /// The animation clock, seconds.
    pub time: f32,
    pub eye: [f32; 3],
    /// How far the frame draws, world units: the fog's length scale.
    pub reach: f32,
    /// The fog's colour (the sky's).
    pub fog_rgb: [f32; 3],
    /// Clip space back to the world, to place each pixel's depth.
    pub inv_view_proj: [[f32; 4]; 4],
}

impl RtLook {
    /// A frame's look from its camera: `view_proj` is the frame's own.
    pub fn new(
        (fog, rain, dust): (f32, f32, f32),
        time: f32,
        eye: Vec3,
        reach: f32,
        fog_rgb: [f32; 3],
        view_proj: Mat4,
    ) -> Self {
        Self {
            fog: fog.clamp(0.0, 1.0),
            rain: rain.clamp(0.0, 1.0),
            dust: dust.clamp(0.0, 1.0),
            time,
            eye: eye.to_array(),
            reach,
            fog_rgb,
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
        }
    }

    /// The composite's uniform after its first vec4 (`Params` in the shader):
    /// eye and reach, fog colour and amount, rain and dust, the matrix.
    pub(super) fn words(&self) -> [f32; 28] {
        let m = self.inv_view_proj;
        let mut w = [0.0; 28];
        w[..4].copy_from_slice(&[self.eye[0], self.eye[1], self.eye[2], self.reach]);
        w[4..8].copy_from_slice(&[self.fog_rgb[0], self.fog_rgb[1], self.fog_rgb[2], self.fog]);
        w[8..12].copy_from_slice(&[self.rain, self.dust, 0.0, 0.0]);
        for (i, col) in m.iter().enumerate() {
            w[12 + i * 4..16 + i * 4].copy_from_slice(col);
        }
        w
    }
}

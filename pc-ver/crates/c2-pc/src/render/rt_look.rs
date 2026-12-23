//! RT MODE's weather look in the composite pass (`shaders/rt_composite.wgsl`):
//! drifting fog, dust haze and rain, drawn over the finished frame. All three
//! at 0 leave the frame exactly as it was.

use glam::{DMat4, DVec3, Mat4, Vec3};

/// The fog RT MODE drifts across the map when nothing else sets it.
pub const MAP_FOG: f32 = 0.3;

/// How much of RT MODE's fog stays on a map that has fog zones: the zones
/// already fog the world in their own colour, so the composite's sky-coloured
/// haze is only a light veil over them, not a second full fog.
pub const ZONE_FOG_SHARE: f32 = 0.25;

/// `fog` as the composite draws it on a map with (`zones`) or without fog
/// zones.
pub fn composite_fog(fog: f32, zones: bool) -> f32 {
    if zones {
        fog * ZONE_FOG_SHARE
    } else {
        fog
    }
}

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
    /// Clip space back to offsets from `eye` (the composite adds the eye
    /// back), to place each pixel's depth. See `eye_relative_inverse`.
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
            inv_view_proj: eye_relative_inverse(view_proj, eye),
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

/// The inverse of `view_proj` about `eye`: clip space to offsets from the eye,
/// not to world positions. The composite adds the eye back, so the matrix
/// carries no large translation for f32 to round away. The inverse is taken in
/// f64 for the same reason: the f32 inverse of a matrix with a world-sized
/// translation column loses digits in its cofactors.
fn eye_relative_inverse(view_proj: Mat4, eye: Vec3) -> [[f32; 4]; 4] {
    let vp = DMat4::from_cols_array(&view_proj.to_cols_array().map(f64::from));
    let about_eye = vp * DMat4::from_translation(DVec3::from(eye.to_array().map(f64::from)));
    let inv = about_eye.inverse().to_cols_array().map(|v| v as f32);
    Mat4::from_cols_array(&inv).to_cols_array_2d()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shader's reconstruction, in f32: the eye plus the offset that the
    /// eye-relative inverse gives for a clip-space point.
    fn reconstruct(inv: Mat4, eye: Vec3, ndc: Vec3) -> Vec3 {
        let w = inv * ndc.extend(1.0);
        eye + w.truncate() / w.w
    }

    #[test]
    fn the_depth_reconstruction_stays_precise_far_from_the_origin() {
        let eye = Vec3::new(21_000.0, 60.0, -15_000.0);
        let forward = Vec3::new(0.6, -0.1, 0.8).normalize();
        let view = glam::camera::rh::view::look_at_mat4(eye, eye + forward, Vec3::Y);
        let vp = crate::camera::projection(1.0, 40_000.0, 1.0) * view;
        let look = RtLook::new((0.0, 0.0, 0.0), 0.0, eye, 4000.0, [0.0; 3], vp);
        let inv = Mat4::from_cols_array_2d(&look.inv_view_proj);
        let absolute = vp.inverse();
        let (mut worst, mut worst_absolute) = (0.0f32, 0.0f32);
        for k in 0..200 {
            let t = k as f32;
            let d = 40.0 + 3.0 * t;
            let lateral = Vec3::new((t * 0.7).sin(), (t * 1.3).cos(), (t * 0.9).sin()) * 0.25 * d;
            let want = eye + forward * d + lateral;
            let clip = vp * want.extend(1.0);
            let ndc = clip.truncate() / clip.w;
            worst = worst.max(reconstruct(inv, eye, ndc).distance(want));
            let w = absolute * ndc.extend(1.0);
            worst_absolute = worst_absolute.max((w.truncate() / w.w).distance(want));
        }
        // Under a pixel at these ranges; the rest of the error is the f32
        // view-projection the frame is drawn with.
        assert!(worst < 0.1, "reconstruction is off by {worst} units");
        assert!(
            worst < worst_absolute,
            "eye-relative {worst} is no better than absolute {worst_absolute}"
        );
    }

    #[test]
    fn fog_zones_thin_the_composite_fog() {
        assert_eq!(composite_fog(MAP_FOG, false), MAP_FOG);
        assert!(composite_fog(MAP_FOG, true) < MAP_FOG);
        assert_eq!(composite_fog(0.0, true), 0.0);
    }

    #[test]
    fn the_fog_march_has_no_per_pixel_jitter() {
        let src = include_str!("../shaders/rt_composite.wgsl");
        assert!(!src.contains("let jitter = hash(px);"));
        assert!(!src.contains("let jitter = hash(px + 0.5);"));
    }

    #[test]
    fn cut_out_foliage_takes_no_screen_space_shadow_or_sharpening() {
        let src = include_str!("../shaders/rt_composite.wgsl");
        assert!(src.contains("let cutout = raw_c.a < 0.5;"));
        assert!(src.contains("if z < 0.99999 && !cutout &&"));
        assert!(src.contains("if !cutout {"));
        assert!(src.contains("textureLoad(scene, spx, 0).a < 0.5"));
    }

    #[test]
    fn ambient_occlusion_skips_non_occluders_and_model_tags_local_legs() {
        let composite = include_str!("../shaders/rt_composite.wgsl");
        let ao_start = composite
            .find("fn ambient_occlusion(")
            .expect("ambient_occlusion");
        let ao_end = composite[ao_start..]
            .find("\nfn ")
            .map_or(composite.len(), |i| ao_start + i);
        let ao_body = &composite[ao_start..ao_end];
        assert!(
            ao_body.contains("textureLoad(scene, spx, 0).a < 0.9"),
            "ambient_occlusion should skip scene alpha < 0.9 (cut-out and local legs)"
        );
        let model = include_str!("../shaders/model.wgsl");
        assert!(
            model.contains("fn fs_opaque_no_ao("),
            "model.wgsl should define fs_opaque_no_ao for local legs"
        );
        let legs = model.find("fn fs_opaque_no_ao(").expect("fs_opaque_no_ao");
        assert!(
            model[legs..].contains("0.75);"),
            "local legs should write scene alpha 0.75"
        );
        let contact = composite
            .find("fn contact_shadow(")
            .expect("contact_shadow");
        assert!(
            composite[contact..].contains("textureLoad(scene, spx, 0).a < 0.5"),
            "contact_shadow should still accept scene alpha 0.75 occluders"
        );
    }
}

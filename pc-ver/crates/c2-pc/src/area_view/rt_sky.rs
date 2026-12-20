//! RT MODE's god rays: where the sun is on the screen and how strongly it
//! shines through (`render::rt_composite`).

use super::AreaView;
use crate::camera::projection;
use crate::render::RtFrame;
use glam::{Vec3, Vec4};

/// God ray strength with the sun high, in front of the camera, on screen.
pub const RAY_STRENGTH: f32 = 0.45;

/// How far past the screen's edge the sun still lights rays, as a share of
/// the screen (they fade to nothing over it).
const EDGE_FADE: f32 = 0.5;

/// The sun's height (`sun_dir().y`) over which the rays come in: none with it
/// at or below the horizon, so none at night (docs/DECISIONS.md, RT MODE 4).
const RISE: f32 = 0.12;

impl AreaView {
    /// What the composite needs this frame: `None` without RT MODE's sky.
    pub(crate) fn rt_frame(&self, aspect: f32) -> Option<RtFrame> {
        let cycle = self.rt_arc()?;
        let sun = self.sun_pos();
        let view = self.cam.view();
        let eye = view.transform_vector3(Vec3::from(sun));
        let clip = projection(aspect, 1000.0, self.zoom) * Vec4::new(eye.x, eye.y, eye.z, 1.0);
        let (strength, sun_uv) = if clip.w > 1.0 {
            let ndc = (clip.x / clip.w, clip.y / clip.w);
            let uv = [ndc.0 * 0.5 + 0.5, 0.5 - ndc.1 * 0.5];
            let off = |v: f32| (-v).max(v - 1.0).max(0.0);
            let fade = (1.0 - off(uv[0]).max(off(uv[1])) / EDGE_FADE).clamp(0.0, 1.0);
            (fade, uv)
        } else {
            (0.0, [0.5, 0.5])
        };
        let height = (cycle.sun_dir()[1] / RISE).clamp(0.0, 1.0);
        // Underwater, the rays would shine through the water's tint.
        let dry = if self.underwater_fog.is_some() {
            0.0
        } else {
            1.0
        };
        Some(RtFrame {
            sun_uv,
            strength: RAY_STRENGTH * strength * height * dry,
        })
    }
}

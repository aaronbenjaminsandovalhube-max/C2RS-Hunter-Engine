//! RT MODE phase 7's share of the composite pass (`shaders/rt_composite.wgsl`):
//! contact shadows, the height fog's sun glow, and rays that grow with the fog.
//! What the shaders read beyond the weather look (`rt_look`), by tier
//! (`crate::rt::Tier`). The default is all zero: none of it runs.

use crate::rt::Tier;
use glam::{Mat4, Vec3};

/// How far above the ground the camera is taken to be, world units: the
/// height fog's floor sits this far under the eye.
pub const EYE_HEIGHT: f32 = 300.0;

/// The height fog thins by one `e` over this share of the view distance.
const FOG_SCALE: f32 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RtShading {
    pub tier: Tier,
    /// The frame's view and projection, to place a ray's samples on screen.
    pub view_proj: [[f32; 4]; 4],
    /// Unit vector toward the sun, and how strongly it shines (its height's
    /// ramp, 0 at night): the fog's glow.
    pub to_sun: [f32; 3],
    pub sun_gain: f32,
    /// Unit vector toward the body that casts shadows (sun or moon), and the
    /// strength of the contact shadows under it (0: none).
    pub to_light: [f32; 3],
    pub contact: f32,
    /// The height fog's floor (world y) and scale height.
    pub fog_floor: f32,
    pub fog_height: f32,
}

impl Default for RtShading {
    /// Tier Low and no light: the composite runs none of phase 7.
    fn default() -> Self {
        Self::new(Tier::Low, Mat4::ZERO, (Vec3::ZERO, 0.0), None, 0.0, 0.0)
    }
}

impl RtShading {
    pub fn new(
        tier: Tier,
        view_proj: Mat4,
        sun: (Vec3, f32),
        light: Option<(Vec3, f32)>,
        eye_y: f32,
        reach: f32,
    ) -> Self {
        let (to_light, contact) = light.map_or(([0.0; 3], 0.0), |(d, s)| (d.to_array(), s));
        Self {
            tier,
            view_proj: view_proj.to_cols_array_2d(),
            to_sun: sun.0.to_array(),
            sun_gain: sun.1,
            to_light,
            contact,
            fog_floor: eye_y - EYE_HEIGHT,
            fog_height: (reach * FOG_SCALE).max(1.0),
        }
    }

    /// The composite's uniform after the weather look's words: the matrix,
    /// the sun, the light and contact strength, the tier's steps, the fog's
    /// height.
    pub(super) fn words(&self) -> [f32; 32] {
        let mut w = [0.0; 32];
        for (i, col) in self.view_proj.iter().enumerate() {
            w[i * 4..i * 4 + 4].copy_from_slice(col);
        }
        let steps = if self.contact > 0.0 {
            self.tier.contact_steps()
        } else {
            0
        };
        w[16..20].copy_from_slice(&[
            self.to_sun[0],
            self.to_sun[1],
            self.to_sun[2],
            self.sun_gain,
        ]);
        w[20..24].copy_from_slice(&[
            self.to_light[0],
            self.to_light[1],
            self.to_light[2],
            self.contact,
        ]);
        w[24..28].copy_from_slice(&[
            steps as f32,
            self.tier.fog_steps() as f32,
            f32::from(u8::from(self.tier.shafts_in_fog())),
            self.tier.ao_samples() as f32,
        ]);
        w[28..32].copy_from_slice(&[
            self.fog_floor,
            self.fog_height,
            f32::from(u8::from(self.tier.tone_map())),
            0.0,
        ]);
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_runs_none_of_it_and_contact_needs_a_light() {
        let low = RtShading::new(
            Tier::Low,
            Mat4::IDENTITY,
            (Vec3::Y, 1.0),
            Some((Vec3::Y, 0.4)),
            0.0,
            1.0,
        );
        assert_eq!(low.words()[24..28], [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(low.words()[30], 0.0, "no tone map at Low");
        let dark = RtShading::new(Tier::High, Mat4::IDENTITY, (Vec3::Y, 0.0), None, 0.0, 1.0);
        assert_eq!(dark.words()[30], 1.0, "tone map at High");
        assert_eq!(dark.words()[24], 0.0);
        assert!(dark.words()[25] > 1.0 && dark.words()[26] == 1.0);
        assert!(dark.words()[27] > 0.0);
        assert_eq!(RtShading::default().words()[..28], [0.0; 28]);
    }
}

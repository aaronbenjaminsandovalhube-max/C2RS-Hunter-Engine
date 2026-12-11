//! "Show shadows" (setting): a basic shadow under each animal, a dark round
//! patch laid on the ground (`c2_core::dino::shadow::blob`), blended at the
//! PC's opacity. The PC and Android draw the posed model flattened instead
//! (`shadow::flatten`); that is too many triangles for a 3DS.

use c2_core::area::Area;
use c2_core::dino::{shadow, Character, Species};
use glam::{Mat4, Vec3};

use crate::gpu::{Blend, FlatVertex, Gpu, LinearBuf};

/// Lifts the patch off the ground: the coarse ground chunks far away do not
/// follow the land's height exactly, and the depth buffer is short on range.
const LIFT: f32 = 6.0;
/// Nearer than this (view space) a corner would cross the camera plane.
const NEAR: f32 = -16.0;

/// One frame's shadows.
#[derive(Default)]
pub struct Shadows {
    verts: Vec<FlatVertex>,
    buf: Option<LinearBuf<FlatVertex>>,
    sun_k: f32,
}

impl Shadows {
    /// Starts a frame under `area`'s light.
    pub fn begin(&mut self, area: &Area) {
        self.verts.clear();
        self.sun_k = shadow::sun_k(area.time_weights());
    }

    /// Adds `c`'s shadow, as the PC decides it: within the view range less
    /// a margin, none for a tranquilized or finished body. `reach` is its
    /// model's (`dino::reach::model_reach`).
    #[allow(clippy::too_many_arguments)]
    pub fn add(
        &mut self,
        area: &Area,
        c: &Character,
        species: &Species,
        reach: f32,
        tranq: bool,
        eye: Vec3,
        view_range: f32,
        view: &Mat4,
    ) {
        if !shadow::in_range(eye.to_array(), c.pos, view_range) {
            return;
        }
        let Some(a) = shadow::alpha(c, species, tranq) else {
            return;
        };
        let ground = |x, z| area.land_height(x, z) + LIFT;
        let blob = shadow::blob(c, reach, self.sun_k, ground);
        let seen: Vec<[f32; 3]> = blob
            .iter()
            .map(|&p| view.transform_point3(Vec3::from(p)).to_array())
            .collect();
        // A patch part behind the camera is left out whole.
        if seen.iter().any(|p| p[2] > NEAR) {
            return;
        }
        let rgba = [0, 0, 0, a];
        self.verts
            .extend(seen.into_iter().map(|pos| FlatVertex { pos, rgba }));
    }

    /// Draws what was added, over the ground and under what is blended
    /// later; leaves the state as the animals' pass has it.
    pub fn draw(&mut self, gpu: &mut Gpu) {
        if self.verts.is_empty() {
            return;
        }
        let n = self.verts.len();
        if self.buf.as_ref().is_none_or(|b| b.cap() < n) {
            self.buf = LinearBuf::new(n.next_power_of_two());
        }
        let Some(b) = self.buf.as_mut() else { return };
        b.write(&self.verts);
        gpu.set_model_view(&Mat4::IDENTITY);
        gpu.blend(Blend::Alpha);
        gpu.depth(false, false);
        gpu.draw_flat(b, 0, b.len());
        gpu.blend(Blend::Cutout);
        gpu.depth(true, false);
    }
}

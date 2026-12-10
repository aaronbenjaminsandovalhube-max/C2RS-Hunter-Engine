//! The wash over the screen when the hunter looks into the sun
//! (`c2_core::glare`). The flat-screen hunt only: `c2-vr` does not draw it,
//! as a full-view flash in a headset is uncomfortable.

use c2_core::glare::{Frame, View, COLOUR};
use c2_core::trace;
use c2_formats::car::Car;

use super::*;

impl HuntView {
    /// Steps the glare for the camera as it now stands; `dt` seconds.
    pub(super) fn update_glare(&mut self, dt: f32) {
        let cam = &self.view.cam;
        let forward = cam.forward();
        let right = forward.cross(Vec3::Y).normalize_or_zero();
        let (w, h) = self.screen;
        let aspect = w.max(1) as f32 / h.max(1) as f32;
        let far = self.view.radius as f32 * c2_core::CELL;
        let proj = crate::camera::projection(aspect, far * 1.5, self.view.zoom);
        let frame = Frame {
            view: View {
                eye: cam.pos.to_array(),
                right: right.to_array(),
                up: right.cross(forward).to_array(),
                forward: forward.to_array(),
                half_tan: [1.0 / proj.x_axis.x, 1.0 / proj.y_axis.y],
            },
            sun: self.view.sun_pos(),
            sky_ms: self.view.render_time().as_millis() as u32,
            brightness: self.view.brightness,
            dt_ms: dt * 1000.0,
        };
        let cars: Vec<Option<&Car>> = self
            .dinos
            .cars
            .iter()
            .map(|c| c.as_ref().map(|(c, _)| c))
            .collect();
        let (area, herd) = (self.view.area(), &self.hunt.herd);
        let eye = frame.view.eye;
        self.glare.update(area, &frame, |ends| {
            let by_world = trace::sight_blocked(area, eye, ends);
            ends.iter()
                .zip(by_world)
                .filter(|&(&end, hit)| {
                    // An animal standing in the way covers it too.
                    hit || trace::trace_shot_world(
                        area,
                        &herd.chars,
                        &herd.species,
                        &cars,
                        eye,
                        end,
                        false,
                    )
                    .is_some()
                })
                .count()
        });
    }

    /// `ShowVideo`: the wash over the world and the weapon, under the HUD.
    /// Not under water.
    pub(super) fn draw_glare(&self, screen: (u32, u32), out: &mut Vec<Sprite>) {
        let alpha = self.glare.alpha();
        if alpha <= 0.0 || self.hunt.player.underwater || self.blacked_out() {
            return;
        }
        let [r, g, b] = COLOUR;
        out.extend(
            self.hud
                .rect(0.0, 0.0, screen.0 as f32, screen.1 as f32, [r, g, b, alpha]),
        );
    }
}

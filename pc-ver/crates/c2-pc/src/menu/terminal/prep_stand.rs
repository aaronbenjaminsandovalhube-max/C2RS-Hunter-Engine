//! The hologram stand under a carousel model (Advanced DHC OS UI): a
//! projector disc with two rims, light shafts rising from the rim and a
//! ring that swells out and fades. The model is drawn over it afterwards
//! (`scene.rs`), so the shafts pass behind it. Only filled rectangles:
//! the disc is a stack of scanlines, the rims and the pulse are dots.

use std::f32::consts::TAU;

use super::palette::themed_rgb;
use super::*;

/// The stand's colours: the terminal's green and an aqua for the rims.
const DISC: [f32; 3] = [0.12, 0.85, 0.5];
const RIM: [f32; 3] = [0.35, 1.0, 0.8];
/// Where the model's feet are in its box, the ellipse's size against the
/// box's width, and its flatness (the turntable's pitch).
const FEET: f32 = 0.78;
const SPAN: f32 = 0.46;
const FLAT: f32 = 0.24;
/// Dots round a rim, and light shafts round the disc.
const DOTS: usize = 90;
const SHAFTS: usize = 30;

fn tint(c: [f32; 3], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], a.clamp(0.0, 1.0)]
}

impl Menu {
    /// A stand in item box `r`, cut to the `clip` columns and lit by
    /// `lit`; `on` (0 to 1) brightens the one being looked at, `time` is
    /// the terminal's clock in seconds.
    pub(super) fn prep_stand(
        &self,
        out: &mut Vec<Sprite>,
        r: Rect,
        clip: (f32, f32),
        lit: f32,
        on: f32,
        time: f32,
    ) {
        let (cx, cy) = (r.0 + r.2 / 2.0, r.1 + r.3 * FEET);
        let rx = r.2 * SPAN;
        let ry = rx * FLAT;
        let k = lit * (0.7 + 0.3 * on);
        // The disc: scanlines, every other one dimmer.
        let rows = (ry * 2.0).floor() as i32;
        for row in 0..rows {
            let dy = (row as f32 + 0.5) / rows as f32 * 2.0 - 1.0;
            let half = rx * (1.0 - dy * dy).sqrt();
            let a = if row % 2 == 0 { 0.16 } else { 0.08 } * k * (1.0 - 0.4 * dy.abs());
            let y = cy - ry + row as f32 * (2.0 * ry / rows as f32);
            self.prep_clipped_fill(
                out,
                (cx - half, y, half * 2.0, 2.0 * ry / rows as f32),
                clip,
                tint(themed_rgb(DISC), a),
            );
        }
        // Shafts of light rising from the rim, fading with height.
        let reach = r.3 * 0.2;
        for i in 0..SHAFTS {
            let a = i as f32 / SHAFTS as f32 * TAU;
            let (x, y) = (cx + a.cos() * rx, cy + a.sin() * ry);
            let flicker = 0.6 + 0.4 * (time * 3.0 + i as f32 * 1.7).sin();
            for step in 0..4 {
                let h = reach / 4.0;
                let fade = 1.0 - step as f32 / 4.0;
                self.prep_clipped_fill(
                    out,
                    (x, y - (step + 1) as f32 * h, 1.0, h),
                    clip,
                    tint(themed_rgb(RIM), 0.22 * fade * fade * flicker * k),
                );
            }
        }
        self.prep_rim(out, (cx, cy, rx, ry), clip, 0.85 * k, 2.0);
        self.prep_rim(out, (cx, cy, rx * 0.72, ry * 0.72), clip, 0.45 * k, 1.0);
        // The pulse: a ring that swells from the middle and fades.
        let p = (time * 0.35 + 0.25).fract();
        let fade = (1.0 - p) * (1.0 - p);
        self.prep_rim(
            out,
            (cx, cy, rx * (0.2 + 0.8 * p), ry * (0.2 + 0.8 * p)),
            clip,
            0.6 * fade * k,
            1.0,
        );
    }

    /// An ellipse `(cx, cy, rx, ry)` as dots of `thick` canvas units.
    fn prep_rim(
        &self,
        out: &mut Vec<Sprite>,
        (cx, cy, rx, ry): (f32, f32, f32, f32),
        clip: (f32, f32),
        alpha: f32,
        thick: f32,
    ) {
        for i in 0..DOTS {
            let a = i as f32 / DOTS as f32 * TAU;
            // The near half is a little brighter than the far half.
            let front = 0.75 + 0.25 * a.sin();
            self.prep_clipped_fill(
                out,
                (
                    cx + a.cos() * rx - thick / 2.0,
                    cy + a.sin() * ry - thick / 2.0,
                    thick,
                    thick,
                ),
                clip,
                tint(themed_rgb(RIM), alpha * front),
            );
        }
    }
}

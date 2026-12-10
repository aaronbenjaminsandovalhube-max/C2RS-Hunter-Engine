//! Looking into the sun washes the screen out (`renderd3d.cpp: RenderSun`,
//! `GetSkyK`, `GetTraceK`, `AddSkySum`; drawn by `ShowVideo`).
//!
//! The strength grows as the sun nears the middle of the view, less with
//! cloud over it and less with things in front of it; both of those come and
//! go smoothly.
//!
//! The original reads nine pixels around the sun back from the frame: their
//! colour, before the sun and the ground are drawn, to find cloud, and
//! later their depth, to find what covers it. Reading a frame back stalls a
//! modern GPU, so [`sky_colour`] looks the same nine points up in the sky
//! texture, and the frontend traces nine rays towards them through the world
//! (`trace::sight_blocked`), no farther than the original's depth test
//! reached ([`REACH`]).

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;

use crate::area::Area;

type V3 = [f32; 3];

/// The wash's colour (`ShowVideo`: `0xFFFFC0`), 0..1 RGB.
pub const COLOUR: V3 = [1.0, 1.0, 192.0 / 255.0];

/// `GetTraceK` counts a depth sample as open sky below 200 of the 16-bit
/// buffer, whose values are `16 / depth`: only what is nearer than this many
/// units (along the view axis) covers the sun. Hills farther off do not.
pub const REACH: f32 = 16.0 * 65535.0 / 200.0;

/// The points sampled around the sun in each of the two tests.
pub const SAMPLES: usize = 9;

/// `GetSkyK`'s and `GetTraceK`'s sample offsets, in pixels of a 480-line
/// screen.
const SKY_AT: [[f32; 2]; SAMPLES] = pattern(6.0, 4.0);
const TRACE_AT: [[f32; 2]; SAMPLES] = pattern(10.0, 8.0);

/// How far inside the screen the sun must be for each test, same pixels.
const SKY_MARGIN: f32 = 10.0;
const TRACE_MARGIN: f32 = 8.0;

const fn pattern(a: f32, d: f32) -> [[f32; 2]; SAMPLES] {
    [
        [0.0, 0.0],
        [0.0, a],
        [0.0, -a],
        [a, 0.0],
        [-a, 0.0],
        [d, d],
        [-d, d],
        [d, -d],
        [-d, -d],
    ]
}

/// The camera, as far as the glare cares.
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub eye: V3,
    /// Unit axes in world space.
    pub right: V3,
    pub up: V3,
    pub forward: V3,
    /// Tangents of half the horizontal and vertical fields of view.
    pub half_tan: [f32; 2],
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl View {
    /// `RotateVector`: `v` in camera space, looking down -Z.
    fn rotate(&self, v: V3) -> V3 {
        [dot(v, self.right), dot(v, self.up), -dot(v, self.forward)]
    }

    /// One pixel of a 480-line screen, on the plane one unit ahead.
    fn pixel(&self) -> f32 {
        self.half_tan[1] / 240.0
    }

    /// Whether the point (on that plane) is `margin` pixels inside the screen.
    fn inside(&self, p: [f32; 2], margin: f32) -> bool {
        let m = margin * self.pixel();
        p[0].abs() <= self.half_tan[0] - m && p[1].abs() <= self.half_tan[1] - m
    }

    /// World offsets, each one unit deep, through the points `at` pixels
    /// around `p`.
    fn rays(&self, p: [f32; 2], at: &[[f32; 2]; SAMPLES]) -> [V3; SAMPLES] {
        let px = self.pixel();
        core::array::from_fn(|i| {
            let (x, y) = (p[0] + at[i][0] * px, p[1] + at[i][1] * px);
            core::array::from_fn(|k| self.forward[k] + self.right[k] * x + self.up[k] * y)
        })
    }
}

/// `RenderSun`: the wash's alpha (of 255) before anything covers the sun,
/// from the sun's position in camera space. `sky` is how clear the sky is
/// there (`SkyTraceK`).
pub fn strength(sun: V3, sky: f32) -> f32 {
    // Behind, or too far to the side to be drawn at all.
    if sun[2] >= -2024.0 {
        return 0.0;
    }
    let d = (sun[0] * sun[0] + sun[1] * sun[1]).sqrt();
    if d >= 2048.0 {
        return 0.0;
    }
    (220.0 - d * 220.0 / 2048.0).min(140.0) * sky
}

/// `GetSkyK`'s target: 1 where the sky around the sun (`mean`, 0..255 RGB)
/// is the area's clear sky colour (`TransRGB`), down to 0.2 the farther off
/// it is (cloud). `night` (0..1) takes it to the night's flatter curve.
pub fn clearness(mean: V3, clear: V3, night: f32) -> f32 {
    let d: V3 = core::array::from_fn(|k| mean[k] - clear[k]);
    let off = dot(d, d).sqrt().min(80.0);
    let k = (1.0 - off / 80.0).max(0.2);
    k + (0.3 + k / 2.75 - k) * night
}

/// `mathematics.cpp: DeltaFunc`: `a` moved towards `b` by at most `step`.
fn approach(a: f32, b: f32, step: f32) -> f32 {
    if b > a {
        (a + step).min(b)
    } else {
        (a - step).max(b)
    }
}

/// The sky's colour (0..255 RGB) in direction `dir` (y above 0) at `ms` on
/// the render clock: the drifting cloud plane as `RenderSkyPlane` lays it
/// out, with the brightness and night tint of `BrightenTexture` and
/// `AddSkySum`'s expansion to 8 bits. `None`: the area has no such sky.
pub fn sky_colour(area: &Area, eye: V3, dir: V3, ms: u32, brightness: f32) -> Option<V3> {
    if dir[1] <= 0.0 {
        return None;
    }
    // The plane is 4*512*16 units above the camera.
    let t = 32768.0 / dir[1];
    let drift = (ms & 0x1_FFFF) as f32 / 512.0;
    let texel = |v: f32| (v.floor() as i32).rem_euclid(256) as usize;
    let u = texel((eye[0] + dir[0] * t) * 0.002 + drift);
    let v = texel((eye[2] + dir[2] * t) * 0.002 - drift);
    let weights = area.time_weights();
    let mut out = [0.0; 3];
    for (time, &w) in weights.iter().enumerate() {
        if w <= 0.0 {
            continue;
        }
        let p = *area.rsc.skies[time].get(v * 256 + u)?;
        let five = |c: u16| (f32::from(c & 31) * brightness).floor().min(31.0);
        let mut rgb = [five(p >> 10), five(p >> 5), five(p)];
        if time == 2 {
            let g = (rgb[1] / 8.0).floor();
            rgb = [g, rgb[1], g];
        }
        for k in 0..3 {
            out[k] += rgb[k] * 8.0 * w;
        }
    }
    Some(out)
}

/// The area's clear sky colour (`SkyTR`, `SkyTG`, `SkyTB`), 0..255 RGB.
pub fn clear_sky(area: &Area, brightness: f32) -> V3 {
    let weights = area.time_weights();
    core::array::from_fn(|k| {
        let c: f32 = (0..3)
            // `LoadResources` zeroes red and blue at night.
            .filter(|&time| time != 2 || k == 1)
            .map(|time| area.rsc.trans_rgb[time][k] as f32 * weights[time])
            .sum();
        (c * brightness).min(255.0)
    })
}

/// One frame's inputs.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub view: View,
    /// `Sun3dPos`: the sun's offset from the camera, world axes.
    pub sun: V3,
    /// The render clock the sky drifts by.
    pub sky_ms: u32,
    /// `(OptBrightness + 128) / 256`.
    pub brightness: f32,
    /// Time passed since the last frame.
    pub dt_ms: f32,
}

/// The glare from one frame to the next.
#[derive(Debug, Clone, Copy, Default)]
pub struct SunGlare {
    /// `SkyTraceK`: how clear the sky is around the sun.
    sky: f32,
    /// `TraceK`: the share of the sun nothing covers.
    open: f32,
    alpha: f32,
}

impl SunGlare {
    /// The wash's opacity for this frame, 0..1. 0 at night; a frontend also
    /// leaves it out under water.
    pub fn alpha(&self) -> f32 {
        self.alpha
    }

    /// Steps the glare. `blocked` is asked, only while the sun is on screen,
    /// how many of the segments from the eye to the given points the world
    /// stops.
    pub fn update(
        &mut self,
        area: &Area,
        f: &Frame,
        blocked: impl FnOnce(&[V3; SAMPLES]) -> usize,
    ) {
        self.alpha = 0.0;
        let sun = f.view.rotate(f.sun);
        let night = area.time_weights()[2];
        // Behind the camera, or full night: nothing to work out.
        if sun[2] >= -2024.0 || night >= 1.0 {
            return;
        }
        let at = [sun[0] / -sun[2], sun[1] / -sun[2]];
        if f.view.inside(at, SKY_MARGIN) {
            let clear = clear_sky(area, f.brightness);
            let mut mean = [0.0; 3];
            for ray in f.view.rays(at, &SKY_AT) {
                let c = sky_colour(area, f.view.eye, ray, f.sky_ms, f.brightness).unwrap_or(clear);
                for k in 0..3 {
                    mean[k] += c[k] / SAMPLES as f32;
                }
            }
            let k = clearness(mean, clear, night);
            let step = (0.07 + (k - self.sky).abs()) * (f.dt_ms / 512.0);
            self.sky = approach(self.sky, k, step);
        }
        // `GetTraceK`: off screen the sun counts as covered, and what was
        // last seen is kept.
        if !f.view.inside(at, TRACE_MARGIN) {
            return;
        }
        let ends = f
            .view
            .rays(at, &TRACE_AT)
            .map(|ray| core::array::from_fn(|k| f.view.eye[k] + ray[k] * REACH));
        let open = SAMPLES.saturating_sub(blocked(&ends)) as f32 / SAMPLES as f32;
        self.open = approach(self.open, open, f.dt_ms / 1024.0);
        let light = strength(sun, self.sky) * self.open;
        // `ShowVideo`: drawn above 1, the alpha a whole number; never at
        // night (faded out here for the PC's moving time of day).
        if light > 1.0 {
            self.alpha = light.floor() / 255.0 * (1.0 - night);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::area::TimeOfDay;
    #[cfg(not(feature = "std"))]
    use alloc::vec;

    /// A view looking straight at `at`.
    fn looking(at: V3) -> View {
        let norm = |v: V3| {
            let l = dot(v, v).sqrt();
            v.map(|c| c / l)
        };
        let f = norm(at);
        let r = norm([-f[2], 0.0, f[0]]);
        let u = [
            r[1] * f[2] - r[2] * f[1],
            r[2] * f[0] - r[0] * f[2],
            r[0] * f[1] - r[1] * f[0],
        ];
        View {
            eye: [100_000.0, 1000.0, 100_000.0],
            right: r,
            up: u,
            forward: f,
            half_tan: [0.8, 0.6],
        }
    }

    fn frame(view: View, time: TimeOfDay, dt_ms: f32) -> Frame {
        Frame {
            view,
            sun: time.sun_pos(),
            sky_ms: 0,
            brightness: 1.0,
            dt_ms,
        }
    }

    /// An area whose skies are all one 5-bit grey, `clear` the colour the
    /// area calls clear.
    fn area(time: TimeOfDay, sky: u16, clear: i32) -> Area {
        let mut a = Area::flat(0);
        let p = (sky << 10) | (sky << 5) | sky;
        a.rsc.skies = core::array::from_fn(|_| vec![p; 256 * 256]);
        a.rsc.trans_rgb = [[clear; 3]; 3];
        a.time = time;
        a
    }

    /// The glare after `ms` of looking at the sun with `blocked` rays shut.
    fn after(a: &Area, time: TimeOfDay, ms: u32, blocked: usize) -> f32 {
        let mut g = SunGlare::default();
        let view = looking(time.sun_pos());
        for _ in 0..ms / 16 {
            g.update(a, &frame(view, time, 16.0), |_| blocked);
        }
        g.alpha()
    }

    #[test]
    fn strength_grows_towards_the_middle_and_is_capped() {
        assert_eq!(strength([0.0, 0.0, -5000.0], 1.0), 140.0);
        assert_eq!(strength([512.0, 0.0, -5000.0], 1.0), 140.0);
        assert_eq!(strength([0.0, 1024.0, -5000.0], 1.0), 110.0);
        assert_eq!(strength([0.0, 1024.0, -5000.0], 0.5), 55.0);
        assert_eq!(strength([2048.0, 0.0, -5000.0], 1.0), 0.0);
        // Behind the camera, or nearly beside it.
        assert_eq!(strength([0.0, 0.0, 5000.0], 1.0), 0.0);
        assert_eq!(strength([0.0, 0.0, -2000.0], 1.0), 0.0);
    }

    #[test]
    fn cloud_lowers_clearness_and_night_flattens_it() {
        let blue = [100.0, 150.0, 200.0];
        assert_eq!(clearness(blue, blue, 0.0), 1.0);
        assert_eq!(clearness([140.0, 150.0, 200.0], blue, 0.0), 0.5);
        assert_eq!(clearness([255.0; 3], blue, 0.0), 0.2);
        assert!((clearness(blue, blue, 1.0) - (0.3 + 1.0 / 2.75)).abs() < 1e-6);
        assert!((clearness([255.0; 3], blue, 1.0) - (0.3 + 0.2 / 2.75)).abs() < 1e-6);
    }

    #[test]
    fn approach_never_overshoots() {
        assert_eq!(approach(0.0, 1.0, 0.25), 0.25);
        assert_eq!(approach(0.9, 1.0, 0.25), 1.0);
        assert_eq!(approach(1.0, 0.0, 0.25), 0.75);
        assert_eq!(approach(0.1, 0.0, 0.25), 0.0);
    }

    #[test]
    fn the_wash_fades_in_to_its_cap_under_a_clear_sky() {
        let a = area(TimeOfDay::Day, 16, 128);
        let start = after(&a, TimeOfDay::Day, 128, 0);
        let half = after(&a, TimeOfDay::Day, 512, 0);
        assert!(0.0 < start && start < half, "{start} {half}");
        assert_eq!(after(&a, TimeOfDay::Day, 3000, 0), 140.0 / 255.0);
    }

    #[test]
    fn cover_and_cloud_weaken_it() {
        let clear = area(TimeOfDay::Day, 16, 128);
        let full = after(&clear, TimeOfDay::Day, 3000, 0);
        let part = after(&clear, TimeOfDay::Day, 3000, 3);
        assert_eq!(part, (140.0f32 * 6.0 / 9.0).floor() / 255.0);
        assert_eq!(after(&clear, TimeOfDay::Day, 3000, SAMPLES), 0.0);
        let cloudy = area(TimeOfDay::Day, 31, 128);
        let dim = after(&cloudy, TimeOfDay::Day, 3000, 0);
        assert_eq!(dim, 28.0 / 255.0);
        assert!(dim < part && part < full);
    }

    #[test]
    fn cover_comes_and_goes_over_about_a_second() {
        let a = area(TimeOfDay::Day, 16, 128);
        let view = looking(TimeOfDay::Day.sun_pos());
        let mut g = SunGlare::default();
        g.update(&a, &frame(view, TimeOfDay::Day, 5000.0), |_| 0);
        let full = g.alpha();
        g.update(&a, &frame(view, TimeOfDay::Day, 512.0), |_| SAMPLES);
        assert!((g.alpha() - full / 2.0).abs() < 1.0 / 255.0);
        g.update(&a, &frame(view, TimeOfDay::Day, 512.0), |_| SAMPLES);
        assert_eq!(g.alpha(), 0.0);
    }

    #[test]
    fn nothing_at_night_or_looking_away() {
        assert_eq!(
            after(&area(TimeOfDay::Night, 16, 128), TimeOfDay::Night, 3000, 0),
            0.0
        );
        let a = area(TimeOfDay::Day, 16, 128);
        let [x, y, z] = TimeOfDay::Day.sun_pos();
        let mut g = SunGlare::default();
        g.update(
            &a,
            &frame(looking([-x, y, -z]), TimeOfDay::Day, 5000.0),
            |_| unreachable!("the sun is off screen"),
        );
        assert_eq!(g.alpha(), 0.0);
    }

    #[test]
    fn magnified_past_the_sun_it_is_off_screen() {
        let a = area(TimeOfDay::Day, 16, 128);
        let [x, y, z] = TimeOfDay::Day.sun_pos();
        // About 11 degrees below the sun: in the plain view, not at 6x.
        let mut view = looking([x, y * 0.6, z]);
        let mut g = SunGlare::default();
        g.update(&a, &frame(view, TimeOfDay::Day, 5000.0), |_| 0);
        assert!(g.alpha() > 0.0);
        view.half_tan = view.half_tan.map(|t| t / 6.0);
        g.update(&a, &frame(view, TimeOfDay::Day, 16.0), |_| 0);
        assert_eq!(g.alpha(), 0.0);
    }

    #[test]
    fn rays_reach_as_deep_as_the_depth_test_did() {
        let a = area(TimeOfDay::Day, 16, 128);
        let view = looking(TimeOfDay::Day.sun_pos());
        let mut g = SunGlare::default();
        g.update(&a, &frame(view, TimeOfDay::Day, 16.0), |ends| {
            for e in ends {
                let d: V3 = core::array::from_fn(|k| e[k] - view.eye[k]);
                assert!((dot(d, view.forward) - REACH).abs() < 1.0);
            }
            0
        });
    }

    #[test]
    fn the_sky_sample_takes_brightness_and_the_night_tint() {
        let day = area(TimeOfDay::Day, 16, 128);
        let up = [0.0, 1.0, 0.0];
        assert_eq!(sky_colour(&day, [0.0; 3], up, 0, 1.0), Some([128.0; 3]));
        assert_eq!(sky_colour(&day, [0.0; 3], up, 0, 0.5), Some([64.0; 3]));
        assert_eq!(sky_colour(&day, [0.0; 3], up, 0, 4.0), Some([248.0; 3]));
        assert_eq!(sky_colour(&day, [0.0; 3], [1.0, 0.0, 0.0], 0, 1.0), None);
        assert_eq!(clear_sky(&day, 1.0), [128.0; 3]);
        let night = area(TimeOfDay::Night, 16, 128);
        assert_eq!(
            sky_colour(&night, [0.0; 3], up, 0, 1.0),
            Some([16.0, 128.0, 16.0])
        );
        assert_eq!(clear_sky(&night, 1.0), [0.0, 128.0, 0.0]);
    }

    #[test]
    fn the_sky_drifts_across_the_sample() {
        let mut a = area(TimeOfDay::Day, 0, 0);
        // One white column, 10 texels along: the drift brings it overhead.
        for row in 0..256 {
            a.rsc.skies[1][row * 256 + 10] = 0x7fff;
        }
        let up = [0.0, 1.0, 0.0];
        assert_eq!(sky_colour(&a, [0.0; 3], up, 0, 1.0), Some([0.0; 3]));
        assert_eq!(
            sky_colour(&a, [0.0; 3], up, 10 * 512, 1.0),
            Some([248.0; 3])
        );
    }
}

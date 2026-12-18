//! The drawn buttons: every control's picture generated in code (flat
//! discs, rings and hexagons, no art from any game). The game draws these
//! when a theme has no picture for a control, and the template sheet is made
//! of them, so a creator starts from exactly what the default looks like.

use super::load::Pic;
use super::spec::{self, Ctl};

type Rgb = [u8; 3];

const YELLOW: Rgb = [242, 219, 64];
const YELLOW_LIT: Rgb = [255, 240, 130];
const ORANGE: Rgb = [235, 120, 50];
const ORANGE_LIT: Rgb = [255, 160, 90];
const DARK: Rgb = [26, 26, 26];
const LIGHT: Rgb = [235, 228, 190];
const GREY: Rgb = [200, 200, 200];

/// A canvas the shapes are blended onto (straight alpha, source over).
struct Canvas {
    pic: Pic,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Self {
            pic: Pic {
                w,
                h,
                px: vec![0; w * h * 4],
            },
        }
    }

    /// Blends `color` at `alpha` (0..=1) over the pixel.
    fn blend(&mut self, x: usize, y: usize, color: Rgb, alpha: f32) {
        if alpha <= 0.0 || x >= self.pic.w || y >= self.pic.h {
            return;
        }
        let i = (y * self.pic.w + x) * 4;
        let dst = &mut self.pic.px[i..i + 4];
        let da = f32::from(dst[3]) / 255.0;
        let oa = alpha + da * (1.0 - alpha);
        for k in 0..3 {
            let c = (f32::from(color[k]) * alpha + f32::from(dst[k]) * da * (1.0 - alpha)) / oa;
            dst[k] = c.round().clamp(0.0, 255.0) as u8;
        }
        dst[3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    /// Fills the shape whose signed distance (negative inside, pixels) is
    /// `dist`, anti-aliased by half a pixel each side.
    fn fill(&mut self, color: Rgb, alpha: f32, dist: impl Fn(f32, f32) -> f32) {
        for y in 0..self.pic.h {
            for x in 0..self.pic.w {
                let d = dist(x as f32 + 0.5, y as f32 + 0.5);
                self.blend(x, y, color, alpha * (0.5 - d).clamp(0.0, 1.0));
            }
        }
    }
}

fn circle(cx: f32, cy: f32, r: f32) -> impl Fn(f32, f32) -> f32 {
    move |x, y| (x - cx).hypot(y - cy) - r
}

/// The band between radii `r0` and `r1`.
fn ring(cx: f32, cy: f32, r0: f32, r1: f32) -> impl Fn(f32, f32) -> f32 {
    move |x, y| {
        let d = (x - cx).hypot(y - cy);
        (d - r1).max(r0 - d)
    }
}

/// A convex polygon (points in order); distance is the largest edge
/// distance, exact inside and close enough outside.
fn polygon(points: Vec<(f32, f32)>) -> impl Fn(f32, f32) -> f32 {
    // Orientation sign so either winding works.
    let area: f32 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum();
    let s = if area >= 0.0 { 1.0 } else { -1.0 };
    move |x, y| {
        let mut worst = f32::MIN;
        for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
            let (ex, ey) = (b.0 - a.0, b.1 - a.1);
            let len = ex.hypot(ey).max(1e-6);
            // The outward normal side is positive.
            let d = s * ((x - a.0) * ey - (y - a.1) * ex) / len;
            worst = worst.max(d);
        }
        worst
    }
}

/// A regular flat-topped hexagon of circumradius `r` about (cx, cy).
fn hexagon(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    (0..6)
        .map(|i| {
            let a = std::f32::consts::FRAC_PI_3 * i as f32;
            (cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

/// The word a control's drawn picture carries in the template (the game
/// draws its own, live, over the default).
pub fn label(ctl: Ctl) -> &'static str {
    match ctl {
        Ctl::Fire => "FIRE",
        Ctl::Binoculars => "BINO",
        Ctl::Call => "CALL",
        Ctl::Weapon => "1",
        _ => "",
    }
}

/// Bakes `text` centred on the canvas in the 8x8 font, as large as fits.
fn bake_text(c: &mut Canvas, text: &str, color: Rgb) {
    use font8x8::{UnicodeFonts, BASIC_FONTS};
    let n = text.chars().count();
    if n == 0 {
        return;
    }
    let side = c.pic.w;
    let k = ((side * 6 / 10) / (8 * n))
        .clamp(1, 12)
        .min((side * 3 / 10 / 8).max(1));
    let width = n * 8 * k;
    let (x0, y0) = (
        (side.saturating_sub(width)) / 2,
        (side.saturating_sub(8 * k)) / 2,
    );
    for (i, ch) in text.chars().enumerate() {
        let Some(g) = BASIC_FONTS.get(ch) else {
            continue;
        };
        for (row, bits) in g.iter().enumerate() {
            for col in 0..8 {
                if bits & (1 << col) != 0 {
                    for dy in 0..k {
                        for dx in 0..k {
                            c.blend(x0 + (i * 8 + col) * k + dx, y0 + row * k + dy, color, 0.9);
                        }
                    }
                }
            }
        }
    }
}

/// A round button.
fn button(c: &mut Canvas, fill: Rgb) {
    let h = c.pic.w as f32 / 2.0;
    c.fill(DARK, 0.9, circle(h, h, h * 0.98));
    c.fill(fill, 0.95, circle(h, h, h * 0.88));
    c.fill(LIGHT, 0.55, ring(h, h, h * 0.78, h * 0.84));
}

fn stick(c: &mut Canvas, pressed: bool) {
    let h = c.pic.w as f32 / 2.0;
    c.fill(
        DARK,
        if pressed { 0.6 } else { 0.4 },
        circle(h, h, h * 0.97),
    );
    let edge = if pressed { YELLOW_LIT } else { LIGHT };
    c.fill(edge, 0.85, ring(h, h, h * 0.90, h * 0.97));
    // An arrow towards each side.
    let (r0, r1, half) = (h * 0.62, h * 0.82, h * 0.12);
    for q in 0..4 {
        let a = std::f32::consts::FRAC_PI_2 * q as f32;
        let (ux, uy) = (a.cos(), a.sin());
        let (vx, vy) = (-uy, ux);
        let tip = (h + ux * r1, h + uy * r1);
        let b1 = (h + ux * r0 + vx * half, h + uy * r0 + vy * half);
        let b2 = (h + ux * r0 - vx * half, h + uy * r0 - vy * half);
        c.fill(edge, 0.8, polygon(vec![tip, b1, b2]));
    }
}

fn knob(c: &mut Canvas, pressed: bool) {
    let h = c.pic.w as f32 / 2.0;
    c.fill(DARK, 0.8, circle(h, h, h * 0.98));
    c.fill(
        if pressed { YELLOW_LIT } else { GREY },
        0.9,
        circle(h, h, h * 0.84),
    );
}

fn call_circle(c: &mut Canvas) {
    let h = c.pic.w as f32 / 2.0;
    c.fill(YELLOW, 0.9, ring(h, h, h * 0.88, h * 0.97));
}

/// The back: a large and a small hexagon, opaque at the left edge and
/// fading away from it (the right edge draws it mirrored).
fn back(c: &mut Canvas) {
    let s = c.pic.w as f32 / 180.0;
    let fade = |x: f32| (1.0 - 0.7 * x / (180.0 * s)).clamp(0.0, 1.0);
    let upper = polygon(vec![
        (0.0, 0.0),
        (150.0 * s, 0.0),
        (178.0 * s, 70.0 * s),
        (150.0 * s, 140.0 * s),
        (0.0, 140.0 * s),
    ]);
    let lower = polygon(hexagon(70.0 * s, 210.0 * s, 52.0 * s, 85.0 * s));
    for y in 0..c.pic.h {
        for x in 0..c.pic.w {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = upper(fx, fy).min(lower(fx, fy));
            let a = (0.5 - d).clamp(0.0, 1.0) * fade(fx);
            c.blend(x, y, DARK, a * 0.85);
            let edge = (0.5 - (d.abs() - 1.5 * s)).clamp(0.0, 1.0) * fade(fx);
            c.blend(x, y, LIGHT, edge * 0.5);
        }
    }
}

/// A control's drawn picture, `side` pixels wide (the back is `side` wide
/// and 16/9 as tall). `labelled` bakes the control's word into it (the
/// template; the game draws its words itself).
pub fn render(ctl: Ctl, pressed: bool, side: usize, labelled: bool) -> Pic {
    let r = spec::region(ctl).rect;
    let h = side * r.3 as usize / r.2 as usize;
    let mut c = Canvas::new(side, h);
    match ctl {
        Ctl::Stick => stick(&mut c, pressed),
        Ctl::Knob => knob(&mut c, pressed),
        Ctl::CallCircle => call_circle(&mut c),
        Ctl::Back => back(&mut c),
        Ctl::Fire => button(&mut c, if pressed { ORANGE_LIT } else { ORANGE }),
        Ctl::Binoculars | Ctl::Call | Ctl::Weapon => {
            button(&mut c, if pressed { YELLOW_LIT } else { YELLOW });
        }
    }
    if labelled {
        bake_text(&mut c, label(ctl), DARK);
    }
    c.pic
}

/// A pointy-topped hexagon cell `w` x `h` pixels, for the pickers and the
/// hunt menu: a dark translucent cell with a light edge, or (`active`) a
/// bright ring alone, drawn over the cell of the one picked.
pub fn hex_cell(w: usize, h: usize, active: bool) -> Pic {
    let mut c = Canvas::new(w, h);
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let pts = |inset: f32| -> Vec<(f32, f32)> {
        (0..6)
            .map(|i| {
                let a = std::f32::consts::FRAC_PI_3 * i as f32 + std::f32::consts::FRAC_PI_6;
                (cx + (cx - inset) * a.cos(), cy + (cy - inset) * a.sin())
            })
            .collect()
    };
    let edge = (w.min(h) as f32 * 0.025).max(1.5);
    let outer = polygon(pts(1.0));
    let inner = polygon(pts(1.0 + edge));
    if active {
        c.fill(YELLOW, 0.95, |x, y| outer(x, y).max(-inner(x, y)));
    } else {
        c.fill(DARK, 0.7, &outer);
        c.fill(LIGHT, 0.6, |x, y| outer(x, y).max(-inner(x, y)));
    }
    c.pic
}

/// The whole template sheet of `size` pixels (1024 or 2048): every region's
/// normal and pressed picture on a transparent sheet.
pub fn sheet(size: u32) -> Pic {
    let scale = size / spec::BASE;
    let mut out = Pic {
        w: size as usize,
        h: size as usize,
        px: vec![0; (size * size * 4) as usize],
    };
    for r in &spec::REGIONS {
        for pressed in [false, true] {
            let Some((x, y, w, _)) = r.at(pressed, scale) else {
                continue;
            };
            let pic = render(r.ctl, pressed, w as usize, true);
            for row in 0..pic.h {
                let d = ((y as usize + row) * out.w + x as usize) * 4;
                out.px[d..d + pic.w * 4].copy_from_slice(&pic.px[row * pic.w * 4..][..pic.w * 4]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_control_draws_something_inside_its_region_size() {
        for r in &spec::REGIONS {
            for pressed in [false, true] {
                if pressed && r.pressed.is_none() {
                    continue;
                }
                let p = render(r.ctl, pressed, r.rect.2 as usize, true);
                assert_eq!(
                    (p.w, p.h),
                    (r.rect.2 as usize, r.rect.3 as usize),
                    "{}",
                    r.name
                );
                assert!(!p.is_blank(), "{} is blank", r.name);
            }
        }
    }

    #[test]
    fn pressed_differs_from_normal() {
        for ctl in [Ctl::Stick, Ctl::Knob, Ctl::Fire, Ctl::Call] {
            assert_ne!(
                render(ctl, false, 104, false),
                render(ctl, true, 104, false)
            );
        }
    }

    #[test]
    fn hex_cells_draw() {
        assert!(!hex_cell(223, 250, false).is_blank());
        let ring = hex_cell(223, 250, true);
        assert_eq!(ring.px[(125 * 223 + 111) * 4 + 3], 0, "the middle is open");
    }

    #[test]
    fn drawing_is_deterministic() {
        assert_eq!(sheet(1024), sheet(1024));
    }
}

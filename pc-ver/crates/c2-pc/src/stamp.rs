//! The "TRANQUILIZED" rubber stamp over a tranquilized kill's plaque: the
//! 8x8 font enlarged, boxed in a double border, tilted, and worn like ink
//! on paper (some specks missing). Drawn once into an RGBA picture (the
//! HUD's sprites are axis-aligned quads, so the tilt is baked in).

use font8x8::{UnicodeFonts, BASIC_FONTS};

/// The stamp's words.
pub const WORD: &str = "TRANQUILIZED";

/// How the picture reads: the ink colour and the tilt.
const TILT_DEGREES: f32 = 12.0;
const SCALE: usize = 3;

/// A stamp ink: its name (for the screenshots' file names) and RGB.
pub const INKS: [(&str, [u8; 3]); 3] = [
    ("red", [255, 0, 0]),
    ("crimson", [176, 36, 48]),
    ("amber", [224, 120, 24]),
];

/// The ink used in play.
pub const INK: [u8; 3] = INKS[1].1;

/// A hash of a pixel, 0..1: the same stamp every time.
fn grain(x: i32, y: i32, salt: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ salt;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// The upright stamp's coverage, `w * h` bytes (255 = ink).
fn upright() -> (usize, Vec<u8>, usize) {
    let pad = 5 * SCALE;
    let text_w = WORD.len() * 8 * SCALE;
    let (w, h) = (
        text_w + pad * 2 + 4 * SCALE,
        8 * SCALE + pad * 2 + 4 * SCALE,
    );
    let mut m = vec![0u8; w * h];
    let mut set = |x: usize, y: usize| m[y * w + x] = 255;
    for (i, ch) in WORD.chars().enumerate() {
        let Some(g) = BASIC_FONTS.get(ch) else {
            continue;
        };
        for (row, bits) in g.iter().enumerate() {
            for col in 0..8 {
                if bits & (1 << col) == 0 {
                    continue;
                }
                for dy in 0..SCALE {
                    for dx in 0..SCALE {
                        let x = pad + 2 * SCALE + (i * 8 + col) * SCALE + dx;
                        let y = pad + 2 * SCALE + row * SCALE + dy;
                        set(x, y);
                    }
                }
            }
        }
    }
    // A thick outer border and a thin inner one.
    let t = 2 * SCALE;
    for y in 0..h {
        for x in 0..w {
            let outer = x < t || y < t || x >= w - t || y >= h - t;
            if outer {
                set(x, y);
            }
        }
    }
    // The thin inner line: one pixel row of the grid, inset.
    let inset = 3 * SCALE + 1;
    for x in inset..w - inset {
        for k in 0..SCALE {
            set(x, inset + k);
            set(x, h - inset - 1 - k);
        }
    }
    for y in inset..h - inset {
        for k in 0..SCALE {
            set(inset + k, y);
            set(w - inset - 1 - k, y);
        }
    }
    (w, m, h)
}

/// The stamp as RGBA: `(width, height, pixels)`, tilted up to the right,
/// the ink `rgb` with its coverage in alpha (worn).
pub fn render(rgb: [u8; 3]) -> (u32, u32, Vec<u8>) {
    let (w, m, h) = upright();
    let a = TILT_DEGREES.to_radians();
    let (s, c) = a.sin_cos();
    let (fw, fh) = (w as f32, h as f32);
    let (ow, oh) = (
        (fw * c + fh * s).ceil() as usize + 2,
        (fw * s + fh * c).ceil() as usize + 2,
    );
    let mut out = vec![0u8; ow * oh * 4];
    let (cx, cy, ocx, ocy) = (fw / 2.0, fh / 2.0, ow as f32 / 2.0, oh as f32 / 2.0);
    for y in 0..oh {
        for x in 0..ow {
            // Four samples a pixel, mapped back through the tilt.
            let mut cover = 0.0;
            for (sx, sy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (dx, dy) = (x as f32 + sx - ocx, y as f32 + sy - ocy);
                // Tilted up to the right: screen y grows downwards.
                let (ux, uy) = (dx * c - dy * s + cx, dx * s + dy * c + cy);
                if ux >= 0.0 && uy >= 0.0 && (ux as usize) < w && (uy as usize) < h {
                    cover += f32::from(m[uy as usize * w + ux as usize]) / 255.0 / 4.0;
                }
            }
            if cover == 0.0 {
                continue;
            }
            // Wear: blotches that thin the ink, and single missing specks.
            let blotch = grain(x as i32 / 7, y as i32 / 7, 11);
            let ink = (0.7 + 0.3 * blotch)
                * if grain(x as i32, y as i32, 29) < 0.1 {
                    0.25
                } else {
                    1.0
                };
            let i = (y * ow + x) * 4;
            out[i..i + 3].copy_from_slice(&rgb);
            out[i + 3] = (cover * ink * 255.0) as u8;
        }
    }
    (ow as u32, oh as u32, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stamp_is_wider_than_tall_tilted_and_in_its_ink() {
        let (w, h, px) = render(INK);
        assert_eq!(px.len(), (w * h * 4) as usize);
        assert!(w > h * 2);
        let inked: Vec<_> = px.chunks(4).filter(|p| p[3] > 0).collect();
        assert!(inked.len() > 1000);
        assert!(inked.iter().all(|p| p[..3] == INK));
        // Tilted up to the right: more ink in the right half's top than
        // the left half's top.
        let top = |range: std::ops::Range<u32>| {
            (0..h / 3)
                .flat_map(|y| range.clone().map(move |x| (y * w + x) as usize))
                .filter(|&i| px[i * 4 + 3] > 0)
                .count()
        };
        assert!(top(w / 2..w) > top(0..w / 2));
    }
}

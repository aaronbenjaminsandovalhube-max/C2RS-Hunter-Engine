//! Picture and sound helpers for the cook: resizing, the 8x8 font, PCM
//! conversion, and the `--phone-pictures` layer.

use std::path::Path;

use anyhow::Result;
use c2_core::game::WeaponInfo;
use c2_formats::limits::{bounded, MAX_SOUND_BYTES};
use c2_vfs::{MemBackend, Vfs};

use crate::{rules, Rules};

/// `--phone-pictures`: the phone game's pictures in place of the game's
/// own (owner, 2026-11-01): weapons (`MENU/PICS/WEAPONn.TGA`) and animals
/// (`DINOn.TGA`) where both games have the model, matched by its file
/// (the names differ: "Moshops", "Moschops"); the call icons from the
/// animals' pictures (the phone has none); the scope's mask
/// (`c2_mods::mobile::SCOPE`).
pub(crate) fn phone_pictures(vfs: &Vfs, dir: &Path, want: &str) -> Result<MemBackend> {
    let phone = c2_mods::vanilla(&[dir.to_path_buf()])?;
    let want = |k: &str| want.split(',').any(|w| w.trim().eq_ignore_ascii_case(k));
    let same = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
    let pics = "HUNTDAT/MENU/PICS";
    let mut layer = MemBackend::new();
    let (mine, theirs) = (rules(vfs)?, rules(&phone)?);
    if want("weapons") {
        let files = |r: &Rules| -> Vec<String> {
            r.res
                .weapons
                .iter()
                .map(|w| WeaponInfo::from_def(w).file)
                .collect()
        };
        let theirs = files(&theirs);
        for (i, f) in files(&mine).iter().enumerate() {
            let Some(j) = theirs.iter().position(|g| same(f, g)) else {
                continue;
            };
            if let Ok(d) = phone.read(&format!("{pics}/WEAPON{}.TGA", j + 1)) {
                layer.insert(&format!("{pics}/WEAPON{}.TGA", i + 1), d);
            }
        }
    }
    if want("animals") {
        for (k, f) in &mine.slot_files {
            let Some((m, _)) = theirs.slot_files.iter().find(|(_, g)| same(f, g)) else {
                continue;
            };
            let Ok(d) = phone.read(&format!("{pics}/DINO{}.TGA", m + 1)) else {
                continue;
            };
            if let Some(icon) = square_middle(&d) {
                layer.insert(&format!("{pics}/CALL{}.TGA", k + 1), icon);
            }
            layer.insert(&format!("{pics}/DINO{}.TGA", k + 1), d);
        }
    }
    if want("scope") {
        if let Some(m) = c2_mods::mobile::scope_mask(&phone) {
            layer.insert(c2_mods::mobile::SCOPE, m);
        }
    }
    Ok(layer)
}

/// A menu picture's middle square, as a `.TGA` (a call icon).
pub(crate) fn square_middle(tga: &[u8]) -> Option<Vec<u8>> {
    let p = c2_formats::tga::parse_console(tga).ok()?;
    let side = p.width.min(p.height);
    let x0 = (p.width - side) / 2;
    let pixels = (0..side)
        .flat_map(|y| {
            let i = y * p.width + x0;
            p.pixels
                .get(i..i + side)
                .unwrap_or_default()
                .iter()
                .copied()
        })
        .collect::<Vec<u16>>();
    (pixels.len() == side * side).then(|| {
        c2_formats::tga::write(&c2_formats::tga::Picture {
            width: side,
            height: side,
            pixels,
        })
    })
}

/// Box-filters a square-ish RGBA8 image down by an integer factor. Alpha is
/// kept binary (cut-out textures): a texel is opaque if most of its block
/// is, and takes the average colour of the opaque ones.
pub(crate) fn downscale(rgba: &[u8], w: usize, h: usize, nw: usize, nh: usize) -> Vec<u8> {
    let (fx, fy) = ((w / nw).max(1), (h / nh).max(1));
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            let (mut sum, mut all, mut opaque) = ([0u32; 3], [0u32; 3], 0u32);
            for dy in 0..fy {
                for dx in 0..fx {
                    let i = ((y * fy + dy) * w + x * fx + dx) * 4;
                    let Some(p) = rgba.get(i..i + 4) else {
                        continue;
                    };
                    for k in 0..3 {
                        all[k] += u32::from(p[k]);
                        if p[3] >= 128 {
                            sum[k] += u32::from(p[k]);
                        }
                    }
                    opaque += u32::from(p[3] >= 128);
                }
            }
            let n = (fx * fy) as u32;
            let (c, d) = if opaque > 0 { (sum, opaque) } else { (all, n) };
            out.extend(c.map(|v| (v / d) as u8));
            out.push(if opaque * 2 >= n { 255 } else { 0 });
        }
    }
    out
}

/// The side of a model texture: 256 (the games') unless `rgba` is a square
/// picture of another size.
pub(crate) fn model_texture_side(rgba: &[u8]) -> usize {
    let side = (rgba.len() / 4).isqrt();
    if side > 0 && side * side * 4 == rgba.len() {
        side
    } else {
        256
    }
}

/// A model texture of any square size at `profile` pixels a side (never
/// enlarged), and that side. A 256x256 texture goes through the same
/// box filter as always, so existing packs are byte-identical.
pub(crate) fn model_texture_px(rgba: &[u8], profile: usize) -> (Vec<u8>, usize) {
    let src = model_texture_side(rgba);
    let side = profile.min(src);
    let px = if src.is_multiple_of(side) {
        downscale(rgba, src, src, side, side)
    } else {
        fit(rgba, src, src, side, side, side, side)
    };
    (px, side)
}

/// Area-averaged resize of an RGBA8 image to `nw` x `nh`, placed at the
/// top left of a transparent `cw` x `ch` canvas (power-of-two for the GPU).
pub(crate) fn fit(
    rgba: &[u8],
    w: usize,
    h: usize,
    nw: usize,
    nh: usize,
    cw: usize,
    ch: usize,
) -> Vec<u8> {
    let mut out = vec![0u8; cw * ch * 4];
    for y in 0..nh.min(ch) {
        for x in 0..nw.min(cw) {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
            let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
            let (mut sum, mut n) = ([0u32; 4], 0u32);
            for sy in y0..y1.min(h) {
                for sx in x0..x1.min(w) {
                    let i = (sy * w + sx) * 4;
                    if let Some(p) = rgba.get(i..i + 4) {
                        for k in 0..4 {
                            sum[k] += u32::from(p[k]);
                        }
                        n += 1;
                    }
                }
            }
            let d = (y * cw + x) * 4;
            for k in 0..4 {
                out[d + k] = (sum[k] / n.max(1)) as u8;
            }
        }
    }
    out
}

/// The 8x8 font (ASCII 32..=127, 16 per row) as white-on-clear, 128x64.
pub(crate) fn font() -> Vec<u8> {
    use font8x8::{UnicodeFonts, BASIC_FONTS};
    let mut px = vec![0u8; 128 * 64 * 4];
    for code in 32u32..128 {
        let Some(glyph) = char::from_u32(code).and_then(|c| BASIC_FONTS.get(c)) else {
            continue;
        };
        let (cx, cy) = ((code - 32) as usize % 16 * 8, (code - 32) as usize / 16 * 8);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..8 {
                if bits & (1 << col) != 0 {
                    let i = ((cy + row) * 128 + cx + col) * 4;
                    px[i..i + 4].copy_from_slice(&[255; 4]);
                }
            }
        }
    }
    px
}

/// 16-bit mono PCM at `rate` from `pcm` in format (`rate0`, `channels`,
/// `bits`): channels averaged, resampled linearly. Empty if that would pass
/// [`MAX_SOUND_BYTES`], as a very low `rate0` makes it.
pub(crate) fn to_mono16(pcm: &[u8], rate0: u32, channels: u16, bits: u16, rate: u32) -> Vec<u8> {
    let ch = usize::from(channels.max(1));
    let samples: Vec<f32> = if bits == 8 {
        pcm.iter()
            .map(|&b| (f32::from(b) - 128.0) * 256.0)
            .collect()
    } else {
        pcm.as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)))
            .collect()
    };
    let mono: Vec<f32> = samples
        .chunks(ch)
        .map(|f| f.iter().sum::<f32>() / f.len() as f32)
        .collect();
    if mono.is_empty() {
        return Vec::new();
    }
    let step = f64::from(rate0.max(1)) / f64::from(rate.max(1));
    let n = (mono.len() as f64 / step) as usize;
    let Some(bytes) = bounded(n, 2, MAX_SOUND_BYTES) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(bytes);
    for i in 0..n {
        let t = i as f64 * step;
        let (k, f) = (t as usize, (t.fract()) as f32);
        let a = mono[k.min(mono.len() - 1)];
        let b = mono[(k + 1).min(mono.len() - 1)];
        let v = (a + (b - a) * f).clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

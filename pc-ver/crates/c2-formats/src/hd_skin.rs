//! HD model skins (HDTEX): a model texture larger than the `.CAR`'s 256
//! columns, kept at its own size next to the 256-wide mesh texture.
//!
//! A `.CAR` has no room for one, so an HD skin travels beside the [`Mesh`]
//! (`crate::model::Mesh`), not inside it: the mesh keeps the 256-wide
//! texture every platform can draw (the cooker, the consoles, the 256
//! fallback), and the skin gives the renderers the full-size pixels and the
//! UVs to read them with. Sizes are square buckets: [`HD_BUCKETS`].

use alloc::vec;
use alloc::vec::Vec;

/// The side lengths a model texture is drawn at, smallest first. The first
/// is the `.CAR`'s own size.
pub const HD_BUCKETS: [usize; 3] = [256, 512, 1024];

/// The largest side of a model skin.
pub const MAX_HD_SIDE: usize = HD_BUCKETS[2];

/// A model skin larger than 256x256: a square RGBA8 picture of a
/// [`HD_BUCKETS`] side, and the UVs of every face of the mesh it belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct HdSkin {
    /// Side in pixels: 512 or 1024.
    pub side: usize,
    /// `side * side` RGBA8 pixels, top row first, opaque.
    pub rgba: Vec<u8>,
    /// Normalised UVs (0..1 of the whole skin) for each face of the mesh, in
    /// the mesh's face order.
    pub uvs: Vec<[[f32; 2]; 3]>,
}

impl HdSkin {
    /// Whether the pixels and UVs fit a mesh of `faces` faces.
    pub fn fits(&self, faces: usize) -> bool {
        HD_BUCKETS[1..].contains(&self.side)
            && self.rgba.len() == self.side * self.side * 4
            && self.uvs.len() == faces
    }
}

/// The bucket a `w` x `h` picture is drawn at: the smallest bucket that holds
/// its longer side, at most [`MAX_HD_SIDE`] (a larger picture is reduced).
pub fn bucket_side(w: usize, h: usize) -> usize {
    let long = w.max(h);
    HD_BUCKETS
        .iter()
        .copied()
        .find(|&b| b >= long)
        .unwrap_or(MAX_HD_SIDE)
}

/// A `w` x `h` RGBA8 picture as a `side` x `side` one: each output pixel is
/// the mean of the source pixels it covers, so a reduction filters and an
/// enlargement (including a stretch of a non-square picture) repeats the
/// nearest pixel. UVs are normalised, so the stretch is invisible on a model.
pub fn resample_square(src: &[u8], w: usize, h: usize, side: usize) -> Vec<u8> {
    let mut out = vec![0u8; side * side * 4];
    if w == 0 || h == 0 || side == 0 || src.len() < w * h * 4 {
        return out;
    }
    // Source span of output index `i` of `n` over `len` pixels.
    let span = |i: usize, n: usize, len: usize| {
        let a = i * len / n;
        (a, ((i + 1) * len).div_ceil(n).max(a + 1).min(len))
    };
    for y in 0..side {
        let (y0, y1) = span(y, side, h);
        for x in 0..side {
            let (x0, x1) = span(x, side, w);
            let mut sum = [0u32; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = (sy * w + sx) * 4;
                    for (s, &c) in sum.iter_mut().zip(&src[i..i + 4]) {
                        *s += u32::from(c);
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let o = (y * side + x) * 4;
            for k in 0..4 {
                out[o + k] = ((sum[k] + n / 2) / n) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buckets_round_up_and_stop_at_1024() {
        assert_eq!(bucket_side(256, 256), 256);
        assert_eq!(bucket_side(257, 100), 512);
        assert_eq!(bucket_side(512, 512), 512);
        assert_eq!(bucket_side(100, 513), 1024);
        assert_eq!(bucket_side(4096, 4096), 1024);
    }

    #[test]
    fn a_same_size_picture_is_copied_exactly() {
        let src: Vec<u8> = (0..4 * 4 * 4).map(|i| i as u8).collect();
        assert_eq!(resample_square(&src, 4, 4, 4), src);
    }

    #[test]
    fn a_reduction_averages_and_an_enlargement_repeats() {
        // 2x2 -> 1x1 averages; 1x1 -> 2x2 repeats.
        let src = [
            0, 0, 0, 255, 200, 100, 50, 255, 0, 0, 0, 255, 200, 100, 50, 255,
        ];
        assert_eq!(resample_square(&src, 2, 2, 1), [100, 50, 25, 255]);
        let one = [9, 8, 7, 255];
        assert_eq!(resample_square(&one, 1, 1, 2), [9, 8, 7, 255].repeat(4));
    }

    #[test]
    fn a_non_square_picture_stretches_to_the_square() {
        // 4x2: left half red, right half blue -> 4x4 keeps the halves.
        let mut src = Vec::new();
        for _ in 0..2 {
            src.extend_from_slice(&[255, 0, 0, 255].repeat(2));
            src.extend_from_slice(&[0, 0, 255, 255].repeat(2));
        }
        let out = resample_square(&src, 4, 2, 4);
        assert_eq!(&out[..4], &[255, 0, 0, 255]);
        assert_eq!(&out[12..16], &[0, 0, 255, 255]);
        assert_eq!(out.len(), 4 * 4 * 4);
    }

    #[test]
    fn a_skin_fits_only_its_bucket_and_face_count() {
        let skin = |side, faces| HdSkin {
            side,
            rgba: vec![255; side * side * 4],
            uvs: vec![[[0.0; 2]; 3]; faces],
        };
        assert!(skin(512, 2).fits(2));
        assert!(!skin(512, 2).fits(3));
        assert!(!skin(256, 2).fits(2), "256 is the mesh's own texture");
        assert!(!skin(300, 2).fits(2));
    }
}

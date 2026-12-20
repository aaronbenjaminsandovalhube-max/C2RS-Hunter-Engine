//! Ceilings on buffers whose size a file's header or text sets rather than
//! the bytes it holds, and the checked multiplication that applies them.
//! `usize` is 32 bits on the 3DS and Wii U, where a product of two header
//! fields can wrap.
//!
//! A parser whose buffer the input already bounds needs none of this (see
//! `Reader::count_of`).

use crate::error::{FormatError, FormatErrorKind};
use crate::model::TEXTURE_WIDTH;

/// Pixels of one TGA, CRT or PNG picture: 8192 x 8192, 256 MiB as RGBA8.
/// The default on every platform but the two [`CONSOLE_MAX_IMAGE_PIXELS`]
/// names. The largest in the games, phone games and add-ons checked is
/// 2048 x 2048.
pub const MAX_IMAGE_PIXELS: usize = 8192 * 8192;

/// The 3DS's and Wii U's pixels of one picture, 4096 x 4096, in place of
/// [`MAX_IMAGE_PIXELS`]: for their apps and for the PC tools that read
/// pictures for them (`c2-cook`, the home-menu art). Each asks for it by
/// name (`tga::parse_console`); neither the build target nor the width of
/// `usize` selects it.
pub const CONSOLE_MAX_IMAGE_PIXELS: usize = 4096 * 4096;

/// Rows of a model texture resampled to [`TEXTURE_WIDTH`] columns: a
/// picture 16 times as tall as wide. The phone games' model textures have
/// 256.
pub const MAX_TEXTURE_ROWS: usize = 4096;

/// Bytes of one `.glb` file read: 64 MiB, far above a figure or creature model
/// with a 2048 x 2048 texture.
pub const MAX_GLB_BYTES: usize = 64 << 20;

/// Vertices and triangles of one converted glTF model. A `.CAR` of the games
/// has a few thousand; the ceiling keeps a file's declared counts from sizing
/// a buffer.
pub const MAX_GLTF_VERTICES: usize = 1 << 16;
pub const MAX_GLTF_FACES: usize = 1 << 17;

/// Terrain tiles of a phone area's atlas (`Hunt.h: Textures[1024]`). The
/// phone games' have at most 256, all their maps' byte-wide tile numbers
/// reach.
pub const MAX_AREA_TILES: usize = 1024;

/// Objects, ambients or random sounds of a phone area, each of which costs
/// a buffer of its own (`Hunt.h: MObjects[256]`, `Ambient[256]`,
/// `RandSound[256]`). The phone games list at most 40.
pub const MAX_AREA_ITEMS: usize = 256;

/// Bytes of one sound resampled for a console: 25 minutes of 16-bit mono at
/// 22050 Hz. The longest in the games and add-ons checked is under 8 MiB.
pub const MAX_SOUND_BYTES: usize = 64 << 20;

/// `a * b`, if it neither overflows `usize` nor passes `max`.
pub fn bounded(a: usize, b: usize, max: usize) -> Option<usize> {
    a.checked_mul(b).filter(|&n| n <= max)
}

/// The rows a `width` x `height` picture has as a model texture, at most
/// [`MAX_TEXTURE_ROWS`]. A zero width counts as one.
pub(crate) fn texture_rows(width: usize, height: usize) -> Result<usize, FormatError> {
    height
        .checked_mul(TEXTURE_WIDTH)
        .map(|n| n / width.max(1))
        .filter(|&rows| rows <= MAX_TEXTURE_ROWS)
        .ok_or_else(|| too_large("texture.rows", height))
}

/// The error of a size or count `n` past its ceiling.
pub(crate) fn too_large(context: &str, n: usize) -> FormatError {
    FormatError {
        offset: 0,
        context: context.into(),
        kind: FormatErrorKind::BadCount(i64::try_from(n).unwrap_or(i64::MAX)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_product_is_bounded_and_never_wraps() {
        assert_eq!(bounded(8192, 8192, MAX_IMAGE_PIXELS), Some(1 << 26));
        assert_eq!(bounded(8193, 8192, MAX_IMAGE_PIXELS), None);
        assert_eq!(bounded(usize::MAX, 2, usize::MAX), None);
        // Wraps to zero in whatever width `usize` has.
        let half = 1 << (usize::BITS / 2);
        assert_eq!(bounded(half, half, usize::MAX), None);
        assert_eq!(bounded(0, usize::MAX, 0), Some(0));
    }

    #[test]
    fn texture_rows_follow_the_pictures_shape() {
        let rows = |w, h| texture_rows(w, h).ok();
        assert_eq!(rows(512, 512), Some(256));
        assert_eq!(rows(1, 16), Some(MAX_TEXTURE_ROWS));
        assert_eq!(rows(1, 17), None);
        assert_eq!(rows(0, 1), Some(256));
        assert_eq!(rows(1, usize::MAX), None);
    }
}

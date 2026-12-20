//! The embedded PNG of a glTF model, as RGBA8.

use super::bad;
use crate::error::FormatError;
use crate::limits::{bounded, MAX_IMAGE_PIXELS};
use crate::mobile::Rgba;

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Decodes `data`, checking the size from the header before the pixels.
pub(crate) fn decode_png(data: &[u8]) -> Result<Rgba, FormatError> {
    const W: &str = "image";
    if data.get(..8) != Some(&SIGNATURE[..]) {
        return Err(bad(
            0,
            W,
            "the texture is not a PNG (JPEG, KTX2 and others are not supported)",
        ));
    }
    let mut dec = png::Decoder::new(std::io::Cursor::new(data));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec
        .read_info()
        .map_err(|e| bad(0, W, format!("not a readable PNG ({e})")))?;
    let (w, h) = r.info().size();
    let (w, h) = (w as usize, h as usize);
    let n = bounded(w, h, MAX_IMAGE_PIXELS)
        .filter(|&n| n > 0)
        .ok_or_else(|| bad(0, W, format!("{w}x{h} is not a usable size")))?;
    let len = r
        .output_buffer_size()
        .filter(|&l| l <= n.saturating_mul(8))
        .ok_or_else(|| bad(0, W, "PNG is too large"))?;
    let mut buf = vec![0; len];
    let info = r
        .next_frame(&mut buf)
        .map_err(|e| bad(0, W, format!("not a readable PNG ({e})")))?;
    let ch = info.color_type.samples();
    let mut pixels = Vec::with_capacity(n * 4);
    for p in buf.get(..n * ch).unwrap_or_default().chunks_exact(ch) {
        pixels.extend_from_slice(&match ch {
            4 => [p[0], p[1], p[2], p[3]],
            3 => [p[0], p[1], p[2], 255],
            2 => [p[0], p[0], p[0], p[1]],
            _ => [p[0], p[0], p[0], 255],
        });
    }
    if pixels.len() != n * 4 {
        return Err(bad(0, W, "damaged PNG"));
    }
    Ok(Rgba {
        width: w,
        height: h,
        pixels,
    })
}

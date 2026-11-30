//! The chunks of ground `terrain.wgsl`'s `vs_ground` and `vs_water` draw,
//! one instance each: the headset's side of `c2-pc render/terrain.rs`. VR
//! draws one level (`levels` 1) and culls nothing; the shader drops cells
//! outside the window or the map, and water vertices where there is none.

use ash::vk;

use crate::scene;

/// Cells per side of a chunk (`terrain.wgsl: lod_cell`).
pub(crate) const CHUNK_CELLS: u32 = 16;
/// Vertices of one chunk's draw: two triangles a cell.
pub(crate) const CHUNK_VERTICES: u32 = CHUNK_CELLS * CHUNK_CELLS * 6;
/// Bytes of one instance: the chunk's top-left map cell (x, y), its level
/// and a zero.
pub(crate) const CHUNK_BYTES: u32 = 16;

pub(crate) const CHUNK_BINDINGS: [vk::VertexInputBindingDescription; 1] =
    [vk::VertexInputBindingDescription {
        binding: 0,
        stride: CHUNK_BYTES,
        input_rate: vk::VertexInputRate::INSTANCE,
    }];
pub(crate) const CHUNK_ATTRIBUTES: [vk::VertexInputAttributeDescription; 1] =
    [scene::attribute(0, 0, vk::Format::R32G32B32A32_SINT, 0)];

/// How many chunks cover a window of `width` cells a side.
pub(crate) const fn count(width: u32) -> u32 {
    let side = width.div_ceil(CHUNK_CELLS);
    side * side
}

/// The instances covering the window of `width` cells a side whose top-left
/// map cell is `origin`, [`count`] of them. Those at the far edges may reach
/// past it.
pub(crate) fn instances(origin: [i32; 2], width: u32) -> Vec<u8> {
    let side = width.div_ceil(CHUNK_CELLS);
    let step = CHUNK_CELLS as i32;
    (0..count(width))
        .flat_map(|k| {
            let x = origin[0] + (k % side) as i32 * step;
            let y = origin[1] + (k / side) as i32 * step;
            [x, y, 0, 0]
        })
        .flat_map(i32::to_ne_bytes)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunks(bytes: &[u8]) -> Vec<[i32; 4]> {
        let (chunks, rest) = bytes.as_chunks::<{ CHUNK_BYTES as usize }>();
        assert!(rest.is_empty());
        chunks
            .iter()
            .map(|c| {
                std::array::from_fn(|i| {
                    i32::from_ne_bytes(c[i * 4..i * 4 + 4].try_into().expect("four bytes"))
                })
            })
            .collect()
    }

    #[test]
    fn the_chunks_cover_each_cell_of_the_window_once() {
        // The game's window, a whole number of chunks, and one off the map.
        for (origin, width) in [([438, 182], 148), ([0, 0], 32), ([-70, 1000], 148)] {
            let bytes = instances(origin, width);
            assert_eq!(bytes.len(), (count(width) * CHUNK_BYTES) as usize);
            let w = width as i32;
            let mut hits = vec![0u8; (width * width) as usize];
            for [x, y, level, pad] in chunks(&bytes) {
                assert_eq!((level, pad), (0, 0));
                for dy in 0..CHUNK_CELLS as i32 {
                    for dx in 0..CHUNK_CELLS as i32 {
                        let (cx, cy) = (x + dx - origin[0], y + dy - origin[1]);
                        assert!(cx >= 0 && cy >= 0, "a chunk before the window");
                        if cx < w && cy < w {
                            hits[(cy * w + cx) as usize] += 1;
                        }
                    }
                }
            }
            assert!(hits.iter().all(|&n| n == 1), "{origin:?}, {width}");
        }
    }
}

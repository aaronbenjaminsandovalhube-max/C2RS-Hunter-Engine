// terrain.wgsl's map data on PC and Android: textures read with
// `textureLoad`, which every driver allows in the vertex shader (Mesa's r600
// has no vertex-stage storage buffers). render/terrain.rs fills them; the
// layouts are in terrain.wgsl.

// 1024x1024 Rgba32Uint, one texel per map cell.
@group(1) @binding(0) var cells: texture_2d<u32>;
// n x 1 Rgba32Float, one texel per water.
@group(1) @binding(1) var waters: texture_2d<f32>;
// 128x128 R8Uint.
@group(1) @binding(5) var sky_map: texture_2d<u32>;

fn cell_at(x: i32, y: i32) -> vec4<u32> {
    return textureLoad(cells, vec2<i32>(x, y), 0);
}

fn water_count() -> u32 {
    return textureDimensions(waters).x;
}

fn water_at(i: u32) -> vec4<f32> {
    return textureLoad(waters, vec2<u32>(i, 0u), 0);
}

fn sky_at(x: i32, y: i32) -> i32 {
    return i32(textureLoad(sky_map, vec2<i32>(x & 127, y & 127), 0).r);
}

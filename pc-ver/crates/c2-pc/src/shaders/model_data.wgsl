// model.wgsl's ground light on PC and Android: a texture read with
// `textureLoad`, which every driver allows in the vertex shader (Mesa's r600
// has no vertex-stage storage buffers). Rgba8Uint, one texel per map cell
// (1024x1024): dawn, day and night light. Models that are not ground-lit
// get one dark texel.
@group(1) @binding(2) var ground: texture_2d<u32>;

// The light record of map cell (x, y), both in 0..1024; past a smaller
// texture's edge, its last texel.
fn ground_cell(x: i32, y: i32) -> vec3<u32> {
    let last = vec2<i32>(textureDimensions(ground)) - vec2<i32>(1);
    return textureLoad(ground, min(vec2<i32>(x, y), last), 0).rgb;
}

// The health bar (`health_bar.rs`): a flat quad in the world per push, its
// colour given in sRGB and written linear to the sRGB swapchain.

struct Push {
    mvp: mat4x4<f32>,
    color: vec4<f32>,
}

var<immediate> p: Push;

@vertex
fn vs_bar(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, -0.5), vec2<f32>(0.5, 0.5),
        vec2<f32>(-0.5, -0.5), vec2<f32>(0.5, 0.5), vec2<f32>(-0.5, 0.5),
    );
    return p.mvp * vec4<f32>(corners[i], 0.0, 1.0);
}

fn linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fs_bar() -> @location(0) vec4<f32> {
    return vec4<f32>(linear(p.color.rgb), p.color.a);
}

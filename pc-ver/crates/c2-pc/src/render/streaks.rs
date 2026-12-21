//! Thin lines in the world: script mods' rain and lightning
//! (`shaders/streaks.wgsl`).

use super::*;

/// One line from `a` to `b`, `wa` and `wb` wide there (two units are the
/// frame's height), in `colour` (RGBA 0..1; a bolt's alpha is its
/// strength).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, Default, PartialEq)]
pub struct Streak {
    pub a: [f32; 3],
    pub wa: f32,
    pub b: [f32; 3],
    pub wb: f32,
    pub colour: [f32; 4],
}

const STREAK_ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Float32, 2 => Float32x3, 3 => Float32, 4 => Float32x4
];

pub struct StreakRenderer {
    rain: wgpu::RenderPipeline,
    bolt: wgpu::RenderPipeline,
    buf: wgpu::Buffer,
    capacity: usize,
}

impl StreakRenderer {
    pub fn new(gpu: &Gpu, globals: &Globals) -> Self {
        let layout = pipeline_layout(gpu, "streaks", &[&globals.layout]);
        let module = shader(gpu, "streaks", include_str!("../shaders/streaks.wgsl"));
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Streak>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &STREAK_ATTRS,
        })];
        let desc = |label, fs, blend| PipelineDesc {
            label,
            module: &module,
            layout: &layout,
            vs: "vs",
            fs,
            buffers: &buffers,
            blend,
        };
        let rain = pipeline(gpu, desc("rain", "fs_rain", Blend::Alpha));
        let bolt = pipeline(gpu, desc("lightning", "fs_bolt", Blend::AdditiveDepth));
        let capacity = 1024;
        Self {
            rain,
            bolt,
            buf: Self::buffer(gpu, capacity),
            capacity,
        }
    }

    fn buffer(gpu: &Gpu, n: usize) -> wgpu::Buffer {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("streaks"),
            size: (n * std::mem::size_of::<Streak>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// The rain's streaks, then the bolts' (one upload: a pass reads the
    /// buffer as last written).
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        globals: &Globals,
        rain: &[Streak],
        bolts: &[Streak],
    ) {
        let n = rain.len() + bolts.len();
        if n == 0 {
            return;
        }
        if n > self.capacity {
            self.capacity = n.next_power_of_two();
            self.buf = Self::buffer(gpu, self.capacity);
        }
        let mut all = Vec::with_capacity(n);
        all.extend_from_slice(rain);
        all.extend_from_slice(bolts);
        gpu.queue
            .write_buffer(&self.buf, 0, bytemuck::cast_slice(&all));
        pass.set_bind_group(0, globals.group(), &[]);
        pass.set_vertex_buffer(0, self.buf.slice(..));
        if !rain.is_empty() {
            pass.set_pipeline(&self.rain);
            pass.draw(0..6, 0..rain.len() as u32);
        }
        if !bolts.is_empty() {
            pass.set_pipeline(&self.bolt);
            pass.draw(0..6, rain.len() as u32..n as u32);
        }
    }
}

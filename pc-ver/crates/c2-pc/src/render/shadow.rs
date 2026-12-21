//! Characters' shadows on the ground (`renderd3d.cpp: RenderShadowClip`;
//! the geometry is `c2_core::dino::shadow`). Every shadow of a frame goes
//! into one vertex and one index buffer.
//!
//! A flattened model covers most of its shadow several times over, and
//! blending each triangle would leave dark patches. The depth buffer's
//! stencil (cleared to 0 each pass) makes each pixel take the shadow once:
//! the first triangle to cover it passes and raises the stencil, the rest
//! fail `Equal 0`. This does not depend on the target's format.

use bytemuck::{Pod, Zeroable};

use super::{depth_state, pipeline_layout, shader, Globals, GpuModel};
use crate::gpu::Gpu;

pub(super) const SHADOW_WGSL: &str = include_str!("../shaders/shadow.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    pos: [f32; 3],
    color: [u8; 4],
}

const ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];

/// A buffer that grows to what a frame needs.
struct Growing {
    buf: wgpu::Buffer,
    usage: wgpu::BufferUsages,
}

impl Growing {
    fn new(gpu: &Gpu, usage: wgpu::BufferUsages, size: u64) -> Self {
        let usage = usage | wgpu::BufferUsages::COPY_DST;
        let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadows"),
            size,
            usage,
            mapped_at_creation: false,
        });
        Self { buf, usage }
    }

    /// `bytes`: a multiple of four long.
    fn write(&mut self, gpu: &Gpu, bytes: &[u8]) {
        if bytes.len() as u64 > self.buf.size() {
            let size = (bytes.len() as u64).next_power_of_two();
            *self = Self::new(gpu, self.usage, size);
        }
        gpu.queue.write_buffer(&self.buf, 0, bytes);
    }
}

pub struct ShadowRenderer {
    /// The passes in order.
    passes: Vec<wgpu::RenderPipeline>,
    vertices: Growing,
    indices: Growing,
    /// This frame's, until [`ShadowRenderer::draw`].
    verts: Vec<Vertex>,
    tris: Vec<u32>,
}

/// Lets the first shadow triangle on a pixel through and shuts the pixel
/// to the rest: stencil 0 passes, and passing makes it 1.
fn once_per_pixel() -> wgpu::StencilState {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Equal,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::IncrementClamp,
    };
    wgpu::StencilState {
        front: face,
        back: face,
        read_mask: 0xff,
        write_mask: 0xff,
    }
}

impl ShadowRenderer {
    pub fn new(gpu: &Gpu, globals: &Globals) -> Self {
        let layout = pipeline_layout(gpu, "shadows", &[&globals.layout]);
        let module = shader(gpu, "shadows", SHADOW_WGSL);
        let pipeline = || {
            gpu.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("shadows"),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[Some(wgpu::VertexBufferLayout {
                            array_stride: std::mem::size_of::<Vertex>() as u64,
                            step_mode: wgpu::VertexStepMode::Vertex,
                            attributes: &ATTRS,
                        })],
                    },
                    primitive: wgpu::PrimitiveState {
                        cull_mode: None,
                        ..Default::default()
                    },
                    // Hidden by what is in front, hiding nothing.
                    depth_stencil: depth_state(false, wgpu::CompareFunction::Less).map(|d| {
                        wgpu::DepthStencilState {
                            stencil: once_per_pixel(),
                            ..d
                        }
                    }),
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some("fs_plain"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: gpu.color_format,
                            // The frame's alpha is left alone.
                            blend: Some(wgpu::BlendState {
                                color: wgpu::BlendState::ALPHA_BLENDING.color,
                                alpha: wgpu::BlendComponent::REPLACE,
                            }),
                            write_mask: wgpu::ColorWrites::COLOR,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
        };
        let passes = vec![pipeline()];
        Self {
            passes,
            vertices: Growing::new(gpu, wgpu::BufferUsages::VERTEX, 1 << 16),
            indices: Growing::new(gpu, wgpu::BufferUsages::INDEX, 1 << 16),
            verts: Vec::new(),
            tris: Vec::new(),
        }
    }

    /// Adds one shadow: `model`'s faces (all of them, see-through ones
    /// too) over `positions`, its vertices as laid on the ground, in the
    /// world. `rgb`: the texture's first texel; `alpha`: of 255.
    pub fn add(
        &mut self,
        model: &GpuModel,
        positions: impl Iterator<Item = [f32; 3]>,
        rgb: [u8; 3],
        alpha: u8,
    ) {
        let color = [rgb[0], rgb[1], rgb[2], alpha];
        let first = self.verts.len();
        self.verts
            .extend(positions.map(|pos| Vertex { pos, color }));
        let count = (self.verts.len() - first) as u32;
        let first = first as u32;
        for face in model.order.as_chunks::<3>().0 {
            if face.iter().all(|&i| i < count) {
                self.tris.extend(face.iter().map(|&i| first + i));
            }
        }
    }

    /// Draws what [`ShadowRenderer::add`] gathered, and forgets it. After
    /// the ground and the solid things, before the water.
    pub fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, globals: &Globals) {
        if !self.tris.is_empty() {
            self.vertices.write(gpu, bytemuck::cast_slice(&self.verts));
            self.indices.write(gpu, bytemuck::cast_slice(&self.tris));
            pass.set_bind_group(0, globals.group(), &[]);
            pass.set_vertex_buffer(0, self.vertices.buf.slice(..));
            pass.set_index_buffer(self.indices.buf.slice(..), wgpu::IndexFormat::Uint32);
            for pipeline in &self.passes {
                pass.set_pipeline(pipeline);
                pass.draw_indexed(0..self.tris.len() as u32, 0, 0..1);
            }
        }
        self.verts.clear();
        self.tris.clear();
    }
}

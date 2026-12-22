//! RT MODE's offscreen frame and composite pass (`shaders/rt_composite.wgsl`).
//! The scene draws into an offscreen colour target instead of the screen;
//! the composite then writes it to the screen, adding god rays. Built the
//! first time a frame asks for it, so a game without RT MODE pays nothing.

use crate::gpu::Gpu;

/// What the composite needs of the scene this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RtFrame {
    /// The sun's place on the screen, 0..1, y down.
    pub sun_uv: [f32; 2],
    /// God ray strength; 0 copies the frame unchanged.
    pub strength: f32,
    /// The weather look: fog, dust and rain (`render::rt_look`).
    pub look: super::rt_look::RtLook,
    /// Phase 7: contact shadows, the fog's sun glow, rays through the fog.
    pub shading: super::rt_shading::RtShading,
}

/// The offscreen colour target, and the pass that composites it.
pub struct RtComposite {
    colour: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    params: wgpu::Buffer,
}

impl RtComposite {
    /// `depth`: the frame's depth texture (`TEXTURE_BINDING` usage).
    pub fn new(gpu: &Gpu, size: (u32, u32), depth: &wgpu::Texture) -> Self {
        let dev = &gpu.device;
        let colour = dev
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("rt frame"),
                size: wgpu::Extent3d {
                    width: size.0.max(1),
                    height: size.1.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: gpu.color_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        let depth = depth.create_view(&wgpu::TextureViewDescriptor {
            aspect: wgpu::TextureAspect::DepthOnly,
            ..Default::default()
        });
        let params = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rt params"),
            size: 256,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rt composite"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let group = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rt composite"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&colour),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&depth),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: params.as_entire_binding(),
                },
            ],
        });
        let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rt composite"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/rt_composite.wgsl").into()),
        });
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rt composite"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("rt composite"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(gpu.color_format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            colour,
            pipeline,
            group,
            params,
        }
    }

    /// Where the scene's pass draws its colour.
    pub fn target(&self) -> &wgpu::TextureView {
        &self.colour
    }

    /// Records the composite pass into `out`.
    pub fn composite(
        &self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        out: &wgpu::TextureView,
        rt: RtFrame,
    ) {
        let mut data = [0.0f32; 64];
        data[..4].copy_from_slice(&[
            rt.sun_uv[0],
            rt.sun_uv[1],
            rt.strength.max(0.0),
            rt.look.time,
        ]);
        data[4..32].copy_from_slice(&rt.look.words());
        data[32..].copy_from_slice(&rt.shading.words());
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&data));
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rt composite"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

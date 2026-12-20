//! RT MODE phase 0: what a backend lets a shader do with the hunt's depth
//! format (`DEPTH_FORMAT`, Depth24PlusStencil8): read its depth aspect, and
//! sample it through a comparison sampler (what shadow maps need).
//! Hardware-only checks (Terascale GL, the phone) are listed in
//! `todo/awaiting.md` (local); this runs on whatever adapter is present.

use super::*;
use crate::gpu::DEPTH_FORMAT;

const PROBE_WGSL: &str = "
@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var cmp: sampler_comparison;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let load = textureLoad(depth, vec2<i32>(pos.xy), 0);
    let uv = pos.xy / 4.0;
    // The stored depth is 0.5: a reference nearer than it is lit (1).
    let lit = textureSampleCompareLevel(depth, cmp, uv, 0.25);
    let shadowed = textureSampleCompareLevel(depth, cmp, uv, 0.75);
    return vec4<f32>(load, lit, shadowed, 1.0);
}
";

#[test]
#[ignore = "requires an available wgpu adapter"]
fn depth_aspect_is_loadable_and_comparison_sampled() -> anyhow::Result<()> {
    let (gpu, target) = Gpu::offscreen((4, 4))?;
    let crate::gpu::Target::Offscreen { texture: out } = target else {
        anyhow::bail!("not offscreen");
    };
    let info = gpu.adapter_info();
    eprintln!("depth probe on {:?} ({})", info.backend, info.name);
    let errors = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let depth = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("probe depth"),
        size: wgpu::Extent3d {
            width: 4,
            height: 4,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let full = depth.create_view(&Default::default());
    let aspect = depth.create_view(&wgpu::TextureViewDescriptor {
        aspect: wgpu::TextureAspect::DepthOnly,
        ..Default::default()
    });
    let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        compare: Some(wgpu::CompareFunction::LessEqual),
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    let layout = gpu
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("probe"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("probe"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&aspect),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    let module = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("probe"),
            source: wgpu::ShaderSource::Wgsl(PROBE_WGSL.into()),
        });
    let pl = gpu
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("probe"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
    let pipe = gpu
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("probe"),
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
    let out_view = out.create_view(&Default::default());
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    // The depth buffer, written by a pass that clears it to 0.5.
    drop(enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: &full,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0.5),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0),
                store: wgpu::StoreOp::Discard,
            }),
        }),
        ..Default::default()
    }));
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &out_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
    gpu.queue.submit([enc.finish()]);
    if let Some(error) = pollster::block_on(errors.pop()) {
        anyhow::bail!("{error}");
    }
    let px = gpu.read_rgba(&out)?;
    for p in px.chunks(4) {
        // 0.5 as 8 bits is 127 or 128; the comparison answers are exact.
        assert!((126..=129).contains(&p[0]), "depth read {}", p[0]);
        assert_eq!((p[1], p[2]), (255, 0), "comparison answers {p:?}");
    }
    Ok(())
}

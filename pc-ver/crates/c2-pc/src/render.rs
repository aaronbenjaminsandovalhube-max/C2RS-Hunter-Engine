//! GPU renderers for models, terrain and sky, shared by the viewers.

use bytemuck::{Pod, Zeroable};
use c2_core::model::{PreparedFace, PreparedModel, MODEL_TEXTURE_SIZE};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use crate::gpu::{Gpu, DEPTH_FORMAT};

const COMMON: &str = include_str!("shaders/common.wgsl");
const FOG_ZONES: &str = include_str!("shaders/fog_zones.wgsl");

fn shader(gpu: &Gpu, label: &str, body: &str) -> wgpu::ShaderModule {
    gpu.device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(shader_source(body).into()),
        })
}

/// A shader's whole source: `body` after the shared globals and fog zones.
fn shader_source(body: &str) -> String {
    format!("{COMMON}\n{FOG_ZONES}\n{body}")
}

/// Zones in `fog_zones.wgsl` (`FogsMap` entries are bytes).
const FOG_ZONE_SLOTS: usize = 256;

/// `FogsMap` cells per side (one per 2x2 map cells).
const FOG_MAP_SIZE: u32 = 512;

/// `model.wgsl` with its ground light (`model_data.wgsl`).
const MODEL_WGSL: &str = concat!(
    include_str!("shaders/model_data.wgsl"),
    "\n",
    include_str!("shaders/model.wgsl")
);

fn model_shader(gpu: &Gpu) -> wgpu::ShaderModule {
    shader(gpu, "model", MODEL_WGSL)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GlobalsData {
    pub view_proj: [[f32; 4]; 4],
    pub proj: [[f32; 4]; 4],
    pub cam_pos: [f32; 4],
    pub fog_color: [f32; 4],
    pub fog: [f32; 4],
    pub misc: [f32; 4],
    pub daylight: [f32; 4],
    pub torch: [f32; 4],
    pub water: [f32; 4],
    pub sun: [f32; 4],
    pub moon: [f32; 4],
    pub reflect: [f32; 4],
}

/// Script mods' weather (`crate::look::Sky`) in the globals, after
/// [`GlobalsData`]: `common.wgsl`'s `lit`, `shade`, `sky_k` and `look`. All
/// zero, and off, unless a script's sky is on ([`Globals::write_look`]).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default, PartialEq, Debug)]
pub struct LookGlobals {
    /// xyz: the sun's light on the world, a factor; w: 1 when on.
    pub lit: [f32; 4],
    /// xyz: the shadows', a factor; w: clouds over the whole sky, 0..1.
    pub shade: [f32; 4],
    /// The sky plane's colour and opacity, factors.
    pub sky: [f32; 4],
    /// x: the clouds' scroll in ms (0..131072), in place of the clock's.
    pub clouds: [f32; 4],
}

/// Per-frame values shared by every shader.
pub struct FrameParams {
    pub view: Mat4,
    pub proj: Mat4,
    pub eye: Vec3,
    pub fog_rgb: [f32; 3],
    pub fog: (f32, f32),
    pub daylight: [f32; 3],
    /// Procedural stars for dynamic-time hunts only.
    pub stars: bool,
    pub night_vision: f32,
    pub ambient: f32,
    pub flashlight: bool,
    pub narrow_flashlight: bool,
    pub time_s: f32,
    /// `(OptBrightness + 128) / 256`, applied to every texture.
    pub brightness: f32,
    /// Desaturated night (PC option `desaturated_night`): how far the world
    /// goes grey and dark, 0..1 (the night's weight with night vision off).
    pub night_grey: f32,
    /// What the water the camera is under lets through of the ground's
    /// colour, per channel (`water_tint`); ones: nothing absorbed.
    pub absorb: [f32; 3],
    pub sky: SkyLight,
    /// The water's mirror for this frame (PC option `modern_reflections`):
    /// the level mirrored, and the size in pixels of the target the water
    /// is drawn to. `None`: the water reflects nothing.
    pub mirror: Option<(f32, (u32, u32))>,
}

/// Where the sun and moon are, for the sky's glow (PC option
/// `modern_sky_glow`).
#[derive(Clone, Copy, Default)]
pub struct SkyLight {
    /// `Sun3dPos`: the sun's offset from the camera, world axes.
    pub sun: [f32; 3],
    /// The moon's.
    pub moon: [f32; 3],
    /// The glow is on.
    pub glow: bool,
}

/// What the sky draws for the sun and the moon.
#[derive(Clone, Copy)]
pub struct SkyBodies {
    /// `Sun3dPos`: the sun's offset from the camera, world axes.
    pub sun: [f32; 3],
    /// The moon's.
    pub moon: [f32; 3],
    /// How visible `(sun, moon)` are, 0..1.
    pub alphas: (f32, f32),
    /// RT MODE: fade the halo's faintest rings out (`fs_sun`), so the
    /// billboard's texture steps do not show as a hard edge on a dim sky.
    pub soft: bool,
}

impl SkyBodies {
    /// The original's: the moon in its night place, the sun and the moon
    /// faded by how much it is `night` (0..1).
    pub fn original(sun: [f32; 3], night: f32) -> Self {
        Self {
            sun,
            moon: c2_core::area::TimeOfDay::Night.sun_pos(),
            alphas: (1.0 - night, night),
            soft: false,
        }
    }
}

pub struct Globals {
    buf: wgpu::Buffer,
    /// `FogZones` in `fog_zones.wgsl`.
    zones: wgpu::Buffer,
    /// The fog zone map's view, kept to rebuild the groups.
    cells: wgpu::TextureView,
    pub layout: wgpu::BindGroupLayout,
    /// Bound for the frame, with no shadow maps (`shadow_map::Off`).
    group: wgpu::BindGroup,
    /// With RT MODE's shadow maps (`Globals::attach_shadow`).
    live: Option<wgpu::BindGroup>,
    /// A shadow pass is being drawn: it binds `group`, as the maps it
    /// fills cannot be sampled at the same time.
    casting: std::rc::Rc<std::cell::Cell<bool>>,
}

impl Globals {
    /// With no fog zones.
    pub fn new(gpu: &Gpu) -> Self {
        Self::with_fog_zones(gpu, &[], &[])
    }

    /// With an area's fog zones: `map` its `FogsMap`, `fogs` its `.RSC` fog
    /// list (`c2_core::fog`). They show once [`Globals::write_fog_frame`]
    /// turns them on.
    pub fn with_fog_zones(gpu: &Gpu, map: &[u8], fogs: &[c2_formats::rsc::Fog]) -> Self {
        let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: (std::mem::size_of::<GlobalsData>() + std::mem::size_of::<LookGlobals>()) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cells = gpu.data_texture(
            "fog zone map",
            wgpu::TextureFormat::R8Uint,
            FOG_MAP_SIZE,
            map,
        );
        let zones = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("fog zones"),
                contents: bytemuck::cast_slice(&fog_zone_data(fogs)),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
        let layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("globals"),
                entries: &[
                    uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                    data_entry(1, DataKind::Uint, wgpu::ShaderStages::VERTEX_FRAGMENT),
                    uniform_entry(2, wgpu::ShaderStages::VERTEX_FRAGMENT),
                    uniform_entry(3, wgpu::ShaderStages::FRAGMENT),
                    shadow_map::map_entry(4),
                    shadow_map::sampler_entry(5),
                ],
            });
        let off = shadow_map::Off::new(gpu);
        let group = Self::make_group(
            gpu,
            &layout,
            [&buf, &zones],
            &cells,
            [&off.params],
            &off.view,
            &off.sampler,
        );
        Self {
            buf,
            zones,
            cells,
            layout,
            group,
            live: None,
            casting: Default::default(),
        }
    }

    fn make_group(
        gpu: &Gpu,
        layout: &wgpu::BindGroupLayout,
        [buf, zones]: [&wgpu::Buffer; 2],
        cells: &wgpu::TextureView,
        [shadow]: [&wgpu::Buffer; 1],
        map: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(cells),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: zones.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: shadow.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(map),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    /// The group a pass binds at 0: the frame's, with RT MODE's shadow maps
    /// once attached, but not while they are being drawn.
    pub fn group(&self) -> &wgpu::BindGroup {
        match &self.live {
            Some(live) if !self.casting.get() => live,
            _ => &self.group,
        }
    }

    /// Script mods' weather ([`LookGlobals`]; the default turns it off).
    pub fn write_look(&self, gpu: &Gpu, l: &LookGlobals) {
        let at = std::mem::size_of::<GlobalsData>() as u64;
        gpu.queue.write_buffer(&self.buf, at, bytemuck::bytes_of(l));
    }

    /// The map's fog zones again after a change of their tops (script
    /// mods' fog volumes): colours and tops, as [`Globals::with_fog_zones`].
    pub fn write_fog_tops(&self, gpu: &Gpu, fogs: &[c2_formats::rsc::Fog]) {
        let n = fogs.len().min(FOG_ZONE_SLOTS - 1);
        if n == 0 {
            return;
        }
        let d = fog_zone_data(fogs);
        let vec4 = std::mem::size_of::<[f32; 4]>() as u64;
        gpu.queue
            .write_buffer(&self.zones, 2 * vec4, bytemuck::cast_slice(&d[2..2 + n]));
    }

    /// The frame's side of the fog zones (`fog_zones.wgsl`).
    pub fn write_fog_frame(&self, gpu: &Gpu, f: &FogFrame) {
        let frame = [
            f32::from(f.camera.unwrap_or(0)),
            f32::from(u8::from(f.on)),
            f.glow,
            f32::from(u8::from(f.underwater.is_some())),
        ];
        gpu.queue
            .write_buffer(&self.zones, 0, bytemuck::cast_slice(&frame));
        // The water's fog in slot 0, which no map zone uses (`FogsList[127]`
        // in the original, rewritten each frame from the camera's water).
        if let Some(([r, g, b], level)) = f.underwater {
            let vec4 = std::mem::size_of::<[f32; 4]>() as u64;
            let colour = [r, g, b, level];
            let shape = [
                c2_core::fog::UNDERWATER_TRANSP * f.underwater_reach,
                c2_core::fog::UNDERWATER_LIMIT,
                1.0,
                0.0,
            ];
            gpu.queue
                .write_buffer(&self.zones, vec4, bytemuck::cast_slice(&colour));
            let at = vec4 * (1 + FOG_ZONE_SLOTS as u64);
            gpu.queue
                .write_buffer(&self.zones, at, bytemuck::cast_slice(&shape));
        }
    }

    pub fn write(&self, gpu: &Gpu, f: &FrameParams) {
        let d = GlobalsData {
            view_proj: (f.proj * f.view).to_cols_array_2d(),
            proj: f.proj.to_cols_array_2d(),
            cam_pos: f.eye.extend(1.0).to_array(),
            fog_color: [f.fog_rgb[0], f.fog_rgb[1], f.fog_rgb[2], 1.0],
            fog: [f.fog.0, f.fog.1, f.night_grey, 0.0],
            daylight: [
                f.daylight[0],
                f.daylight[1],
                f.daylight[2],
                f32::from(f.stars),
            ],
            misc: [f.night_vision, f.time_s, f.brightness, f.ambient],
            torch: f
                .view
                .inverse()
                .transform_vector3(Vec3::NEG_Z)
                .extend(if !f.flashlight {
                    0.0
                } else if f.narrow_flashlight {
                    2.0
                } else {
                    1.0
                })
                .to_array(),
            water: [f.absorb[0], f.absorb[1], f.absorb[2], 0.0],
            sun: Vec3::from(f.sky.sun)
                .normalize_or_zero()
                .extend(f32::from(f.sky.glow))
                .to_array(),
            moon: Vec3::from(f.sky.moon)
                .normalize_or_zero()
                .extend(0.0)
                .to_array(),
            reflect: f.mirror.map_or([0.0; 4], |(level, (w, h))| {
                [level, 1.0, 1.0 / w.max(1) as f32, 1.0 / h.max(1) as f32]
            }),
        };
        gpu.queue.write_buffer(&self.buf, 0, bytemuck::bytes_of(&d));
    }
}

/// The frame's side of the fog zones.
#[derive(Clone, Copy, Default)]
pub struct FogFrame {
    /// The zone the camera is in (`c2_core::fog::Zones::camera_zone`).
    pub camera: Option<u8>,
    /// The map's zones show (above water).
    pub on: bool,
    /// The sun's glow through them (PC option `modern_fog_glow`); 0 off.
    pub glow: f32,
    /// Original underwater fog (PC option `original_underwater_fog`): the
    /// camera is under water whose fog has this colour (0..1 RGB) and top
    /// (world units). Every point is then in that fog (`Hunt2.cpp`: zone 127).
    pub underwater: Option<([f32; 3], f32)>,
    /// Scales that fog's `Transp` (1; [`c2_core::fog::SCUBA_VIEW_K`] with
    /// scuba gear).
    pub underwater_reach: f32,
}

/// `FogZones` in `fog_zones.wgsl`, off: the frame's vec4, then per zone its
/// colour and top, then its `Transp`, `FLimit` and presence.
fn fog_zone_data(fogs: &[c2_formats::rsc::Fog]) -> Vec<[f32; 4]> {
    let mut d = vec![[0.0; 4]; 1 + 2 * FOG_ZONE_SLOTS];
    for (i, f) in fogs.iter().take(FOG_ZONE_SLOTS - 1).enumerate() {
        let [r, g, b] = c2_core::fog::rgb(f.rgb);
        d[2 + i] = [r, g, b, f.y_begin * c2_core::H_SCALE];
        d[2 + FOG_ZONE_SLOTS + i] = [f.transp, f.f_limit, 1.0, 0.0];
    }
    d
}

fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

/// The texel type of a [`data_entry`].
#[derive(Clone, Copy)]
enum DataKind {
    Uint,
    Float,
}

/// Map data the vertex shader reads with `textureLoad` (`Gpu::data_texture`).
fn data_entry(
    binding: u32,
    kind: DataKind,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayoutEntry {
    let sample_type = match kind {
        DataKind::Uint => wgpu::TextureSampleType::Uint,
        DataKind::Float => wgpu::TextureSampleType::Float { filterable: false },
    };
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn texture_entries(first: u32) -> [wgpu::BindGroupLayoutEntry; 2] {
    [
        wgpu::BindGroupLayoutEntry {
            binding: first,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            binding: first + 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        },
    ]
}

fn texture_group(
    gpu: &Gpu,
    label: &str,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> (wgpu::BindGroupLayout, wgpu::BindGroup) {
    let layout = gpu
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(label),
            entries: &texture_entries(0),
        });
    let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    (layout, group)
}

fn depth_state(write: bool, compare: wgpu::CompareFunction) -> Option<wgpu::DepthStencilState> {
    Some(wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(write),
        depth_compare: Some(compare),
        stencil: Default::default(),
        bias: Default::default(),
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Blend {
    Opaque,
    /// Alpha blending, depth-tested but not written.
    Alpha,
    /// Alpha blending without depth testing (sky).
    Background,
    /// `dst + src` without depth testing (sun, moon).
    Additive,
    /// `dst + src`, depth-tested but not written (water rings).
    AdditiveDepth,
    /// Replaces the colour, depth-tested but not written (outlines).
    Overlay,
}

struct PipelineDesc<'a> {
    label: &'a str,
    module: &'a wgpu::ShaderModule,
    layout: &'a wgpu::PipelineLayout,
    vs: &'a str,
    fs: &'a str,
    buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    blend: Blend,
}

fn pipeline(gpu: &Gpu, d: PipelineDesc<'_>) -> wgpu::RenderPipeline {
    use wgpu::CompareFunction::{Always, Less};
    let additive = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent::OVER,
    };
    let (blend, depth_stencil) = match d.blend {
        Blend::Opaque => (None, depth_state(true, Less)),
        Blend::Alpha => (
            Some(wgpu::BlendState::ALPHA_BLENDING),
            depth_state(false, Less),
        ),
        Blend::Background => (
            Some(wgpu::BlendState::ALPHA_BLENDING),
            depth_state(false, Always),
        ),
        Blend::Additive => (Some(additive), depth_state(false, Always)),
        Blend::AdditiveDepth => (Some(additive), depth_state(false, Less)),
        Blend::Overlay => (None, depth_state(false, Less)),
    };
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(d.label),
            layout: Some(d.layout),
            vertex: wgpu::VertexState {
                module: d.module,
                entry_point: Some(d.vs),
                compilation_options: Default::default(),
                buffers: d.buffers,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: d.module,
                entry_point: Some(d.fs),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.color_format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
}

fn pipeline_layout(
    gpu: &Gpu,
    label: &str,
    groups: &[&wgpu::BindGroupLayout],
) -> wgpu::PipelineLayout {
    let groups: Vec<Option<&wgpu::BindGroupLayout>> = groups.iter().copied().map(Some).collect();
    gpu.device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &groups,
            immediate_size: 0,
        })
}

// ---------------------------------------------------------------- models

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ModelVertex {
    pos: [f32; 3],
    uv: [f32; 2],
    vlight: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct Instance {
    pub offset: [f32; 3],
    pub turns: f32,
    pub light: f32,
    pub layer: u32,
    /// Screen-door fade, 0 = solid. `d` in 0..1 keeps a pixel where the
    /// dither pattern is at least `d` (fading out); `-d` keeps the rest
    /// (fading in), so a model at `d` and its sprite at `-d` cover each
    /// pixel once.
    pub dither: f32,
}

/// One model on the GPU: faces expanded to unshared vertices (solid, cutout,
/// then blended), so a new animation pose is a single buffer write.
pub struct GpuModel {
    vbuf: wgpu::Buffer,
    /// Face corner -> vertex index, in draw order.
    order: Vec<u32>,
    uvs: Vec<[f32; 2]>,
    /// Per-vertex `VLight` for the 4 rotations; empty = unlit (all zero).
    vlights: Vec<[f32; 4]>,
    opaque: u32, // End of solid vertices.
    cutout: u32, // End of solid + cutout vertices.
    total: u32,
}

impl GpuModel {
    pub fn new(gpu: &Gpu, m: &PreparedModel, vlights: Vec<[f32; 4]>) -> Self {
        let mut order = Vec::new();
        let mut uvs = Vec::new();
        let (opaque, blended): (Vec<&PreparedFace>, Vec<&PreparedFace>) =
            m.faces.iter().partition(|f| !f.is_transparent());
        let (solid, cutout): (Vec<_>, Vec<_>) = opaque
            .iter()
            .partition(|f| f.flags & c2_formats::model::face_flags::OPACITY == 0);
        let solid_count = solid.len() as u32 * 3;
        for f in solid
            .into_iter()
            .chain(cutout)
            .copied()
            .chain(blended.iter().copied())
        {
            for k in 0..3 {
                order.push(f.v[k]);
                uvs.push(f.uv[k]);
            }
        }
        let verts: Vec<_> = Self::vertices(&order, &uvs, &vlights, &m.positions).collect();
        let empty = [0u8; std::mem::size_of::<ModelVertex>()];
        let vbuf = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("model vertices"),
                contents: if verts.is_empty() {
                    &empty
                } else {
                    bytemuck::cast_slice(&verts)
                },
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
        Self {
            vbuf,
            order,
            uvs,
            vlights,
            opaque: solid_count,
            cutout: opaque.len() as u32 * 3,
            total: (opaque.len() + blended.len()) as u32 * 3,
        }
    }

    fn vertices<'a>(
        order: &'a [u32],
        uvs: &'a [[f32; 2]],
        vlights: &'a [[f32; 4]],
        positions: &'a [[f32; 3]],
    ) -> impl Iterator<Item = ModelVertex> + 'a {
        order.iter().zip(uvs).map(move |(&i, &uv)| ModelVertex {
            pos: positions.get(i as usize).copied().unwrap_or_default(),
            uv,
            vlight: vlights.get(i as usize).copied().unwrap_or_default(),
        })
    }

    fn write_vertices(
        order: &[u32],
        uvs: &[[f32; 2]],
        vlights: &[[f32; 4]],
        positions: &[[f32; 3]],
        mut dst: wgpu::WriteOnly<'_, [u8]>,
    ) {
        let size = std::mem::size_of::<ModelVertex>();
        for (i, vertex) in Self::vertices(order, uvs, vlights, positions).enumerate() {
            // Staging memory need not have ModelVertex's alignment. Copy
            // bytes rather than casting the destination to a vertex slice.
            dst.slice(i * size..(i + 1) * size)
                .copy_from_slice(bytemuck::bytes_of(&vertex));
        }
    }

    pub fn set_lighting(&mut self, gpu: &Gpu, lights: Vec<[f32; 4]>, positions: &[[f32; 3]]) {
        self.vlights = lights;
        self.set_pose(gpu, positions);
    }

    /// Uploads a new pose (same vertex count as the rest pose).
    pub fn set_pose(&self, gpu: &Gpu, positions: &[[f32; 3]]) {
        let Some(size) =
            wgpu::BufferSize::new((self.order.len() * std::mem::size_of::<ModelVertex>()) as u64)
        else {
            return;
        };
        let Some(mut dst) = gpu.queue.write_buffer_with(&self.vbuf, 0, size) else {
            return;
        };
        // Expand into upload staging directly, avoiding a temporary vertex
        // vector and its copy into wgpu's staging allocation.
        Self::write_vertices(
            &self.order,
            &self.uvs,
            &self.vlights,
            positions,
            dst.slice(..),
        );
    }
}

pub struct ModelRenderer {
    opaque: wgpu::RenderPipeline,
    cutout: wgpu::RenderPipeline,
    blend: wgpu::RenderPipeline,
    /// [`ModelRenderer::with_outlines`]; `None`: outlines are not drawn.
    outline: Option<outline::OutlinePipelines>,
    tex_layout: wgpu::BindGroupLayout,
    textures: wgpu::BindGroup,
    instances: wgpu::Buffer,
    capacity: usize,
}

#[cfg(test)]
mod pose_upload_tests {
    use super::{GpuModel, ModelVertex};

    #[test]
    #[ignore = "requires an available wgpu adapter"]
    fn staged_pose_reaches_gpu_with_expected_bytes() -> anyhow::Result<()> {
        let (gpu, _) = crate::gpu::Gpu::offscreen((1, 1))?;
        let expected = [
            ModelVertex {
                pos: [4.0, 5.0, 6.0],
                uv: [0.1, 0.2],
                vlight: [0.0; 4],
            },
            ModelVertex {
                pos: [1.0, 2.0, 3.0],
                uv: [0.3, 0.4],
                vlight: [0.0; 4],
            },
        ];
        let size = std::mem::size_of_val(&expected) as u64;
        let model = GpuModel {
            vbuf: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pose upload test"),
                size,
                usage: wgpu::BufferUsages::VERTEX
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            order: vec![1, 0],
            uvs: vec![[0.1, 0.2], [0.3, 0.4]],
            vlights: vec![],
            opaque: 2,
            cutout: 2,
            total: 2,
        };
        model.set_pose(&gpu, &[[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pose readback test"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&model.vbuf, 0, &readback, 0, size);
        gpu.queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv()??;
        let bytes = slice
            .get_mapped_range()
            .map_err(|e| anyhow::anyhow!("readback: {e:?}"))?;
        assert_eq!(&*bytes, bytemuck::cast_slice::<_, u8>(&expected));
        Ok(())
    }

    #[test]
    fn staging_bytes_preserve_face_order_uvs_lights_and_missing_vertex_defaults() {
        let expected = [
            ModelVertex {
                pos: [7.0, 8.0, 9.0],
                uv: [0.1, 0.2],
                vlight: [3.0; 4],
            },
            ModelVertex {
                pos: [1.0, 2.0, 3.0],
                uv: [0.3, 0.4],
                vlight: [1.0; 4],
            },
            ModelVertex {
                pos: [7.0, 8.0, 9.0],
                uv: [0.5, 0.6],
                vlight: [3.0; 4],
            },
            ModelVertex {
                pos: [0.0; 3],
                uv: [0.7, 0.8],
                vlight: [0.0; 4],
            },
        ];
        let expected_bytes = bytemuck::cast_slice::<_, u8>(&expected);
        // Offset the destination to exercise byte writes without assuming
        // staging storage has the alignment of ModelVertex.
        let mut storage = vec![0xAB; expected_bytes.len() + 2];
        GpuModel::write_vertices(
            &[2, 0, 2, 99],
            &[[0.1, 0.2], [0.3, 0.4], [0.5, 0.6], [0.7, 0.8]],
            &[[1.0; 4], [2.0; 4], [3.0; 4]],
            &[[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]],
            wgpu::WriteOnly::from_mut(&mut storage[1..expected_bytes.len() + 1]),
        );
        assert_eq!(&storage[1..expected_bytes.len() + 1], expected_bytes);
        assert_eq!(storage[0], 0xAB);
        assert_eq!(storage[storage.len() - 1], 0xAB);
    }
}

fn model_buffers() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
    [
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ModelVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &VERTEX_ATTRS,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Instance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRS,
        }),
    ]
}

const VERTEX_ATTRS: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4];
const INSTANCE_ATTRS: [wgpu::VertexAttribute; 5] =
    wgpu::vertex_attr_array![3 => Float32x3, 4 => Float32, 5 => Float32, 6 => Uint32, 7 => Float32];

impl ModelRenderer {
    /// `textures`: one 256x256 RGBA8 texture per model, indexed by `Instance::layer`.
    pub fn new(gpu: &Gpu, globals: &Globals, textures: &[&[u8]]) -> Self {
        Self::with_entry(gpu, globals, textures, "vs", &[])
    }

    /// For an area's objects: `light_map` (1024x1024) lights instances with
    /// a negative light per vertex from the ground under them
    /// (`CalcModelGroundLight`).
    pub fn with_ground(
        gpu: &Gpu,
        globals: &Globals,
        textures: &[&[u8]],
        light_map: &[[u8; 3]],
    ) -> Self {
        let packed: Vec<u8> = light_map
            .iter()
            .flat_map(|v| [v[0], v[1], v[2], 0])
            .collect();
        Self::with_entry(gpu, globals, textures, "vs", &packed)
    }

    /// For the first-person weapon (always in front of the world).
    pub fn near(gpu: &Gpu, globals: &Globals, textures: &[&[u8]]) -> Self {
        Self::with_entry(gpu, globals, textures, "vs_near", &[])
    }

    /// Additive, depth-tested (water rings).
    pub fn additive(gpu: &Gpu, globals: &Globals, textures: &[&[u8]]) -> Self {
        let mut r = Self::with_entry(gpu, globals, textures, "vs", &[]);
        r.opaque = r.blend_variant(gpu, globals, "fs_add", Blend::AdditiveDepth);
        r.cutout = r.blend_variant(gpu, globals, "fs_add", Blend::AdditiveDepth);
        r.blend = r.blend_variant(gpu, globals, "fs_add", Blend::AdditiveDepth);
        r
    }

    fn blend_variant(
        &self,
        gpu: &Gpu,
        globals: &Globals,
        fs: &str,
        blend: Blend,
    ) -> wgpu::RenderPipeline {
        let layout = pipeline_layout(gpu, "model", &[&globals.layout, &self.tex_layout]);
        let module = model_shader(gpu);
        let buffers = model_buffers();
        pipeline(
            gpu,
            PipelineDesc {
                label: "model additive",
                module: &module,
                layout: &layout,
                vs: "vs",
                fs,
                buffers: &buffers,
                blend,
            },
        )
    }

    fn with_entry(
        gpu: &Gpu,
        globals: &Globals,
        textures: &[&[u8]],
        vs: &str,
        ground: &[u8],
    ) -> Self {
        let size = MODEL_TEXTURE_SIZE as u32;
        let view = gpu.world_texture_array("model textures", size, size, textures);
        let [t0, t1] = texture_entries(0);
        let tex_layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("model tex"),
                entries: &[
                    t0,
                    t1,
                    data_entry(2, DataKind::Uint, wgpu::ShaderStages::VERTEX),
                ],
            });
        // One texel per map cell (`model_data.wgsl`); one dark texel for
        // models that are not ground-lit.
        let ground = gpu.data_texture(
            "ground light",
            wgpu::TextureFormat::Rgba8Uint,
            c2_formats::map::MAP_SIZE as u32,
            ground,
        );
        let sampler = gpu.sampler(crate::gpu::world_linear(), false);
        let group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("model tex"),
            layout: &tex_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&ground),
                },
            ],
        });
        let layout = pipeline_layout(gpu, "model", &[&globals.layout, &tex_layout]);
        let module = model_shader(gpu);
        let buffers = model_buffers();
        let desc = |label, fs, blend| PipelineDesc {
            label,
            module: &module,
            layout: &layout,
            vs,
            fs,
            buffers: &buffers,
            blend,
        };
        let opaque = pipeline(gpu, desc("model opaque", "fs_opaque", Blend::Opaque));
        let cutout = pipeline(gpu, desc("model cutout", "fs_cutout", Blend::Opaque));
        let blend = pipeline(gpu, desc("model blend", "fs_blend", Blend::Alpha));
        let capacity = 1024;
        let instances = Self::instance_buffer(gpu, capacity);
        Self {
            opaque,
            cutout,
            blend,
            outline: None,
            tex_layout,
            textures: group,
            instances,
            capacity,
        }
    }

    fn instance_buffer(gpu: &Gpu, n: usize) -> wgpu::Buffer {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: (n * std::mem::size_of::<Instance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Draws solid and cutout faces before blended faces. Only cutout faces
    /// alpha-test the shared texture, as in renderd3d.cpp: d3dFlushBuffer.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        globals: &Globals,
        batches: &[(&GpuModel, &[Instance])],
    ) {
        self.draw_outlined(gpu, pass, globals, batches, &[]);
    }

    /// [`ModelRenderer::draw`], with an outline first around the first
    /// instance of each batch `outlined` names (only once
    /// [`ModelRenderer::with_outlines`] built the pipelines).
    pub fn draw_outlined(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        globals: &Globals,
        batches: &[(&GpuModel, &[Instance])],
        outlined: &[(usize, c2_core::game::Outline)],
    ) {
        let outlined: Vec<(usize, c2_core::game::Outline, Instance)> = if self.outline.is_some() {
            outlined
                .iter()
                .filter_map(|&(b, t)| Some((b, t, *batches.get(b)?.1.first()?)))
                .collect()
        } else {
            Vec::new()
        };
        let plain: usize = batches.iter().map(|(_, i)| i.len()).sum();
        let total = plain + outlined.len() * outline::DIRECTIONS;
        if total == 0 {
            return;
        }
        if total > self.capacity {
            self.capacity = total.next_power_of_two();
            self.instances = Self::instance_buffer(gpu, self.capacity);
        }
        // Straight into the upload staging, batch by batch: no gathered copy.
        let stride = std::mem::size_of::<Instance>();
        let Some(size) = wgpu::BufferSize::new((total * stride) as u64) else {
            return;
        };
        let Some(mut dst) = gpu.queue.write_buffer_with(&self.instances, 0, size) else {
            return;
        };
        let mut at = 0;
        for (_, inst) in batches {
            let bytes: &[u8] = bytemuck::cast_slice(inst);
            dst.slice(at..at + bytes.len()).copy_from_slice(bytes);
            at += bytes.len();
        }
        // The outlines' copies after every batch's instances.
        for &(_, tint, base) in &outlined {
            let copies = outline::copies(base, tint);
            let bytes: &[u8] = bytemuck::cast_slice(&copies);
            dst.slice(at..at + bytes.len()).copy_from_slice(bytes);
            at += bytes.len();
        }
        drop(dst);
        pass.set_bind_group(0, globals.group(), &[]);
        pass.set_bind_group(1, &self.textures, &[]);
        pass.set_vertex_buffer(1, self.instances.slice(..));
        if let (Some(o), false) = (&self.outline, outlined.is_empty()) {
            let which: Vec<usize> = outlined.iter().map(|&(b, ..)| b).collect();
            o.draw(pass, batches, &which, plain as u32);
        }
        for (pipe, phase) in [(&self.opaque, 0), (&self.cutout, 1), (&self.blend, 2)] {
            pass.set_pipeline(pipe);
            let mut first = 0u32;
            for (m, inst) in batches {
                let n = inst.len() as u32;
                let range = match phase {
                    0 => 0..m.opaque,
                    1 => m.opaque..m.cutout,
                    _ => m.cutout..m.total,
                };
                if !range.is_empty() && n > 0 {
                    pass.set_vertex_buffer(0, m.vbuf.slice(..));
                    pass.draw(range, first..first + n);
                }
                first += n;
            }
        }
    }
}

mod frustum;
pub use frustum::Frustum;
mod outline;
mod shadow;
pub use shadow::ShadowRenderer;
pub mod terrain;
pub use terrain::TerrainRenderer;

#[cfg(test)]
#[path = "render_time_tests.rs"]
mod time_tests;

#[cfg(test)]
#[path = "render_rt_tests.rs"]
mod rt_tests;

#[cfg(test)]
#[path = "render_rt_look_tests.rs"]
mod rt_look_tests;

#[cfg(test)]
#[path = "render_shadow_map_tests.rs"]
mod shadow_map_tests;

#[cfg(test)]
#[path = "render_depth_probe_tests.rs"]
mod depth_probe_tests;

#[cfg(test)]
#[path = "render_water_tests.rs"]
mod water_tests;

#[cfg(test)]
#[path = "render_fog_tests.rs"]
mod fog_tests;

#[cfg(test)]
#[path = "render_shader_tests.rs"]
mod shader_tests;

#[cfg(test)]
#[path = "render_shadow_tests.rs"]
mod shadow_tests;

mod sky;
pub use sky::SkyRenderer;
mod droplets;
pub use droplets::{DropletRenderer, Wet, DROPLETS_ENABLED};
mod streaks;
pub use streaks::{Streak, StreakRenderer};
pub mod reflection;
pub mod rt_composite;
pub mod rt_look;
pub mod rt_shading;
pub mod shadow_map;
pub use rt_composite::RtFrame;
pub use rt_look::RtLook;
pub use rt_shading::RtShading;

// ---------------------------------------------------------------- particles

/// One disc: centre, world radius, centre and edge colour (RGBA 0..1).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct Disc {
    pub center: [f32; 3],
    pub radius: f32,
    pub c0: [f32; 4],
    pub c1: [f32; 4],
}

const DISC_ATTRS: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32, 2 => Float32x4, 3 => Float32x4];

pub struct DiscRenderer {
    pipeline: wgpu::RenderPipeline,
    buf: wgpu::Buffer,
    capacity: usize,
}

impl DiscRenderer {
    pub fn new(gpu: &Gpu, globals: &Globals) -> Self {
        let layout = pipeline_layout(gpu, "discs", &[&globals.layout]);
        let module = shader(gpu, "particles", include_str!("shaders/particles.wgsl"));
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Disc>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &DISC_ATTRS,
        })];
        let pipeline = pipeline(
            gpu,
            PipelineDesc {
                label: "discs",
                module: &module,
                layout: &layout,
                vs: "vs",
                fs: "fs",
                buffers: &buffers,
                blend: Blend::Alpha,
            },
        );
        let capacity = 256;
        let buf = Self::buffer(gpu, capacity);
        Self {
            pipeline,
            buf,
            capacity,
        }
    }

    fn buffer(gpu: &Gpu, n: usize) -> wgpu::Buffer {
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("discs"),
            size: (n * std::mem::size_of::<Disc>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub fn draw(
        &mut self,
        gpu: &Gpu,
        pass: &mut wgpu::RenderPass<'_>,
        globals: &Globals,
        discs: &[Disc],
    ) {
        if discs.is_empty() {
            return;
        }
        if discs.len() > self.capacity {
            self.capacity = discs.len().next_power_of_two();
            self.buf = Self::buffer(gpu, self.capacity);
        }
        gpu.queue
            .write_buffer(&self.buf, 0, bytemuck::cast_slice(discs));
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, globals.group(), &[]);
        pass.set_vertex_buffer(0, self.buf.slice(..));
        pass.draw(0..6, 0..discs.len() as u32);
    }
}

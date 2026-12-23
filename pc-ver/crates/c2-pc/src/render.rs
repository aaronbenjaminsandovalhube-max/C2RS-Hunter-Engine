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

impl GlobalsData {
    /// The shaders' view of a frame.
    fn new(f: &FrameParams) -> Self {
        Self {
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
            water: [
                f.absorb[0],
                f.absorb[1],
                f.absorb[2],
                f32::from(f.look.water),
            ],
            sun: Vec3::from(f.sky.sun)
                .normalize_or_zero()
                .extend(f32::from(f.sky.glow))
                .to_array(),
            moon: Vec3::from(f.sky.moon)
                .normalize_or_zero()
                .extend(f32::from(f.look.on))
                .to_array(),
            reflect: f.mirror.map_or([0.0; 4], |(level, (w, h))| {
                [level, 1.0, 1.0 / w.max(1) as f32, 1.0 / h.max(1) as f32]
            }),
        }
    }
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
    /// The water's mirror for this frame (PC option `pretty_water`):
    /// the level mirrored, and the size in pixels of the target the water
    /// is drawn to. `None`: the water reflects nothing.
    pub mirror: Option<(f32, (u32, u32))>,
    /// Which parts of Overhauled graphics' look are drawn; the default is
    /// none of them.
    pub look: crate::rt::Look,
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

/// Side length of the procedural seamless micro-detail noise texture.
const DETAIL_NOISE_SIZE: u32 = 256;

/// Deterministic integer hash mapped to `0.0..=1.0`, wrapped to `period`.
fn tileable_hash(x: u32, y: u32, period: u32, seed: u32) -> f32 {
    let wx = x % period;
    let wy = y % period;
    let mut h = wx
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(wy.wrapping_mul(0x85eb_ca77))
        .wrapping_add(seed.wrapping_mul(0xc2b2_ae3d));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h as f32) / (u32::MAX as f32)
}

/// C2-continuous quintic fade for smooth micro-normal gradients.
fn fade5(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// One octave of periodic value noise in `0.0..=1.0`.
fn periodic_noise(u: f32, v: f32, period: u32, seed: u32) -> f32 {
    let pf = period as f32;
    let x = u * pf;
    let y = v * pf;
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let fx = fade5(x - x.floor());
    let fy = fade5(y - y.floor());
    let n00 = tileable_hash(x0, y0, period, seed);
    let n10 = tileable_hash(x0.wrapping_add(1), y0, period, seed);
    let n01 = tileable_hash(x0, y0.wrapping_add(1), period, seed);
    let n11 = tileable_hash(x0.wrapping_add(1), y0.wrapping_add(1), period, seed);
    let nx0 = n00 + (n10 - n00) * fx;
    let nx1 = n01 + (n11 - n01) * fx;
    nx0 + (nx1 - nx0) * fy
}

/// Generates a deterministic 256×256 seamless grayscale (`R8Unorm`) micro-detail
/// noise texture on the CPU at startup. Every octave wraps modulo its period so
/// opposite edges match smoothly in both value and gradient.
fn detail_noise_texture() -> Vec<u8> {
    let size = DETAIL_NOISE_SIZE as usize;
    let inv = 1.0 / (DETAIL_NOISE_SIZE as f32);
    let mut data = Vec::with_capacity(size * size);
    let octaves: [(u32, f32, u32); 4] = [
        (8, 0.50, 11),
        (16, 0.25, 29),
        (32, 0.15, 53),
        (64, 0.10, 97),
    ];
    for y in 0..size {
        let v = (y as f32) * inv;
        for x in 0..size {
            let u = (x as f32) * inv;
            let mut sum = 0.0;
            for (period, weight, seed) in octaves {
                sum += periodic_noise(u, v, period, seed) * weight;
            }
            data.push((sum.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    data
}

pub struct Globals {
    buf: wgpu::Buffer,
    /// `FogZones` in `fog_zones.wgsl`.
    zones: wgpu::Buffer,
    /// The fog zone map's view, kept to rebuild the groups.
    cells: wgpu::TextureView,
    /// Procedural 256×256 seamless grayscale micro-detail noise (`common.wgsl`).
    detail_view: wgpu::TextureView,
    detail_sampler: wgpu::Sampler,
    pub layout: wgpu::BindGroupLayout,
    /// Bound for the frame, with no shadow maps (`shadow_map::Off`).
    group: wgpu::BindGroup,
    /// With RT MODE's shadow maps (`Globals::attach_shadow`).
    live: Option<wgpu::BindGroup>,
    /// Per-cascade uniform buffers and bind groups (shadow maps unbound) so
    /// all cascades can be recorded into one command encoder and submission.
    cascade: Option<(
        [wgpu::Buffer; shadow_map::CASCADES],
        [wgpu::BindGroup; shadow_map::CASCADES],
    )>,
    /// Holds the active shadow cascade index while a shadow pass is recorded.
    casting: std::rc::Rc<std::cell::Cell<Option<usize>>>,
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
        let detail_bytes = detail_noise_texture();
        let detail_view = gpu.data_texture(
            "detail noise",
            wgpu::TextureFormat::R8Unorm,
            DETAIL_NOISE_SIZE,
            &detail_bytes,
        );
        let detail_sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("detail noise sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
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
                    wgpu::BindGroupLayoutEntry {
                        binding: 6,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 7,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    shadow_map::depth_entry(8),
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
            &detail_view,
            &detail_sampler,
        );
        Self {
            buf,
            zones,
            cells,
            detail_view,
            detail_sampler,
            layout,
            group,
            live: None,
            cascade: None,
            casting: Default::default(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn make_group(
        gpu: &Gpu,
        layout: &wgpu::BindGroupLayout,
        [buf, zones]: [&wgpu::Buffer; 2],
        cells: &wgpu::TextureView,
        [shadow]: [&wgpu::Buffer; 1],
        map: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        detail_view: &wgpu::TextureView,
        detail_sampler: &wgpu::Sampler,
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
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(detail_view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::Sampler(detail_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(map),
                },
            ],
        })
    }

    /// The active shadow cascade index while recording a shadow pass.
    pub fn casting_cascade(&self) -> Option<usize> {
        self.casting.get()
    }

    /// The group a pass binds at 0: the frame's, with RT MODE's shadow maps
    /// once attached, or the active shadow cascade's map-less group while
    /// shadows are being recorded.
    pub fn group(&self) -> &wgpu::BindGroup {
        if let Some(i) = self.casting.get() {
            if let Some((_, groups)) = &self.cascade {
                return &groups[i];
            }
            return &self.group;
        }
        self.live.as_ref().unwrap_or(&self.group)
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
        if self.casting.get().is_some() {
            return;
        }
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
        let d = GlobalsData::new(f);
        let target = match (self.casting.get(), &self.cascade) {
            (Some(i), Some((bufs, _))) => &bufs[i],
            _ => &self.buf,
        };
        gpu.queue.write_buffer(target, 0, bytemuck::bytes_of(&d));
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
    pipeline_with_cull(gpu, d, None)
}

fn pipeline_with_cull(
    gpu: &Gpu,
    d: PipelineDesc<'_>,
    cull_mode: Option<wgpu::Face>,
) -> wgpu::RenderPipeline {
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
                cull_mode,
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

/// Raster bias of the shadow maps, against acne on slopes steep to the light.
/// The slope term does the work; `shadow_light` (`common.wgsl`) adds its own
/// per-cascade bias on top. No clamp: GLES does not offer one everywhere.
const SHADOW_DEPTH_BIAS: wgpu::DepthBiasState = wgpu::DepthBiasState {
    constant: 2,
    slope_scale: 2.0,
    clamp: 0.0,
};

#[allow(clippy::too_many_arguments)]
fn shadow_pipeline_with_cull(
    gpu: &Gpu,
    label: &str,
    module: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    vs: &str,
    fs: Option<&str>,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    cull_mode: Option<wgpu::Face>,
) -> wgpu::RenderPipeline {
    let fragment = fs.map(|entry| wgpu::FragmentState {
        module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        targets: &[],
    });
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode,
                ..Default::default()
            },
            depth_stencil: depth_state(true, wgpu::CompareFunction::Less).map(|d| {
                wgpu::DepthStencilState {
                    bias: SHADOW_DEPTH_BIAS,
                    ..d
                }
            }),
            multisample: Default::default(),
            fragment,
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
    normal: [f32; 3],
}

/// Cosine of the 60-degree crease angle threshold for smooth vertex normals.
const SMOOTH_CREASE_COS: f32 = 0.5;

#[derive(Default)]
struct SmoothScratch {
    face_weighted: Vec<[f32; 3]>,
    face_unit: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
}

/// Precomputed CSR adjacency and rest-pose winding sign for crease-angle
/// smoothed vertex normals on solid character faces.
struct SmoothNormals {
    winding_sign: f32,
    vert_face_offsets: Vec<u32>,
    vert_faces: Vec<u32>,
    scratch: std::cell::RefCell<SmoothScratch>,
}

impl SmoothNormals {
    fn new(solid_order: &[u32], positions: &[[f32; 3]]) -> Self {
        let faces = solid_order.len() / 3;
        let mut signed_vol = 0.0f32;
        let mut counts = vec![0u32; positions.len()];
        for f in 0..faces {
            let i0 = solid_order[f * 3] as usize;
            let i1 = solid_order[f * 3 + 1] as usize;
            let i2 = solid_order[f * 3 + 2] as usize;
            if let (Some(&p0), Some(&p1), Some(&p2)) =
                (positions.get(i0), positions.get(i1), positions.get(i2))
            {
                let cx = p1[1] * p2[2] - p1[2] * p2[1];
                let cy = p1[2] * p2[0] - p1[0] * p2[2];
                let cz = p1[0] * p2[1] - p1[1] * p2[0];
                signed_vol += p0[0] * cx + p0[1] * cy + p0[2] * cz;
            }
            for &i in &[i0, i1, i2] {
                if let Some(c) = counts.get_mut(i) {
                    *c += 1;
                }
            }
        }
        let winding_sign = if signed_vol < 0.0 { -1.0 } else { 1.0 };
        let mut vert_face_offsets = Vec::with_capacity(positions.len() + 1);
        let mut total = 0u32;
        vert_face_offsets.push(0);
        for &c in &counts {
            total += c;
            vert_face_offsets.push(total);
        }
        let mut cursor = vert_face_offsets[..positions.len()].to_vec();
        let mut vert_faces = vec![0u32; total as usize];
        for f in 0..faces {
            for k in 0..3 {
                let vi = solid_order[f * 3 + k] as usize;
                if let Some(at) = cursor.get_mut(vi) {
                    vert_faces[*at as usize] = f as u32;
                    *at += 1;
                }
            }
        }
        Self {
            winding_sign,
            vert_face_offsets,
            vert_faces,
            scratch: std::cell::RefCell::new(SmoothScratch {
                face_weighted: Vec::with_capacity(faces),
                face_unit: Vec::with_capacity(faces),
                normals: Vec::with_capacity(solid_order.len()),
            }),
        }
    }

    fn compute_into(
        &self,
        order: &[u32],
        opaque: usize,
        positions: &[[f32; 3]],
        out: &mut SmoothScratch,
    ) {
        let solid_faces = opaque / 3;
        out.face_weighted.clear();
        out.face_unit.clear();
        out.normals.clear();
        out.normals.resize(order.len(), [0.0; 3]);

        for f in 0..solid_faces {
            let i0 = order[f * 3] as usize;
            let i1 = order[f * 3 + 1] as usize;
            let i2 = order[f * 3 + 2] as usize;
            let p0 = positions.get(i0).copied().unwrap_or_default();
            let p1 = positions.get(i1).copied().unwrap_or_default();
            let p2 = positions.get(i2).copied().unwrap_or_default();
            let u = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            let w = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
            let raw = [
                (u[1] * w[2] - u[2] * w[1]) * self.winding_sign,
                (u[2] * w[0] - u[0] * w[2]) * self.winding_sign,
                (u[0] * w[1] - u[1] * w[0]) * self.winding_sign,
            ];
            let len = (raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2]).sqrt();
            let unit = if len > 1e-6 {
                [raw[0] / len, raw[1] / len, raw[2] / len]
            } else {
                [0.0; 3]
            };
            out.face_weighted.push(raw);
            out.face_unit.push(unit);
        }

        let vcount = self.vert_face_offsets.len().saturating_sub(1);
        for f in 0..solid_faces {
            let fn_unit = out.face_unit[f];
            let fn_len_sq =
                fn_unit[0] * fn_unit[0] + fn_unit[1] * fn_unit[1] + fn_unit[2] * fn_unit[2];
            if fn_len_sq < 0.25 {
                continue;
            }
            for k in 0..3 {
                let corner = f * 3 + k;
                let vi = order[corner] as usize;
                let mut sum = [0.0f32; 3];
                if vi < vcount {
                    let start = self.vert_face_offsets[vi] as usize;
                    let end = self.vert_face_offsets[vi + 1] as usize;
                    for &g in &self.vert_faces[start..end] {
                        let gu = out.face_unit[g as usize];
                        let dot = fn_unit[0] * gu[0] + fn_unit[1] * gu[1] + fn_unit[2] * gu[2];
                        if dot >= SMOOTH_CREASE_COS {
                            let gw = out.face_weighted[g as usize];
                            sum[0] += gw[0];
                            sum[1] += gw[1];
                            sum[2] += gw[2];
                        }
                    }
                }
                let slen = (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt();
                out.normals[corner] = if slen > 1e-6 {
                    [sum[0] / slen, sum[1] / slen, sum[2] / slen]
                } else {
                    fn_unit
                };
            }
        }
    }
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
    /// Optional crease-angle smoothed vertex normals (characters/hunters).
    smooth: Option<SmoothNormals>,
}

impl GpuModel {
    pub fn new(gpu: &Gpu, m: &PreparedModel, vlights: Vec<[f32; 4]>) -> Self {
        Self::build(gpu, m, vlights, false)
    }

    /// Builds a model whose solid faces carry crease-angle (~60°) smoothed
    /// outward vertex normals, updated on every pose upload.
    pub fn new_smooth(gpu: &Gpu, m: &PreparedModel, vlights: Vec<[f32; 4]>) -> Self {
        Self::build(gpu, m, vlights, true)
    }

    fn build(gpu: &Gpu, m: &PreparedModel, vlights: Vec<[f32; 4]>, smoothed: bool) -> Self {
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
        let smooth =
            smoothed.then(|| SmoothNormals::new(&order[..solid_count as usize], &m.positions));
        let verts: Vec<_> = if let Some(s) = &smooth {
            let mut scratch = s.scratch.borrow_mut();
            s.compute_into(&order, solid_count as usize, &m.positions, &mut scratch);
            Self::vertices(&order, &uvs, &vlights, &m.positions, &scratch.normals).collect()
        } else {
            Self::vertices(&order, &uvs, &vlights, &m.positions, &[]).collect()
        };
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
            smooth,
        }
    }

    fn vertices<'a>(
        order: &'a [u32],
        uvs: &'a [[f32; 2]],
        vlights: &'a [[f32; 4]],
        positions: &'a [[f32; 3]],
        normals: &'a [[f32; 3]],
    ) -> impl Iterator<Item = ModelVertex> + 'a {
        order
            .iter()
            .zip(uvs)
            .enumerate()
            .map(move |(corner, (&i, &uv))| ModelVertex {
                pos: positions.get(i as usize).copied().unwrap_or_default(),
                uv,
                vlight: vlights.get(i as usize).copied().unwrap_or_default(),
                normal: normals.get(corner).copied().unwrap_or_default(),
            })
    }

    fn write_vertices(
        order: &[u32],
        uvs: &[[f32; 2]],
        vlights: &[[f32; 4]],
        positions: &[[f32; 3]],
        normals: &[[f32; 3]],
        mut dst: wgpu::WriteOnly<'_, [u8]>,
    ) {
        let size = std::mem::size_of::<ModelVertex>();
        for (i, vertex) in Self::vertices(order, uvs, vlights, positions, normals).enumerate() {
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
        if let Some(s) = &self.smooth {
            let mut scratch = s.scratch.borrow_mut();
            s.compute_into(&self.order, self.opaque as usize, positions, &mut scratch);
            Self::write_vertices(
                &self.order,
                &self.uvs,
                &self.vlights,
                positions,
                &scratch.normals,
                dst.slice(..),
            );
        } else {
            Self::write_vertices(
                &self.order,
                &self.uvs,
                &self.vlights,
                positions,
                &[],
                dst.slice(..),
            );
        }
    }
}

pub struct ModelRenderer {
    opaque: wgpu::RenderPipeline,
    cutout: wgpu::RenderPipeline,
    blend: wgpu::RenderPipeline,
    shadow_opaque: wgpu::RenderPipeline,
    shadow_cutout: wgpu::RenderPipeline,
    /// [`ModelRenderer::with_outlines`]; `None`: outlines are not drawn.
    outline: Option<outline::OutlinePipelines>,
    tex_layout: wgpu::BindGroupLayout,
    textures: wgpu::BindGroup,
    /// Textures in more than one size (HD skins); `None`: the one 256 array.
    skins: Option<skins::Skins>,
    instances: wgpu::Buffer,
    capacity: usize,
    shadow_instances: Option<[wgpu::Buffer; shadow_map::CASCADES]>,
    shadow_capacity: [usize; shadow_map::CASCADES],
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
                normal: [0.0; 3],
            },
            ModelVertex {
                pos: [1.0, 2.0, 3.0],
                uv: [0.3, 0.4],
                vlight: [0.0; 4],
                normal: [0.0; 3],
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
            smooth: None,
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
                normal: [0.0; 3],
            },
            ModelVertex {
                pos: [1.0, 2.0, 3.0],
                uv: [0.3, 0.4],
                vlight: [1.0; 4],
                normal: [0.0; 3],
            },
            ModelVertex {
                pos: [7.0, 8.0, 9.0],
                uv: [0.5, 0.6],
                vlight: [3.0; 4],
                normal: [0.0; 3],
            },
            ModelVertex {
                pos: [0.0; 3],
                uv: [0.7, 0.8],
                vlight: [0.0; 4],
                normal: [0.0; 3],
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
            &[],
            wgpu::WriteOnly::from_mut(&mut storage[1..expected_bytes.len() + 1]),
        );
        assert_eq!(&storage[1..expected_bytes.len() + 1], expected_bytes);
        assert_eq!(storage[0], 0xAB);
        assert_eq!(storage[storage.len() - 1], 0xAB);
    }

    #[test]
    fn smooth_normals_average_below_crease_and_split_above() {
        // Two triangles sharing edge (0, 1): dihedral angle 45 deg (should smooth).
        let a = 45.0f32.to_radians();
        let pos_smooth = [
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [-a.cos(), 0.0, a.sin()],
        ];
        let order = [0, 2, 1, 0, 1, 3];
        let sn = super::SmoothNormals::new(&order, &pos_smooth);
        let mut scratch = sn.scratch.borrow_mut();
        sn.compute_into(&order, order.len(), &pos_smooth, &mut scratch);
        let n0_a = scratch.normals[0];
        let n0_b = scratch.normals[3];
        let diff = ((n0_a[0] - n0_b[0]).powi(2)
            + (n0_a[1] - n0_b[1]).powi(2)
            + (n0_a[2] - n0_b[2]).powi(2))
        .sqrt();
        assert!(
            diff < 1e-4,
            "expected shared normal below 60 deg, got {n0_a:?} vs {n0_b:?}"
        );

        // Same topology at 90 deg (should split along the crease).
        let pos_sharp = [
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        sn.compute_into(&order, order.len(), &pos_sharp, &mut scratch);
        let n0_a = scratch.normals[0];
        let n0_b = scratch.normals[3];
        let dot = n0_a[0] * n0_b[0] + n0_a[1] * n0_b[1] + n0_a[2] * n0_b[2];
        assert!(
            dot.abs() < 1e-4,
            "expected crease split at 90 deg, got {n0_a:?} vs {n0_b:?}"
        );
    }

    #[test]
    fn smooth_normals_orient_outward_for_both_cw_and_ccw_closed_meshes() {
        let pos = [
            [-1.0, -1.0, -1.0],
            [1.0, -1.0, -1.0],
            [1.0, 1.0, -1.0],
            [-1.0, 1.0, -1.0],
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, 1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
        ];
        // Outward-CCW cube triangles.
        let ccw: [u32; 36] = [
            0, 2, 1, 0, 3, 2, // -Z
            4, 5, 6, 4, 6, 7, // +Z
            0, 1, 5, 0, 5, 4, // -Y
            3, 6, 2, 3, 7, 6, // +Y
            0, 4, 7, 0, 7, 3, // -X
            1, 2, 6, 1, 6, 5, // +X
        ];
        let mut cw = ccw;
        for f in 0..12 {
            cw.swap(f * 3 + 1, f * 3 + 2);
        }
        for (name, order) in [("ccw", ccw), ("cw", cw)] {
            let sn = super::SmoothNormals::new(&order, &pos);
            let mut scratch = sn.scratch.borrow_mut();
            sn.compute_into(&order, order.len(), &pos, &mut scratch);
            for (c, &vi) in order.iter().enumerate() {
                let p = pos[vi as usize];
                let n = scratch.normals[c];
                let dot = p[0] * n[0] + p[1] * n[1] + p[2] * n[2];
                assert!(
                    dot > 0.5,
                    "{name} corner {c} normal {n:?} points inward at {p:?}"
                );
            }
        }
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

const VERTEX_ATTRS: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4, 8 => Float32x3];
const INSTANCE_ATTRS: [wgpu::VertexAttribute; 5] =
    wgpu::vertex_attr_array![3 => Float32x3, 4 => Float32, 5 => Float32, 6 => Uint32, 7 => Float32];

impl ModelRenderer {
    /// `textures`: one RGBA8 texture per model, indexed by `Instance::layer`:
    /// 256x256, or for an HD skin a square 512 or 1024 one (smaller on a
    /// device that cannot hold it).
    pub fn new(gpu: &Gpu, globals: &Globals, textures: &[&[u8]]) -> Self {
        Self::with_entry(gpu, globals, textures, "vs", &[])
    }

    /// Back-face culled model renderer (used for the local hunter's 1P legs
    /// so interior tube faces never render when looking down). Tagged with
    /// scene alpha 0.75: they cast contact shadows but not SSAO.
    #[cfg(feature = "multiplayer")]
    pub fn backface_culled(gpu: &Gpu, globals: &Globals, textures: &[&[u8]]) -> Self {
        Self::with_entry_cull(
            gpu,
            globals,
            textures,
            "vs",
            "fs_opaque_no_ao",
            &[],
            Some(wgpu::Face::Back),
        )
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
        Self::with_entry_cull(gpu, globals, textures, vs, "fs_opaque", ground, None)
    }

    fn with_entry_cull(
        gpu: &Gpu,
        globals: &Globals,
        textures: &[&[u8]],
        vs: &str,
        opaque_fs: &str,
        ground: &[u8],
        cull_mode: Option<wgpu::Face>,
    ) -> Self {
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
        let make_group = |view: &wgpu::TextureView| {
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("model tex"),
                layout: &tex_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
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
            })
        };
        // The games' 256 array, unless a skin needs more than one size.
        let mut skins = skins::Skins::new(gpu, textures, make_group);
        let group = match skins.as_mut().and_then(|s| s.groups[0].take()) {
            Some(g) => g,
            None => {
                let size = MODEL_TEXTURE_SIZE as u32;
                make_group(&gpu.world_texture_array("model textures", size, size, textures))
            }
        };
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
        let opaque = pipeline_with_cull(
            gpu,
            desc("model opaque", opaque_fs, Blend::Opaque),
            cull_mode,
        );
        let cutout = pipeline_with_cull(
            gpu,
            desc("model cutout", "fs_cutout", Blend::Opaque),
            cull_mode,
        );
        let blend = pipeline_with_cull(
            gpu,
            desc("model blend", "fs_blend", Blend::Alpha),
            cull_mode,
        );
        let shadow_opaque = shadow_pipeline_with_cull(
            gpu,
            "model shadow opaque",
            &module,
            &layout,
            vs,
            None,
            &buffers,
            cull_mode,
        );
        let shadow_cutout = shadow_pipeline_with_cull(
            gpu,
            "model shadow cutout",
            &module,
            &layout,
            vs,
            Some("fs_shadow_cutout"),
            &buffers,
            cull_mode,
        );
        let capacity = 1024;
        let instances = Self::instance_buffer(gpu, capacity);
        Self {
            opaque,
            cutout,
            blend,
            shadow_opaque,
            shadow_cutout,
            outline: None,
            tex_layout,
            textures: group,
            skins,
            instances,
            capacity,
            shadow_instances: None,
            shadow_capacity: [0; shadow_map::CASCADES],
        }
    }

    /// The bind group of texture size `bucket` (0: the games' 256).
    fn group(&self, bucket: usize) -> &wgpu::BindGroup {
        self.skins
            .as_ref()
            .and_then(|s| s.groups.get(bucket))
            .and_then(Option::as_ref)
            .unwrap_or(&self.textures)
    }

    /// Draws `range` of the bound model for `inst`, which start at instance
    /// `first`: one draw per run of a texture size, each with its bind group.
    /// Instance layers are local to a size's array, so every pass that reads
    /// the texture draws through this.
    fn draw_runs(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        range: std::ops::Range<u32>,
        inst: &[Instance],
        first: u32,
    ) {
        match &self.skins {
            Some(sk) => {
                for (bucket, r) in sk.runs(inst) {
                    pass.set_bind_group(1, self.group(bucket), &[]);
                    pass.draw(range.clone(), first + r.start..first + r.end);
                }
            }
            None => pass.draw(range, first..first + inst.len() as u32),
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
        let cascade = globals.casting_cascade();
        let outlined: Vec<(usize, c2_core::game::Outline, Instance)> =
            if cascade.is_none() && self.outline.is_some() {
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
        let target_buf = if let Some(slot) = cascade {
            let bufs = self.shadow_instances.get_or_insert_with(|| {
                let init = 256;
                self.shadow_capacity = [init; shadow_map::CASCADES];
                std::array::from_fn(|_| Self::instance_buffer(gpu, init))
            });
            if total > self.shadow_capacity[slot] {
                let next = total.next_power_of_two();
                self.shadow_capacity[slot] = next;
                bufs[slot] = Self::instance_buffer(gpu, next);
            }
            &bufs[slot]
        } else {
            if total > self.capacity {
                self.capacity = total.next_power_of_two();
                self.instances = Self::instance_buffer(gpu, self.capacity);
            }
            &self.instances
        };
        // Straight into the upload staging, batch by batch: no gathered copy.
        let stride = std::mem::size_of::<Instance>();
        let Some(size) = wgpu::BufferSize::new((total * stride) as u64) else {
            return;
        };
        let Some(mut dst) = gpu.queue.write_buffer_with(target_buf, 0, size) else {
            return;
        };
        let mut at = 0;
        let mut local: Vec<Instance> = Vec::new();
        for (_, inst) in batches {
            let mut inst: &[Instance] = inst;
            if let Some(sk) = &self.skins {
                // Each model's layer within its size's array.
                local.clear();
                local.extend(inst.iter().map(|i| Instance {
                    layer: sk.local_layer(i.layer),
                    ..*i
                }));
                inst = &local;
            }
            let bytes: &[u8] = bytemuck::cast_slice(inst);
            dst.slice(at..at + bytes.len()).copy_from_slice(bytes);
            at += bytes.len();
        }
        // The outlines' copies after every batch's instances.
        for &(_, tint, base) in &outlined {
            let base = match &self.skins {
                Some(sk) => Instance {
                    layer: sk.local_layer(base.layer),
                    ..base
                },
                None => base,
            };
            let copies = outline::copies(base, tint);
            let bytes: &[u8] = bytemuck::cast_slice(&copies);
            dst.slice(at..at + bytes.len()).copy_from_slice(bytes);
            at += bytes.len();
        }
        drop(dst);
        pass.set_bind_group(0, globals.group(), &[]);
        pass.set_bind_group(1, &self.textures, &[]);
        pass.set_vertex_buffer(1, target_buf.slice(..));
        if cascade.is_some() {
            for (pipe, phase) in [(&self.shadow_opaque, 0), (&self.shadow_cutout, 1)] {
                pass.set_pipeline(pipe);
                let mut first = 0u32;
                for (m, inst) in batches {
                    let n = inst.len() as u32;
                    let range = match phase {
                        0 => 0..m.opaque,
                        _ => m.opaque..m.cutout,
                    };
                    if !range.is_empty() && n > 0 {
                        pass.set_vertex_buffer(0, m.vbuf.slice(..));
                        if phase == 0 {
                            // Depth only: the texture is not read.
                            pass.draw(range, first..first + n);
                        } else {
                            self.draw_runs(pass, range, inst, first);
                        }
                    }
                    first += n;
                }
            }
            return;
        }
        if let (Some(o), false) = (&self.outline, outlined.is_empty()) {
            let which: Vec<usize> = outlined.iter().map(|&(b, ..)| b).collect();
            let sizes: Vec<usize> = match &self.skins {
                Some(sk) => outlined.iter().map(|&(.., i)| sk.slot(i.layer).0).collect(),
                None => Vec::new(),
            };
            o.draw(pass, batches, &which, plain as u32, |k| {
                self.skins.as_ref().map(|_| self.group(sizes[k]))
            });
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
                    self.draw_runs(pass, range, inst, first);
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
mod skins;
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

#[cfg(test)]
#[path = "render_skin_tests.rs"]
mod skin_tests;

#[cfg(test)]
#[path = "render_skin_load_tests.rs"]
mod skin_load_tests;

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

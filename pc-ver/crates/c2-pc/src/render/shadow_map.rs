//! RT MODE's cascaded shadow maps (docs/DECISIONS.md, Overhauled graphics phase 6).
//!
//! Three orthographic depth maps around the camera, drawn from the sun's or
//! the moon's side by the area's own renderers (`AreaView`), read by
//! `surface_light` in `common.wgsl` with a small PCF. They darken the baked
//! light, they do not replace it. The frame's globals bind a map-less group
//! until [`ShadowMap::attach`], and while the maps are drawn.

use super::Globals;
use crate::gpu::{Gpu, DEPTH_FORMAT};
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};

/// Cascades, and texels per side of each.
pub const CASCADES: usize = 3;
pub const SIZE: u32 = 2048;

/// How far the ground and the objects may stand above or below what a
/// cascade holds and still cast into it (world units).
const REACH: f32 = 10_000.0;

/// Each cascade's radius, as a share of the view distance.
const RADII: [f32; CASCADES] = [0.06, 0.22, 0.6];

/// Smallest radius, so a short view keeps usable maps.
const MIN_RADIUS: f32 = 1024.0;

/// Where the last cascade starts to fade out, as a share of its half width.
const FADE_FROM: f32 = 0.75;

/// What the shaders read (`Shadow` in `common.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
pub struct ShadowData {
    pub vp: [[[f32; 4]; 4]; CASCADES],
    pub params: [f32; 4],
    pub dir: [f32; 4],
    pub bias: [f32; 4],
    pub push: [f32; 4],
    /// Per cascade: the depth range the clip depth spans, world units.
    pub range: [f32; 4],
    /// Per cascade: one shadow texel in world units.
    pub texel: [f32; 4],
    /// x, y: blocker search and filter taps (0: the four-tap filter), z: the
    /// light's size as a tangent (the penumbra per unit of blocker
    /// distance), w: the widest filter, in texels.
    pub pcss: [f32; 4],
}

/// One cascade: the light's view and projection, and its bias terms.
#[derive(Clone, Copy, Debug)]
pub struct Cascade {
    pub view: Mat4,
    pub proj: Mat4,
    /// Depth bias in clip space, and the push toward the light in world
    /// units.
    pub bias: f32,
    pub push: f32,
    /// The depth range of the map and one texel, world units (for PCSS).
    pub range: f32,
    pub texel: f32,
}

/// The body that lights the scene.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    /// Unit vector toward it.
    pub to_light: Vec3,
    /// How dark a full shadow is, 0..1.
    pub strength: f32,
    /// The soft shadow filter (`rt::Pcss`); no taps: the plain filter.
    pub pcss: crate::rt::Pcss,
}

/// The sun's size as a tangent, enlarged from the real 0.005 so a penumbra
/// shows at the map's resolution.
const LIGHT_SIZE: f32 = 0.03;

/// The cascades for a camera at `eye` looking along `forward` (any length)
/// with `far` the view distance, lit from `to_light` (unit). Each map's
/// middle is snapped to its texels, so shadows do not shimmer as the
/// camera moves.
pub fn cascades(eye: Vec3, forward: Vec3, far: f32, to_light: Vec3) -> [Cascade; CASCADES] {
    let ahead = Vec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
    let up = if to_light.y.abs() > 0.95 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let view = glam::camera::rh::view::look_to_mat4(Vec3::ZERO, -to_light, up);
    RADII.map(|share| {
        let radius = (far * share).max(MIN_RADIUS);
        let r = f64::from(radius);
        let centre = view.transform_point3(eye + ahead * radius * 0.55);
        let texel = 2.0 * radius / SIZE as f32;
        let texel_d = 2.0 * r / f64::from(SIZE);
        // Snap X, Y, and Z in light space to whole shadow-map texel increments
        // using f64 so large world coordinates do not introduce projection
        // cancellation or depth-slice crawling when the camera moves.
        let snapped_x = (f64::from(centre.x) / texel_d).round() * texel_d;
        let snapped_y = (f64::from(centre.y) / texel_d).round() * texel_d;
        let snapped_z = (f64::from(centre.z) / texel_d).round() * texel_d;
        // Light space looks down -z: what is nearer the light is larger z.
        let near = -(snapped_z + r + f64::from(REACH));
        let far_z = -(snapped_z - r);
        let range_d = far_z - near;
        let inv_r = 1.0 / r;
        let inv_range = 1.0 / range_d;
        // Equivalent to right-handed DirectX orthographic(snapped.x - r,
        // snapped.x + r, snapped.y - r, snapped.y + r, near, far_z), built
        // directly from the snapped center to avoid (right - left) cancellation.
        let proj = Mat4::from_cols(
            Vec4::new(inv_r as f32, 0.0, 0.0, 0.0),
            Vec4::new(0.0, inv_r as f32, 0.0, 0.0),
            Vec4::new(0.0, 0.0, (-inv_range) as f32, 0.0),
            Vec4::new(
                (-snapped_x * inv_r) as f32,
                (-snapped_y * inv_r) as f32,
                (-near * inv_range) as f32,
                1.0,
            ),
        );
        let range = range_d as f32;
        Cascade {
            view,
            proj,
            bias: (texel * 2.5 + 1.0) / range,
            push: texel * 1.5,
            range,
            texel,
        }
    })
}

/// The globals' stand-in while no shadow map is read: a one-texel map and a
/// zeroed `Shadow` (strength 0: nothing is darkened).
pub struct Off {
    pub params: wgpu::Buffer,
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
}

pub fn map_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Depth,
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    }
}

/// The maps bound a second time for `textureLoad` (`shadow_depth`): a depth
/// view may be read as unfilterable float, which GLSL supports.
pub fn depth_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    }
}

pub fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
        count: None,
    }
}

fn depth_array(gpu: &Gpu, label: &str, size: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: CASCADES as u32,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn sample_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        aspect: wgpu::TextureAspect::DepthOnly,
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

impl Off {
    pub fn new(gpu: &Gpu) -> Self {
        let texture = depth_array(gpu, "shadow off", 1);
        Self {
            params: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shadow off"),
                size: std::mem::size_of::<ShadowData>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            view: sample_view(&texture),
            sampler: comparison_sampler(gpu),
        }
    }
}

fn comparison_sampler(gpu: &Gpu) -> wgpu::Sampler {
    gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("shadow"),
        compare: Some(wgpu::CompareFunction::LessEqual),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

/// The cascades' depth maps and what draws into them.
pub struct ShadowMap {
    layers: Vec<wgpu::TextureView>,
    params: wgpu::Buffer,
    /// Shared with the globals: holds the cascade index while one is drawn.
    casting: std::rc::Rc<std::cell::Cell<Option<usize>>>,
    _texture: wgpu::Texture,
}

/// What draws one cascade's casters: the pass, the light's view and
/// projection.
pub type DrawCasters<'a> = dyn FnMut(&Gpu, &mut wgpu::RenderPass<'_>, Mat4, Mat4) + 'a;

impl ShadowMap {
    /// Makes the maps and binds them in `globals` (read by the frame once
    /// [`ShadowMap::light`] sets a strength).
    pub fn new(gpu: &Gpu, globals: &mut Globals) -> Self {
        let texture = depth_array(gpu, "shadow map", SIZE);
        let layers = (0..CASCADES as u32)
            .map(|layer| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    aspect: wgpu::TextureAspect::All,
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let params = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shadow"),
            size: std::mem::size_of::<ShadowData>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = comparison_sampler(gpu);
        globals.attach_shadow(gpu, &params, &sample_view(&texture), &sampler);
        Self {
            layers,
            params,
            casting: globals.casting.clone(),
            _texture: texture,
        }
    }

    /// Turns the shadows off for the frame.
    pub fn off(&self, gpu: &Gpu) {
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&ShadowData::default()));
    }

    /// Draws the cascades for `light` around the camera and turns the
    /// shadows on for the frame. All cascades are batched into a single
    /// depth-only command encoder and queue submission.
    pub fn light(
        &self,
        gpu: &Gpu,
        light: Light,
        camera: (Vec3, Vec3, f32),
        draw: &mut DrawCasters<'_>,
    ) {
        let (eye, forward, far) = camera;
        let set = cascades(eye, forward, far, light.to_light);
        let mut data = ShadowData {
            params: [light.strength, 1.0 / SIZE as f32, FADE_FROM, 0.0],
            dir: light.to_light.extend(0.0).to_array(),
            pcss: [
                light.pcss.blocker_taps as f32,
                light.pcss.filter_taps as f32,
                LIGHT_SIZE,
                light.pcss.max_texels,
            ],
            ..Default::default()
        };
        for (i, c) in set.iter().enumerate() {
            data.vp[i] = (c.proj * c.view).to_cols_array_2d();
            data.bias[i] = c.bias;
            data.push[i] = c.push;
            data.range[i] = c.range;
            data.texel[i] = c.texel;
        }
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("shadow cascades"),
            });
        for (i, (c, layer)) in set.iter().zip(&self.layers).enumerate() {
            self.casting.set(Some(i));
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow map"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: layer,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Discard,
                    }),
                }),
                ..Default::default()
            });
            draw(gpu, &mut pass, c.view, c.proj);
        }
        self.casting.set(None);
        gpu.queue.submit([enc.finish()]);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&data));
    }
}

impl Globals {
    /// Binds RT MODE's shadow maps for the frame's passes and prepares
    /// per-cascade uniform buffers so all cascades can share one submission.
    fn attach_shadow(
        &mut self,
        gpu: &Gpu,
        params: &wgpu::Buffer,
        map: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) {
        self.live = Some(Self::make_group(
            gpu,
            &self.layout,
            [&self.buf, &self.zones],
            &self.cells,
            [params],
            map,
            sampler,
            &self.detail_view,
            &self.detail_sampler,
        ));
        if self.cascade.is_none() {
            let off = Off::new(gpu);
            let buf_size = (std::mem::size_of::<super::GlobalsData>()
                + std::mem::size_of::<super::LookGlobals>()) as u64;
            let bufs: [wgpu::Buffer; CASCADES] = std::array::from_fn(|_| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("shadow cascade globals"),
                    size: buf_size,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            });
            let groups: [wgpu::BindGroup; CASCADES] = std::array::from_fn(|i| {
                Self::make_group(
                    gpu,
                    &self.layout,
                    [&bufs[i], &self.zones],
                    &self.cells,
                    [&off.params],
                    &off.view,
                    &off.sampler,
                    &self.detail_view,
                    &self.detail_sampler,
                )
            });
            self.cascade = Some((bufs, groups));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cascades_are_nested_and_follow_the_light() {
        let to_light = Vec3::new(0.3, 0.8, 0.2).normalize();
        let set = cascades(
            Vec3::new(1.0e5, 3000.0, 1.0e5),
            Vec3::NEG_Z,
            18_944.0,
            to_light,
        );
        let span = |c: &Cascade| 1.0 / c.proj.x_axis.x;
        assert!(span(&set[0]) < span(&set[1]) && span(&set[1]) < span(&set[2]));
        // The eye is inside every cascade, and a point toward the light is
        // nearer it than the eye (smaller depth).
        let eye = Vec3::new(1.0e5, 3000.0, 1.0e5);
        for c in &set {
            let p = (c.proj * c.view).project_point3(eye);
            assert!(p.x.abs() < 1.0 && p.y.abs() < 1.0, "{p:?}");
            let up = (c.proj * c.view).project_point3(eye + to_light * 500.0);
            assert!(up.z < p.z && (0.0..1.0).contains(&p.z), "{p:?} {up:?}");
        }
    }

    #[test]
    fn the_middle_is_snapped_to_texels() {
        let to_light = Vec3::new(0.3, 0.8, 0.2).normalize();
        let a = cascades(
            Vec3::new(1.0e5, 3000.0, 1.0e5),
            Vec3::NEG_Z,
            18_944.0,
            to_light,
        );
        let b = cascades(
            Vec3::new(1.0e5 + 0.02, 3000.0, 1.0e5),
            Vec3::NEG_Z,
            18_944.0,
            to_light,
        );
        // Moving less than a texel leaves the near cascade's entire
        // view-projection (including depth offset) unchanged.
        let (a, b) = (
            (a[0].proj * a[0].view).to_cols_array(),
            (b[0].proj * b[0].view).to_cols_array(),
        );
        assert_eq!(a, b);
    }
}

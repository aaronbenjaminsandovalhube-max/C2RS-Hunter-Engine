//! wgpu device + surface setup, and an offscreen target for screenshots.

use std::sync::Arc;

use anyhow::{anyhow, Context, Result};
use winit::window::Window;

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

/// The ground's and models' textures get mip levels (`mips.rs`), so far,
/// small surfaces neither shimmer nor cost full-size texture reads
/// (docs/DECISIONS.md).
pub const WORLD_MIPS: bool = true;

/// Mip chain for world textures. `C2_DIAG_MIPS=0|1` overrides the
/// default for texture-detail diagnostics (`docs/TEXTURE-DETAIL.md`).
pub fn world_mips() -> bool {
    match std::env::var("C2_DIAG_MIPS").as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        _ => WORLD_MIPS,
    }
}

static CLASSIC_FILTER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Classic filter (Video option): point-sample ground and model textures, as
/// the original's software renderer. Takes effect for the next area loaded.
pub fn set_classic_filter(on: bool) {
    CLASSIC_FILTER.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether world textures are bilinear. The classic filter option, or
/// `C2_DIAG_FILTER=nearest` for diagnostics, selects point sampling.
pub fn world_linear() -> bool {
    !CLASSIC_FILTER.load(std::sync::atomic::Ordering::Relaxed)
        && std::env::var("C2_DIAG_FILTER").as_deref() != Ok("nearest")
}

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub color_format: wgpu::TextureFormat,
    /// `max_texture_array_layers` actually granted.
    pub max_layers: u32,
    /// Kept to make a new window surface when Android gives the app a new
    /// window after a pause ([`Gpu::window_target`]).
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
}

/// Where frames go: a window surface or an offscreen texture.
pub enum Target {
    Window {
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
    },
    Offscreen {
        texture: wgpu::Texture,
    },
}

pub struct Frame {
    pub size: (u32, u32),
    pub depth: wgpu::TextureView,
    depth_texture: wgpu::Texture,
    /// RT MODE's offscreen frame and composite, made on first use.
    rt: std::cell::OnceCell<crate::render::rt_composite::RtComposite>,
}

impl Frame {
    pub fn new(gpu: &Gpu, size: (u32, u32)) -> Self {
        let depth_texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width: size.0.max(1),
                height: size.1.max(1),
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
        let depth = depth_texture.create_view(&Default::default());
        Self {
            size,
            depth,
            depth_texture,
            rt: std::cell::OnceCell::new(),
        }
    }

    /// RT MODE's offscreen target and composite for this frame size.
    pub fn rt(&self, gpu: &Gpu) -> &crate::render::rt_composite::RtComposite {
        self.rt.get_or_init(|| {
            crate::render::rt_composite::RtComposite::new(gpu, self.size, &self.depth_texture)
        })
    }
}

fn instance(display: Option<winit::event_loop::OwnedDisplayHandle>) -> wgpu::Instance {
    let desc = match display {
        Some(d) => wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(d)),
        None => wgpu::InstanceDescriptor::new_without_display_handle_from_env(),
    };
    wgpu::Instance::new(desc)
}

fn device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue)> {
    let request = |required_limits| {
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("c2rs"),
            required_limits,
            // The benchmark's GPU times, where the adapter has them.
            required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
            ..Default::default()
        }))
    };
    let limits = wgpu::Limits {
        max_texture_array_layers: adapter.limits().max_texture_array_layers,
        ..Default::default()
    };
    match request(limits) {
        Ok(d) => Ok(d),
        // Phone GPUs can fall short of wgpu's desktop defaults somewhere the
        // game never reaches; ask for what the adapter has instead.
        Err(e) => {
            tracing::warn!("default GPU limits refused ({e}); using the adapter's own");
            request(adapter.limits()).context("requesting GPU device")
        }
    }
}

/// The window surface's settings; `format` if the surface offers it.
fn surface_config(
    adapter: &wgpu::Adapter,
    surface: &wgpu::Surface<'static>,
    size: (u32, u32),
    format: Option<wgpu::TextureFormat>,
) -> Result<wgpu::SurfaceConfiguration> {
    let mut config = surface
        .get_default_config(adapter, size.0.max(1), size.1.max(1))
        .ok_or_else(|| anyhow!("surface not supported by adapter"))?;
    // The original lights and fogs raw 16-bit colour values, so keep the maths
    // in that space: non-sRGB surface and textures, no gamma conversion.
    let caps = surface.get_capabilities(adapter);
    let wanted = |f: &&wgpu::TextureFormat| match format {
        Some(want) => **f == want,
        None => !f.has_srgb_suffix(),
    };
    if let Some(f) = caps.formats.iter().find(wanted) {
        config.format = *f;
    }
    config.present_mode = wgpu::PresentMode::AutoVsync;
    Ok(config)
}

impl Gpu {
    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn for_window(
        display: winit::event_loop::OwnedDisplayHandle,
        window: Arc<Window>,
    ) -> Result<(Self, Target)> {
        let size = window.inner_size();
        Self::for_surface(instance(Some(display)), window, (size.width, size.height))
    }

    /// A device and a surface on any window (Android's `NativeWindow`).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn for_native(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        size: (u32, u32),
    ) -> Result<(Self, Target)> {
        Self::for_surface(instance(None), target, size)
    }

    fn for_surface(
        instance: wgpu::Instance,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        size: (u32, u32),
    ) -> Result<(Self, Target)> {
        let surface = instance
            .create_surface(target)
            .context("creating window surface")?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .context("no suitable GPU adapter")?;
        tracing::info!("GPU: {:?}", adapter.get_info().name);
        let (device, queue) = device(&adapter)?;
        let config = surface_config(&adapter, &surface, size, None)?;
        surface.configure(&device, &config);
        let max_layers = device.limits().max_texture_array_layers;
        Ok((
            Self {
                device,
                queue,
                color_format: config.format,
                max_layers,
                instance,
                adapter,
            },
            Target::Window { surface, config },
        ))
    }

    /// A surface on a new window (Android: the window is replaced after each
    /// pause), in the colour format the pipelines were built for.
    pub fn new_surface(
        &self,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        size: (u32, u32),
    ) -> Result<Target> {
        let surface = self
            .instance
            .create_surface(target)
            .context("creating window surface")?;
        let config = surface_config(&self.adapter, &surface, size, Some(self.color_format))?;
        anyhow::ensure!(
            config.format == self.color_format,
            "the new window has no {:?} surface",
            self.color_format
        );
        surface.configure(&self.device, &config);
        Ok(Target::Window { surface, config })
    }

    /// The adapter in use (recorded with regression runs).
    pub fn adapter_info(&self) -> wgpu::AdapterInfo {
        self.adapter.get_info()
    }

    /// Runs `build` and returns the first GPU error it raised (a shader the
    /// driver cannot build, a limit it lacks) as an error naming the driver,
    /// in place of wgpu's default handler, which aborts the process.
    pub fn guarded<T>(&self, what: &str, build: impl FnOnce() -> Result<T>) -> Result<T> {
        let internal = self.device.push_error_scope(wgpu::ErrorFilter::Internal);
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let built = build();
        let error = pollster::block_on(validation.pop()).or(pollster::block_on(internal.pop()));
        if let Some(e) = error {
            return Err(anyhow!(
                "{what} needs a feature this graphics driver ({}) lacks: {e}",
                self.adapter_info().name
            ));
        }
        built
    }

    /// A 2D texture of map data for `textureLoad`, the vertex shaders' way
    /// to read it: some drivers (Mesa's r600 for Terascale 2 GPUs) have no
    /// storage buffers in the vertex stage, and every driver has textures
    /// there. `data` fills rows of `width` texels of `format`; a short last
    /// row is padded with zeros, and no data makes one zero texel.
    pub fn data_texture(
        &self,
        label: &str,
        format: wgpu::TextureFormat,
        width: u32,
        data: &[u8],
    ) -> wgpu::TextureView {
        self.data_texture_with(label, format, width, data, wgpu::TextureUsages::empty())
    }

    /// A [`Gpu::data_texture`] that can be written again (`write_texture`
    /// on its view's texture).
    pub fn writable_data_texture(
        &self,
        label: &str,
        format: wgpu::TextureFormat,
        width: u32,
        data: &[u8],
    ) -> wgpu::TextureView {
        self.data_texture_with(label, format, width, data, wgpu::TextureUsages::COPY_DST)
    }

    fn data_texture_with(
        &self,
        label: &str,
        format: wgpu::TextureFormat,
        width: u32,
        data: &[u8],
        usage: wgpu::TextureUsages,
    ) -> wgpu::TextureView {
        use wgpu::util::DeviceExt as _;
        // Uncompressed colour formats only, which all have a texel size.
        let texel = format.block_copy_size(None).unwrap_or(4) as usize;
        let texels = data.len() / texel;
        let width = width.clamp(1, texels.max(1) as u32);
        let height = texels.div_ceil(width as usize).max(1) as u32;
        let mut bytes = data[..texels * texel].to_vec();
        bytes.resize((width * height) as usize * texel, 0);
        let tex = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &bytes,
        );
        tex.create_view(&wgpu::TextureViewDescriptor::default())
    }

    pub fn offscreen(size: (u32, u32)) -> Result<(Self, Target)> {
        let instance = instance(None);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .context("no suitable GPU adapter")?;
        let (device, queue) = device(&adapter)?;
        let color_format = wgpu::TextureFormat::Rgba8Unorm;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: color_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let max_layers = device.limits().max_texture_array_layers;
        Ok((
            Self {
                device,
                queue,
                color_format,
                max_layers,
                instance,
                adapter,
            },
            Target::Offscreen { texture },
        ))
    }

    /// Reads back an offscreen texture as tightly packed RGBA8 rows.
    pub fn read_rgba(&self, texture: &wgpu::Texture) -> Result<Vec<u8>> {
        let (w, h) = (texture.width(), texture.height());
        let row = (w * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            texture.size(),
        );
        self.queue.submit([enc.finish()]);
        let slice = buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .context("waiting for GPU")?;
        rx.recv()
            .context("readback channel")?
            .context("mapping readback buffer")?;
        let data = slice
            .get_mapped_range()
            .map_err(|e| anyhow!("mapping readback buffer: {e:?}"))?;
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let s = (y * row) as usize;
            out.extend_from_slice(&data[s..s + (w * 4) as usize]);
        }
        Ok(out)
    }

    /// Creates a `width x height x layers` RGBA8 array texture from tightly packed layers.
    pub fn texture_array(
        &self,
        label: &str,
        width: u32,
        height: u32,
        layers: &[&[u8]],
    ) -> wgpu::TextureView {
        self.texture_array_with(label, width, height, layers, false)
    }

    /// [`Gpu::texture_array`] for the world's ground and models: with mip
    /// levels where [`WORLD_MIPS`] (see `mips.rs`).
    pub fn world_texture_array(
        &self,
        label: &str,
        width: u32,
        height: u32,
        layers: &[&[u8]],
    ) -> wgpu::TextureView {
        self.texture_array_with(label, width, height, layers, world_mips())
    }

    /// [`Gpu::texture_array`] with or without mip levels, as asked.
    pub fn texture_array_mips(
        &self,
        label: &str,
        width: u32,
        height: u32,
        layers: &[&[u8]],
        mips: bool,
    ) -> wgpu::TextureView {
        self.texture_array_with(label, width, height, layers, mips)
    }

    fn texture_array_with(
        &self,
        label: &str,
        width: u32,
        height: u32,
        layers: &[&[u8]],
        mips: bool,
    ) -> wgpu::TextureView {
        let mut n = (layers.len() as u32).clamp(1, self.max_layers);
        // wgpu's GL backend picks a texture's kind from its layer count
        // (wgpu-hal gles: `get_info_from_desc`): one layer makes a plain 2D
        // texture, and 6k layers on a square a cube map. A 2D array view
        // reads neither, so those models drew black or with another bound
        // texture. One unused layer more keeps it an array; the shaders never
        // index it.
        if n == 1 || (width == height && n.is_multiple_of(6)) {
            n = (n + 1).min(self.max_layers);
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: n,
        };
        let levels = if mips {
            crate::mips::levels(width, height)
        } else {
            1
        };
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (i, data) in layers.iter().take(n as usize).enumerate() {
            let mut level: std::borrow::Cow<[u8]> = (*data).into();
            let (mut w, mut h) = (width, height);
            for mip in 0..levels {
                if mip > 0 {
                    level = crate::mips::half(&level, w as usize, h as usize).into();
                    (w, h) = ((w / 2).max(1), (h / 2).max(1));
                }
                self.write_layer(&tex, mip, i as u32, &level, (w, h));
            }
        }
        tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
    }

    fn write_layer(
        &self,
        tex: &wgpu::Texture,
        mip: u32,
        layer: u32,
        data: &[u8],
        size: (u32, u32),
    ) {
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: mip,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.0 * 4),
                rows_per_image: Some(size.1),
            },
            wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn sampler(&self, linear: bool, repeat: bool) -> wgpu::Sampler {
        let f = if linear {
            wgpu::FilterMode::Linear
        } else {
            wgpu::FilterMode::Nearest
        };
        let a = if repeat {
            wgpu::AddressMode::Repeat
        } else {
            wgpu::AddressMode::ClampToEdge
        };
        self.device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: a,
            address_mode_v: a,
            mag_filter: f,
            min_filter: f,
            // Blend between levels, so no seam shows where one takes over;
            // point sampling keeps one level per pixel. Textures without
            // levels are unaffected.
            mipmap_filter: if linear {
                wgpu::MipmapFilterMode::Linear
            } else {
                wgpu::MipmapFilterMode::Nearest
            },
            ..Default::default()
        })
    }
}

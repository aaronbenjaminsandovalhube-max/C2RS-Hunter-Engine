//! F12: the frame on screen as a PNG in the user's data folder
//! (`Hunt2.cpp: MainWndProc`, `Resources.cpp: SaveScreenShot`).
//!
//! The original writes `HUNT0001.BMP` beside the game, counting from one
//! each run. Ours writes PNG to `screenshots` in the data folder (never the
//! game's own), takes the first free number, and says so on screen.
//!
//! The key is the desktop's; Android uses only [`capture`] (the benchmark).
#![cfg_attr(target_os = "android", allow(dead_code))]

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::gpu::{Frame, Gpu};
use crate::hud::{Hud, Sprite};
use crate::scene::{render, Scene};

/// Seconds the confirmation stays up (`AddMessage`'s two).
const SHOWN_S: f32 = 2.0;

/// The screenshot asked for, and the line that confirms the last one.
pub struct Screenshots {
    hud: Hud,
    wanted: bool,
    message: Option<(String, f32)>,
}

impl Screenshots {
    pub fn new(gpu: &Gpu) -> Self {
        Screenshots {
            hud: Hud::new(gpu),
            wanted: false,
            message: None,
        }
    }

    /// The next frame is to be saved.
    pub fn request(&mut self) {
        self.wanted = true;
    }

    pub fn tick(&mut self, dt: f32) {
        if let Some((_, left)) = &mut self.message {
            *left -= dt;
            if *left <= 0.0 {
                self.message = None;
            }
        }
    }

    /// Saves `scene`'s frame if one was asked for. It is drawn again
    /// offscreen without the app's overlays, so neither the pointer nor this
    /// confirmation is in the picture.
    pub fn take(&mut self, gpu: &Gpu, scene: &mut dyn Scene, frame: &Frame) {
        if !std::mem::take(&mut self.wanted) {
            return;
        }
        let dir = crate::save::data_dir().join("screenshots");
        let saved = capture(gpu, scene, frame).and_then(|rgba| {
            let png = crate::png::encode_rgba(frame.size.0, frame.size.1, &rgba);
            write_new(&dir, &png).with_context(|| format!("writing to {}", dir.display()))
        });
        let text = match saved {
            Ok(path) => {
                tracing::info!("screenshot: {}", path.display());
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                format!("Screenshot saved: {name}")
            }
            Err(e) => {
                tracing::warn!("screenshot failed: {e:#}");
                "Screenshot failed".to_string()
            }
        };
        self.message = Some((text, SHOWN_S));
    }

    /// The confirmation, over the scene in its pass: bottom left, above the
    /// save notice's line.
    pub fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, screen: (u32, u32)) {
        let Some((text, _)) = &self.message else {
            return;
        };
        let scale = (screen.1 as f32 / 480.0).floor().max(1.0);
        let px = 8.0 * scale;
        let (x, y) = (6.0 * scale, screen.1 as f32 - 2.0 * px - 16.0 * scale);
        let width = self.hud.label_width(px, text);
        let mut sprites: Vec<Sprite> = self
            .hud
            .rect(
                x - 3.0 * scale,
                y - 3.0 * scale,
                width + 6.0 * scale,
                px + 6.0 * scale,
                [0.0, 0.0, 0.0, 0.6],
            )
            .into_iter()
            .collect();
        sprites.extend(self.hud.label(x, y, px, [0.95, 0.9, 0.75, 1.0], text));
        self.hud.draw(gpu, pass, screen, &sprites);
    }
}

/// `scene` drawn into a texture of the window's size and format, read back
/// as opaque RGBA8.
pub(crate) fn capture(gpu: &Gpu, scene: &mut dyn Scene, frame: &Frame) -> Result<Vec<u8>> {
    let (width, height) = frame.size;
    anyhow::ensure!(width > 0 && height > 0, "the window has no size");
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("screenshot"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: gpu.color_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&Default::default());
    render(gpu, scene, &view, frame);
    let mut pixels = gpu.read_rgba(&texture)?;
    to_rgba(gpu.color_format, &mut pixels)?;
    Ok(pixels)
}

/// Turns pixels read back from a surface of `format` into opaque RGBA8.
fn to_rgba(format: wgpu::TextureFormat, pixels: &mut [u8]) -> Result<()> {
    use wgpu::TextureFormat as F;
    for p in pixels.as_chunks_mut::<4>().0 {
        match format {
            F::Rgba8Unorm | F::Rgba8UnormSrgb => {}
            F::Bgra8Unorm | F::Bgra8UnormSrgb => p.swap(0, 2),
            F::Rgb10a2Unorm => {
                let v = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
                for (i, c) in p.iter_mut().take(3).enumerate() {
                    *c = ((v >> (10 * i + 2)) & 0xff) as u8;
                }
            }
            other => anyhow::bail!("no screenshots of a {other:?} window"),
        }
        p[3] = 255;
    }
    Ok(())
}

/// Writes `png` to the first `HUNTnnnn.png` in `dir` that does not exist
/// yet. Nothing is ever overwritten.
fn write_new(dir: &Path, png: &[u8]) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    for n in 1..=u32::MAX {
        let path = dir.join(format!("HUNT{n:04}.png"));
        match std::fs::File::create_new(&path) {
            Ok(mut file) => {
                file.write_all(png)?;
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("no free screenshot name"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshots_take_the_first_free_name_and_overwrite_nothing() {
        let scratch = crate::test_support::Scratch::new("screenshot-names");
        let dir = scratch.path().join("screenshots");
        let name = |p: PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name(write_new(&dir, b"one").unwrap()), "HUNT0001.png");
        assert_eq!(name(write_new(&dir, b"two").unwrap()), "HUNT0002.png");
        std::fs::remove_file(dir.join("HUNT0001.png")).unwrap();
        assert_eq!(name(write_new(&dir, b"three").unwrap()), "HUNT0001.png");
        assert_eq!(name(write_new(&dir, b"four").unwrap()), "HUNT0003.png");
        assert_eq!(std::fs::read(dir.join("HUNT0002.png")).unwrap(), b"two");
    }

    #[test]
    fn surface_pixels_become_opaque_rgba() {
        use wgpu::TextureFormat as F;
        let mut p = [10, 20, 30, 0];
        to_rgba(F::Rgba8Unorm, &mut p).unwrap();
        assert_eq!(p, [10, 20, 30, 255]);
        let mut p = [30, 20, 10, 7];
        to_rgba(F::Bgra8Unorm, &mut p).unwrap();
        assert_eq!(p, [10, 20, 30, 255]);
        // 10 bits a channel, red lowest: the top 8 of each are kept.
        let mut p = ((40u32) | (80 << 10) | (120 << 20)).to_le_bytes();
        to_rgba(F::Rgb10a2Unorm, &mut p).unwrap();
        assert_eq!(p, [10, 20, 30, 255]);
        assert!(to_rgba(F::Rgba16Float, &mut [0; 4]).is_err());
    }

    struct Red;

    impl Scene for Red {
        fn title(&self) -> String {
            String::new()
        }
        fn update(&mut self, _gpu: &Gpu, _dt: f32, _input: &crate::input::Input) {}
        fn clear_color(&self) -> [f64; 3] {
            [1.0, 0.0, 0.0]
        }
        fn draw(&mut self, _gpu: &Gpu, _pass: &mut wgpu::RenderPass<'_>, _screen: (u32, u32)) {}
    }

    #[test]
    #[ignore = "requires an available wgpu adapter"]
    fn a_scene_is_captured_without_the_confirmation() -> Result<()> {
        let (gpu, _) = Gpu::offscreen((64, 48))?;
        let frame = Frame::new(&gpu, (64, 48));
        let rgba = capture(&gpu, &mut Red, &frame)?;
        assert_eq!(rgba.len(), 64 * 48 * 4);
        assert!(rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [255, 0, 0, 255]));
        Ok(())
    }
}

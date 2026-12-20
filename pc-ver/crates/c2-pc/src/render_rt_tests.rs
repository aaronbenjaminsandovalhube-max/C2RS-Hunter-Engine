//! RT MODE phase 5: the offscreen frame and composite. The null-effect
//! identity (RT MODE on, god ray strength 0, matches the normal frame) needs
//! a GPU adapter, so it is ignored by default:
//! `cargo test -p c2-pc --lib rt_composite -- --ignored`.

use super::*;
use crate::gpu::{Frame, Target};
use crate::render::RtFrame;
use crate::scene::Scene;

/// A bright sky and nothing else (the depth stays at its clear value, as it
/// does where the sky shows), drawn straight or through the composite.
struct Flat(Option<RtFrame>);

impl Scene for Flat {
    fn title(&self) -> String {
        "flat sky".into()
    }
    fn update(&mut self, _: &Gpu, _: f32, _: &crate::input::Input) {}
    fn clear_color(&self) -> [f64; 3] {
        [0.9, 0.8, 0.6]
    }
    fn rt_frame(&self, _: (u32, u32)) -> Option<RtFrame> {
        self.0
    }
    fn draw(&mut self, _: &Gpu, _: &mut wgpu::RenderPass<'_>, _: (u32, u32)) {}
}

fn pixels(gpu: &Gpu, texture: &wgpu::Texture, scene: &mut Flat) -> anyhow::Result<Vec<u8>> {
    let view = texture.create_view(&Default::default());
    let frame = Frame::new(gpu, (32, 32));
    crate::scene::render(gpu, scene, &view, &frame);
    gpu.read_rgba(texture)
}

#[test]
#[ignore = "requires an available wgpu adapter"]
fn rt_composite_with_zero_strength_matches_the_normal_frame() -> anyhow::Result<()> {
    let (gpu, Target::Offscreen { texture }) = Gpu::offscreen((32, 32))? else {
        anyhow::bail!("not offscreen");
    };
    let info = gpu.adapter_info();
    eprintln!("rt composite on {:?} ({})", info.backend, info.name);
    let errors = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let normal = pixels(&gpu, &texture, &mut Flat(None))?;
    let at = |strength| {
        Flat(Some(RtFrame {
            sun_uv: [0.5, 0.5],
            strength,
            ..Default::default()
        }))
    };
    let off = pixels(&gpu, &texture, &mut at(0.0))?;
    let rays = pixels(&gpu, &texture, &mut at(0.45))?;
    if let Some(error) = pollster::block_on(errors.pop()) {
        anyhow::bail!("{error}");
    }
    assert_eq!(normal, off, "strength 0 changed the frame");
    assert_ne!(normal, rays, "strength 0.45 left the frame unchanged");
    Ok(())
}

/// A bright sky with a HUD rectangle drawn late (after the composite).
struct WithHud {
    rt: RtFrame,
    hud: crate::hud::Hud,
}

impl Scene for WithHud {
    fn title(&self) -> String {
        "hud".into()
    }
    fn update(&mut self, _: &Gpu, _: f32, _: &crate::input::Input) {}
    fn clear_color(&self) -> [f64; 3] {
        [0.9, 0.8, 0.6]
    }
    fn rt_frame(&self, _: (u32, u32)) -> Option<RtFrame> {
        Some(self.rt)
    }
    fn draw(&mut self, _: &Gpu, _: &mut wgpu::RenderPass<'_>, _: (u32, u32)) {}
    fn draw_late(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, screen: (u32, u32)) {
        let rect = self.hud.rect(8.0, 8.0, 16.0, 16.0, [0.1, 0.2, 0.9, 1.0]);
        self.hud
            .draw(gpu, pass, screen, &rect.into_iter().collect::<Vec<_>>());
    }
}

#[test]
#[ignore = "requires an available wgpu adapter"]
fn rt_god_rays_leave_the_hud_alone() -> anyhow::Result<()> {
    let (gpu, Target::Offscreen { texture }) = Gpu::offscreen((32, 32))? else {
        anyhow::bail!("not offscreen");
    };
    let info = gpu.adapter_info();
    eprintln!("rt hud on {:?} ({})", info.backend, info.name);
    let errors = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shot = |strength| -> anyhow::Result<Vec<u8>> {
        let hud = crate::hud::Hud::new(&gpu);
        let mut scene = WithHud {
            rt: RtFrame {
                sun_uv: [0.5, 0.5],
                strength,
                ..Default::default()
            },
            hud,
        };
        let view = texture.create_view(&Default::default());
        let frame = Frame::new(&gpu, (32, 32));
        crate::scene::render(&gpu, &mut scene, &view, &frame);
        gpu.read_rgba(&texture)
    };
    let off = shot(0.0)?;
    let rays = shot(0.45)?;
    if let Some(error) = pollster::block_on(errors.pop()) {
        anyhow::bail!("{error}");
    }
    let inside = |i: usize| {
        let (x, y) = ((i / 4) % 32, (i / 4) / 32);
        (8..24).contains(&x) && (8..24).contains(&y)
    };
    let mut hud_pixels = 0;
    let mut sky_differs = false;
    for i in (0..off.len()).step_by(4) {
        if inside(i) {
            hud_pixels += 1;
            assert_eq!(off[i..i + 4], rays[i..i + 4], "HUD pixel {} changed", i / 4);
        } else if off[i..i + 4] != rays[i..i + 4] {
            sky_differs = true;
        }
    }
    assert_eq!(hud_pixels, 256);
    assert!(sky_differs, "the rays changed nothing outside the HUD");
    Ok(())
}

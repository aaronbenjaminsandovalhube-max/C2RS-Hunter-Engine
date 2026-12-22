//! RT MODE's weather look (`render/rt_look.rs`, `shaders/rt_composite.wgsl`)
//! over synthetic ground: with fog, dust and rain at 0 the frame is the
//! composite's plain copy; each of them on changes it as it should.
//! `cargo test -p c2-pc --lib rt_look -- --ignored --test-threads=1`.

use super::*;
use crate::render::{RtFrame, RtLook, RtShading};
use crate::rt::Tier;
use crate::scene::Scene;
use c2_core::area::Area;

const SIZE: u32 = 64;
const GROUND: u8 = 60;
const MIDDLE: f32 = 512.0 * 256.0;
const REACH: f32 = 32.0 * 256.0;

fn eye() -> Vec3 {
    Vec3::new(MIDDLE, f32::from(GROUND) * 64.0 + 3000.0, MIDDLE + 6000.0)
}

fn view_proj() -> (Mat4, Mat4) {
    let at = Vec3::new(MIDDLE, f32::from(GROUND) * 64.0, MIDDLE - 3000.0);
    let view = glam::camera::rh::view::look_at_mat4(eye(), at, Vec3::Y);
    (view, crate::camera::projection(1.0, REACH * 1.5, 1.0))
}

struct Ground {
    terrain: TerrainRenderer,
    globals: Globals,
    /// (fog, rain, dust)
    weather: (f32, f32, f32),
    tier: Tier,
}

impl Scene for Ground {
    fn title(&self) -> String {
        "weather look ground".into()
    }
    fn update(&mut self, _: &Gpu, _: f32, _: &crate::input::Input) {}
    fn clear_color(&self) -> [f64; 3] {
        [0.0; 3]
    }
    fn rt_frame(&self, _: (u32, u32)) -> Option<RtFrame> {
        let (view, proj) = view_proj();
        Some(RtFrame {
            look: RtLook::new(
                self.weather,
                3.0,
                eye(),
                REACH,
                [0.8, 0.8, 0.85],
                proj * view,
            ),
            shading: RtShading::new(
                self.tier,
                proj * view,
                (Vec3::new(0.0, 0.5, -0.8).normalize(), 1.0),
                None,
                eye().y,
                REACH,
            ),
            ..Default::default()
        })
    }
    fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, _: (u32, u32)) {
        let (view, proj) = view_proj();
        self.globals.write(
            gpu,
            &FrameParams {
                view,
                proj,
                eye: eye(),
                fog_rgb: [0.0; 3],
                fog: (1.0e9, 2.0e9),
                daylight: [0.0, 1.0, 0.0],
                stars: false,
                night_vision: 0.0,
                ambient: 1.0,
                flashlight: false,
                narrow_flashlight: false,
                time_s: 0.0,
                brightness: 1.0,
                night_grey: 0.0,
                absorb: [1.0; 3],
                sky: Default::default(),
                mirror: None,
                look: Default::default(),
            },
        );
        let frustum = Frustum::new(proj * view);
        self.terrain
            .set_window(gpu, (512, 512), 32, false, 1, 0, false, &frustum);
        self.terrain.draw_ground(pass, &self.globals);
    }
}

fn render(weather: (f32, f32, f32)) -> anyhow::Result<Vec<[u8; 4]>> {
    render_tier(weather, Tier::Low)
}

fn render_tier(weather: (f32, f32, f32), tier: Tier) -> anyhow::Result<Vec<[u8; 4]>> {
    let (gpu, target) = Gpu::offscreen((SIZE, SIZE))?;
    let crate::gpu::Target::Offscreen { texture } = target else {
        unreachable!()
    };
    let output = texture.create_view(&Default::default());
    let frame = crate::gpu::Frame::new(&gpu, (SIZE, SIZE));
    let mut area = Area::flat(GROUND);
    area.rsc.textures = vec![vec![0x2d4a; 128 * 128]];
    let globals = Globals::new(&gpu);
    let terrain = TerrainRenderer::new(&gpu, &globals, &area);
    let mut scene = Ground {
        terrain,
        globals,
        weather,
        tier,
    };
    let errors = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    crate::scene::render(&gpu, &mut scene, &output, &frame);
    if let Some(e) = pollster::block_on(errors.pop()) {
        anyhow::bail!("{e}");
    }
    let px = gpu.read_rgba(&texture)?;
    Ok(px.as_chunks::<4>().0.to_vec())
}

/// The mean of channel `c` over pixels the ground covers (not the clear black).
fn ground_mean(px: &[[u8; 4]], c: usize) -> f32 {
    let g: Vec<f32> = px
        .iter()
        .filter(|p| p[..3].iter().any(|&v| v > 8))
        .map(|p| f32::from(p[c]))
        .collect();
    assert!(g.len() > 100, "ground not in view: {}", g.len());
    g.iter().sum::<f32>() / g.len() as f32
}

#[test]
#[ignore = "requires an available wgpu adapter; run with --test-threads=1"]
fn fog_dust_and_rain_change_the_frame_only_when_on() -> anyhow::Result<()> {
    let plain = render((0.0, 0.0, 0.0))?;
    assert_eq!(plain, render((0.0, 0.0, 0.0))?, "not deterministic");
    let fog = render((0.8, 0.0, 0.0))?;
    let dust = render((0.0, 0.0, 0.8))?;
    let rain = render((0.0, 0.8, 0.0))?;
    let (p, f) = (ground_mean(&plain, 0), ground_mean(&fog, 0));
    eprintln!("ground red: plain {p:.1} fog {f:.1}");
    // The ground is darker than the fog's colour: fog lifts it toward it.
    assert!(f > p + 5.0, "fog did not lift the ground: {p} -> {f}");
    // Dust is warm: red gains on blue.
    let warm = |px: &[[u8; 4]]| ground_mean(px, 0) - ground_mean(px, 2);
    assert!(warm(&dust) > warm(&plain) + 3.0, "dust is not warm");
    // Rain changes the frame (streaks and a greyer, darker look).
    assert_ne!(plain, rain, "rain left the frame unchanged");
    Ok(())
}

#[test]
#[ignore = "requires an available wgpu adapter; run with --test-threads=1"]
fn the_fog_tiers_all_lift_the_ground_and_differ_from_each_other() -> anyhow::Result<()> {
    let fog = (0.8, 0.0, 0.0);
    let plain = render(fog_off())?;
    let low = render_tier(fog, Tier::Low)?;
    let standard = render_tier(fog, Tier::Standard)?;
    let high = render_tier(fog, Tier::High)?;
    assert_eq!(
        standard,
        render_tier(fog, Tier::Standard)?,
        "not deterministic"
    );
    let m = |px: &[[u8; 4]]| ground_mean(px, 0);
    eprintln!(
        "ground red: plain {:.1} low {:.1} standard {:.1} high {:.1}",
        m(&plain),
        m(&low),
        m(&standard),
        m(&high)
    );
    for (name, px) in [("low", &low), ("standard", &standard), ("high", &high)] {
        assert!(
            m(px) > m(&plain) + 3.0,
            "{name} fog did not lift the ground"
        );
    }
    assert_ne!(low, standard, "the height fog left the plain fog as it was");
    assert_ne!(
        standard, high,
        "marching the fog left the closed form as it was"
    );
    // No fog, no change: the tiers add nothing of their own to a clear frame.
    // Standard and High share the composite's tone map (`Tier::tone_map`), so
    // they compare with each other, not with the plain frame.
    assert_eq!(
        render_tier(fog_off(), Tier::Standard)?,
        render_tier(fog_off(), Tier::High)?
    );
    Ok(())
}

fn fog_off() -> (f32, f32, f32) {
    (0.0, 0.0, 0.0)
}

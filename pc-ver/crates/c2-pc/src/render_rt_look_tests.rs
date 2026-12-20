//! RT MODE's weather look (`render/rt_look.rs`, `shaders/rt_composite.wgsl`)
//! over synthetic ground: with fog, dust and rain at 0 the frame is the
//! composite's plain copy; each of them on changes it as it should.
//! `cargo test -p c2-pc --lib rt_look -- --ignored --test-threads=1`.

use super::*;
use crate::render::{RtFrame, RtLook};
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
            },
        );
        let frustum = Frustum::new(proj * view);
        self.terrain
            .set_window(gpu, (512, 512), 32, false, 1, 0, false, &frustum);
        self.terrain.draw_ground(pass, &self.globals);
    }
}

fn render(weather: (f32, f32, f32)) -> anyhow::Result<Vec<[u8; 4]>> {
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

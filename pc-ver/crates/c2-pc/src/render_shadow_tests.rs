//! Characters' shadows (`render/shadow.rs`) over synthetic flat ground: they
//! show where they lie on it, darken it by their alpha once however many
//! triangles cover a pixel, and leave the frame's alpha whole.

use super::*;
use crate::scene::Scene;
use c2_core::area::Area;
use c2_core::model::PreparedModel;

const SIZE: u32 = 128;
const GROUND: u8 = 60;
const RED: u16 = 0x7c00;
const EYE_UP: f32 = 220.0;
const PITCH: f32 = -0.3;
const ALPHA: u8 = c2_core::dino::shadow::ALPHA;

fn eye() -> Vec3 {
    Vec3::new(
        512.5 * 256.0,
        f32::from(GROUND) * 64.0 + EYE_UP,
        512.5 * 256.0,
    )
}

fn view_proj() -> (Mat4, Mat4) {
    let forward = Vec3::new(0.0, PITCH.sin(), -PITCH.cos());
    let view = glam::camera::rh::view::look_at_mat4(eye(), eye() + forward, Vec3::Y);
    (view, crate::camera::projection(1.0, 64.0 * 256.0, 1.0))
}

/// The ground point `side` units right of where the view's middle meets it.
fn on_ground(side: f32) -> Vec3 {
    let ahead = EYE_UP / (-PITCH).tan();
    eye() + Vec3::new(side, -EYE_UP, -ahead)
}

/// Where in the frame `p` shows.
fn pixel(p: Vec3) -> usize {
    let (view, proj) = view_proj();
    let c = (proj * view).project_point3(p);
    let x = ((c.x + 1.0) * 0.5 * SIZE as f32) as usize;
    let y = ((1.0 - c.y) * 0.5 * SIZE as f32) as usize;
    y * SIZE as usize + x
}

/// A rectangle on the ground from `left` to `right` of the view's middle,
/// `up` above it (negative: below).
fn strip(left: f32, right: f32, up: f32) -> [[f32; 3]; 4] {
    [(left, -90.0), (right, -90.0), (right, 90.0), (left, 90.0)]
        .map(|(x, z)| (on_ground(x) + Vec3::new(0.0, up, z)).to_array())
}

struct Ground {
    terrain: TerrainRenderer,
    globals: Globals,
    shadows: ShadowRenderer,
    /// Two triangles over four vertices.
    quad: GpuModel,
    cast: Vec<[[f32; 3]; 4]>,
}

impl Scene for Ground {
    fn title(&self) -> String {
        "synthetic shadow ground".into()
    }
    fn update(&mut self, _: &Gpu, _: f32, _: &crate::input::Input) {}
    fn clear_color(&self) -> [f64; 3] {
        [0.0; 3]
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
        for quad in &self.cast {
            self.shadows
                .add(&self.quad, quad.iter().copied(), [0; 3], ALPHA);
        }
        self.shadows.draw(gpu, pass, &self.globals);
    }
}

/// The frame's pixels with `cast` on the ground.
fn render(cast: &[[[f32; 3]; 4]]) -> anyhow::Result<Vec<[u8; 4]>> {
    let (gpu, target) = Gpu::offscreen((SIZE, SIZE))?;
    let crate::gpu::Target::Offscreen { texture } = target else {
        unreachable!()
    };
    let output = texture.create_view(&Default::default());
    let frame = crate::gpu::Frame::new(&gpu, (SIZE, SIZE));
    let mut area = Area::flat(GROUND);
    area.rsc.textures = vec![vec![RED; 128 * 128]];
    let globals = Globals::new(&gpu);
    let quad = PreparedModel {
        positions: vec![[0.0; 3]; 4],
        faces: [[0, 1, 2], [0, 2, 3]]
            .map(|v| c2_core::model::PreparedFace {
                v,
                uv: [[0.0; 2]; 3],
                flags: 0,
            })
            .to_vec(),
        texture_rgba: Vec::new(),
    };
    let mut scene = Ground {
        terrain: TerrainRenderer::new(&gpu, &globals, &area),
        shadows: ShadowRenderer::new(&gpu, &globals),
        quad: GpuModel::new(&gpu, &quad, Vec::new()),
        globals,
        cast: cast.to_vec(),
    };
    crate::scene::render(&gpu, &mut scene, &output, &frame);
    let px = gpu.read_rgba(&texture)?;
    Ok(px.as_chunks::<4>().0.to_vec())
}

#[test]
#[ignore = "requires an available wgpu adapter; run with --test-threads=1"]
fn overlapping_shadow_triangles_darken_the_ground_once() -> anyhow::Result<()> {
    let bare = render(&[])?;
    // Two rectangles overlapping in the middle, and the first again.
    let (a, b) = (strip(-150.0, 40.0, 0.0), strip(-40.0, 150.0, 0.0));
    let cast = render(&[a, b, a])?;
    let keep = 1.0 - f32::from(ALPHA) / 255.0;
    for side in [-100.0, 0.0, 100.0] {
        let i = pixel(on_ground(side));
        let want = f32::from(bare[i][0]) * keep;
        assert!(bare[i][0] > 100, "ground at {side}: {:?}", bare[i]);
        assert!(
            (f32::from(cast[i][0]) - want).abs() <= 2.0,
            "at {side}: {:?}, ground {:?}, want red {want}",
            cast[i],
            bare[i]
        );
        assert_eq!(cast[i][3], 255, "alpha at {side}");
    }
    // Beside the shadow nothing changes.
    let i = pixel(on_ground(220.0));
    assert_eq!(cast[i], bare[i]);
    Ok(())
}

#[test]
#[ignore = "requires an available wgpu adapter; run with --test-threads=1"]
fn a_shadow_just_under_the_ground_still_shows_and_a_buried_one_does_not() -> anyhow::Result<()> {
    let bare = render(&[])?;
    let i = pixel(on_ground(0.0));
    // The depth pull is about 3% of the 750 units to the ground here.
    let dipped = render(&[strip(-100.0, 100.0, -4.0)])?;
    assert!(dipped[i][0] < bare[i][0], "{:?} {:?}", dipped[i], bare[i]);
    let buried = render(&[strip(-100.0, 100.0, -60.0)])?;
    assert_eq!(buried[i], bare[i]);
    Ok(())
}

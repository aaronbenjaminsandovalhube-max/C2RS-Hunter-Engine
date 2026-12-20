//! HD model skins drawn (`render/skins.rs`): models of three texture sizes in
//! one draw each read their own size's array, at the UVs their face gives.

use super::*;
use crate::scene::Scene;
use c2_core::model::{PreparedFace, PreparedModel};

const SIZE: u32 = 128;

fn view_proj() -> (Mat4, Mat4) {
    let view = glam::camera::rh::view::look_at_mat4(Vec3::ZERO, -Vec3::Z, Vec3::Y);
    (view, crate::camera::projection(1.0, 64.0 * 256.0, 1.0))
}

/// A square of side 40 facing the camera, its four corners at `uv` corners.
fn quad(uv: [f32; 2]) -> PreparedModel {
    let (u0, u1) = (uv[0], uv[1]);
    PreparedModel {
        positions: vec![
            [-20.0, -20.0, 0.0],
            [20.0, -20.0, 0.0],
            [20.0, 20.0, 0.0],
            [-20.0, 20.0, 0.0],
        ],
        faces: [
            ([0, 1, 2], [[u0, u1], [u1, u1], [u1, u0]]),
            ([0, 2, 3], [[u0, u1], [u1, u0], [u0, u0]]),
        ]
        .map(|(v, uv)| PreparedFace { v, uv, flags: 1 })
        .to_vec(),
        texture_rgba: Vec::new(),
    }
}

struct Models {
    globals: Globals,
    renderer: ModelRenderer,
    models: Vec<GpuModel>,
    offsets: Vec<f32>,
}

impl Scene for Models {
    fn title(&self) -> String {
        "synthetic skins".into()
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
                look: crate::rt::Look::default(),
                view,
                proj,
                eye: Vec3::ZERO,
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
        // Model k reads texture layer k, left to right.
        let inst: Vec<[Instance; 1]> = self
            .offsets
            .iter()
            .enumerate()
            .map(|(k, &x)| {
                [Instance {
                    offset: [x, 0.0, -100.0],
                    turns: 0.0,
                    light: 1.0,
                    layer: k as u32,
                    dither: 0.0,
                }]
            })
            .collect();
        let batches: Vec<(&GpuModel, &[Instance])> = self
            .models
            .iter()
            .zip(&inst)
            .map(|(m, i)| (m, &i[..]))
            .collect();
        self.renderer.draw(gpu, pass, &self.globals, &batches);
    }
}

/// A `side` square picture: the top left quarter `a`, the rest `b`.
fn picture(side: usize, a: [u8; 3], b: [u8; 3]) -> Vec<u8> {
    (0..side * side)
        .flat_map(|i| {
            let (x, y) = (i % side, i / side);
            let c = if x < side / 2 && y < side / 2 { a } else { b };
            [c[0], c[1], c[2], 255]
        })
        .collect()
}

/// The frame's pixel at the middle of each model.
fn render(textures: &[Vec<u8>], uvs: &[[f32; 2]]) -> anyhow::Result<Vec<[u8; 4]>> {
    let (gpu, target) = Gpu::offscreen((SIZE, SIZE))?;
    let crate::gpu::Target::Offscreen { texture } = target else {
        unreachable!()
    };
    let output = texture.create_view(&Default::default());
    let frame = crate::gpu::Frame::new(&gpu, (SIZE, SIZE));
    let globals = Globals::new(&gpu);
    let refs: Vec<&[u8]> = textures.iter().map(Vec::as_slice).collect();
    let renderer = ModelRenderer::new(&gpu, &globals, &refs);
    let offsets: Vec<f32> = (0..uvs.len()).map(|k| (k as f32 - 1.0) * 35.0).collect();
    let mut scene = Models {
        models: uvs
            .iter()
            .map(|&uv| GpuModel::new(&gpu, &quad(uv), Vec::new()))
            .collect(),
        renderer,
        globals,
        offsets: offsets.clone(),
    };
    crate::scene::render(&gpu, &mut scene, &output, &frame);
    let px = gpu.read_rgba(&texture)?;
    let px = px.as_chunks::<4>().0;
    let (view, proj) = view_proj();
    Ok(offsets
        .iter()
        .map(|&x| {
            let c = (proj * view).project_point3(Vec3::new(x, 0.0, -100.0));
            let (cx, cy) = (
                ((c.x + 1.0) * 0.5 * SIZE as f32) as usize,
                ((1.0 - c.y) * 0.5 * SIZE as f32) as usize,
            );
            px[cy * SIZE as usize + cx]
        })
        .collect())
}

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];

fn dominant(p: [u8; 4]) -> usize {
    (0..3).max_by_key(|&k| p[k]).unwrap()
}

#[test]
#[ignore = "requires an available wgpu adapter"]
fn models_of_three_sizes_read_their_own_arrays() -> anyhow::Result<()> {
    // Layer 0 is a 256 skin, 1 a 1024 one, 2 a 512 one. Each reads the
    // top left quarter of its picture (UVs 0.1..0.2): red, green, blue.
    let textures = [
        picture(256, RED, BLACK),
        picture(1024, GREEN, BLACK),
        picture(512, BLUE, BLACK),
    ];
    let px = render(&textures, &[[0.1, 0.2]; 3])?;
    assert_eq!(
        px.iter().map(|&p| dominant(p)).collect::<Vec<_>>(),
        [0, 1, 2],
        "{px:?}"
    );
    Ok(())
}

const BLACK: [u8; 3] = [0, 0, 0];

#[test]
#[ignore = "requires an available wgpu adapter"]
fn a_1024_skin_is_read_at_its_own_uvs() -> anyhow::Result<()> {
    // The same 1024 picture: its top left quarter is green, the rest blue.
    let skin = picture(1024, GREEN, BLUE);
    let textures = [picture(256, RED, RED), skin.clone(), skin];
    let px = render(&textures, &[[0.1, 0.2], [0.1, 0.2], [0.7, 0.8]])?;
    assert_eq!(
        px.iter().map(|&p| dominant(p)).collect::<Vec<_>>(),
        [0, 1, 2],
        "{px:?}"
    );
    Ok(())
}

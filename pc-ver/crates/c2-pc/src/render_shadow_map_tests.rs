//! RT MODE's shadow maps (`render/shadow_map.rs`) over synthetic ground with a
//! raised block on it, lit from the east: the ground west of the block is in
//! its shadow, the ground east of it is not, and with the maps off (or never
//! made) the frame is the unshadowed one.
//! `cargo test -p c2-pc --lib shadow_map -- --ignored --test-threads=1`.

use super::*;
use crate::render::shadow_map::{Light, ShadowMap};
use crate::scene::Scene;
use c2_core::area::Area;
use c2_core::model::{PreparedFace, PreparedModel};
use c2_formats::model::face_flags;

const SIZE: u32 = 128;
const GROUND: u8 = 60;
const BLOCK: u8 = 70;
const MIDDLE: f32 = 512.0 * 256.0;

fn ground_y() -> f32 {
    f32::from(GROUND) * 64.0
}

fn eye() -> Vec3 {
    Vec3::new(MIDDLE, ground_y() + 5500.0, MIDDLE + 4500.0)
}

fn view_proj() -> (Mat4, Mat4) {
    let at = Vec3::new(MIDDLE - 600.0, ground_y(), MIDDLE);
    let view = glam::camera::rh::view::look_at_mat4(eye(), at, Vec3::Y);
    (view, crate::camera::projection(1.0, 64.0 * 256.0, 1.0))
}

/// The pixel the ground `east` units east of the block's middle shows in.
fn pixel(east: f32) -> usize {
    pixel_at(east, 0.0)
}

/// [`pixel`], and `south` units south of it.
fn pixel_at(east: f32, south: f32) -> usize {
    let (view, proj) = view_proj();
    let p = Vec3::new(MIDDLE + east, ground_y(), MIDDLE + south);
    let c = (proj * view).project_point3(p);
    let x = ((c.x + 1.0) * 0.5 * SIZE as f32) as usize;
    let y = ((1.0 - c.y) * 0.5 * SIZE as f32) as usize;
    y * SIZE as usize + x
}

fn params(view: Mat4, proj: Mat4) -> FrameParams {
    FrameParams {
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
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Maps {
    /// Never made: the frame as it is without RT MODE.
    Never,
    Off,
    On,
}

struct Block {
    terrain: TerrainRenderer,
    globals: Globals,
    maps: Option<ShadowMap>,
    on: bool,
    pcss: crate::rt::Pcss,
    /// Cutout panels over the ground that only cast (`panel_shadows`).
    panels: Option<Panels>,
}

/// Level squares of side 600, 800 over the ground, whose faces are all cut
/// out by their texture: panel `k` reads layer `k` and is at `PANEL_Z[k]`.
struct Panels {
    renderer: ModelRenderer,
    model: GpuModel,
    count: usize,
}

const PANEL_Z: [f32; 3] = [-900.0, 0.0, 900.0];
const PANEL_HEIGHT: f32 = 800.0;

impl Panels {
    fn new(gpu: &Gpu, globals: &Globals, textures: &[Vec<u8>]) -> Self {
        let refs: Vec<&[u8]> = textures.iter().map(Vec::as_slice).collect();
        let square = PreparedModel {
            positions: [
                (-300.0, -300.0),
                (300.0, -300.0),
                (300.0, 300.0),
                (-300.0, 300.0),
            ]
            .map(|(x, z)| [x, 0.0, z])
            .to_vec(),
            faces: [[0, 1, 2], [0, 2, 3]]
                .map(|v| PreparedFace {
                    v,
                    uv: [[0.25, 0.25], [0.75, 0.25], [0.75, 0.75]],
                    flags: face_flags::OPACITY | face_flags::DOUBLE_SIDE,
                })
                .to_vec(),
            texture_rgba: Vec::new(),
        };
        Self {
            renderer: ModelRenderer::new(gpu, globals, &refs),
            model: GpuModel::new(gpu, &square, Vec::new()),
            count: textures.len(),
        }
    }

    fn cast(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, globals: &Globals) {
        let inst: Vec<Instance> = (0..self.count)
            .map(|k| Instance {
                offset: [MIDDLE, ground_y() + PANEL_HEIGHT, MIDDLE + PANEL_Z[k]],
                turns: 0.0,
                light: 1.0,
                layer: k as u32,
                dither: 0.0,
            })
            .collect();
        self.renderer
            .draw(gpu, pass, globals, &[(&self.model, &inst)]);
    }
}

impl Block {
    fn draw_ground(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, view: Mat4, proj: Mat4) {
        self.globals.write(gpu, &params(view, proj));
        let frustum = Frustum::new(proj * view);
        if let Some(slot) = self.globals.casting_cascade() {
            self.terrain
                .set_shadow_window(gpu, slot, (512, 512), 32, false, 1, 0, false, &frustum);
        } else {
            self.terrain
                .set_window(gpu, (512, 512), 32, false, 1, 0, false, &frustum);
        }
        self.terrain.draw_ground(pass, &self.globals);
        if self.globals.casting_cascade().is_some() {
            if let Some(panels) = &mut self.panels {
                panels.cast(gpu, pass, &self.globals);
            }
        }
    }
}

impl Scene for Block {
    fn title(&self) -> String {
        "shadow map block".into()
    }
    fn update(&mut self, _: &Gpu, _: f32, _: &crate::input::Input) {}
    fn clear_color(&self) -> [f64; 3] {
        [0.0; 3]
    }
    fn prepare(&mut self, gpu: &Gpu, _: (u32, u32)) {
        let Some(maps) = self.maps.take() else { return };
        if self.on {
            let light = Light {
                to_light: Vec3::new(1.0, 0.9, 0.0).normalize(),
                strength: 0.5,
                pcss: self.pcss,
            };
            let camera = (
                eye(),
                (Vec3::new(MIDDLE, ground_y(), MIDDLE) - eye()),
                16_000.0,
            );
            maps.light(gpu, light, camera, &mut |gpu, pass, view, proj| {
                self.draw_ground(gpu, pass, view, proj)
            });
        } else {
            maps.off(gpu);
        }
        self.maps = Some(maps);
    }
    fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, _: (u32, u32)) {
        let (view, proj) = view_proj();
        self.draw_ground(gpu, pass, view, proj);
    }
}

fn render(maps: Maps) -> anyhow::Result<Vec<[u8; 4]>> {
    render_with(maps, Default::default())
}

fn render_with(maps: Maps, pcss: crate::rt::Pcss) -> anyhow::Result<Vec<[u8; 4]>> {
    render_casters(maps, pcss, None)
}

/// The ground under the block's shadow or, given their textures, the panels'.
fn render_casters(
    maps: Maps,
    pcss: crate::rt::Pcss,
    panels: Option<&[Vec<u8>]>,
) -> anyhow::Result<Vec<[u8; 4]>> {
    let (gpu, target) = Gpu::offscreen((SIZE, SIZE))?;
    let crate::gpu::Target::Offscreen { texture } = target else {
        unreachable!()
    };
    let output = texture.create_view(&Default::default());
    let frame = crate::gpu::Frame::new(&gpu, (SIZE, SIZE));
    let mut area = Area::flat(GROUND);
    area.rsc.textures = vec![vec![0x5ef7; 128 * 128]];
    let cell = |x: usize, y: usize| y * c2_formats::map::MAP_SIZE + x;
    for y in 510..514 {
        for x in 510..514 {
            area.map.height[cell(x, y)] = if panels.is_some() { GROUND } else { BLOCK };
        }
    }
    let mut globals = Globals::new(&gpu);
    let terrain = TerrainRenderer::new(&gpu, &globals, &area);
    let made = (maps != Maps::Never).then(|| ShadowMap::new(&gpu, &mut globals));
    let panels = panels.map(|t| Panels::new(&gpu, &globals, t));
    let mut scene = Block {
        panels,
        terrain,
        globals,
        maps: made,
        on: maps == Maps::On,
        pcss,
    };
    let errors = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    crate::scene::render(&gpu, &mut scene, &output, &frame);
    if let Some(e) = pollster::block_on(errors.pop()) {
        anyhow::bail!("{e}");
    }
    let px = gpu.read_rgba(&texture)?;
    Ok(px.as_chunks::<4>().0.to_vec())
}

#[test]
#[ignore = "requires an available wgpu adapter; run with --test-threads=1"]
fn a_block_shadows_the_ground_away_from_the_sun_and_off_is_the_plain_frame() -> anyhow::Result<()> {
    let plain = render(Maps::Never)?;
    let off = render(Maps::Off)?;
    assert_eq!(plain, off, "maps attached but off changed the frame");
    let lit = render(Maps::On)?;
    // West of the block, inside its shadow; east of it, in the sun.
    let (shaded, sunny) = (pixel(-1100.0), pixel(2200.0));
    eprintln!(
        "plain {:?} lit {:?} sunny {:?}/{:?}",
        plain[shaded], lit[shaded], plain[sunny], lit[sunny]
    );
    assert!(plain[shaded][0] > 60, "ground: {:?}", plain[shaded]);
    assert!(
        f32::from(lit[shaded][0]) < f32::from(plain[shaded][0]) * 0.7,
        "shadow: {:?} over {:?}",
        lit[shaded],
        plain[shaded]
    );
    assert_eq!(lit[sunny], plain[sunny], "ground in the sun changed");
    Ok(())
}

#[test]
#[ignore = "requires an available wgpu adapter; run with --test-threads=1"]
fn soft_shadows_still_shade_behind_the_block_and_leave_the_sun_alone() -> anyhow::Result<()> {
    let plain = render(Maps::Never)?;
    for tier in [crate::rt::Tier::Standard, crate::rt::Tier::High] {
        let soft = render_with(Maps::On, tier.pcss())?;
        let (shaded, sunny) = (pixel(-1100.0), pixel(2200.0));
        eprintln!(
            "{tier:?}: shaded {:?} sunny {:?}",
            soft[shaded], soft[sunny]
        );
        assert!(
            f32::from(soft[shaded][0]) < f32::from(plain[shaded][0]) * 0.8,
            "{tier:?}: shadow {:?} over {:?}",
            soft[shaded],
            plain[shaded]
        );
        assert_eq!(
            soft[sunny], plain[sunny],
            "{tier:?}: ground in the sun changed"
        );
    }
    Ok(())
}

/// A `side` square texture, all of it kept or all of it cut out.
fn sheet(side: usize, kept: bool) -> Vec<u8> {
    [90, 90, 90, if kept { 255 } else { 0 }].repeat(side * side)
}

/// Whether each panel's shadow is on the ground, by the soft or hard maps.
fn panel_shadows(textures: &[Vec<u8>], pcss: crate::rt::Pcss) -> anyhow::Result<Vec<bool>> {
    let plain = render_casters(Maps::Never, pcss, Some(textures))?;
    let lit = render_casters(Maps::On, pcss, Some(textures))?;
    // The light comes from the east, 0.9 up for every 1 along.
    let west = -PANEL_HEIGHT / 0.9;
    Ok((0..textures.len())
        .map(|k| {
            let at = pixel_at(west, PANEL_Z[k]);
            f32::from(lit[at][0]) < f32::from(plain[at][0]) * 0.8
        })
        .collect())
}

#[test]
#[ignore = "requires an available wgpu adapter; run with --test-threads=1"]
fn hd_skin_cutouts_cast_shadows_by_their_own_texture() -> anyhow::Result<()> {
    // The shadow pass alpha-tests the texture, so each panel must read its
    // own size's array: the 256 array's layer 0 says the opposite here.
    for tier in [crate::rt::Tier::Low, crate::rt::Tier::High] {
        let cases: [(&[(usize, bool)], &str); 6] = [
            (&[(256, true)], "256 alone"),
            (&[(512, true)], "512 alone"),
            (&[(1024, true)], "1024 alone"),
            (&[(1024, false)], "1024 alone, cut out"),
            (&[(256, false), (1024, true), (512, true)], "kept HD"),
            (&[(256, true), (1024, false), (512, false)], "cut-out HD"),
        ];
        for (panels, name) in cases {
            let textures: Vec<Vec<u8>> = panels.iter().map(|&(s, k)| sheet(s, k)).collect();
            let want: Vec<bool> = panels.iter().map(|&(_, k)| k).collect();
            assert_eq!(
                panel_shadows(&textures, tier.pcss())?,
                want,
                "{name}, {tier:?}"
            );
        }
    }
    Ok(())
}

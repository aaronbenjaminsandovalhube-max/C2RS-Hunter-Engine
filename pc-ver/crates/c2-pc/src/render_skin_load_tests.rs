//! HD model skins from the file to the screen: a `.glb` named in `_RES.TXT`
//! beside a 256 model, read by the hunt's own loader and drawn by the hunt's
//! own renderer, plainly and with RT MODE's cascades and composite. The
//! models are made here; nothing is read from the game.
//! `cargo test -p c2-pc --lib skin -- --ignored`.

use super::*;
use crate::dinos::{load_species, DinoAssets, Seen};
use crate::render::shadow_map::{Light, ShadowMap};
use crate::render::{RtFrame, RtShading};
use crate::rt::Tier;
use crate::scene::Scene;
use crate::test_support::{glb_quad, Scratch};
use c2_core::area::Area;
use c2_core::dino::{Character, Herd};
use c2_core::ship::Ship;
use c2_formats::res_txt::ResTxt;

const SIZE: u32 = 256;
/// Where the two animals stand: the HD one left, the 256 one right.
const AT: [[f32; 3]; 2] = [[-160.0, 0.0, -600.0], [160.0, 0.0, -600.0]];

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const WHITE: [u8; 3] = [255, 255, 255];

/// A `side` square picture of four colours: top left, top right, bottom
/// left, bottom right.
fn quarters(side: u32, c: [[u8; 3]; 4]) -> impl Fn(u32, u32) -> [u8; 3] {
    move |x, y| c[usize::from(x >= side / 2) + 2 * usize::from(y >= side / 2)]
}

const HD: [[u8; 3]; 4] = [RED, GREEN, BLUE, WHITE];
const SMALL: [[u8; 3]; 4] = [BLUE, RED, WHITE, GREEN];

fn view_proj() -> (Mat4, Mat4) {
    let view = glam::camera::rh::view::look_at_mat4(Vec3::ZERO, -Vec3::Z, Vec3::Y);
    (view, crate::camera::projection(1.0, 64.0 * 256.0, 1.0))
}

struct Animals {
    globals: Globals,
    dinos: DinoAssets,
    herd: Herd,
    ship: Ship,
    /// RT MODE's shadow maps and tier.
    rt: Option<(ShadowMap, Tier)>,
}

impl Animals {
    fn draw_with(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, view: Mat4, proj: Mat4) {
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
        let seen = Seen {
            eye: [0.0; 3],
            max: 1.0e6,
            frustum: &Frustum::new(proj * view),
            outline: &|_| None,
            tints: &Default::default(),
        };
        self.dinos
            .draw(gpu, pass, &self.globals, &self.herd, &self.ship, seen, None);
    }
}

impl Scene for Animals {
    fn title(&self) -> String {
        "synthetic HD animal".into()
    }
    fn update(&mut self, _: &Gpu, _: f32, _: &crate::input::Input) {}
    fn clear_color(&self) -> [f64; 3] {
        [0.0; 3]
    }
    fn prepare(&mut self, gpu: &Gpu, _: (u32, u32)) {
        let Some((maps, tier)) = self.rt.take() else {
            return;
        };
        let light = Light {
            to_light: Vec3::new(0.0, 0.6, 0.8),
            strength: 0.5,
            pcss: tier.pcss(),
        };
        let camera = (Vec3::ZERO, -Vec3::Z, 16_000.0);
        maps.light(gpu, light, camera, &mut |gpu, pass, view, proj| {
            self.draw_with(gpu, pass, view, proj)
        });
        self.rt = Some((maps, tier));
    }
    fn rt_frame(&self, _: (u32, u32)) -> Option<RtFrame> {
        let (view, proj) = view_proj();
        let sun = (Vec3::new(0.0, 0.6, 0.8), 1.0);
        self.rt.as_ref().map(|&(_, tier)| RtFrame {
            shading: RtShading::new(tier, proj * view, sun, Some(sun), 0.0, 8192.0),
            ..Default::default()
        })
    }
    fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, _: (u32, u32)) {
        let (view, proj) = view_proj();
        self.draw_with(gpu, pass, view, proj);
    }
}

/// The colours in each animal's four quarters, as drawn.
fn render(hd_side: u32, rt: Option<Tier>) -> anyhow::Result<[[[u8; 4]; 4]; 2]> {
    let dir = Scratch::new("hd-skin");
    // The HD model under a `.CAR` name, as when it replaces a game's model.
    std::fs::write(
        dir.path().join("HD.CAR"),
        glb_quad(hd_side, quarters(hd_side, HD)),
    )?;
    std::fs::write(
        dir.path().join("SMALL.GLB"),
        glb_quad(256, quarters(256, SMALL)),
    )?;
    let res = ResTxt::parse(
        "characters {\n{\n name = 'Hd'\n file = 'hd.car'\n ai = 10\n}\n\
         {\n name = 'Small'\n file = 'small.glb'\n ai = 11\n}\n}\n",
    )?
    .to_data();
    let (species, cars) = load_species(dir.path(), &res)?;

    let (gpu, target) = Gpu::offscreen((SIZE, SIZE))?;
    let crate::gpu::Target::Offscreen { texture } = target else {
        unreachable!()
    };
    let output = texture.create_view(&Default::default());
    let frame = crate::gpu::Frame::new(&gpu, (SIZE, SIZE));
    let errors = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut globals = Globals::new(&gpu);
    let rt = rt.map(|tier| (ShadowMap::new(&gpu, &mut globals), tier));
    let dinos = DinoAssets::new(&gpu, &globals, cars, None);

    // The HD skin is in its size's array, the 256 one still in the first.
    let skins = dinos.renderer().skins.as_ref().expect("an HD skin");
    let bucket = if hd_side == 512 { 1 } else { 2 };
    assert_eq!(skins.slot(0), (bucket, 0));
    assert_eq!(skins.slot(1), (0, 0));

    let chars = (0..2)
        .map(|k| Character {
            ctype: k,
            pos: AT[k],
            scale: 1.0,
            // Heading toward the camera (`pose::quarter_turns`: no turn).
            alpha: std::f32::consts::FRAC_PI_2,
            ..Default::default()
        })
        .collect();
    let mut ship = Ship::new(&Area::flat(0), (0.0, 0.0));
    ship.state = -1;
    let mut scene = Animals {
        globals,
        dinos,
        herd: Herd {
            species,
            chars,
            ..Default::default()
        },
        ship,
        rt,
    };
    crate::scene::render(&gpu, &mut scene, &output, &frame);
    if let Some(e) = pollster::block_on(errors.pop()) {
        anyhow::bail!("{e}");
    }
    let px = gpu.read_rgba(&texture)?;
    let px = px.as_chunks::<4>().0;
    let (view, proj) = view_proj();
    let at = |p: [f32; 3], x: f32, y: f32| {
        // The square is 256 across: its quarters' middles are 64 out.
        let c = (proj * view).project_point3(Vec3::from(p) + Vec3::new(x, y, 0.0));
        let col = ((c.x + 1.0) * 0.5 * SIZE as f32) as usize;
        let row = ((1.0 - c.y) * 0.5 * SIZE as f32) as usize;
        px[row * SIZE as usize + col]
    };
    Ok(AT.map(|p| {
        [
            at(p, -64.0, 64.0),
            at(p, 64.0, 64.0),
            at(p, -64.0, -64.0),
            at(p, 64.0, -64.0),
        ]
    }))
}

/// Which of `RED`, `GREEN`, `BLUE` or `WHITE` a drawn pixel is.
fn colour(p: [u8; 4]) -> [u8; 3] {
    let top = p[..3].iter().copied().max().unwrap_or(0);
    assert!(top > 40, "nothing drawn: {p:?}");
    [0, 1, 2].map(|k| if p[k] > top / 2 { 255 } else { 0 })
}

#[test]
#[ignore = "requires an available wgpu adapter"]
fn an_hd_glb_is_loaded_and_drawn_beside_a_256_model() -> anyhow::Result<()> {
    for side in [512, 1024] {
        for rt in [
            None,
            Some(Tier::Low),
            Some(Tier::Standard),
            Some(Tier::High),
        ] {
            let [hd, small] = render(side, rt)?;
            assert_eq!(hd.map(colour), HD, "HD {side}, RT {rt:?}: {hd:?}");
            assert_eq!(
                small.map(colour),
                SMALL,
                "256 by {side}, RT {rt:?}: {small:?}"
            );
        }
    }
    Ok(())
}

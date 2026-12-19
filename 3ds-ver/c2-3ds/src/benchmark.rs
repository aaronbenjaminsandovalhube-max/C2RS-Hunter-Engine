//! The benchmark install: the builder puts a `benchmark.txt` beside the
//! packs, and the app then offers to play the fixed scenes of
//! `bench_plan.rs` by itself, writing frame times to `benchmark/runNNN.csv`.
//! The hunts take nothing from the player's settings or saves and write
//! neither.

use std::io::Write;
use std::path::PathBuf;

use anyhow::{Context, Result};
use c2_core::area::TimeOfDay;
use c2_core::dino::predation::bench;
use c2_core::rng::MsRand;
use c2_formats::bits::Bits;
use c2_vfs::Vfs;
use ctru::prelude::KeyPad;
use glam::Vec3;

use crate::bench_plan::{self as plan, Scene};
use crate::draw2d::{Canvas, WHITE};
use crate::gpu::Gpu;
use crate::hunt::{Game, PackInfo, Setup};
use crate::ui::Ui;
use crate::world::{Poser, World};
use crate::{camera, dir, loading_screen, sound, ticks, ui, Io, TICKS_PER_SEC};

const GOLD: [u8; 4] = [240, 200, 70, 255];

/// The `perf_ab.rs` settings each scene is played with, in order: the
/// suffix its rows' scene names get, `fast_frame_flush`,
/// `split_animal_buffers`.
const VARIANTS: [(&str, bool, bool); 3] = [
    ("", false, false),
    ("+flush", true, false),
    ("+both", true, true),
];

/// Whether this install was built as a benchmark.
pub fn requested() -> bool {
    std::path::Path::new(&format!("{}/benchmark.txt", dir())).is_file()
}

pub enum Choice {
    Run,
    Play,
    Quit,
}

/// A page of centred lines on the top screen until one of `keys`.
fn page(vfs: &Vfs, gpu: &mut Gpu, io: &mut Io, lines: &[String], keys: KeyPad) -> Option<KeyPad> {
    let mut c = Canvas::new(ui::load(vfs, "C2RS/FONT.TX"));
    while io.apt.main_loop() && !io.quit() {
        let (held, down) = io.keys();
        if down.intersects(keys) {
            return Some(down);
        }
        c.new_frame();
        gpu.begin([0, 0, 0]);
        gpu.begin_2d(None);
        c.text_c(gpu, 200.0, 24.0, 2.0, GOLD, "Benchmark");
        for (k, line) in lines.iter().enumerate() {
            c.text_c(gpu, 200.0, 60.0 + 14.0 * k as f32, 1.0, WHITE, line);
        }
        gpu.begin_2d(Some([0, 0, 0]));
        gpu.end();
        io.screenshot(held, down);
        io.frame += 1;
    }
    None
}

pub fn offer(vfs: &Vfs, gpu: &mut Gpu, io: &mut Io) -> Choice {
    let lines = [
        format!("{} fixed scenes, about 12 minutes:", plan::SCENES.len()),
        "each three times, to compare two speed-ups.".into(),
        "Leave the console alone while it runs,".into(),
        "plugged in and with the lid open.".into(),
        String::new(),
        "A: run    B: play normally    START: quit".into(),
    ];
    match page(vfs, gpu, io, &lines, KeyPad::A | KeyPad::B | KeyPad::START) {
        Some(k) if k.contains(KeyPad::A) => Choice::Run,
        Some(k) if k.contains(KeyPad::B) => Choice::Play,
        _ => Choice::Quit,
    }
}

fn console_name() -> &'static str {
    let mut new = false;
    if unsafe { ctru_sys::APT_CheckNew3DS(&mut new) } >= 0 && new {
        "New 3DS"
    } else {
        "Old 3DS"
    }
}

/// A new `benchmark/runNNN.csv`, so no run replaces another.
fn results_file() -> Result<PathBuf> {
    let folder = PathBuf::from(format!("{}/benchmark", dir()));
    std::fs::create_dir_all(&folder).context("making the benchmark folder")?;
    (1..1000)
        .map(|n| folder.join(format!("run{n:03}.csv")))
        .find(|p| !p.exists())
        .context("the benchmark folder is full")
}

fn append(path: &std::path::Path, text: &str) -> Result<()> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .with_context(|| format!("writing {}", path.display()))
}

/// Runs every scene, saving each as it ends, then shows the frame rates.
/// START stops it.
pub fn run(vfs: &Vfs, info: &PackInfo, gpu: &mut Gpu, io: &mut Io) -> Result<()> {
    let path = results_file()?;
    let header = plan::header(env!("CARGO_PKG_VERSION"), console_name(), &info.target);
    append(&path, &header)?;
    append(
        &path,
        "# A/B: each scene three times: as released, \"+flush\" with fast_frame_flush, \
         \"+both\" with fast_frame_flush and split_animal_buffers (perf_ab.rs)\n",
    )?;
    let mut summary = vec![format!(
        "{:<14} {:>6} {:>6} {:>6}",
        "fps", "off", "flush", "both"
    )];
    let runs = plan::SCENES.len() * VARIANTS.len();
    'scenes: for (n, scene) in plan::SCENES.iter().enumerate() {
        let mut line = format!("{:<14}", scene.name);
        for (k, &(suffix, flush, split)) in VARIANTS.iter().enumerate() {
            crate::perf_ab::set(flush, split);
            let name = format!("{}{suffix}", scene.name);
            let title = format!("{name} ({}/{runs})", n * VARIANTS.len() + k + 1);
            match measure(vfs, info, scene, &title, gpu, io) {
                Ok(Some(m)) => {
                    append(&path, &plan::rows(&name, &m.samples, m.animals, m.state))?;
                    let t = plan::stats(&m.samples[0]);
                    line.push_str(&format!(" {:6.1}", 1000.0 / t.mean.max(1e-3)));
                }
                Ok(None) => {
                    append(&path, "# stopped before the end\n")?;
                    summary.push(line);
                    summary.push("Stopped".into());
                    break 'scenes;
                }
                // A pack without the area, say: the others still count.
                Err(e) => {
                    append(&path, &format!("# {name} skipped: {e:#}\n"))?;
                    line.push_str(&format!(" {:>6}", "-"));
                }
            }
        }
        summary.push(line);
    }
    crate::perf_ab::set(false, false);
    summary.push(String::new());
    summary.push(format!("Saved {}", path.display()));
    summary.push("START: quit".into());
    page(vfs, gpu, io, &summary, KeyPad::START);
    Ok(())
}

/// A scene's hunt: an observer by day, everything else fixed.
fn setup(area: &str) -> Setup {
    let mut targets = Bits::NONE;
    for ai in 10..13 {
        targets.set(ai);
    }
    Setup {
        area: area.into(),
        time: TimeOfDay::Day,
        targets,
        roamers: Vec::new(),
        silent_calls: Vec::new(),
        weapons: Bits::NONE,
        double_ammo: false,
        observer: true,
        resupplies: 0,
        score_factor: 1.0,
        max_ambient: 4,
        dino_run_k: 1.0,
        secret_max: 0,
        secret_radar: false,
        bounded_flee: false,
        blood: true,
        death_anim: false,
        friendly: false,
        stealth: false,
        map_mobile: false,
        teleport: false,
        hints: false,
        random_ambients: false,
        tree_sprites: false,
        shadows: false,
        crouch_key: crate::settings::CrouchKey::Zl,
        gyro_k: 0.0,
        survival: None,
        half_tranq: false,
        free_observer: false,
        dhc_terminal: false,
        mission: None,
    }
}

struct Measured {
    /// Per [`plan::PARTS`], a time per frame.
    samples: Vec<Vec<f32>>,
    animals: usize,
    state: u32,
}

/// One scene; `None` if stopped.
fn measure(
    vfs: &Vfs,
    info: &PackInfo,
    scene: &Scene,
    title: &str,
    gpu: &mut Gpu,
    io: &mut Io,
) -> Result<Option<Measured>> {
    loading_screen(vfs, gpu, title);
    let room = c2_core::profile::new_player("Benchmark", 0, 0);
    let mut game = Game::load(
        vfs,
        info.clone(),
        setup(scene.area),
        room,
        plan::SEED,
        &mut |_| {},
    )?;
    let start = (game.hunt.player.x, game.hunt.player.z);
    if let Some(n) = scene.crowd {
        let mut rng = MsRand::new(plan::SEED);
        bench::fill(&mut game.hunt.herd, &game.area, start, &mut rng, n);
        bench::gather(
            &mut game.hunt.herd,
            &game.area,
            start,
            &mut rng,
            plan::CROWD_CELLS,
        );
    }
    let mut world = World::new(
        vfs,
        &game.area,
        game.draw.clone(),
        &game.cars,
        &game.keys,
        &game.weapon_cars,
        &game.weapon_models,
    );
    let mut hud = Ui::new(vfs, &game);
    let mut sound = sound::Sound::new(vfs, &game).ok();
    game.trim();
    let mut samples = vec![Vec::with_capacity(plan::MEASURE as usize); plan::PARTS.len()];
    let ms = |from: u64, to: u64| ((to - from) as f64 / TICKS_PER_SEC * 1000.0) as f32;
    let mut last = ticks();
    for frame in 0..plan::SETTLE + plan::MEASURE {
        if !io.apt.main_loop() || io.quit() {
            return Ok(None);
        }
        let (held, down) = io.keys();
        if down.contains(KeyPad::START) {
            return Ok(None);
        }
        let t_sim = ticks();
        let (x, z, alpha) = plan::camera_at(scene.motion, start, frame);
        let y = game.area.land_height(x, z);
        let p = &mut game.hunt.player;
        (p.x, p.y, p.z, p.alpha, p.beta) = (x, y, z, alpha, 0.0);
        game.idle(plan::FRAME_SECS);
        if let Some(s) = sound.as_mut() {
            s.update(&game.events, &game.hunt, plan::FRAME_SECS);
        }
        game.events.clear();
        let (pos, alpha, beta) = game.hunt.camera();
        let pos = Vec3::from(pos);
        let (view, fwd) = camera(pos, alpha, beta);
        let fovy = 2.0 * (0.6 / game.hunt.zoom().max(0.1)).atan();
        let t_wait = ticks();
        gpu.begin(world.sky);
        // The GPU's time for the frame it has just finished.
        let gpu_ms = unsafe { citro3d_sys::C3D_GetDrawingTime() };
        let t_world = ticks();
        let poser = Poser {
            cars: &game.cars,
            weapon_cars: &game.weapon_cars,
        };
        world.draw(gpu, &game.area, &game.hunt, &poser, &view, pos, fwd, fovy);
        let t_ui = ticks();
        hud.new_frame();
        hud.draw_top(gpu, &game, &game.hunt, "", None, None);
        hud.draw_bottom(gpu, &game, Some(title));
        gpu.end();
        let now = ticks();
        if frame >= plan::SETTLE {
            // In `plan::PARTS` order.
            let times = [
                ms(last, now),
                ms(t_sim, t_wait),
                ms(t_world, t_ui),
                ms(t_ui, now),
                ms(t_wait, t_world),
                gpu_ms,
            ];
            for (list, v) in samples.iter_mut().zip(times) {
                list.push(v);
            }
        }
        last = now;
        io.screenshot(held, down);
        io.frame += 1;
    }
    let chars = &game.hunt.herd.chars;
    let state = plan::fnv(chars.iter().flat_map(|c| c.pos.iter().map(|v| v.to_bits())));
    Ok(Some(Measured {
        samples,
        animals: chars.len(),
        state,
    }))
}

//! `c2-pc benchmark GAME_DIR`: the benchmark offscreen, without a window.
//! The simulation steps a fixed 1/60 s a frame, so the walk and the cast are
//! the same each run; the frame times are the machine's (a frame drawn and
//! waited for). Vsync does not apply.

use std::path::PathBuf;

use anyhow::{bail, Context, Result};

use super::scene::{new_run_dir, BenchScene, Config};
use super::{pick_areas, Pass, MEASURE_S};
use crate::gpu::{Frame, Gpu, Target};
use crate::input::Input;
use crate::scene::{render, Scene};

/// The step of a simulated frame.
const STEP: f32 = 1.0 / 60.0;

/// What the command line asked for.
pub struct Args {
    pub game_dir: PathBuf,
    pub pass: Pass,
    pub areas: Option<Vec<u8>>,
    pub seconds: Option<f32>,
    pub shots_only: bool,
    pub out: Option<PathBuf>,
    pub size: (u32, u32),
}

/// Parses `--maps 1,3,5`.
pub fn parse_maps(v: &str) -> Result<Vec<u8>> {
    let maps: Vec<u8> = v
        .split(',')
        .map(|n| n.trim().parse())
        .collect::<Result<_, _>>()
        .context("--maps N[,N...]")?;
    if maps.is_empty() {
        bail!("--maps N[,N...]");
    }
    Ok(maps)
}

pub fn run(a: Args) -> Result<()> {
    let areas_dir = a.game_dir.join("HUNTDAT").join("AREAS");
    let (areas, fallback) = match a.areas {
        Some(m) => (m, false),
        None => pick_areas(&areas_dir),
    };
    if areas.is_empty() {
        bail!("no AREAn.MAP in {}", areas_dir.display());
    }
    let base = a
        .out
        .unwrap_or_else(|| crate::save::data_dir().join("benchmarks"));
    let out_dir = new_run_dir(&base)?;
    let cfg = Config {
        game_dir: a.game_dir,
        reg: 0,
        pass: a.pass,
        areas,
        fallback_areas: fallback,
        measure_s: a
            .seconds
            .unwrap_or(if a.shots_only { 4.0 } else { MEASURE_S }),
        shots_only: a.shots_only,
        out_dir,
    };
    let (gpu, target) = Gpu::offscreen(a.size)?;
    let Target::Offscreen { texture } = &target else {
        bail!("offscreen target expected")
    };
    let frame = Frame::new(&gpu, a.size);
    let view = texture.create_view(&Default::default());
    let mut scene = BenchScene::new(&gpu, cfg, Some(STEP), false);
    let input = Input::default();
    let mut shown = -1.0f32;
    while !scene.finished() {
        scene.update(&gpu, STEP, &input);
        if scene.finished() {
            break;
        }
        render(&gpu, &mut scene, &view, &frame);
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        if scene.progress() - shown >= 0.1 {
            shown = scene.progress();
            println!("benchmark: {:.0}%", shown * 100.0);
        }
    }
    if let Some(e) = &scene.error {
        bail!("benchmark failed: {e}");
    }
    if let Some(t) = &scene.text {
        println!("{t}");
    }
    Ok(())
}

//! `--bench FRAMES`: a scene's frames rendered offscreen, each waited for,
//! so the GPU's time per frame can be compared between ways of drawing the
//! ground (`render::terrain::GroundProbe`). Profiling only: the camera and
//! the clock stay still, so every frame draws the same picture.

use anyhow::Result;
use std::time::{Duration, Instant};

use crate::app::MakeScene;
use crate::gpu::{Frame, Gpu, Target};
use crate::input::Input;
use crate::render::terrain::{self, GroundProbe};
use crate::scene::render;

/// Frames drawn and thrown away before each probe is timed (pipelines,
/// first uploads, clocks ramping up).
const WARMUP: u32 = 30;

/// Frame times of one probe, in milliseconds.
pub struct Timing {
    pub probe: GroundProbe,
    pub median: f64,
    pub mean: f64,
    pub best: f64,
}

/// Median, mean and best of `times`, in milliseconds (`times` not empty).
fn summarise(probe: GroundProbe, times: &mut [Duration]) -> Timing {
    times.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let total: f64 = times.iter().copied().map(ms).sum();
    Timing {
        probe,
        median: ms(times[times.len() / 2]),
        mean: total / times.len() as f64,
        best: ms(times[0]),
    }
}

/// Renders `frames` frames of the scene per probe at `size`, each submitted
/// and waited for, and prints (and logs) the times.
pub fn run(size: (u32, u32), frames: u32, make: MakeScene) -> Result<Vec<Timing>> {
    let (gpu, target) = Gpu::offscreen(size)?;
    let Target::Offscreen { texture } = &target else {
        anyhow::bail!("offscreen target expected")
    };
    let info = gpu.adapter_info();
    let frame = Frame::new(&gpu, size);
    let view = texture.create_view(&Default::default());
    let mut scene = make(&gpu)?;
    let step = |scene: &mut dyn crate::scene::Scene| {
        let mut i = Input::default();
        scene.before_update(&mut i);
        scene.update(&gpu, 0.0, &i);
    };
    step(scene.as_mut());
    for _ in 0..4 {
        let Some(next) = scene.next() else { break };
        scene = next(&gpu)?;
        step(scene.as_mut());
    }
    let wait = |gpu: &Gpu| gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let mut out = Vec::new();
    for probe in GroundProbe::ALL {
        terrain::set_ground_probe(probe);
        for _ in 0..WARMUP {
            render(&gpu, scene.as_mut(), &view, &frame);
            wait(&gpu)?;
        }
        let mut times = Vec::with_capacity(frames as usize);
        for _ in 0..frames.max(1) {
            let t = Instant::now();
            render(&gpu, scene.as_mut(), &view, &frame);
            wait(&gpu)?;
            times.push(t.elapsed());
        }
        out.push(summarise(probe, &mut times));
    }
    terrain::set_ground_probe(GroundProbe::Drawn);
    let head = format!(
        "bench: {} ({:?}), {}x{}, {} frames per probe: {}",
        info.name,
        info.backend,
        size.0,
        size.1,
        frames,
        scene.title()
    );
    println!("{head}");
    tracing::info!("{head}");
    for t in &out {
        let line = format!(
            "bench: {:<10} median {:7.3} ms, mean {:7.3} ms, best {:7.3} ms",
            t.probe.name(),
            t.median,
            t.mean,
            t.best
        );
        println!("{line}");
        tracing::info!("{line}");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_takes_the_middle_frame() {
        let mut t: Vec<Duration> = [5, 1, 3, 9, 2].map(Duration::from_millis).into();
        let s = summarise(GroundProbe::Drawn, &mut t);
        assert_eq!((s.median, s.best), (3.0, 1.0));
        assert!((s.mean - 4.0).abs() < 1e-9);
    }
}

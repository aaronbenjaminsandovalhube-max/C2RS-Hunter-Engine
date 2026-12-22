//! The console benchmark's fixed workload and its figures, shared by the
//! 3DS (`c2-3ds/src/benchmark.rs`) and the Wii U
//! (`wiiu-ver/perf-probe/src/benchmark.rs`), so their scenes and `state`
//! checksums are comparable. Nothing here touches a console.
//!
//! Results are only comparable between runs of the same [`VERSION`]: change
//! it with any change to the scenes, the seed or the frame counts.

#[cfg(not(feature = "std"))]
use alloc::{format, string::String, vec::Vec};
use core::f32::consts::TAU;

#[cfg(not(feature = "std"))]
#[cfg_attr(test, allow(unused_imports))] // Shadowed by std's methods in tests.
use crate::portable_math::FloatMath as _;

/// The engine's version, for a results file's header where the app has no
/// version of its own (the Wii U).
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The workload's version, in every results file.
pub const VERSION: u32 = 1;
/// The hunt's random seed (placement, landing spot, behaviour).
pub const SEED: u32 = 0x00C2_B001;
/// Game time per frame, whatever the frame takes: two 20 ms ticks, so every
/// run simulates and draws the same things.
pub const FRAME_SECS: f32 = 0.040;
/// Frames before measuring (chunks build, buffers are first allocated),
/// then frames measured.
pub const SETTLE: u32 = 90;
pub const MEASURE: u32 = 600;
/// A gathered crowd's radius in cells (inside the Old 3DS's draw distance).
pub const CROWD_CELLS: f32 = 12.0;
/// World units a travelling camera moves per measured frame.
const TRAVEL_STEP: f32 = 48.0;
/// The middle of a map, in world units.
const CENTRE: f32 = 512.0 * 256.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// One full turn at the landing spot.
    Spin,
    /// A straight line towards the middle of the map: new terrain all the
    /// way.
    Travel,
}

#[derive(Debug, Clone, Copy)]
pub struct Scene {
    pub name: &'static str,
    pub area: &'static str,
    /// The main population made this many and gathered about the camera.
    pub crowd: Option<usize>,
    pub motion: Motion,
}

const fn scene(
    name: &'static str,
    area: &'static str,
    crowd: Option<usize>,
    motion: Motion,
) -> Scene {
    Scene {
        name,
        area,
        crowd,
        motion,
    }
}

pub const SCENES: [Scene; 6] = [
    scene("area1-spin", "AREA1", None, Motion::Spin),
    scene("area1-travel", "AREA1", None, Motion::Travel),
    scene("area1-crowd20", "AREA1", Some(20), Motion::Spin),
    scene("area1-crowd40", "AREA1", Some(40), Motion::Spin),
    scene("area3-spin", "AREA3", None, Motion::Spin),
    scene("area3-travel", "AREA3", None, Motion::Travel),
];

/// [`SCENES`] with the largest crowd moved to the end: the scene likeliest
/// to run out of memory or crash, so the others are measured first.
pub fn crowd_last() -> [Scene; SCENES.len()] {
    let mut order = SCENES;
    let biggest = (0..order.len()).max_by_key(|&i| order[i].crowd);
    if let Some(tail) = biggest.and_then(|i| order.get_mut(i..)) {
        tail.rotate_left(1);
    }
    order
}

/// The camera at `frame` of a scene begun at `start`: x, z and heading. It
/// holds still while settling.
pub fn camera_at(motion: Motion, start: (f32, f32), frame: u32) -> (f32, f32, f32) {
    let moved = frame.saturating_sub(SETTLE) as f32;
    match motion {
        Motion::Spin => (start.0, start.1, moved / MEASURE as f32 * TAU),
        Motion::Travel => {
            let (dx, dz) = (CENTRE - start.0, CENTRE - start.1);
            let len = dx.hypot(dz);
            let (dx, dz) = if len > 1.0 {
                (dx / len, dz / len)
            } else {
                (0.0, -1.0)
            };
            let d = moved * TRAVEL_STEP;
            (start.0 + dx * d, start.1 + dz * d, dx.atan2(-dz))
        }
    }
}

/// What is timed each frame, in ms: the whole frame, the simulation (and
/// sound), drawing the world and the 2D on the CPU, waiting for the GPU and
/// vblank, and the GPU's own drawing time.
pub const PARTS: [&str; 6] = ["frame", "sim", "world", "2d", "wait", "gpu"];

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stats {
    pub mean: f32,
    pub p50: f32,
    pub p95: f32,
    pub p99: f32,
    pub worst: f32,
}

/// Mean, nearest-rank percentiles and the worst of `samples`.
pub fn stats(samples: &[f32]) -> Stats {
    let mut s = samples.to_vec();
    s.sort_by(f32::total_cmp);
    let rank = |p: usize| {
        let i = (s.len() * p).div_ceil(100).saturating_sub(1);
        s.get(i).copied().unwrap_or_default()
    };
    let sum: f64 = s.iter().map(|&v| f64::from(v)).sum();
    Stats {
        mean: (sum / s.len().max(1) as f64) as f32,
        p50: rank(50),
        p95: rank(95),
        p99: rank(99),
        worst: rank(100),
    }
}

/// The results file's first lines.
pub fn header(app: &str, console: &str, target: &str) -> String {
    header_numbered(VERSION, app, console, target)
}

/// [`header`] for an app whose workload has its own number (the 3DS).
pub fn header_numbered(number: u32, app: &str, console: &str, target: &str) -> String {
    format!(
        "# c2rs benchmark {number}; app {app}; console {console}; pack {target}; \
         {MEASURE} frames per scene, ms\n\
         scene,part,frames,mean,p50,p95,p99,worst,animals,state\n"
    )
}

/// A scene's lines: one per part. `state` is [`fnv`] of where the herd ended
/// up: equal between runs that simulated the same.
pub fn rows(scene: &str, samples: &[Vec<f32>], animals: usize, state: u32) -> String {
    PARTS
        .iter()
        .zip(samples)
        .map(|(part, s)| {
            let t = stats(s);
            format!(
                "{scene},{part},{},{:.2},{:.2},{:.2},{:.2},{:.2},{animals},{state:08x}\n",
                s.len(),
                t.mean,
                t.p50,
                t.p95,
                t.p99,
                t.worst
            )
        })
        .collect()
}

/// FNV-1a of a list of words.
pub fn fnv(words: impl IntoIterator<Item = u32>) -> u32 {
    words
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .fold(0x811c_9dc5, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(feature = "std"))]
    use alloc::vec;

    #[test]
    fn crowd_last_moves_only_the_biggest_crowd() {
        let names = crowd_last().map(|s| s.name);
        assert_eq!(
            names,
            [
                "area1-spin",
                "area1-travel",
                "area1-crowd20",
                "area3-spin",
                "area3-travel",
                "area1-crowd40",
            ]
        );
    }

    #[test]
    fn figures_are_nearest_rank() {
        let v: Vec<f32> = (1..=200).rev().map(|n| n as f32).collect();
        let s = stats(&v);
        assert_eq!(
            (s.mean, s.p50, s.p95, s.p99, s.worst),
            (100.5, 100.0, 190.0, 198.0, 200.0)
        );
        assert_eq!(stats(&[]), Stats::default());
        assert_eq!(stats(&[7.0]).p99, 7.0);
    }

    #[test]
    fn camera_holds_then_moves_the_same_way_every_run() {
        let start = (40_000.0, 90_000.0);
        for m in [Motion::Spin, Motion::Travel] {
            assert_eq!(camera_at(m, start, 0), camera_at(m, start, SETTLE));
            assert_eq!(camera_at(m, start, 300), camera_at(m, start, 300));
        }
        let (x, z, a) = camera_at(Motion::Travel, start, SETTLE + 100);
        let gone = (x - start.0).hypot(z - start.1);
        assert!((gone - 100.0 * TRAVEL_STEP).abs() < 1.0);
        // Looking the way it moves (forward is (sin a, -cos a)).
        assert!((a.sin() - (x - start.0) / gone).abs() < 1e-4);
        assert!((-a.cos() - (z - start.1) / gone).abs() < 1e-4);
        // From the very middle it still moves.
        let (_, z, _) = camera_at(Motion::Travel, (CENTRE, CENTRE), SETTLE + 1);
        assert!(z < CENTRE);
        let (_, _, a) = camera_at(Motion::Spin, start, SETTLE + MEASURE);
        assert!((a - TAU).abs() < 1e-4);
    }

    #[test]
    fn results_have_a_row_per_part() {
        let samples = vec![vec![1.0, 3.0]; PARTS.len()];
        let r = rows("area1-spin", &samples, 12, 0xab);
        assert_eq!(r.lines().count(), PARTS.len());
        assert_eq!(
            r.lines().next(),
            Some("area1-spin,frame,2,2.00,1.00,3.00,3.00,3.00,12,000000ab")
        );
        let columns = header("0", "Old 3DS", "o3ds")
            .lines()
            .last()
            .map(|l| l.split(',').count());
        assert_eq!(columns, r.lines().next().map(|l| l.split(',').count()));
        assert_ne!(fnv([1, 2]), fnv([2, 1]));
    }
}

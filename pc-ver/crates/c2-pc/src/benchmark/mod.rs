//! The benchmark: a scripted walk through three times of day with animals in
//! view, timed. `c2-pc benchmark` runs it offscreen (`cli`); the settings'
//! Benchmark row runs it in the window (`scene`, results in `results`).
//! PC and Android only; the consoles have their own `benchmark.txt`.
//!
//! The player's current video settings are measured as they are and printed
//! in the report; the seed is fixed and the animals run their normal AI.

use std::path::Path;

use c2_core::area::TimeOfDay;

mod cast;
pub mod cli;
mod clock;
pub mod gpu_time;
mod report;
pub mod results;
mod route;
pub mod scene;

/// Shares a text with another app (Android's share sheet), installed by the
/// host app. The text is the run's summary: no machine names in it.
pub type ShareHook = Box<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

static SHARE: std::sync::OnceLock<ShareHook> = std::sync::OnceLock::new();

/// Installs the way to share a result (the Android app does, once).
pub fn set_share_hook(hook: ShareHook) {
    let _ = SHARE.set(hook);
}

/// Whether the results screen can offer Share.
pub(crate) fn can_share() -> bool {
    SHARE.get().is_some()
}

pub(crate) fn share(text: &str) {
    if let Some(Err(e)) = SHARE.get().map(|h| h(text)) {
        tracing::warn!("benchmark: sharing the result: {e}");
    }
}

/// Seconds a segment is measured.
pub const MEASURE_S: f32 = 20.0;
/// Seconds drawn and not counted, at the start of a pass or of each segment.
pub const WARMUP_S: f32 = 5.0;
/// The seed every segment's hunt and cast use.
pub const SEED: u32 = 20_261_220;
/// The stock areas, in the order the full pass visits them: a plain, a
/// shore, open ground. Others present stand in for any missing.
pub const WANTED_AREAS: [u8; 3] = [1, 3, 5];

/// How much of the benchmark to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// One map, day, dawn and night: about a minute (65 s with the one
    /// warm-up).
    Fast,
    /// Three maps, each day, dawn and night, a warm-up for each.
    Full,
}

impl Pass {
    /// The settings' row label.
    pub fn label(self) -> &'static str {
        match self {
            Pass::Fast => "1 minute fast pass",
            Pass::Full => "5 minute full pass",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Pass::Fast => "fast",
            Pass::Full => "full",
        }
    }
}

/// The three times of day, in the order they are run. Dawn is the
/// game's `Dusk` (it uses the authored dawn art).
pub const TIMES: [(TimeOfDay, &str); 3] = [
    (TimeOfDay::Day, "day"),
    (TimeOfDay::Dusk, "dawn"),
    (TimeOfDay::Night, "night"),
];

/// One run of the scripted walk: a map at a time of day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    /// `HUNTDAT/AREAS/AREA<n>.MAP`.
    pub area: u8,
    pub time: TimeOfDay,
    pub time_name: &'static str,
    /// Drawn first and left out of the figures.
    pub warmup_s: f32,
    pub measure_s: f32,
}

impl Segment {
    pub fn name(&self) -> String {
        format!("area{}-{}", self.area, self.time_name)
    }
}

/// The segments of `pass` over `areas` (at least one; the fast pass uses
/// the first). `measure_s` is the measured length of each.
pub fn plan(pass: Pass, areas: &[u8], measure_s: f32) -> Vec<Segment> {
    let maps = match pass {
        Pass::Fast => &areas[..areas.len().min(1)],
        Pass::Full => areas,
    };
    let mut out = Vec::new();
    for &area in maps {
        for (time, time_name) in TIMES {
            // The fast pass warms up once, before its first segment.
            let warmup_s = match pass {
                Pass::Full => WARMUP_S,
                Pass::Fast if out.is_empty() => WARMUP_S,
                Pass::Fast => 0.0,
            };
            out.push(Segment {
                area,
                time,
                time_name,
                warmup_s,
                measure_s,
            });
        }
    }
    out
}

/// The areas to run: 1, 3 and 5 when the game has them, else the first
/// three AREAn.MAP present. The flag says the fallback was used.
pub fn pick_areas(areas_dir: &Path) -> (Vec<u8>, bool) {
    let has = |n: u8| areas_dir.join(format!("AREA{n}.MAP")).is_file();
    if WANTED_AREAS.iter().all(|&n| has(n)) {
        return (WANTED_AREAS.to_vec(), false);
    }
    let found: Vec<u8> = (1..=99).filter(|&n| has(n)).take(3).collect();
    (found, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fast_pass_is_one_map_and_warms_up_once() {
        let p = plan(Pass::Fast, &[1, 3, 5], MEASURE_S);
        assert_eq!(p.len(), 3);
        assert!(p.iter().all(|s| s.area == 1));
        let total: f32 = p.iter().map(|s| s.warmup_s + s.measure_s).sum();
        assert_eq!(total, 65.0);
        assert_eq!(p[0].warmup_s, WARMUP_S);
        assert_eq!(p[1].warmup_s, 0.0);
    }

    #[test]
    fn the_full_pass_is_three_maps_by_three_times() {
        let p = plan(Pass::Full, &[1, 3, 5], MEASURE_S);
        assert_eq!(p.len(), 9);
        assert_eq!(p[0].time, TimeOfDay::Day);
        assert_eq!(p[1].time, TimeOfDay::Dusk);
        assert_eq!(p[2].time, TimeOfDay::Night);
        assert_eq!((p[3].area, p[8].area), (3, 5));
        assert!(p.iter().all(|s| s.warmup_s == WARMUP_S));
        let total: f32 = p.iter().map(|s| s.warmup_s + s.measure_s).sum();
        assert_eq!(total, 225.0);
    }

    #[test]
    fn labels_are_the_settings_wording() {
        assert_eq!(Pass::Fast.label(), "1 minute fast pass");
        assert_eq!(Pass::Full.label(), "5 minute full pass");
    }

    #[test]
    fn missing_areas_fall_back_to_the_first_present() {
        let dir = std::env::temp_dir().join(format!("c2bench-areas-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in [2u8, 4, 6, 7] {
            std::fs::write(dir.join(format!("AREA{n}.MAP")), b"").unwrap();
        }
        assert_eq!(pick_areas(&dir), (vec![2, 4, 6], true));
        for n in [1u8, 3, 5] {
            std::fs::write(dir.join(format!("AREA{n}.MAP")), b"").unwrap();
        }
        assert_eq!(pick_areas(&dir), (vec![1, 3, 5], false));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

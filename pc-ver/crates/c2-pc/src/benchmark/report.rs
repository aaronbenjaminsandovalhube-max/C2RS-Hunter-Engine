//! What a run measured: per-segment figures, the whole run's score, the
//! saved `result.json` and the text summary. Nothing here names the GPU or
//! the machine; the result carries generic labels only, so the summary can be
//! shared as it is.

use c2_regress::metrics::Stats;
use serde_json::{json, Value};

use super::{Pass, Segment};

/// A stutter: a frame longer than this many times the median ...
pub const STUTTER_FACTOR: f64 = 2.0;
/// ... and longer than the median by this many ms (at a thousand frames a
/// second a frame twice as slow is still a small step).
pub const STUTTER_MIN_MS: f64 = 4.0;

/// The samples of one segment, a value per measured frame.
#[derive(Default)]
pub struct Samples {
    /// Wall time between frames, ms.
    pub frame_ms: Vec<f64>,
    /// Time in the hunt's update (simulation and input), ms.
    pub update_ms: Vec<f64>,
    /// Time recording the frame's draw calls, ms.
    pub record_ms: Vec<f64>,
    /// Animals in view, each frame.
    pub in_view: Vec<u32>,
    /// GPU time of the frame, ms, where the adapter measures it.
    pub gpu_ms: Vec<f64>,
}

/// One segment's figures.
#[derive(Clone, Debug)]
pub struct SegmentResult {
    pub name: String,
    pub area: u8,
    pub time: &'static str,
    pub frames: usize,
    pub fps_avg: f64,
    pub fps_median: f64,
    pub low_1: f64,
    pub low_01: f64,
    pub worst_ms: f64,
    pub stutters: usize,
    pub update_ms: Option<Stats>,
    pub record_ms: Option<Stats>,
    pub gpu_ms: Option<Stats>,
    pub frame: Option<Stats>,
    pub animals_avg: f64,
    pub cast: usize,
    pub recasts: u32,
    pub stuck: u32,
    pub walked: f32,
    pub hunter_died: bool,
    pub shot: Option<String>,
    /// How the day was kept: "static", or "frozen at dawn" (RT MODE).
    pub clock: String,
}

/// Mean of the slowest `frac` of `sorted` (ascending), at least one frame.
fn slowest_mean(sorted: &[f64], frac: f64) -> f64 {
    let n = ((sorted.len() as f64 * frac).ceil() as usize).clamp(1, sorted.len());
    sorted[sorted.len() - n..].iter().sum::<f64>() / n as f64
}

fn fps(ms: f64) -> f64 {
    if ms > 0.0 {
        1000.0 / ms
    } else {
        0.0
    }
}

/// The figures of a segment from its frames; `None` when there were none.
pub fn aggregate(seg: &Segment, s: &Samples) -> Option<SegmentResult> {
    let frame = Stats::of(&s.frame_ms)?;
    let mut sorted = s.frame_ms.clone();
    sorted.sort_by(f64::total_cmp);
    let stutters = s
        .frame_ms
        .iter()
        .filter(|&&t| t > frame.median * STUTTER_FACTOR && t - frame.median > STUTTER_MIN_MS)
        .count();
    Some(SegmentResult {
        name: seg.name(),
        area: seg.area,
        time: seg.time_name,
        frames: s.frame_ms.len(),
        fps_avg: fps(frame.mean),
        fps_median: fps(frame.median),
        low_1: fps(slowest_mean(&sorted, 0.01)),
        low_01: fps(slowest_mean(&sorted, 0.001)),
        worst_ms: frame.max,
        stutters,
        update_ms: Stats::of(&s.update_ms),
        record_ms: Stats::of(&s.record_ms),
        gpu_ms: Stats::of(&s.gpu_ms),
        frame: Some(frame),
        animals_avg: if s.in_view.is_empty() {
            0.0
        } else {
            s.in_view.iter().sum::<u32>() as f64 / s.in_view.len() as f64
        },
        cast: 0,
        recasts: 0,
        stuck: 0,
        walked: 0.0,
        hunter_died: false,
        shot: None,
        clock: "static".into(),
    })
}

/// The run's headline numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Overall {
    /// Mean of the segments' average frame rates.
    pub score_fps: f64,
    /// The worst 1% low of any segment.
    pub min_low_1: f64,
    /// The last segment's average over that of the first segment on the
    /// same map, minus one (a drop shows as negative): heat and throttling,
    /// the map being the same.
    pub drift: f64,
}

pub fn overall(results: &[SegmentResult]) -> Option<Overall> {
    let last = results.last()?;
    let first = results.iter().find(|r| r.area == last.area)?;
    let n = results.len() as f64;
    Some(Overall {
        score_fps: results.iter().map(|r| r.fps_avg).sum::<f64>() / n,
        min_low_1: results.iter().map(|r| r.low_1).fold(f64::MAX, f64::min),
        drift: if first.fps_avg > 0.0 {
            last.fps_avg / first.fps_avg - 1.0
        } else {
            0.0
        },
    })
}

/// Where and how a run was made, generic enough to share.
pub struct Run {
    pub pass: Pass,
    pub areas: Vec<u8>,
    pub fallback_areas: bool,
    /// "Vulkan", "Metal"...
    pub backend: String,
    /// "discrete GPU", "integrated GPU", "software renderer"...
    pub gpu_class: String,
    pub resolution: (u32, u32),
    /// Presenting without waiting for the display (PC); Android is capped.
    pub vsync: bool,
    pub os: &'static str,
    pub build: &'static str,
    /// The player's video settings as `(name, value)` lines.
    pub settings: Vec<(String, String)>,
    pub seed: u32,
    pub started_unix: u64,
    pub aborted: bool,
}

fn stats_ms(s: &Option<Stats>) -> Value {
    s.as_ref().map_or(Value::Null, Stats::json_ms)
}

/// The saved `result.json`.
pub fn to_json(run: &Run, results: &[SegmentResult]) -> Value {
    let segs: Vec<Value> = results
        .iter()
        .map(|r| {
            json!({
                "name": r.name,
                "area": r.area,
                "time": r.time,
                "clock": r.clock,
                "frames": r.frames,
                "fps_avg": r.fps_avg,
                "fps_median": r.fps_median,
                "fps_1pct_low": r.low_1,
                "fps_0_1pct_low": r.low_01,
                "worst_frame_ms": r.worst_ms,
                "stutters": r.stutters,
                "frame_ms": stats_ms(&r.frame),
                "update_ms": stats_ms(&r.update_ms),
                "record_ms": stats_ms(&r.record_ms),
                "gpu_ms": r.gpu_ms.as_ref().map_or_else(
                    || c2_regress::metrics::unavailable("no GPU timestamps from the adapter"),
                    Stats::json_ms,
                ),
                "animals_in_view_avg": r.animals_avg,
                "animals_cast": r.cast,
                "recasts": r.recasts,
                "walk_skips": r.stuck,
                "walk_cells": r.walked,
                "hunter_died": r.hunter_died,
                "screenshot": r.shot,
            })
        })
        .collect();
    let o = overall(results);
    json!({
        "format": 1,
        "build": run.build,
        "pass": run.pass.id(),
        "aborted": run.aborted,
        "started_unix": run.started_unix,
        "seed": run.seed,
        "system": {
            "os": run.os,
            "backend": run.backend,
            "gpu_class": run.gpu_class,
            "resolution": [run.resolution.0, run.resolution.1],
            "vsync": run.vsync,
            // The settings' Overhauled graphics line says what it measured.
            "overhauled_graphics": run
                .settings
                .iter()
                .find(|(k, _)| k == "Overhauled graphics")
                .map(|(_, v)| v),
        },
        "areas": run.areas,
        "areas_fallback": run.fallback_areas,
        "settings": run.settings.iter().cloned().collect::<std::collections::BTreeMap<_, _>>(),
        "segments": segs,
        "overall": o.map(|o| json!({
            "score_fps": o.score_fps,
            "min_fps_1pct_low": o.min_low_1,
            "drift_last_map": o.drift,
        })),
    })
}

/// The text of the summary: the results screen and `summary.txt`.
pub fn summary(run: &Run, results: &[SegmentResult], saved_in: Option<&str>) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let _ = writeln!(s, "C2RS benchmark: {}", run.pass.label());
    if run.aborted {
        let _ = writeln!(s, "(stopped early: the figures are partial)");
    }
    let vsync = if run.vsync {
        "capped at the display's rate"
    } else {
        "uncapped"
    };
    let _ = writeln!(
        s,
        "{} {}, {}x{}, {}, build {}",
        run.backend, run.gpu_class, run.resolution.0, run.resolution.1, vsync, run.build
    );
    if run.fallback_areas {
        let _ = writeln!(s, "areas used: {:?} (stand-ins for 1, 3, 5)", run.areas);
    }
    if let Some(o) = overall(results) {
        let _ = writeln!(
            s,
            "Score {:.0} fps average, worst 1% low {:.0} fps, drift over the last map {:+.0}%",
            o.score_fps,
            o.min_low_1,
            o.drift * 100.0
        );
    }
    let gpu = results.iter().any(|r| r.gpu_ms.is_some());
    let _ = writeln!(
        s,
        "\n{:<14}{:>8}{:>9}{:>9}{:>9}{:>9}{}",
        "segment",
        "avg",
        "median",
        "1% low",
        "0.1% low",
        "stutter",
        if gpu { "    gpu ms" } else { "" }
    );
    for r in results {
        let _ = write!(
            s,
            "{:<14}{:>8.1}{:>9.1}{:>9.1}{:>9.1}{:>9}",
            r.name, r.fps_avg, r.fps_median, r.low_1, r.low_01, r.stutters
        );
        let _ = match (&r.gpu_ms, gpu) {
            (Some(g), _) => writeln!(s, "{:>10.2}", g.median),
            (None, true) => writeln!(s, "{:>10}", "-"),
            (None, false) => writeln!(s),
        };
    }
    let _ = writeln!(s, "\nClock:");
    for r in results {
        let _ = writeln!(s, "  {}: {}", r.name, r.clock);
    }
    let _ = writeln!(s, "\nVideo settings measured:");
    for (k, v) in &run.settings {
        let _ = writeln!(s, "  {k}: {v}");
    }
    if let Some(dir) = saved_in {
        let _ = writeln!(s, "\nFull results and screenshots: {dir}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_core::area::TimeOfDay;

    fn seg() -> Segment {
        Segment {
            area: 3,
            time: TimeOfDay::Night,
            time_name: "night",
            warmup_s: 5.0,
            measure_s: 20.0,
        }
    }

    fn run() -> Run {
        Run {
            pass: Pass::Full,
            areas: vec![1, 3, 5],
            fallback_areas: false,
            backend: "Vulkan".into(),
            gpu_class: "discrete GPU".into(),
            resolution: (1280, 720),
            vsync: false,
            os: "linux",
            build: "1.0.0",
            settings: vec![("render distance".into(), "180".into())],
            seed: 1,
            started_unix: 0,
            aborted: false,
        }
    }

    #[test]
    fn a_steady_run_reports_its_rate() {
        let s = Samples {
            frame_ms: vec![10.0; 100],
            in_view: vec![6; 100],
            ..Default::default()
        };
        let r = aggregate(&seg(), &s).unwrap();
        assert!((r.fps_avg - 100.0).abs() < 1e-9);
        assert!((r.low_1 - 100.0).abs() < 1e-9);
        assert_eq!(r.stutters, 0);
        assert_eq!(r.animals_avg, 6.0);
        assert_eq!(r.name, "area3-night");
    }

    #[test]
    fn lows_and_stutters_follow_the_slow_frames() {
        let mut ms = vec![10.0; 990];
        ms.extend(vec![50.0; 10]);
        let r = aggregate(
            &seg(),
            &Samples {
                frame_ms: ms,
                ..Default::default()
            },
        )
        .unwrap();
        assert!((r.fps_median - 100.0).abs() < 1e-9);
        assert!((r.low_1 - 20.0).abs() < 1e-9, "{}", r.low_1);
        assert!((r.low_01 - 20.0).abs() < 1e-9);
        assert_eq!(r.stutters, 10);
        assert_eq!(r.worst_ms, 50.0);
    }

    #[test]
    fn fast_frames_twice_the_median_are_not_stutters() {
        let ms: Vec<f64> = (0..100)
            .map(|i| if i % 2 == 0 { 0.6 } else { 1.4 })
            .collect();
        let r = aggregate(
            &seg(),
            &Samples {
                frame_ms: ms,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(r.stutters, 0);
    }

    #[test]
    fn no_frames_no_result() {
        assert!(aggregate(&seg(), &Samples::default()).is_none());
    }

    #[test]
    fn the_score_is_the_mean_of_the_segments() {
        let mk = |ms: f64| {
            aggregate(
                &seg(),
                &Samples {
                    frame_ms: vec![ms; 10],
                    ..Default::default()
                },
            )
            .unwrap()
        };
        let o = overall(&[mk(10.0), mk(20.0), mk(5.0)]).unwrap();
        assert!((o.score_fps - (100.0 + 50.0 + 200.0) / 3.0).abs() < 1e-9);
        assert!((o.min_low_1 - 50.0).abs() < 1e-9);
        // All on one map here: the last (5 ms) against the first (10 ms).
        assert!((o.drift - 1.0).abs() < 1e-9);
        assert!(overall(&[]).is_none());
    }

    #[test]
    fn the_json_system_block_carries_the_overhauled_graphics_line() {
        let mut run = run();
        run.settings
            .push(("Overhauled graphics".into(), "off".into()));
        let j = to_json(&run, &[]);
        assert_eq!(j["system"]["overhauled_graphics"], "off");
        assert_eq!(j["settings"]["Overhauled graphics"], "off");
    }

    #[test]
    fn the_json_has_the_agreed_shape_and_no_machine_names() {
        let r = aggregate(
            &seg(),
            &Samples {
                frame_ms: vec![10.0; 10],
                ..Default::default()
            },
        )
        .unwrap();
        let j = to_json(&run(), std::slice::from_ref(&r));
        assert_eq!(j["format"], 1);
        assert_eq!(j["pass"], "full");
        assert_eq!(j["system"]["gpu_class"], "discrete GPU");
        assert!(j["system"]["overhauled_graphics"].is_null());
        assert_eq!(j["system"]["vsync"], false);
        assert_eq!(j["settings"]["render distance"], "180");
        assert_eq!(j["segments"][0]["name"], "area3-night");
        assert!(j["segments"][0]["gpu_ms"]["unavailable"].is_string());
        assert!(j["overall"]["score_fps"].as_f64().unwrap() > 99.0);
        let text = j.to_string();
        assert!(!text.contains("adapter_name") && !text.contains("\"name\":\"NVIDIA"));
        let again: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(again, j);
    }

    #[test]
    fn the_summary_lists_settings_and_where_it_was_saved() {
        let r = aggregate(
            &seg(),
            &Samples {
                frame_ms: vec![10.0; 10],
                ..Default::default()
            },
        )
        .unwrap();
        let t = summary(&run(), &[r], Some("benchmarks/bench-1"));
        assert!(t.contains("5 minute full pass"));
        assert!(t.contains("render distance: 180"));
        assert!(t.contains("uncapped"));
        assert!(t.contains("benchmarks/bench-1"));
    }

    #[test]
    fn the_clock_is_in_the_summary_and_the_saved_result() {
        let mut r = aggregate(
            &seg(),
            &Samples {
                frame_ms: vec![10.0; 10],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(r.clock, "static");
        r.clock = "frozen at night".into();
        let t = summary(&run(), std::slice::from_ref(&r), None);
        assert!(t.contains("area3-night: frozen at night"));
        let j = to_json(&run(), &[r]);
        assert_eq!(j["segments"][0]["clock"], "frozen at night");
    }
}

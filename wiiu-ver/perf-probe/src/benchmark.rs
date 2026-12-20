//! The benchmark install: with a `benchmark.txt` in the app's folder the
//! app offers to play the fixed scenes of `c2_core::bench_plan` by itself
//! (`bench_scene.rs` runs the hunts; `benchmark.h` draws and times them).
//!
//! Nothing is lost to a crash: each scene's figures are appended to
//! `benchmark/runNNN.csv` as it ends, and `benchmark/runNNN-progress.txt`
//! says which scene is running and how far it got. Every write opens,
//! flushes and closes its file, and is kept out of the frame times.
use alloc::{boxed::Box, format, string::String, vec::Vec};
use c2_core::bench_plan::{self as plan, Scene};

use crate::hunt_setup::HuntChoice;
use crate::ui::{self, rect, Canvas};
use crate::{bench_scene, menu_ref, play_events, Simulation};

extern "C" {
    fn c2_sd_stat(path: *const u8, len: usize) -> i32;
    fn c2_sd_mkdir(path: *const u8, len: usize) -> i32;
    fn c2_sd_append(path: *const u8, len: usize, data: *const u8, size: u32) -> i32;
    fn c2_checkpoint(message: *const u8, len: usize);
}

const MARKER: &str = "benchmark.txt";
const FOLDER: &str = "benchmark";
/// Frames between progress records within a scene.
const PROGRESS_EVERY: u32 = 50;
/// Of `plan::PARTS`, those timed here, in order: all but the GPU's own
/// time, whose timestamps are unreliable on this console.
const TIMED: usize = 5;

/// `c2_bench_frame`'s answers (`benchmark.h`).
const CONTINUE: u32 = 0;
/// The card was written: the next frame is not to be timed.
const PAUSE: u32 = 1;
const SCENE_DONE: u32 = 2;

struct Benchmark {
    order: [Scene; plan::SCENES.len()],
    /// The scene being run, or next to run.
    index: usize,
    results: String,
    progress: String,
    samples: Vec<Vec<f32>>,
    /// The scene's landing spot, where its camera path begins.
    start: (f32, f32),
    /// A line per scene for the last page.
    summary: Vec<String>,
}

fn append(path: &str, text: &str) -> bool {
    let Ok(size) = u32::try_from(text.len()) else {
        return false;
    };
    unsafe { c2_sd_append(path.as_ptr(), path.len(), text.as_ptr(), size) == 0 }
}

fn exists(path: &str) -> bool {
    unsafe { c2_sd_stat(path.as_ptr(), path.len()) == 0 }
}

fn log(text: &str) {
    unsafe { c2_checkpoint(text.as_ptr(), text.len()) }
}

impl Benchmark {
    fn name(&self) -> &'static str {
        self.order.get(self.index).map_or("", |s| s.name)
    }

    /// "scene 2/6 area1-travel: `what`" in the progress file.
    fn note(&self, what: &str) {
        let line = format!(
            "scene {}/{} {}: {what}",
            self.index + 1,
            self.order.len(),
            self.name()
        );
        append(&self.progress, &format!("{line}\n"));
        log(&format!("Benchmark {line}"));
    }

    fn result(&self, text: &str) {
        if !append(&self.results, text) {
            log("Benchmark: the results could not be written");
        }
    }

    /// The first `runNNN` with neither file, so no run replaces another.
    fn begin(&mut self) -> bool {
        unsafe { c2_sd_mkdir(FOLDER.as_ptr(), FOLDER.len()) };
        let free = (1..1000)
            .map(|n| {
                (
                    format!("{FOLDER}/run{n:03}.csv"),
                    format!("{FOLDER}/run{n:03}-progress.txt"),
                )
            })
            .find(|(a, b)| !exists(a) && !exists(b));
        let Some((results, progress)) = free else {
            return false;
        };
        (self.results, self.progress) = (results, progress);
        self.index = 0;
        self.summary.clear();
        let header = plan::header(plan::ENGINE_VERSION, "Wii U", "wiiu");
        append(&self.progress, "benchmark started\n") && append(&self.results, &header)
    }
}

fn bench<'a>(ptr: *mut core::ffi::c_void) -> &'a mut Benchmark {
    unsafe { &mut *ptr.cast::<Benchmark>() }
}

/// A benchmark if the install asks for one, else null.
#[no_mangle]
pub extern "C" fn c2_bench_new() -> *mut core::ffi::c_void {
    if !exists(MARKER) {
        return core::ptr::null_mut();
    }
    Box::into_raw(Box::new(Benchmark {
        order: plan::crowd_last(),
        index: 0,
        results: String::new(),
        progress: String::new(),
        samples: Vec::new(),
        start: (0.0, 0.0),
        summary: Vec::new(),
    }))
    .cast()
}

/// Starts a run: 1 if its files could be made. `progress` gets the progress
/// file's name (a C string), for `c2_move_panic`.
#[no_mangle]
pub extern "C" fn c2_bench_begin(
    ptr: *mut core::ffi::c_void,
    progress: *mut u8,
    capacity: u32,
) -> u32 {
    let b = bench(ptr);
    if !b.begin() || b.progress.len() >= capacity as usize {
        return 0;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(b.progress.as_ptr(), progress, b.progress.len());
        *progress.add(b.progress.len()) = 0;
    }
    1
}

/// What every scene plays with, for the C side.
#[no_mangle]
pub extern "C" fn c2_bench_choice(out: *mut HuntChoice) {
    unsafe {
        *out = choice();
    }
}

fn choice() -> HuntChoice {
    HuntChoice {
        observer: 1,
        radar: 0,
        weapons: crate::pick_mask::PickMask::NONE,
        ..HuntChoice::default()
    }
}

/// Loads the next scene into `result`: 0, or 1 when none is left. A scene
/// that cannot load is recorded and passed over.
#[no_mangle]
pub extern "C" fn c2_bench_load(
    ptr: *mut core::ffi::c_void,
    ui: *mut core::ffi::c_void,
    result: *mut *mut core::ffi::c_void,
) -> u32 {
    let b = bench(ptr);
    let m = menu_ref(ui);
    while let Some(scene) = b.order.get(b.index).copied() {
        b.note("loading");
        let loaded = match m.install.as_ref() {
            Some(install) => bench_scene::load(install, &scene),
            None => Err(-1),
        };
        match loaded {
            Ok(l) => {
                b.start = (l.hunt.player.x, l.hunt.player.z);
                b.samples = (0..TIMED)
                    .map(|_| Vec::with_capacity(plan::MEASURE as usize))
                    .collect();
                let room = l.hunt.room.clone();
                let sim = crate::simulation(m, l, choice(), room, None);
                b.note(&format!("running, {} frames", plan::SETTLE + plan::MEASURE));
                unsafe {
                    *result = Box::into_raw(sim).cast();
                }
                return 0;
            }
            Err(e) => {
                b.result(&format!("# {} skipped: load error {e}\n", scene.name));
                b.note(&format!("skipped, load error {e}"));
                b.summary.push(format!("{:<14} skipped", scene.name));
                b.index += 1;
            }
        }
    }
    append(&b.progress, "all scenes done\n");
    log("Benchmark: all scenes done");
    1
}

/// Frame `frame` of the scene: moves the camera and runs the simulation.
#[no_mangle]
pub extern "C" fn c2_bench_step(
    ptr: *mut core::ffi::c_void,
    sim: *mut core::ffi::c_void,
    frame: u32,
) {
    let b = bench(ptr);
    let sim = unsafe { &mut *sim.cast::<Simulation>() };
    let Some(scene) = b.order.get(b.index) else {
        return;
    };
    let cars: Vec<Option<&c2_formats::car::Car>> = sim.cars.iter().map(Option::as_ref).collect();
    sim.events.clear();
    bench_scene::step(
        &mut sim.hunt,
        &sim.area,
        &cars,
        scene,
        b.start,
        frame,
        &mut sim.events,
    );
    sim.notice
        .tick(bench_scene::TICK_MS * bench_scene::TICKS_PER_FRAME as i32);
    play_events(sim);
}

/// Frame `frame` has been drawn and took `ms` (`TIMED` of `plan::PARTS`).
/// Records it, and writes the scene's figures after its last frame.
#[no_mangle]
pub extern "C" fn c2_bench_frame(
    ptr: *mut core::ffi::c_void,
    sim: *mut core::ffi::c_void,
    frame: u32,
    ms: *const f32,
) -> u32 {
    let b = bench(ptr);
    let sim = unsafe { &*sim.cast::<Simulation>() };
    let ms = unsafe { core::slice::from_raw_parts(ms, TIMED) };
    if frame >= plan::SETTLE {
        for (list, &v) in b.samples.iter_mut().zip(ms) {
            list.push(v);
        }
    }
    let done = frame + 1;
    let all = plan::SETTLE + plan::MEASURE;
    if done >= all {
        let name = b.name();
        let animals = sim.hunt.herd.chars.len();
        b.result(&plan::rows(
            name,
            &b.samples,
            animals,
            bench_scene::state(&sim.hunt),
        ));
        b.note("done, results saved");
        let t = plan::stats(b.samples.first().map_or(&[], Vec::as_slice));
        b.summary.push(format!(
            "{name:<14} {:5.1} fps  p95 {:5.1} ms",
            1000.0 / t.mean.max(1e-3),
            t.p95
        ));
        b.index += 1;
        return SCENE_DONE;
    }
    if !done.is_multiple_of(PROGRESS_EVERY) {
        return CONTINUE;
    }
    if b.samples.first().is_none_or(Vec::is_empty) {
        b.note(&format!("frame {done}/{all}, settling"));
    } else {
        let figures: Vec<plan::Stats> = b.samples.iter().map(|s| plan::stats(s)).collect();
        let mean = |i: usize| figures.get(i).map_or(0.0, |s| s.mean);
        let worst = figures.first().map_or(0.0, |s| s.worst);
        b.note(&format!(
            "frame {done}/{all}, ms so far: frame {:.1} (worst {worst:.1}) sim {:.1} world {:.1} 2d {:.1} wait {:.1}",
            mean(0), mean(1), mean(2), mean(3), mean(4)
        ));
    }
    PAUSE
}

/// The run was left at frame `frame` of the scene.
#[no_mangle]
pub extern "C" fn c2_bench_stop(ptr: *mut core::ffi::c_void, frame: u32) {
    let b = bench(ptr);
    if b.index < b.order.len() {
        b.result(&format!("# stopped during {} at frame {frame}\n", b.name()));
        b.note(&format!("stopped at frame {frame}"));
    }
}

/// `benchmark.h`'s pages.
const OFFER: u32 = 0;
const LOADING: u32 = 1;

/// A page into an RGBA8 surface: the offer to run, the scene being loaded,
/// or the results.
#[no_mangle]
pub extern "C" fn c2_bench_page(
    ptr: *mut core::ffi::c_void,
    ui: *mut core::ffi::c_void,
    page: u32,
    pixels: *mut u8,
    pitch: u32,
    width: u32,
    height: u32,
) {
    let b = bench(ptr);
    let m = menu_ref(ui);
    let lines: Vec<String> = match page {
        OFFER => [
            &*format!("{} fixed scenes, a few minutes.", b.order.len()),
            "Leave the console alone while it runs.",
            "",
            "A: run     B: play normally     +: quit",
        ]
        .map(String::from)
        .into(),
        LOADING => [
            format!("Scene {} of {}: {}", b.index + 1, b.order.len(), b.name()),
            "Loading... (+ stops the run)".into(),
        ]
        .into(),
        _ => {
            let mut lines = b.summary.clone();
            lines.push(String::new());
            lines.push(format!("Saved {}", b.results));
            lines.push("+: quit".into());
            lines
        }
    };
    let px =
        unsafe { core::slice::from_raw_parts_mut(pixels, pitch as usize * height as usize * 4) };
    let c = &mut Canvas::new(px, pitch as usize, width as usize, height as usize);
    c.fill(rect(0.0, 0.0, ui::WIDTH, ui::HEIGHT), [12, 18, 12, 255]);
    c.text_centered(
        &m.font,
        rect(0.0, 80.0, ui::WIDTH, 60.0),
        56.0,
        [240, 200, 70, 255],
        "Benchmark",
    );
    for (k, line) in lines.iter().enumerate() {
        c.text_centered(
            &m.font,
            rect(0.0, 200.0 + 44.0 * k as f32, ui::WIDTH, 36.0),
            32.0,
            [255, 255, 255, 255],
            line,
        );
    }
}

//! The benchmark's run as a scene: each segment loads a hunt, walks it by
//! script with animals in view, and records every frame. The window runs it
//! as any scene; `cli` drives it offscreen with a fixed step.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use anyhow::Result;
use c2_formats::bits::Bits;
use winit::keyboard::KeyCode;

use super::cast::{self, Cast};
use super::clock::Clock;
use super::report::{self, Run, Samples, SegmentResult};
use super::route::{self, Pose, Walker};
use super::{Pass, Segment, SEED};
use crate::gpu::{Frame, Gpu};
use crate::hud::Hud;
use crate::hunt_view::{HuntSetup, HuntView};
use crate::input::Input;
use crate::scene::{MakeScene, Scene};
use crate::settings::PcSettings;

/// What to run and where to put it.
pub struct Config {
    pub game_dir: PathBuf,
    /// The player whose options the hunt reads.
    pub reg: i32,
    pub pass: Pass,
    pub areas: Vec<u8>,
    pub fallback_areas: bool,
    pub measure_s: f32,
    /// Skip the warm-up and the files but the images: for looking.
    pub shots_only: bool,
    /// The folder of this run (made, never one that exists).
    pub out_dir: PathBuf,
}

/// A folder under `base` named for this moment, not one that is there.
pub fn new_run_dir(base: &std::path::Path) -> Result<PathBuf> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    for n in 0..1000 {
        let name = if n == 0 {
            format!("bench-{secs}")
        } else {
            format!("bench-{secs}-{n}")
        };
        let dir = base.join(name);
        if !dir.exists() {
            std::fs::create_dir_all(&dir)?;
            return Ok(dir);
        }
    }
    anyhow::bail!("no free folder in {}", base.display())
}

struct Live {
    hv: HuntView,
    cast: Cast,
    walker: Rc<RefCell<Walker>>,
    samples: Samples,
    /// Seconds into the segment, warm-up included.
    t: f32,
    shot: Option<String>,
    last: Option<Instant>,
    clock: Clock,
}

pub struct BenchScene {
    cfg: Config,
    segs: Vec<Segment>,
    idx: usize,
    live: Option<Live>,
    results: Vec<SegmentResult>,
    hud: Hud,
    /// The frame step of an offscreen run (the window passes its own).
    fixed_dt: Option<f32>,
    screen: (u32, u32),
    record_s: f64,
    run: Option<Run>,
    /// The finished run's text (also in the folder, unless `shots_only`).
    pub text: Option<String>,
    pub error: Option<String>,
    /// Stopped with Escape or by the app leaving: no results.
    cancelled: bool,
    started_unix: u64,
    backend: String,
    gpu_class: String,
    vsync: bool,
    settings: Vec<(String, String)>,
    timer: Option<super::gpu_time::GpuTimer>,
}

fn gpu_class(t: wgpu::DeviceType) -> &'static str {
    match t {
        wgpu::DeviceType::DiscreteGpu => "discrete GPU",
        wgpu::DeviceType::IntegratedGpu => "integrated GPU",
        wgpu::DeviceType::VirtualGpu => "virtual GPU",
        wgpu::DeviceType::Cpu => "software renderer",
        wgpu::DeviceType::Other => "GPU",
    }
}

impl BenchScene {
    pub fn new(gpu: &Gpu, cfg: Config, fixed_dt: Option<f32>, vsync: bool) -> Self {
        let mut segs = super::plan(cfg.pass, &cfg.areas, cfg.measure_s);
        if cfg.shots_only {
            segs.iter_mut()
                .for_each(|s| s.warmup_s = s.warmup_s.min(2.0));
        }
        let info = gpu.adapter_info();
        BenchScene {
            segs,
            idx: 0,
            live: None,
            results: Vec::new(),
            hud: Hud::new(gpu),
            fixed_dt,
            screen: (0, 0),
            record_s: 0.0,
            run: None,
            text: None,
            error: None,
            cancelled: false,
            started_unix: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            backend: format!("{:?}", info.backend),
            gpu_class: gpu_class(info.device_type).to_string(),
            vsync,
            settings: Vec::new(),
            timer: super::gpu_time::GpuTimer::new(gpu),
            cfg,
        }
    }

    pub fn finished(&self) -> bool {
        self.run.is_some() || self.error.is_some() || self.cancelled
    }

    /// 0..1 of the whole run done.
    pub fn progress(&self) -> f32 {
        let total: f32 = self.segs.iter().map(|s| s.warmup_s + s.measure_s).sum();
        let done: f32 = self.segs[..self.idx.min(self.segs.len())]
            .iter()
            .map(|s| s.warmup_s + s.measure_s)
            .sum();
        let now = self.live.as_ref().map_or(0.0, |l| l.t);
        ((done + now) / total.max(1.0)).clamp(0.0, 1.0)
    }

    fn load(&mut self, gpu: &Gpu) -> Result<()> {
        let seg = self.segs[self.idx];
        let huntdat = self.cfg.game_dir.join("HUNTDAT");
        let map = huntdat.join("AREAS").join(format!("AREA{}.MAP", seg.area));
        let mut pc = PcSettings::load();
        // The clock never moves in a segment; the HUD is not part of the run.
        pc.dynamic_time = 0;
        pc.hide_hud = 1;
        let setup = HuntSetup {
            game_dir: self.cfg.game_dir.clone(),
            map,
            time: seg.time,
            seed: Some(SEED),
            targets: Bits::NONE,
            weapons: Bits::ALL,
            double_ammo: false,
            night_vision: false,
            flashlight: false,
            advanced_binoculars: false,
            scuba: false,
            observer: false,
            survival: None,
            survival_budget: 0,
            hardcore: false,
            mission: None,
            reg: self.cfg.reg,
            from_menu: false,
            pc,
        };
        let mut hv = HuntView::load(gpu, setup)?;
        // RT MODE's lighting reads a day cycle; the run gives it one held at
        // the segment's time. Without RT MODE the plain static day is kept.
        let rt_tier = hv.bench_rt_tier();
        let clock = Clock::for_segment(rt_tier.is_some(), seg.time);
        if let Some(cycle) = clock.cycle() {
            hv.bench_set_clock(cycle);
        }
        if self.settings.is_empty() {
            let (o, p) = hv.bench_options();
            self.settings = settings_lines(o, p, rt_tier);
        }
        let (hx, hz, _) = hv.bench_hunter();
        let area = hv.bench_area();
        // Dry, level and clear of big objects and no-way cells (the rule
        // that keeps a placed animal off bad ground), with a cell's margin
        // either side: the hunter is not a point and the camera is at his head.
        let dry = |x: f32, z: f32| {
            [
                (0.0, 0.0),
                (256.0, 0.0),
                (-256.0, 0.0),
                (0.0, 256.0),
                (0.0, -256.0),
            ]
            .iter()
            .all(|(dx, dz)| {
                let mut p = [x + dx, 0.0, z + dz];
                !c2_core::dino::check_place_collision_p(area, &mut p)
            })
        };
        let walker = Rc::new(RefCell::new(Walker::new(route::plan((hx, hz), &dry))));
        let w = walker.clone();
        hv.bench_drive(Some(Box::new(move |hin, p, _| {
            w.borrow_mut().drive(hin, Pose::from(p));
        })));
        let cast = Cast::new(&mut hv, SEED ^ u32::from(seg.area), cast::COUNT);
        tracing::info!(
            "benchmark: {} loaded, {} animals cast",
            seg.name(),
            cast.len()
        );
        self.live = Some(Live {
            hv,
            cast,
            walker,
            samples: Samples::default(),
            t: 0.0,
            shot: None,
            last: None,
            clock,
        });
        Ok(())
    }

    fn finish_segment(&mut self) {
        let Some(l) = self.live.take() else { return };
        let seg = self.segs[self.idx];
        if let Some(mut r) = report::aggregate(&seg, &l.samples) {
            r.cast = l.cast.len();
            r.recasts = l.cast.recasts;
            r.stuck = l.walker.borrow().stuck;
            r.walked = l.walker.borrow().walked;
            r.hunter_died = l.hv.bench_dead();
            r.shot = l.shot;
            r.clock = l.clock.label();
            self.results.push(r);
        }
        self.idx += 1;
        if self.idx >= self.segs.len() {
            self.finalize();
        }
    }

    fn finalize(&mut self) {
        let run = Run {
            pass: self.cfg.pass,
            areas: self.cfg.areas.clone(),
            fallback_areas: self.cfg.fallback_areas,
            backend: self.backend.clone(),
            gpu_class: self.gpu_class.clone(),
            resolution: self.screen,
            vsync: self.vsync,
            os: std::env::consts::OS,
            build: env!("CARGO_PKG_VERSION"),
            settings: self.settings.clone(),
            seed: SEED,
            started_unix: self.started_unix,
            aborted: false,
        };
        let dir = self.cfg.out_dir.display().to_string();
        let text = report::summary(&run, &self.results, Some(&dir));
        if !self.cfg.shots_only {
            let json = report::to_json(&run, &self.results);
            let write = |name: &str, body: String| {
                if let Err(e) = std::fs::write(self.cfg.out_dir.join(name), body) {
                    tracing::warn!("benchmark: writing {name}: {e}");
                }
            };
            write(
                "result.json",
                serde_json::to_string_pretty(&json).unwrap_or_default(),
            );
            write("summary.txt", text.clone());
        }
        tracing::info!("benchmark: results in {dir}");
        self.text = Some(text);
        self.run = Some(run);
    }

    fn shoot(&mut self, gpu: &Gpu) {
        let name = self.segs[self.idx].name();
        let dir = self.cfg.out_dir.clone();
        let Some(l) = &mut self.live else { return };
        let frame = Frame::new(gpu, self.screen);
        let shot = crate::screenshot_key::capture(gpu, &mut l.hv, &frame).and_then(|rgba| {
            let png = crate::png::encode_rgba(self.screen.0, self.screen.1, &rgba);
            let file = format!("bench-{name}.png");
            std::fs::write(dir.join(&file), png)?;
            Ok(file)
        });
        match shot {
            Ok(f) => l.shot = Some(f),
            Err(e) => tracing::warn!("benchmark: screenshot of {name}: {e:#}"),
        }
    }
}

/// The Overhauled graphics line of a run's settings: off, on with its tier, or on but
/// not run (`tier` is `None` when the hunt did not engage it: a backend that
/// does not allow it).
fn rt_line(p: &PcSettings, tier: Option<crate::rt::Tier>) -> String {
    match (p.rt_mode, tier) {
        (0, _) => "off".into(),
        (_, Some(t)) => format!("on, {} (clock frozen per segment)", t.name()),
        (_, None) => "on, but not run on this backend".into(),
    }
}

/// The video settings a run measures, as lines for the report.
fn settings_lines(
    o: &c2_formats::sav::Options,
    p: &PcSettings,
    rt_tier: Option<crate::rt::Tier>,
) -> Vec<(String, String)> {
    let on = |v: i32| if v != 0 { "on" } else { "off" }.to_string();
    let n = |v: i32| v.to_string();
    vec![
        ("View range".into(), n(o.view_r)),
        ("Render distance".into(), n(p.render)),
        ("Foliage distance".into(), n(p.model_distance)),
        ("Brightness".into(), n(o.brightness)),
        ("Shadows".into(), on(o.shadows)),
        ("Resolution scale".into(), n(p.render_scale)),
        ("High end view".into(), on(p.high_end_view)),
        ("Pretty underwater view".into(), on(p.pretty_underwater)),
        ("Classic texture filter".into(), on(p.classic_filter)),
        ("Animated waves".into(), on(p.modern_waves)),
        ("Water depth tint".into(), on(p.modern_water_tint)),
        ("Sun and moon glow".into(), on(p.modern_sky_glow)),
        ("Water reflections".into(), on(p.modern_reflections)),
        ("Sun through fog".into(), on(p.modern_fog_glow)),
        ("Desaturated night".into(), on(p.desaturated_night)),
        ("Underwater effects".into(), on(p.modern_underwater)),
        ("Overhauled graphics".into(), rt_line(p, rt_tier)),
    ]
}

impl Scene for BenchScene {
    fn title(&self) -> String {
        format!("c2rs benchmark {:.0}%", self.progress() * 100.0)
    }

    fn update(&mut self, gpu: &Gpu, dt: f32, input: &Input) {
        if self.finished() {
            return;
        }
        if input.pressed(KeyCode::Escape) {
            self.cancelled = true;
            self.live = None;
            return;
        }
        if self.live.is_none() {
            if let Err(e) = self.load(gpu) {
                self.error = Some(format!("{e:#}"));
            }
            return;
        }
        let dt = self.fixed_dt.unwrap_or(dt);
        let seg = self.segs[self.idx];
        let screen = self.screen;
        let record_s = std::mem::take(&mut self.record_s);
        let now = Instant::now();
        let gpu_ms = self.timer.as_ref().and_then(|t| t.take(gpu));
        let Some(l) = &mut self.live else { return };
        let frame_ms = l.last.map(|t| (now - t).as_secs_f64() * 1000.0);
        let began = Instant::now();
        l.hv.update(gpu, dt, &Input::default());
        let update_ms = began.elapsed().as_secs_f64() * 1000.0;
        l.cast.tick(&mut l.hv, dt);
        l.t += dt;
        if let (Some(frame_ms), true) = (frame_ms, l.t > seg.warmup_s) {
            l.samples.frame_ms.push(frame_ms);
            l.samples.update_ms.push(update_ms);
            l.samples.record_ms.push(record_s * 1000.0);
            l.samples.in_view.push(l.cast.in_view(&l.hv));
            l.samples.gpu_ms.extend(gpu_ms);
        }
        l.last = Some(Instant::now());
        let halfway = seg.warmup_s + seg.measure_s / 2.0;
        let (shoot, done) = (
            l.shot.is_none() && l.t >= halfway && screen.0 > 0,
            l.t >= seg.warmup_s + seg.measure_s,
        );
        if shoot {
            self.shoot(gpu);
            // The capture is not a frame of the run.
            if let Some(l) = &mut self.live {
                l.last = None;
            }
        }
        if done {
            self.finish_segment();
        }
    }

    fn clear_color(&self) -> [f64; 3] {
        self.live.as_ref().map_or([0.0; 3], |l| l.hv.clear_color())
    }

    fn prepare(&mut self, gpu: &Gpu, screen: (u32, u32)) {
        self.screen = screen;
        if let Some(l) = &mut self.live {
            let t = Instant::now();
            l.hv.prepare(gpu, screen);
            self.record_s += t.elapsed().as_secs_f64();
        }
    }

    fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, screen: (u32, u32)) {
        let t = Instant::now();
        if let Some(l) = &mut self.live {
            l.hv.draw(gpu, pass, screen);
        }
        self.record_s += t.elapsed().as_secs_f64();
        // A thin progress line, under the picture in the corner.
        let seg = self.segs.get(self.idx).copied();
        let text = match seg {
            Some(s) => format!(
                "Benchmark {}/{}  Area {}  {}  {:.0}%",
                self.idx + 1,
                self.segs.len(),
                s.area,
                s.time_name,
                self.progress() * 100.0
            ),
            None => "Benchmark".to_string(),
        };
        let scale = (screen.1 as f32 / 480.0).floor().max(1.0);
        let px = 8.0 * scale;
        let sprites = self
            .hud
            .label(6.0 * scale, 4.0 * scale, px, [0.95, 0.9, 0.75, 1.0], &text);
        self.hud.draw(gpu, pass, screen, &sprites);
    }

    fn keep_awake(&self) -> bool {
        !self.finished()
    }

    fn gpu_timer(&self) -> Option<super::gpu_time::GpuTimer> {
        self.timer.clone()
    }

    fn uncapped(&self) -> bool {
        !self.vsync && !self.finished()
    }

    fn next(&mut self) -> Option<MakeScene> {
        if !self.finished() {
            return None;
        }
        let (dir, reg) = (self.cfg.game_dir.clone(), self.cfg.reg);
        if self.cancelled {
            // Back to the menus, nothing kept (the folder is this run's own).
            let _ = std::fs::remove_dir_all(&self.cfg.out_dir);
            return Some(Box::new(move |gpu| {
                Ok(Box::new(crate::menu::Menu::new(gpu, &dir, Some(reg))?) as Box<dyn Scene>)
            }));
        }
        let (text, folder) = match (&self.error, self.text.take()) {
            (Some(e), _) => (format!("The benchmark could not run:\n{e}"), None),
            (None, t) => (t.unwrap_or_default(), Some(self.cfg.out_dir.clone())),
        };
        Some(Box::new(move |gpu| {
            Ok(Box::new(super::results::ResultsScene::new(
                gpu, &text, dir, reg, folder,
            )) as Box<dyn Scene>)
        }))
    }

    fn handles_escape(&self) -> bool {
        true
    }

    fn grab_cursor(&self) -> bool {
        false
    }

    fn suspend(&mut self) {
        // The app is going away: what ran so far is what there is.
        if !self.finished() && self.live.is_some() {
            self.cancelled = true;
            self.live = None;
        }
    }
}

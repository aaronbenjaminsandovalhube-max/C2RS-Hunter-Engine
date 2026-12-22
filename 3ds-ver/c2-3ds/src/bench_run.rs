//! One benchmark run on the console: an observer scene, or a survival or
//! hunt played by a scripted player (`bench_modes`) through the same
//! [`Game::update`] a player's controls go to.

use anyhow::{Context, Result};
use c2_core::area::TimeOfDay;
use c2_core::dino::predation::bench;
use c2_core::game::GameEvent;
use c2_core::rng::MsRand;
use c2_formats::bits::Bits;
use c2_vfs::Vfs;
use ctru::prelude::KeyPad;
use glam::Vec3;

use crate::bench_modes::{self as modes, Figures, Mode};
use crate::bench_plan::{self as plan, Scene};
use crate::hunt::{Game, PackInfo, Pad, Setup, SURVIVAL_MAX};
use crate::menu::Menu;
use crate::ui::Ui;
use crate::world::{Poser, World};
use crate::{camera, loading_screen, sound, ticks, Io, TICKS_PER_SEC};

/// How far off the scripted player aims at an animal, world units.
const AIM_RANGE: f32 = 40.0 * 256.0;
/// How near it stops walking towards one.
const STOP_RANGE: f32 = 6.0 * 256.0;
/// The height above an animal's feet it aims at.
const AIM_UP: f32 = 100.0;

/// What one run loads and does.
#[derive(Debug, Clone, Copy)]
pub enum Run {
    Observer(Scene),
    /// The hunt as the menu sets it up; with a count, the main population
    /// made that many (as far as the plan allows) and gathered.
    Hunt(Option<usize>),
    /// The Modded survival; `full`: with points for a whole wave.
    Survival {
        full: bool,
    },
}

impl Run {
    pub fn mode(self) -> Mode {
        match self {
            Run::Observer(_) => Mode::Observer,
            Run::Hunt(_) => Mode::Hunt,
            Run::Survival { .. } => Mode::Survival,
        }
    }

    pub fn name(self) -> String {
        match self {
            Run::Observer(s) => s.name.into(),
            Run::Hunt(None) => "hunt".into(),
            Run::Hunt(Some(n)) => format!("hunt-{n}"),
            Run::Survival { full: false } => "survival".into(),
            Run::Survival { full: true } => "survival-full".into(),
        }
    }
}

pub struct Measured {
    /// Per [`plan::PARTS`], a time per frame.
    pub samples: Vec<Vec<f32>>,
    pub animals: usize,
    pub state: u32,
    pub figures: Figures,
    /// What the menu picked, for a hunt's comment line.
    pub picks: Option<(usize, usize)>,
}

/// An observer scene's hunt: by day, everything else fixed.
fn observer_setup(area: &str) -> Setup {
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

/// The run's setup, and a menu hunt's picks. The menu is gone before the
/// hunt loads.
fn setup(vfs: &Vfs, info: &PackInfo, run: Run) -> Result<(Setup, Option<(usize, usize)>)> {
    Ok(match run {
        Run::Observer(scene) => (observer_setup(scene.area), None),
        Run::Hunt(_) => {
            let h = Menu::bench(vfs, info.clone())?
                .bench_hunt(modes::HUNT_AREA)
                .map_err(anyhow::Error::msg)?;
            (h.setup, Some((h.animals, h.weapons)))
        }
        Run::Survival { .. } => {
            let s = Menu::bench(vfs, info.clone())?
                .bench_survival(plan::SEED)
                .map_err(anyhow::Error::msg)?;
            (s, None)
        }
    })
}

/// Points enough for every wave to be as big as a wave gets
/// ([`SURVIVAL_MAX`]).
fn fill_waves(game: &mut Game) -> Result<()> {
    let s = game.hunt.survival.as_mut().context("not a survival")?;
    let dearest = s.opts.roster.iter().map(|r| r.1).max().unwrap_or(0);
    let all = dearest.saturating_mul(u32::try_from(SURVIVAL_MAX).unwrap_or(u32::MAX));
    s.opts.starting_budget = s.opts.starting_budget.max(all);
    Ok(())
}

/// The plan's figures beside what is on the map.
fn figures(game: &Game, run: Run) -> Figures {
    let p = &game.plan;
    let planned = |n: usize| p.planned.then_some(n);
    let ambient_max = usize::try_from(game.setup.max_ambient).unwrap_or(0);
    Figures {
        requested: match run {
            Run::Hunt(n) => n,
            Run::Observer(s) => s.crowd,
            Run::Survival { .. } => None,
        },
        placed: bench::population(&game.hunt.herd),
        planned: planned(p.huntables_max()),
        skins: p.huntables.len(),
        secrets: planned(p.secrets()),
        secrets_dropped: planned(
            p.secrets_asked
                .saturating_sub(p.rule_secrets.iter().map(|s| s.1).sum()),
        ),
        ambient: planned(p.ambients_max),
        ambient_dropped: planned(ambient_max.saturating_sub(p.ambients_max)),
        wave: None,
    }
}

/// The nearest animal the player would shoot at, within [`AIM_RANGE`]: its
/// distance and where to aim.
fn target(game: &Game) -> Option<(f32, [f32; 3])> {
    let herd = &game.hunt.herd;
    let survival = game.hunt.survival.is_some();
    let p = &game.hunt.player;
    herd.chars
        .iter()
        .filter(|c| c.health > 0 && (!survival || c.wave > 0))
        .filter(|c| herd.species.get(c.ctype).is_some_and(|s| s.info.ai >= 10))
        .map(|c| {
            let d = (c.pos[0] - p.x).hypot(c.pos[2] - p.z);
            (d, [c.pos[0], c.pos[1] + AIM_UP, c.pos[2]])
        })
        .filter(|t| t.0 < AIM_RANGE)
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// The scripted player's controls for `frame`, its aim taken.
fn drive(game: &mut Game, frame: u32) -> Pad {
    let act = modes::act(frame);
    let at = target(game);
    if let Some((_, to)) = at {
        let (alpha, beta) = modes::aim(game.hunt.camera().0, to);
        (game.hunt.player.alpha, game.hunt.player.beta) = (alpha, beta);
    }
    if act.resupply {
        game.hunt.weapons.resupply();
    }
    let near = at.is_some_and(|t| t.0 < STOP_RANGE);
    Pad {
        stick: (0.0, if act.walk && !near { 1.0 } else { 0.0 }),
        turn_right: act.turn && at.is_none(),
        fire: act.fire,
        binoculars: act.binoculars,
        call: act.call,
        next_weapon: act.next_weapon,
        select_weapon: act
            .draw
            .then(|| game.setup.carried().first().copied())
            .flatten(),
        ..Pad::default()
    }
}

/// One run; `None` if stopped.
pub fn measure(
    vfs: &Vfs,
    info: &PackInfo,
    run: Run,
    title: &str,
    gpu: &mut crate::gpu::Gpu,
    io: &mut Io,
) -> Result<Option<Measured>> {
    loading_screen(vfs, gpu, title);
    let (setup, picks) = setup(vfs, info, run)?;
    let room = c2_core::profile::new_player("Benchmark", 0, 0);
    let mut game = Game::load(vfs, info.clone(), setup, room, plan::SEED, &mut |_| {})?;
    // Only here: nothing in play sets it.
    game.hunt.invincible = run.mode().invincible();
    let start = (game.hunt.player.x, game.hunt.player.z);
    let crowd = match run {
        Run::Observer(s) => s.crowd,
        Run::Hunt(n) => {
            anyhow::ensure!(
                n.is_none() || game.plan.planned,
                "a pack without the memory plan's figures has no ladder"
            );
            n
        }
        Run::Survival { full } => {
            if full {
                fill_waves(&mut game)?;
            }
            None
        }
    };
    if let Some(n) = crowd {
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
    let mut figures = figures(&game, run);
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
    let mut message: Option<(String, u32)> = None;
    let mut kill: Option<(String, i32, u32)> = None;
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
        match run {
            Run::Observer(scene) => {
                let (x, z, alpha) = plan::camera_at(scene.motion, start, frame);
                let y = game.area.land_height(x, z);
                let p = &mut game.hunt.player;
                (p.x, p.y, p.z, p.alpha, p.beta) = (x, y, z, alpha, 0.0);
                game.idle(plan::FRAME_SECS);
            }
            Run::Hunt(_) | Run::Survival { .. } => {
                let pad = drive(&mut game, frame);
                game.update(&pad, plan::FRAME_SECS);
            }
        }
        if let Some(s) = sound.as_mut() {
            s.update(&game.events, &game.hunt, plan::FRAME_SECS);
        }
        for e in game.events.drain(..) {
            match e {
                GameEvent::Message(m) => message = Some((m, frame + 90)),
                GameEvent::Scored { ctype, score, .. } => {
                    let sp = game.hunt.herd.species.get(ctype);
                    let name = sp.map_or_else(String::new, |s| s.info.name.clone());
                    kill = Some((name, score, frame + 120));
                }
                _ => {}
            }
        }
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
        let shown = kill
            .as_ref()
            .filter(|k| k.2 > frame)
            .map(|k| (k.0.as_str(), k.1));
        let scope = world.aim_point.map(|p| (p, fovy));
        hud.draw_top(gpu, &game, &game.hunt, "", shown, scope);
        let msg = message.as_ref().filter(|m| m.1 > frame);
        let msg = msg.map_or(title, |m| m.0.as_str());
        hud.draw_bottom(gpu, &game, Some(msg));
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
    figures.wave = game.hunt.survival.as_ref().map(|s| s.wave);
    Ok(Some(Measured {
        samples,
        animals: chars.len(),
        state,
        figures,
        picks,
    }))
}

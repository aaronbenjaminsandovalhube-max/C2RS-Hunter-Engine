//! Script mods (the `lua` feature): Lua mods of the shared script API 1
//! (`c2-script`), given with `--script-mod DIR` on the PC and found in the
//! `scripts` folder beside `addons` on Android. Without one, none of this
//! runs.
//!
//! One runtime lives for the whole run, through the menus and the hunts.
//! Game time advances 10 ms per tick: the menus count ticks of their own,
//! a hunt its simulation's ticks (not while paused). Gameplay events fire
//! right after the tick they happened in.

mod hunt_host;
mod synthetic;
pub mod test_run;

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use c2_core::area::Area;
use c2_core::game::{GameEvent, Hunt};
use c2_script::{Config, GameInfo, Host, Line, Runtime, ScriptMod, SpeciesInfo, Stage};

use hunt_host::{Census, HuntHost};

/// Game time a tick adds, ms.
const TICK_MS: f32 = c2_script::runtime::TICK_MS as f32;

/// `math.random`'s seed when the scripts start (each hunt reseeds it from
/// the hunt's own seed).
const START_SEED: i64 = 0;

thread_local! {
    static SCRIPTS: RefCell<Option<Scripts>> = const { RefCell::new(None) };
}

/// Where printed lines go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Output {
    /// The game's log.
    Log,
    /// Standard output, and kept (`script-test`).
    Print,
}

/// The scripts of this run, and what they know of the game.
pub(crate) struct Scripts {
    rt: Runtime,
    game: GameInfo,
    /// The base game's content namespace (`c2`, `iapc` ...).
    ns: String,
    /// The game's species, for the menus.
    species: Vec<SpeciesInfo>,
    acc_ms: f32,
    /// The last creature number given (never reused in a run).
    next_id: u32,
    census: Census,
    /// A hunt is on (from `new_hunt` to `hunt_end`; not the trophy room).
    in_hunt: bool,
    /// `hunt_start` has fired for it.
    started: bool,
    output: Output,
    pub(crate) lines: Vec<Line>,
}

/// The base game's id (MOD-FORMAT section 5) and content namespace.
fn game_id(game_dir: &Path) -> (&'static str, &'static str) {
    if crate::mods_cli::is_ice_age(game_dir) {
        ("iceage-pc", "iapc")
    } else if crate::area_view::find_file(game_dir, "HUNTDAT/MOBILE").is_some() {
        ("dinohunter-apk", "dh")
    } else {
        ("c2", "c2")
    }
}

impl Scripts {
    /// Scripts for the mods in `dirs`, over the game in `game_dir`; mod data
    /// goes to `data_dir`. Their main files run at once, from the menus.
    pub(crate) fn new(
        dirs: &[PathBuf],
        game_dir: &Path,
        data_dir: &Path,
        output: Output,
    ) -> anyhow::Result<Self> {
        let mut mods = Vec::new();
        for d in dirs {
            let m = ScriptMod::read(d)?;
            tracing::info!("script mod {} ({}) from {}", m.id, m.name, d.display());
            mods.push(m);
        }
        let (id, ns) = game_id(game_dir);
        for m in &mods {
            if !m.games.is_empty() && !m.games.iter().any(|g| g == id || g == "any") {
                tracing::info!(
                    "script mod {}: made for {}, running in {id} (C2RS loads it all the same)",
                    m.id,
                    m.games.join(", ")
                );
            }
        }
        let game = GameInfo {
            id: id.into(),
            version: env!("CARGO_PKG_VERSION").into(),
            platform: match std::env::consts::OS {
                "linux" | "windows" | "macos" | "android" => std::env::consts::OS.into(),
                other => other.into(),
            },
            language: "en".into(),
        };
        let species = menu_species(game_dir, ns);
        let rt = Runtime::new(mods, Config::new(data_dir.to_path_buf(), START_SEED))
            .map_err(|e| anyhow::anyhow!("starting Lua: {e}"))?;
        let mut s = Self {
            rt,
            game,
            ns: ns.into(),
            species,
            acc_ms: 0.0,
            next_id: 0,
            census: Census::default(),
            in_hunt: false,
            started: false,
            output,
            lines: Vec::new(),
        };
        let mut host = MenuHost::new(&s.game, &s.species, Stage::MenuMain, 0.0);
        s.rt.start(&mut host);
        s.flush();
        Ok(s)
    }

    /// Each mod's id and, if it stopped, why.
    pub(crate) fn status(&self) -> Vec<(String, Option<String>)> {
        self.rt.status()
    }

    /// A frame in the menus: their ticks of game time, then `frame`.
    pub(crate) fn menu_frame(&mut self, stage: Stage, dt: f32) {
        let mut host = MenuHost::new(&self.game, &self.species, stage, f64::from(dt));
        self.acc_ms = (self.acc_ms + dt * 1000.0).min(250.0);
        while self.acc_ms >= TICK_MS {
            self.acc_ms -= TICK_MS;
            self.rt.tick(&mut host);
        }
        self.rt.frame(&mut host, f64::from(dt));
        if self.rt.reload_requested() {
            if let Err(e) = self.rt.reload(&mut host) {
                tracing::warn!("scripts: reloading: {e}");
            }
        }
        self.flush();
    }

    fn host<'a>(
        &'a mut self,
        hunt: &'a mut Hunt,
        area: &'a Area,
        message: &'a mut Option<(String, f32)>,
        dt: f64,
    ) -> (&'a mut Runtime, HuntHost<'a>) {
        (
            &mut self.rt,
            HuntHost {
                hunt,
                area,
                game: &self.game,
                ns: &self.ns,
                next_id: &mut self.next_id,
                census: &mut self.census,
                message,
                dt,
            },
        )
    }

    /// A new hunt was set up (with `seed`): `new_hunt`, then `spawn` for the
    /// game's own creatures. `hunt_start` follows on its first tick.
    pub(crate) fn hunt_new(
        &mut self,
        hunt: &mut Hunt,
        area: &Area,
        seed: u32,
        message: &mut Option<(String, f32)>,
    ) {
        self.census = Census::default();
        self.in_hunt = true;
        self.started = false;
        let (placed, _) = hunt_host::census(hunt, &mut self.census, &mut self.next_id, &[]);
        let (rt, mut host) = self.host(hunt, area, message, 0.0);
        rt.new_hunt(&mut host, i64::from(seed));
        rt.spawned(&mut host, &placed);
        self.flush();
    }

    /// After a tick of the hunt (`events`: that tick's): `hunt_start` on
    /// the first, `spawn`, `kill` and `shot` for what happened, then the
    /// timers due, unless the game is paused.
    pub(crate) fn hunt_tick(
        &mut self,
        hunt: &mut Hunt,
        area: &Area,
        events: &[GameEvent],
        message: &mut Option<(String, f32)>,
    ) {
        if !self.in_hunt {
            // The trophy room: game time runs, as in the menus.
            let mut host = MenuHost::new(&self.game, &self.species, Stage::Other, 0.0);
            self.rt.tick(&mut host);
            self.flush();
            return;
        }
        let first = !self.started;
        self.started = true;
        let (new, died) = hunt_host::census(hunt, &mut self.census, &mut self.next_id, events);
        let shot = hunt_host::shots(hunt, &mut self.census);
        let paused = hunt.paused && hunt.health > 0;
        let (rt, mut host) = self.host(hunt, area, message, f64::from(TICK_MS) / 1000.0);
        if first {
            rt.hunt_start(&mut host);
        }
        rt.spawned(&mut host, &new);
        rt.killed(&mut host, &died);
        if let Some(weapon) = shot {
            rt.shot(&mut host, weapon);
        }
        if !paused {
            rt.tick(&mut host);
        }
        if rt.reload_requested() {
            if let Err(e) = rt.reload(&mut host) {
                tracing::warn!("scripts: reloading: {e}");
            }
        }
        self.flush();
    }

    /// A frame of the hunt (`frame`).
    pub(crate) fn hunt_frame(
        &mut self,
        hunt: &mut Hunt,
        area: &Area,
        dt: f32,
        message: &mut Option<(String, f32)>,
    ) {
        if !self.rt.listens("frame") {
            return;
        }
        if !self.in_hunt {
            let mut host = MenuHost::new(&self.game, &self.species, Stage::Other, f64::from(dt));
            self.rt.frame(&mut host, f64::from(dt));
            self.flush();
            return;
        }
        let (rt, mut host) = self.host(hunt, area, message, f64::from(dt));
        rt.frame(&mut host, f64::from(dt));
        self.flush();
    }

    /// The hunt is over (`hunt_end`).
    pub(crate) fn hunt_end(
        &mut self,
        hunt: &mut Hunt,
        area: &Area,
        message: &mut Option<(String, f32)>,
    ) {
        if !std::mem::take(&mut self.in_hunt) {
            return;
        }
        let (rt, mut host) = self.host(hunt, area, message, 0.0);
        rt.hunt_end(&mut host);
        self.flush();
    }

    /// The game quits (`unload`).
    pub(crate) fn quit(&mut self) {
        let mut host = MenuHost::new(&self.game, &self.species, Stage::Other, 0.0);
        self.rt.unload(&mut host);
        self.flush();
    }

    fn flush(&mut self) {
        for l in self.rt.take_lines() {
            match self.output {
                Output::Print => println!("[{}] {}", l.mod_id, l.text),
                Output::Log if l.error => tracing::warn!("[{}] {}", l.mod_id, l.text),
                Output::Log => tracing::info!("[{}] {}", l.mod_id, l.text),
            }
            if self.output == Output::Print {
                self.lines.push(l);
            }
        }
    }
}

/// The game's species from its `_RES.TXT`, for the menus (a hunt lists
/// the ones it loaded).
fn menu_species(game_dir: &Path, ns: &str) -> Vec<SpeciesInfo> {
    let Some(path) = crate::area_view::find_file(game_dir, "HUNTDAT/_RES.TXT") else {
        return Vec::new();
    };
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let Ok(txt) = c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(&bytes)) else {
        return Vec::new();
    };
    txt.to_data()
        .characters
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let info = c2_core::dino::DinoInfo::from_def(d);
            let a = info.ai;
            SpeciesInfo {
                id: hunt_host::species_id(ns, &info.name),
                kind: i as i64,
                predator: matches!(
                    a,
                    c2_core::dino::ai::ALLO
                        | c2_core::dino::ai::VELO
                        | c2_core::dino::ai::SPINO
                        | c2_core::dino::ai::CERAT
                        | c2_core::dino::ai::TREX
                ),
                huntable: a >= 10,
                dangerous: info.danger_call,
                flyer: c2_core::dino::mee::is_flyer(a),
                loaded: false,
                health: f64::from(info.health0),
                name: info.name,
                ..Default::default()
            }
        })
        .collect()
}

/// The menus as the scripts' host.
struct MenuHost<'a> {
    game: &'a GameInfo,
    species: &'a [SpeciesInfo],
    stage: Stage,
    dt: f64,
}

impl<'a> MenuHost<'a> {
    fn new(game: &'a GameInfo, species: &'a [SpeciesInfo], stage: Stage, dt: f64) -> Self {
        Self {
            game,
            species,
            stage,
            dt,
        }
    }
}

impl Host for MenuHost<'_> {
    fn game(&self) -> GameInfo {
        self.game.clone()
    }

    fn stage(&self) -> Stage {
        self.stage
    }

    fn dt(&self) -> f64 {
        self.dt
    }

    fn message(&mut self, text: &str, _seconds: f64) {
        tracing::info!("script message: {text}");
    }

    fn species(&self) -> Vec<SpeciesInfo> {
        self.species.to_vec()
    }
}

/// A script mod's folder as it is, or each script mod in a folder of them
/// (Android's `scripts`).
fn expand(dir: &Path) -> Vec<PathBuf> {
    if dir.join("mod.json").is_file() || dir.join("main.lua").is_file() {
        vec![dir.to_path_buf()]
    } else {
        c2_script::manifest::find(dir)
    }
}

/// Turns script mods on for this run (`--script-mod`, Android's
/// `scripts` folder). Mods that cannot be read are reported and left out.
pub fn enable(dirs: &[PathBuf], game_dir: &Path) {
    let readable: Vec<PathBuf> = dirs
        .iter()
        .flat_map(|d| expand(d))
        .filter(|d| match ScriptMod::read(d) {
            Ok(_) => true,
            Err(e) => {
                tracing::warn!("script mod left out: {e}");
                false
            }
        })
        .collect();
    if readable.is_empty() {
        return;
    }
    match Scripts::new(&readable, game_dir, &crate::save::data_dir(), Output::Log) {
        Ok(s) => SCRIPTS.with_borrow_mut(|slot| *slot = Some(s)),
        Err(e) => tracing::warn!("script mods are off: {e:#}"),
    }
}

/// Runs `f` on this run's scripts, if there are any.
fn with(f: impl FnOnce(&mut Scripts)) {
    SCRIPTS.with_borrow_mut(|slot| {
        if let Some(s) = slot.as_mut() {
            f(s);
        }
    });
}

pub(crate) fn menu_frame(stage: Stage, dt: f32) {
    with(|s| s.menu_frame(stage, dt));
}

pub(crate) fn hunt_new(
    hunt: &mut Hunt,
    area: &Area,
    seed: u32,
    message: &mut Option<(String, f32)>,
) {
    with(|s| s.hunt_new(hunt, area, seed, message));
}

pub(crate) fn hunt_tick(
    hunt: &mut Hunt,
    area: &Area,
    events: &[GameEvent],
    message: &mut Option<(String, f32)>,
) {
    with(|s| s.hunt_tick(hunt, area, events, message));
}

pub(crate) fn hunt_frame(
    hunt: &mut Hunt,
    area: &Area,
    dt: f32,
    message: &mut Option<(String, f32)>,
) {
    with(|s| s.hunt_frame(hunt, area, dt, message));
}

pub(crate) fn hunt_end(hunt: &mut Hunt, area: &Area, message: &mut Option<(String, f32)>) {
    with(|s| s.hunt_end(hunt, area, message));
}

/// The app is closing: `unload`, so mods can save.
pub fn quit() {
    with(Scripts::quit);
}

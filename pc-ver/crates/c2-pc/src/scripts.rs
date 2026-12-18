//! Script mods (the `lua` feature): Lua mods of the shared script API 1
//! (`c2-script`), given with `--script-mod DIR` on the PC and found in the
//! `scripts` folder beside `addons` on Android. Without one, none of this
//! runs.
//!
//! One runtime lives for the whole run, through the menus and the hunts.
//! Game time advances 10 ms per tick: the menus count ticks of their own,
//! a hunt its simulation's ticks (not while paused). The events a script
//! may change or cancel (`hit`, `player_death` ...) run inside the hunt's
//! tick through its hooks ([`c2_core::game::Hooks`]); the others fire right
//! after the tick they happened in.

mod hunt_host;
mod look_host;
pub mod test_run;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use c2_core::area::Area;
use c2_core::game::{GameEvent, Hook, Hooks, Hunt, HuntTuning};
use c2_formats::car::Car;
use c2_script::{
    Config, GameInfo, Host, Line, Rules, Runtime, ScriptMod, SpeciesChange, SpeciesInfo, Stage,
};

use hunt_host::{Census, Extra, HuntHost, Session};

/// Game time a tick adds, ms.
const TICK_MS: f32 = c2_script::runtime::TICK_MS as f32;

/// `math.random`'s seed when the scripts start (each hunt reseeds it from
/// the hunt's own seed).
const START_SEED: i64 = 0;

thread_local! {
    static SCRIPTS: RefCell<Option<Scripts>> = const { RefCell::new(None) };
}

/// Keys scripts see but cannot take from the game: Escape pauses, brings
/// the exit prompt (and from it the settings; C2RS has no settings key of
/// its own) and goes back in the menus, also as a phone's Back.
const RESERVED_KEYS: &[winit::keyboard::KeyCode] = &[winit::keyboard::KeyCode::Escape];

/// Where printed lines go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Output {
    /// The game's log.
    Log,
    /// Standard output, and kept (`script-test`).
    Print,
}

/// What the scripts and the hunt's hooks share.
struct State {
    rt: Runtime,
    game: GameInfo,
    /// The base game's content namespace (`c2`, `iapc` ...).
    ns: String,
    /// The last creature number given (never reused in a run).
    next_id: u32,
    census: Census,
    session: Session,
    /// A message a hook's script showed, for the hunt's screen.
    message: Option<(String, f32)>,
}

impl State {
    /// The running hunt as the scripts' host. `message`: the hunt screen's;
    /// `None` inside the hunt's tick (a hook), where removals wait for the
    /// tick's end and a message for the next look.
    fn host<'a>(
        &'a mut self,
        hunt: &'a mut Hunt,
        area: &'a Area,
        cars: &'a [Option<&'a Car>],
        message: Option<&'a mut Option<(String, f32)>>,
        dt: f64,
    ) -> (&'a mut Runtime, HuntHost<'a>) {
        let in_tick = message.is_none();
        (
            &mut self.rt,
            HuntHost {
                hunt,
                area,
                game: &self.game,
                ns: &self.ns,
                next_id: &mut self.next_id,
                census: &mut self.census,
                session: &mut self.session,
                message: message.unwrap_or(&mut self.message),
                dt,
                in_tick,
                cars,
            },
        )
    }
}

/// The hunt's hooks: its tick reaches the scripts through them.
struct TickHooks(Rc<RefCell<State>>);

impl Hooks for TickHooks {
    fn wants(&self, name: &str) -> bool {
        self.0
            .try_borrow()
            .is_ok_and(|st| hunt_host::wants(&st.rt, &st.census, &st.session, name))
    }

    fn run(&mut self, hunt: &mut Hunt, area: &Area, hook: &mut Hook) -> bool {
        // Busy: the scripts themselves made the game do this.
        let Ok(mut st) = self.0.try_borrow_mut() else {
            return false;
        };
        let (rt, mut host) = st.host(hunt, area, &[], None, f64::from(TICK_MS) / 1000.0);
        hunt_host::run_hook(rt, &mut host, hook)
    }
}

/// A hunt's frame as the scripts' host sees it: the hunt, its map, the
/// creatures' models and the hunt screen's message.
type HuntParts<'a, 'c> = (
    &'a mut Hunt,
    &'a Area,
    &'a [Option<&'c Car>],
    &'a mut Option<(String, f32)>,
);

/// The scripts of this run, and what they know of the game.
pub(crate) struct Scripts {
    st: Rc<RefCell<State>>,
    /// The game's species, for the menus.
    species: Vec<SpeciesInfo>,
    acc_ms: f32,
    /// A hunt is on (from `new_hunt` to `hunt_end`; not the trophy room).
    in_hunt: bool,
    /// `hunt_start` has fired for it.
    started: bool,
    /// The menu screen of the last menu frame.
    menu_stage: Stage,
    output: Output,
    pub(crate) lines: Vec<Line>,
}

/// The base game's id (MOD-FORMAT section 5) and content namespace.
/// Reads `game_id` from `from-apk.txt` when present; otherwise falls back to
/// `HUNTDAT/MOBILE` and `is_ice_age` for legacy builds and PC installs.
fn game_id(game_dir: &Path) -> (&'static str, &'static str) {
    if let Some(p) = crate::area_view::find_file(game_dir, c2_mods::mobile_base::SOURCE_APK) {
        if let Ok(text) = std::fs::read_to_string(&p) {
            match c2_mods::mobile_base::parse_source_game_id(&text) {
                Some("iceage-apk") => return ("iceage-apk", "ia"),
                Some("dinohunter-apk") => return ("dinohunter-apk", "dh"),
                _ => {}
            }
        }
    }
    let mobile = crate::area_view::find_file(game_dir, "HUNTDAT/MOBILE").is_some();
    match (crate::mods_cli::is_ice_age(game_dir), mobile) {
        (true, true) => ("iceage-apk", "ia"),
        (true, false) => ("iceage-pc", "iapc"),
        (false, true) => ("dinohunter-apk", "dh"),
        (false, false) => ("c2", "c2"),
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
        look_host::index_sounds(game_dir, dirs);
        let rt = Runtime::new(mods, Config::new(data_dir.to_path_buf(), START_SEED))
            .map_err(|e| anyhow::anyhow!("starting Lua: {e}"))?;
        let s = Self {
            st: Rc::new(RefCell::new(State {
                rt,
                game,
                ns: ns.into(),
                next_id: 0,
                census: Census::default(),
                session: Session::default(),
                message: None,
            })),
            species,
            acc_ms: 0.0,
            in_hunt: false,
            started: false,
            menu_stage: Stage::MenuMain,
            output,
            lines: Vec::new(),
        };
        let mut s = s;
        s.menu(Stage::MenuMain, 0.0, None, |rt, host| rt.start(host));
        Ok(s)
    }

    /// Each mod's id and, if it stopped, why.
    pub(crate) fn status(&self) -> Vec<(String, Option<String>)> {
        self.st.borrow().rt.status()
    }

    /// Runs `f` with the menus as the scripts' host (`credits`: the
    /// signed-in player's, which scripts may change); whether they did.
    fn menu(
        &mut self,
        stage: Stage,
        dt: f64,
        credits: Option<&mut i32>,
        f: impl FnOnce(&mut Runtime, &mut MenuHost<'_>),
    ) -> bool {
        let changed = {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            let mut host = MenuHost {
                game: &st.game,
                species: &self.species,
                session: &mut st.session,
                stage,
                dt,
                credits,
                changed: false,
            };
            f(&mut st.rt, &mut host);
            if st.rt.reload_requested() {
                // Unloading undoes what the scripts changed.
                *host.session = Session::default();
                look_host::unload();
                if let Err(e) = st.rt.reload(&mut host) {
                    tracing::warn!("scripts: reloading: {e}");
                }
            }
            host.changed
        };
        self.flush();
        changed
    }

    /// A frame in the menus: their ticks of game time, then `frame`.
    /// `credits`: the signed-in player's; whether scripts changed them.
    pub(crate) fn menu_frame(&mut self, stage: Stage, dt: f32, credits: Option<&mut i32>) -> bool {
        self.menu_stage = stage;
        self.acc_ms = (self.acc_ms + dt * 1000.0).min(250.0);
        let mut ticks = 0;
        while self.acc_ms >= TICK_MS {
            self.acc_ms -= TICK_MS;
            ticks += 1;
        }
        self.menu(stage, f64::from(dt), credits, |rt, host| {
            for _ in 0..ticks {
                rt.tick(host);
            }
            rt.frame(host, f64::from(dt));
        })
    }

    /// Runs `f` on the running hunt as the scripts' host.
    fn in_hunt(
        &mut self,
        hunt: &mut Hunt,
        area: &Area,
        cars: &[Option<&Car>],
        message: &mut Option<(String, f32)>,
        dt: f64,
        f: impl FnOnce(&mut Runtime, &mut HuntHost<'_>),
    ) {
        {
            let mut st = self.st.borrow_mut();
            if let Some(m) = st.message.take() {
                *message = Some(m);
            }
            let (rt, mut host) = st.host(hunt, area, cars, Some(message), dt);
            f(rt, &mut host);
            if rt.reload_requested() {
                // Unloading undoes what the scripts changed, in this hunt too.
                *host.session = Session::default();
                hunt_host::undo(host.hunt, host.census);
                look_host::unload();
                if let Err(e) = rt.reload(&mut host) {
                    tracing::warn!("scripts: reloading: {e}");
                }
            }
        }
        self.flush();
    }

    /// A new hunt was set up (with `seed`): the session's changes apply to
    /// it, its tick gets the scripts' hooks, `new_hunt` fires, then `spawn`
    /// for the game's own creatures. `hunt_start` follows on its first tick.
    pub(crate) fn hunt_new(
        &mut self,
        hunt: &mut Hunt,
        area: &Area,
        seed: u32,
        message: &mut Option<(String, f32)>,
    ) {
        self.in_hunt = true;
        self.started = false;
        let placed = {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            st.census = Census::new(hunt);
            st.session.apply(hunt, &mut st.census, &st.ns);
            hunt_host::census(hunt, &mut st.census, &mut st.next_id, &[]).0
        };
        hunt.hooks = Some(Box::new(TickHooks(Rc::clone(&self.st))));
        self.in_hunt(hunt, area, &[], message, 0.0, |rt, host| {
            rt.new_hunt(host, i64::from(seed));
            rt.spawned(host, &placed);
        });
    }

    /// After a tick of the hunt (`events`: that tick's): creatures removed
    /// during it go, then `hunt_start` on the first, `spawn` and `kill` for
    /// what happened, then the timers due, unless the game is paused.
    pub(crate) fn hunt_tick(
        &mut self,
        hunt: &mut Hunt,
        area: &Area,
        cars: &[Option<&Car>],
        events: &[GameEvent],
        message: &mut Option<(String, f32)>,
    ) {
        if !self.in_hunt {
            // The trophy room: game time runs, as in the menus.
            self.menu(Stage::Other, 0.0, None, |rt, host| rt.tick(host));
            return;
        }
        let first = !self.started;
        self.started = true;
        let (new, died) = {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            hunt_host::removals(hunt, &mut st.census);
            hunt_host::census(hunt, &mut st.census, &mut st.next_id, events)
        };
        let paused = hunt.paused && hunt.health > 0;
        self.in_hunt(
            hunt,
            area,
            cars,
            message,
            f64::from(TICK_MS) / 1000.0,
            |rt, host| {
                if first {
                    rt.hunt_start(host);
                }
                rt.spawned(host, &new);
                rt.killed(host, &died);
                if !paused {
                    rt.tick(host);
                }
            },
        );
    }

    /// A frame of the hunt (`frame`).
    pub(crate) fn hunt_frame(
        &mut self,
        hunt: &mut Hunt,
        area: &Area,
        cars: &[Option<&Car>],
        dt: f32,
        message: &mut Option<(String, f32)>,
    ) {
        if !self.st.borrow().rt.listens("frame") {
            return;
        }
        let dt = f64::from(dt);
        if !self.in_hunt {
            self.menu(Stage::Other, dt, None, |rt, host| rt.frame(host, dt));
            return;
        }
        self.in_hunt(hunt, area, cars, message, dt, |rt, host| rt.frame(host, dt));
    }

    /// Key events for the scripts (`key`); the keys they took.
    fn keys(
        &mut self,
        events: &[(winit::keyboard::KeyCode, String, i64, bool)],
        hunt: Option<HuntParts<'_, '_>>,
    ) -> Vec<winit::keyboard::KeyCode> {
        if !self.st.borrow().rt.listens("key") {
            return Vec::new();
        }
        let mut taken = Vec::new();
        let mut run = |rt: &mut Runtime, host: &mut dyn Host| {
            for (k, name, code, down) in events {
                if rt.key(host, name, *code, *down) && *down && !RESERVED_KEYS.contains(k) {
                    taken.push(*k);
                }
            }
        };
        match hunt {
            Some((hunt, area, cars, message)) if self.in_hunt => {
                self.in_hunt(hunt, area, cars, message, 0.0, |rt, host| run(rt, host));
            }
            _ => {
                let stage = self.menu_stage;
                self.menu(stage, 0.0, None, |rt, host| run(rt, host));
            }
        }
        taken
    }

    /// The hunt is over (`hunt_end`); its tick has no hooks any more.
    pub(crate) fn hunt_end(
        &mut self,
        hunt: &mut Hunt,
        area: &Area,
        message: &mut Option<(String, f32)>,
    ) {
        hunt.hooks = None;
        if !std::mem::take(&mut self.in_hunt) {
            return;
        }
        self.in_hunt(hunt, area, &[], message, 0.0, |rt, host| rt.hunt_end(host));
    }

    /// The game quits (`unload`).
    pub(crate) fn quit(&mut self) {
        self.menu(Stage::Other, 0.0, None, |rt, host| rt.unload(host));
        look_host::unload();
    }

    fn flush(&mut self) {
        let lines = self.st.borrow_mut().rt.take_lines();
        for l in lines {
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
            let predator = matches!(
                a,
                c2_core::dino::ai::ALLO
                    | c2_core::dino::ai::VELO
                    | c2_core::dino::ai::SPINO
                    | c2_core::dino::ai::CERAT
                    | c2_core::dino::ai::TREX
            );
            hunt_host::species_basics(ns, i, &info, predator)
        })
        .collect()
}

/// The menus as the scripts' host.
struct MenuHost<'a> {
    game: &'a GameInfo,
    species: &'a [SpeciesInfo],
    session: &'a mut Session,
    stage: Stage,
    dt: f64,
    /// The signed-in player's credits, and whether scripts changed them.
    credits: Option<&'a mut i32>,
    changed: bool,
}

impl MenuHost<'_> {
    /// The session's rules (the game's until a script changes them).
    fn hunt_rules(&self) -> HuntTuning {
        self.session.rules.unwrap_or_default()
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
        self.species
            .iter()
            .map(|s| {
                let mut s = s.clone();
                for e in self.session.species.get(&s.id).into_iter().flatten() {
                    hunt_host::edit_info(&mut s, e);
                }
                s
            })
            .collect()
    }

    fn credits(&self) -> i64 {
        self.credits.as_deref().map_or(0, |c| i64::from(*c))
    }

    fn add_credits(&mut self, n: i64) -> Option<i64> {
        let c = self.credits.as_deref_mut()?;
        let after = i64::from(*c)
            .saturating_add(n)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        *c = after as i32;
        self.changed = true;
        Some(after)
    }

    fn rules(&self) -> Rules {
        let k = self.session.score_factor.unwrap_or(1.0);
        hunt_host::api_rules(&self.hunt_rules(), k, &self.session.extra)
    }

    fn game_rules(&self) -> Rules {
        hunt_host::api_rules(&HuntTuning::default(), 1.0, &Extra::default())
    }

    fn set_rules(&mut self, rules: Rules) {
        let old = self.rules();
        let mut r = self.hunt_rules();
        hunt_host::core_rules(&mut r, &old, &rules);
        self.session.rules = Some(r);
        if rules.score_multiplier != old.score_multiplier {
            self.session.score_factor = Some(rules.score_multiplier as f32);
        }
        self.session.extra = Extra {
            resupply_threshold: rules.resupply_threshold,
            resupply_in_water: rules.resupply_in_water,
        };
    }

    fn set_max_health(&mut self, health: f64) -> bool {
        let mut r = self.hunt_rules();
        r.max_health = (health * 1000.0).round().clamp(1.0, f64::from(i32::MAX)) as i32;
        self.session.rules = Some(r);
        true
    }

    fn set_species(&mut self, i: usize, change: SpeciesChange) -> bool {
        let Some(id) = self.species.get(i).map(|s| s.id.clone()) else {
            return false;
        };
        self.session.edit(&id, change);
        true
    }

    fn reset_species(&mut self, i: usize) {
        if let Some(s) = self.species.get(i) {
            self.session.species.remove(&s.id);
        }
    }

    fn fights(&mut self, on: Option<bool>) -> bool {
        if on.is_some() {
            self.session.fights = on;
        }
        self.session.fights == Some(true)
    }

    fn god(&mut self, on: Option<bool>) -> bool {
        if let Some(on) = on {
            self.session.god = on;
        }
        self.session.god
    }

    fn hud_parts(&self) -> Vec<c2_script::HudPart> {
        look_host::hud_parts()
    }

    fn set_hud(&mut self, name: &str, look: c2_script::HudLook) {
        look_host::set_hud(name, look);
    }

    fn play_sound(&mut self, sound: &c2_script::SoundPlay) -> bool {
        look_host::play_sound(sound)
    }

    fn set_ambience(&mut self, factor: f64) {
        look_host::set_ambience(factor);
    }

    fn key_down(&self, key: &str) -> bool {
        look_host::key_down(key)
    }

    fn mouse(&self) -> (f64, f64, bool, bool, bool) {
        look_host::mouse()
    }

    fn binding(&self, action: &str) -> (Option<String>, Option<String>) {
        look_host::binding(&look_host::default_keys(), action)
    }

    fn time_scale(&mut self, factor: Option<f64>) -> f64 {
        look_host::time_scale(factor)
    }

    fn next_time(&mut self, t: Option<Option<&'static str>>) -> Option<&'static str> {
        if let Some(t) = t {
            self.session.next_time = t;
        }
        self.session.next_time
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

/// Whether script mods run (multiplayer sessions refuse them).
#[cfg(feature = "multiplayer")]
pub(crate) fn active() -> bool {
    SCRIPTS.with_borrow(Option::is_some)
}

/// Runs `f` on this run's scripts, if there are any.
fn with<R: Default>(f: impl FnOnce(&mut Scripts) -> R) -> R {
    SCRIPTS.with_borrow_mut(|slot| slot.as_mut().map(f).unwrap_or_default())
}

/// A frame in the menus; whether scripts changed the signed-in player's
/// `credits` (to be saved).
pub(crate) fn menu_frame(stage: Stage, dt: f32, credits: Option<&mut i32>) -> bool {
    with(|s| s.menu_frame(stage, dt, credits))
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
    cars: &[Option<&Car>],
    events: &[GameEvent],
    message: &mut Option<(String, f32)>,
) {
    with(|s| s.hunt_tick(hunt, area, cars, events, message));
}

pub(crate) fn hunt_frame(
    hunt: &mut Hunt,
    area: &Area,
    cars: &[Option<&Car>],
    dt: f32,
    message: &mut Option<(String, f32)>,
) {
    with(|s| s.hunt_frame(hunt, area, cars, dt, message));
}

/// The time of day scripts chose for the next hunt (`world.nextTime`).
pub(crate) fn next_time() -> Option<c2_core::area::TimeOfDay> {
    use c2_core::area::TimeOfDay;
    let t = with(|s| s.st.borrow().session.next_time);
    t.map(|t| match t {
        "dawn" => TimeOfDay::Dusk,
        "night" => TimeOfDay::Night,
        _ => TimeOfDay::Day,
    })
}

pub(crate) fn hunt_end(hunt: &mut Hunt, area: &Area, message: &mut Option<(String, f32)>) {
    with(|s| s.hunt_end(hunt, area, message));
}

/// The frame's keys go to the scripts first (the `key` event): a key a
/// script takes, the game does not see. Also what the player holds, for
/// `keys.down` and `keys.mouse`. `hunt`: a hunt's frame.
pub(crate) fn input(input: &mut crate::input::Input, hunt: Option<HuntParts<'_, '_>>) {
    let held = crate::look::Held {
        keys: input
            .held_keys()
            .filter_map(look_host::key_name)
            .map(|(n, _)| n)
            .collect(),
        mouse: input.cursor.unwrap_or((0.0, 0.0)),
        left: input.mouse_down,
        right: input.right_down,
        middle: false,
    };
    crate::look::with(|l| l.held = held);
    let events: Vec<_> = input
        .key_events
        .iter()
        .filter_map(|&(k, down)| look_host::key_name(k).map(|(n, code)| (k, n, code, down)))
        .collect();
    if events.is_empty() {
        return;
    }
    let taken = with(|s| s.keys(&events, hunt));
    for k in taken {
        input.forget(k);
    }
}

/// The app is closing: `unload`, so mods can save.
pub fn quit() {
    with(Scripts::quit);
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_base_game_has_its_shared_id() {
        let scratch = crate::test_support::Scratch::new("game-ids");
        let game = |name: &str, animal: &str, mobile: bool| {
            let dir = scratch.path().join(name);
            let huntdat = dir.join("HUNTDAT");
            std::fs::create_dir_all(&huntdat).unwrap();
            let res =
                format!("characters {{\n{{\n name = 'A'\n file = '{animal}'\n ai = 17\n}}\n}}\n");
            std::fs::write(huntdat.join("_RES.TXT"), res).unwrap();
            if mobile {
                std::fs::create_dir_all(huntdat.join("MOBILE")).unwrap();
            }
            super::game_id(&dir)
        };
        assert_eq!(game("c2", "par2.car", false), ("c2", "c2"));
        assert_eq!(game("ia", "mamm.car", false), ("iceage-pc", "iapc"));
        assert_eq!(game("dh", "par2.car", true), ("dinohunter-apk", "dh"));
        assert_eq!(game("iam", "mamm.car", true), ("iceage-apk", "ia"));

        // `from-apk.txt` with `game_id` takes precedence even without `HUNTDAT/MOBILE`.
        let from_apk_dh = scratch.path().join("from_apk_dh");
        std::fs::create_dir_all(from_apk_dh.join("HUNTDAT")).unwrap();
        std::fs::write(
            from_apk_dh.join(c2_mods::mobile_base::SOURCE_APK),
            "sha256:00\ngame_id dinohunter-apk\n",
        )
        .unwrap();
        assert_eq!(super::game_id(&from_apk_dh), ("dinohunter-apk", "dh"));

        let from_apk_ia = scratch.path().join("from_apk_ia");
        std::fs::create_dir_all(from_apk_ia.join("HUNTDAT")).unwrap();
        std::fs::write(
            from_apk_ia.join(c2_mods::mobile_base::SOURCE_APK),
            "sha256:00\ngame_id iceage-apk\n",
        )
        .unwrap();
        assert_eq!(super::game_id(&from_apk_ia), ("iceage-apk", "ia"));

        // Legacy `from-apk.txt` without `game_id` falls back to `HUNTDAT/MOBILE`.
        let legacy_dh = scratch.path().join("legacy_dh");
        std::fs::create_dir_all(legacy_dh.join("HUNTDAT/MOBILE")).unwrap();
        std::fs::write(
            legacy_dh.join(c2_mods::mobile_base::SOURCE_APK),
            "sha256:00\n",
        )
        .unwrap();
        assert_eq!(super::game_id(&legacy_dh), ("dinohunter-apk", "dh"));
    }

    #[test]
    fn a_cancelled_escape_still_reaches_the_game() {
        use winit::keyboard::KeyCode;
        let scratch = crate::test_support::Scratch::new("escape-kept");
        let game = scratch.path().join("game");
        crate::synthetic::write(&game).unwrap();
        let m = scratch.path().join("keys");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&m).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let main = r#"
            on("key", function(e) print("key", e.key, e.down); e.cancelled = true end)
            keys.bind("Escape", function() print("bound") end)
        "#;
        std::fs::write(m.join("main.lua"), main).unwrap();
        let mut s = super::Scripts::new(&[m], &game, &data, super::Output::Print).unwrap();
        s.menu_frame(c2_script::Stage::MenuMain, 0.01, None);
        super::SCRIPTS.with_borrow_mut(|slot| *slot = Some(s));
        let mut input = crate::input::Input::default();
        input.key(KeyCode::Escape, true);
        input.key(KeyCode::KeyA, true);
        super::input(&mut input, None);
        assert!(input.pressed(KeyCode::Escape), "Escape stays the game's");
        assert!(!input.pressed(KeyCode::KeyA), "a script took A");
        let s = super::SCRIPTS.with_borrow_mut(Option::take).unwrap();
        let t: Vec<&str> = s.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(t, ["key Escape true", "bound", "key A true"]);
    }
}

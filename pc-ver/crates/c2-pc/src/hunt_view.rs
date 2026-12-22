//! `c2-pc hunt <AREA.MAP>`: hunting an area (M3, in progress).
//!
//! The simulation lives in `c2_core::game::Hunt`; this file maps input,
//! drives fixed ticks and draws the world, animals, weapon and HUD.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use c2_core::area::TimeOfDay;
use c2_core::dino::{Herd, PlaceOptions};
use c2_core::game::{
    GameEvent, Hunt, HuntInput, HuntOptions, SurvivalKind, SurvivalOptions, WeaponInfo, Weapons,
};
use c2_core::player::{Controls, Player};
use c2_core::rng::MsRand;
use c2_formats::car::Car;
use glam::Vec3;
use winit::keyboard::KeyCode;

use crate::area_view::{find_file, AreaView};
use crate::audio::Audio;
use crate::dinos::{load_res, load_ship, load_species, DinoAssets};
use crate::effects_view::EffectsView;
use crate::gpu::Gpu;
use crate::hud::{load_tga, Hud, Sprite};
use crate::hunt_kit::{Buttons, HuntKit};
use crate::input::Input;
use crate::keys;
use crate::menu::kit::{GOLD, LIGHT};
use crate::scene::Scene;
use crate::settings_touch::{FIRE_ATTACHED, FIRE_LEFT, FIRE_TAP};
use crate::sounds::{get, SoundBank};
use crate::touch_geom::Geom;
use crate::weapons::{load_weapons, WeaponAssets};
use c2_core::ship::ship_sound;
use c2_core::sound::SoundCmd;

pub(crate) mod bench_hooks;
mod breath;
mod debug;
mod dhc_cards;
mod draw;
mod extras;
mod flow;
mod gauges;
mod glare;
mod hardcore;
mod health_bar;
mod hide_key;
mod hud_look;
mod kill_cards;
mod lights;
pub(crate) use lights::bought as lights_bought;
#[cfg(test)]
mod hide_hud_tests;
#[cfg(test)]
mod kit_tests;
mod load;
mod map;
mod map_touch;
mod map_viewport;
mod new_hunt;
mod picker;
mod prompts;
mod regress;
mod rt_weather;
mod screens;
mod script_look;
#[cfg(feature = "multiplayer")]
mod session_admin;
#[cfg(feature = "multiplayer")]
mod session_hud;
#[cfg(feature = "multiplayer")]
mod session_spectate;
mod settings;
#[cfg(test)]
mod settings_tests;
mod stick;
mod survival_hud;
#[cfg(test)]
mod tick_tests;
mod touch;
mod touch_draw;
#[cfg(test)]
mod touch_hud_tests;
mod touch_layout;
#[cfg(test)]
mod touch_modes_tests;
mod trophy;
mod update;
pub(crate) mod variants;
#[cfg(test)]
mod view_tests;

use map_touch::{map_tap, MapTap};
use picker::{Pick, HOLD_TO_PICK};
use trophy::Ask;

/// A key's name as the bindings show it.
fn keys_name(k: KeyCode) -> String {
    keys::vk_of(k).map_or_else(|| format!("{k:?}"), keys::name)
}

/// Gamepad: a stick past this walks (as a key would).
const PAD_STEP: f32 = 0.33;
/// Gamepad: the right stick full over, in mouse pixels a second.
const PAD_LOOK: f32 = 900.0;

/// Simulation step. The original runs on variable `TimeDt`; a fixed step keeps
/// the simulation deterministic (needed for logic parity later).
const TICK_MS: u32 = 10;
/// The most animals in a survival wave on the PC.
const SURVIVAL_MAX: usize = 12;

/// What to hunt with. The original menu passes these to the game on its
/// command line (`prj=`, `din=`, `wep=`, `dtm=`, `-double`, `-observ`); the
/// accessories come from the player's save.
#[derive(Debug, Clone)]
pub struct HuntSetup {
    /// The game install (`HUNTDAT`'s parent).
    pub game_dir: PathBuf,
    /// `HUNTDAT/AREAS/AREAn.MAP`, or `TROPHY.MAP` for the trophy room.
    pub map: PathBuf,
    pub time: TimeOfDay,
    /// Fixed RNG seed (reproducible runs); `None` = from the clock.
    pub seed: Option<u32>,
    /// `TargetDino`: bit per AI.
    pub targets: c2_formats::bits::Bits,
    /// `WeaponPres`: bit per `_RES.TXT` weapon.
    pub weapons: c2_formats::bits::Bits,
    pub double_ammo: bool,
    pub night_vision: bool,
    pub flashlight: bool,
    /// The advanced binoculars (gear page, `equip` bit 64): outlines
    /// through the binoculars, kills score 40% less.
    pub advanced_binoculars: bool,
    /// Scuba gear (gear page, `equip` bit 128): faster under water, and
    /// the underwater fog farther away.
    pub scuba: bool,
    pub observer: bool,
    /// A survival instead of a hunt (README M13).
    pub survival: Option<SurvivalKind>,
    /// Survival's starting points: the instance's (the launcher's), else
    /// the menu's `survival_start`; 0 is automatic. Set as the hunt loads
    /// ([`crate::survival_setup::budget`]).
    pub survival_budget: u32,
    /// The instance's hardcore hunt ruleset (`hunt` lines of `_RULES.TXT`)
    /// applies. Off: a regular hunt, whatever the rules file holds.
    pub hardcore: bool,
    /// A mission hunt (`c2_core::game::MissionPlan`): the hunter starts at
    /// its entry, with the locked weapons, and the hunt plays it.
    pub mission: Option<c2_core::game::MissionPlan>,
    /// The player (`trophy0N.sav`).
    pub reg: i32,
    /// Return to the menu afterwards (otherwise close the window).
    pub from_menu: bool,
    /// Render distance and fog (PC-only settings).
    pub pc: crate::settings::PcSettings,
}

impl HuntSetup {
    /// The original enables trophy mode when the project name contains "trophy".
    pub fn trophy(&self) -> bool {
        self.map
            .file_stem()
            .is_some_and(|s| s.to_string_lossy().to_ascii_lowercase().contains("trophy"))
    }
}

pub struct HuntView {
    view: AreaView,
    hunt: Hunt,
    dinos: DinoAssets,
    weapons: WeaponAssets,
    weapon_infos: Vec<WeaponInfo>,
    weapon_anims: Vec<c2_core::game::WeaponAnims>,
    hud: Hud,
    /// The HUD's sprites, held for `draw_late` while RT MODE composites.
    late: Vec<Sprite>,
    /// RT MODE's weather zones (`rt_weather`).
    weather: rt_weather::Weather,
    exit_img: Option<usize>,
    map_img: Option<usize>,
    /// Where the area sits in the map picture (`MAPFRAME.TGA`'s 11, 23).
    map_at: (f32, f32),
    /// The phone game's hunt screen (an APK-built game).
    kit: Option<HuntKit>,
    /// The touch buttons' art (`touch_theme`): with the kit, or drawn on
    /// Android without it.
    touch_art: Option<crate::touch_theme::TouchTheme>,
    /// The original's wind indicator and compass (not with the kit, which
    /// has its own), and Caps Lock's toggle that hides them.
    gauges: Option<gauges::Gauges>,
    gauges_hidden: bool,
    /// The map's tick for where the hunter looks (PC setting).
    map_heading: bool,
    /// The map drawn as the mobile game's (PC setting).
    map_mobile: bool,
    /// Teleporting: the marker on the open map (world x, z), and the spot
    /// picked (a circle) waiting for Enter.
    map_cursor: Option<(f32, f32)>,
    /// The window's size at the last draw (taps on the light buttons).
    screen: (u32, u32),
    /// The DHC OS screens' mouse and touch presses.
    pointer: screens::input::Pointer,
    /// A screen has just closed: fire and jump wait to be let go.
    release_wait: bool,
    /// The last input was a touch (the screens' hints and menu tab).
    touch_last: bool,
    map_viewport: map_viewport::MapViewport,
    teleport_pick: Option<(f32, f32)>,
    call_imgs: Vec<Option<usize>>,
    /// The phone kit's call pictures (its animals'), by call id 10..
    call_pics: Vec<Option<usize>>,
    /// The trophy plaque (`TROPHY.TGA` in the room, `TROPHY_G.TGA` after a
    /// kill) and the room's "Esc to exit" banner (`TROPHY_E.TGA`).
    plaque_img: Option<usize>,
    pause_img: Option<usize>,
    trophy_exit_img: Option<usize>,
    setup: HuntSetup,
    /// Camera position before the latest tick, for interpolation.
    prev_cam: [f32; 3],
    acc_ms: f32,
    /// `RunMode` (toggled with the run key).
    run: bool,
    last_jump_tap: Option<std::time::Instant>,
    fire_was_down: bool,
    empty_reload: Option<usize>,
    /// Crouching from the gamepad (D-pad up toggles it).
    pad_crouch: bool,
    /// How long the pad's right-stick click has been down (`breath`).
    r3_down: Option<f32>,
    /// The phone's on-screen buttons (`touch`).
    touch: touch::Touch,
    /// The pad was used more lately than the keys and mouse (which hints
    /// to show).
    pad_last: bool,
    /// Key presses seen this frame, applied on the next tick.
    pending: HuntInput,
    events: Vec<GameEvent>,
    message: Option<(String, f32)>,
    /// The last kill's notice (bottom right): animal, points, metres,
    /// tranquilized; seconds left.
    kill: Option<(String, i32, f32, bool, f32, u8)>,
    /// The plaque of a kill that left no trophy (tranquilized, no stand),
    /// with the seconds left, for the plaque setting.
    kill_plaque: Option<(c2_formats::sav::TrophyItem, f32, bool)>,
    /// The "Tranquilized" stamp's picture (`stamp`).
    stamp_img: Option<usize>,
    /// The trophy room's question waiting for Y / N.
    ask: Option<Ask>,
    /// The weapon-pick screen (PC only): open with the highlighted row.
    /// The hunt doesn't tick while it's up.
    picker: Option<usize>,
    /// What the picker picks, and whether it was opened by holding its key
    /// (letting go then picks).
    picker_kind: Pick,
    picker_held: bool,
    /// A pick key held down: which, and for how long (seconds).
    held_pick: Option<(Pick, f32)>,
    pick_from_pad: bool,
    picker_axis: i8,
    /// Seconds left of the new weapon's hexagon (the phone's look).
    weapon_flash: f32,
    seed: u32,
    /// Finishing, saving and what follows the hunt.
    flow: flow::Flow,
    audio: Audio,
    effects: EffectsView,
    sounds: SoundBank,
    /// Modder's Edition data: the hunt's spawn tables (`None`: original data).
    mee: Option<c2_formats::mee::Tables>,
    /// The weapon whose rounds are drawn top left, and the lowest they
    /// reached on screen since (the survival box stays under them).
    ammo_low: (usize, f32),
    /// Water on the screen after surfacing (PC option `modern_underwater`).
    wet: crate::render::Wet,
    droplets: crate::render::DropletRenderer,
    /// The wash when looking into the sun (`glare`).
    glare: c2_core::glare::SunGlare,
    /// The settings over the hunt (`settings`): the options screen, which
    /// has the frame while it is open.
    settings: Option<Box<crate::menu::Menu>>,
    /// They were asked for and open with the next frame; they have just
    /// opened or closed (the pad's pointer starts afresh); they have just
    /// closed (the tap that closed them is not the menu's).
    settings_wanted: bool,
    settings_edge: bool,
    settings_closed: bool,
    /// The hunter's options as the settings last left them, for the next
    /// hunt on this view (its save is read from disk).
    kept_options: Option<c2_formats::sav::Options>,
    /// What script mods change of the look and sound (`crate::look`).
    look: script_look::ScriptLook,
    /// Read-only multiplayer observer session (`multiplayer` feature).
    #[cfg(feature = "multiplayer")]
    observer: Option<crate::net::ObserverSession>,
    /// 3D streak renderer for remote hunters and shots (`multiplayer` feature).
    #[cfg(feature = "multiplayer")]
    mp_streaks: Option<crate::render::StreakRenderer>,
    /// The hunter model remote hunters are drawn with, if the install has one.
    #[cfg(feature = "multiplayer")]
    mp_figures: Option<crate::net::hunter_figures::HunterFigures>,
    /// Recent remote shots with remaining display time in seconds (`multiplayer` feature).
    #[cfg(feature = "multiplayer")]
    mp_shots: Vec<(c2_multiplayer::hnet_proto::msg::ShotSeen, f32)>,
    /// Whether the in-hunt chat input prompt is open (`multiplayer` feature).
    #[cfg(feature = "multiplayer")]
    chat_open: bool,
    /// Current in-hunt chat line being typed (`multiplayer` feature).
    #[cfg(feature = "multiplayer")]
    chat_input: String,
    /// Kill feed, scoreboard, results and the extraction rule (`multiplayer` feature).
    #[cfg(feature = "multiplayer")]
    mp_hud: session_hud::SessionHud,
    /// Whether the F3 performance/network diagnostics overlay is visible.
    debug_hud: bool,
    /// Whether the F5 rig bone/weapon-grip RGB axis gizmo is visible.
    #[cfg(feature = "multiplayer")]
    debug_rig_gizmo: bool,
    /// Most recent `update_hunt` duration in milliseconds.
    perf_step_ms: f32,
    /// Most recent multiplayer step duration in milliseconds.
    perf_net_ms: f32,
    /// Most recent `draw_frame` duration in milliseconds.
    perf_draw_ms: f32,
    /// Fixed simulation ticks executed in the most recent frame.
    perf_ticks: u32,
    /// The benchmark's scripted walk: rewrites each frame's controls.
    drive: Option<bench_hooks::Drive>,
}

impl HuntView {
    /// Dead with the death camera turned off: nothing but the prompt.
    fn blacked_out(&self) -> bool {
        self.hunt.death.is_some() && !self.hunt.opts.death_anim
    }
}

impl Scene for HuntView {
    fn draw_late(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, screen: (u32, u32)) {
        let sprites = std::mem::take(&mut self.late);
        self.hud.draw(gpu, pass, screen, &sprites);
    }

    fn rt_frame(&self, screen: (u32, u32)) -> Option<crate::render::RtFrame> {
        if self.settings.is_some() {
            return None;
        }
        self.view
            .rt_frame(screen.0.max(1) as f32 / screen.1.max(1) as f32)
    }

    fn title(&self) -> String {
        let h = &self.hunt;
        let p = &h.player;
        let w = &h.weapons;
        let weapon = match w.pose() {
            Some(_) => format!(
                " — {} ({} left)",
                w.info[w.current].name,
                w.rounds(w.current)
            ),
            None => String::new(),
        };
        let msg = self
            .message
            .as_ref()
            .map(|(m, _)| format!(" — {m}"))
            .unwrap_or_default();
        format!(
            "c2rs hunt {} — {:.0} fps — {} animals, {} bagged{}{}{}{}",
            self.view.name(),
            self.view.fps,
            h.herd
                .chars
                .iter()
                .filter(|c| c.health > 0 && c.ai >= 10)
                .count(),
            h.successes,
            weapon,
            if self.run { " — RUN" } else { "" },
            if p.underwater {
                " — UNDERWATER"
            } else if p.swim {
                " — SWIMMING"
            } else {
                ""
            },
            msg,
        )
    }

    fn update(&mut self, gpu: &Gpu, dt: f32, input: &Input) {
        self.open_settings(gpu);
        if self.settings_open() {
            self.update_settings(gpu, dt, input);
            if self.hunt.opts.session {
                self.run_ticks(HuntInput::default(), dt);
                self.handle_events();
                self.age_notices(dt);
                self.check_outcome();
            }
            return self.look_update(true);
        }
        let chat_open = {
            #[cfg(feature = "multiplayer")]
            {
                self.chat_open
            }
            #[cfg(not(feature = "multiplayer"))]
            {
                false
            }
        };
        if !chat_open && !self.settings_open() && input.pressed(KeyCode::F3) {
            self.debug_hud = !self.debug_hud;
        }
        #[cfg(feature = "multiplayer")]
        if !chat_open && !self.settings_open() && input.pressed(KeyCode::F5) {
            self.debug_rig_gizmo = !self.debug_rig_gizmo;
        }
        let step_start = std::time::Instant::now();
        self.update_hunt(gpu, dt, input);
        self.perf_step_ms = step_start.elapsed().as_secs_f32() * 1000.0;
        #[cfg(feature = "lua")]
        if !self.hunt.opts.session {
            let cars: Vec<_> = self
                .dinos
                .cars
                .iter()
                .map(|c| c.as_ref().map(|(c, _)| c))
                .collect();
            crate::scripts::hunt_frame(
                &mut self.hunt,
                self.view.area(),
                &cars,
                dt,
                &mut self.message,
            );
        }
        self.look_update(false);
        self.update_rt_weather(dt);
    }

    fn clear_color(&self) -> [f64; 3] {
        if self.settings_open() || self.blacked_out() {
            return [0.0; 3];
        }
        self.view.clear_color()
    }

    fn prepare(&mut self, gpu: &Gpu, screen: (u32, u32)) {
        if !self.settings_open() {
            self.look_view(gpu);
            #[cfg(feature = "multiplayer")]
            let figures = self.figures_look();
            #[cfg(feature = "multiplayer")]
            if let Some((obs, f)) = self.observer.as_ref().zip(self.mp_figures.as_mut()) {
                f.set_view(
                    crate::net::hunter_figures::figure_range(self.view.radius),
                    figures,
                );
                let refs = obs
                    .hunter()
                    .map(|h| h.weapon_refs())
                    .or_else(|| obs.host().map(|h| h.weapon_refs()))
                    .unwrap_or(&[]);
                f.prepare_frame(
                    obs.remote_hunters(),
                    refs,
                    Some(self.view.area()),
                    self.view.cam.pos.to_array(),
                );
            }
            self.draw_mirror(gpu, screen);
            self.draw_shadows(gpu);
        }
    }

    fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, screen: (u32, u32)) {
        if let Some(menu) = self.settings.as_mut() {
            self.screen = screen;
            return menu.draw(gpu, pass, screen);
        }
        self.draw_frame(gpu, pass, screen);
    }

    fn before_update(&mut self, input: &mut Input) {
        // Script mods see the keys first (not while the settings are open or
        // in a multiplayer session).
        #[cfg(feature = "lua")]
        if !self.settings_open() && !self.hunt.opts.session {
            let cars: Vec<_> = self
                .dinos
                .cars
                .iter()
                .map(|c| c.as_ref().map(|(c, _)| c))
                .collect();
            crate::scripts::input(
                input,
                Some((&mut self.hunt, self.view.area(), &cars, &mut self.message)),
            );
        }
        if !self.settings_input(input) {
            self.touch_input(input);
        }
    }

    // The settings keep what they changed on the way out of the app.
    fn suspend(&mut self) {
        if let Some(menu) = &self.settings {
            menu.settings_pc().store();
        }
    }

    fn grab_cursor(&self) -> bool {
        true
    }

    // A DHC OS screen, or the original prompt over a dead hunter, takes the
    // pointer, unless a pad is working it.
    fn free_cursor(&self) -> bool {
        self.settings_open() || (self.dialog_open() || self.dead_prompt()) && !self.pad_last
    }

    fn handles_escape(&self) -> bool {
        true
    }

    fn wants_exit(&self) -> bool {
        self.flow.done && !self.setup.from_menu
    }

    fn next(&mut self) -> Option<crate::scene::MakeScene> {
        if !(self.flow.done && self.setup.from_menu) {
            return None;
        }
        let (game_dir, reg) = (self.setup.game_dir.clone(), self.setup.reg);
        #[cfg(feature = "lua")]
        crate::scripts::hunt_end(&mut self.hunt, self.view.area(), &mut self.message);
        Some(Box::new(move |gpu| {
            Ok(Box::new(crate::menu::Menu::new(gpu, &game_dir, Some(reg))?) as Box<dyn Scene>)
        }))
    }
}

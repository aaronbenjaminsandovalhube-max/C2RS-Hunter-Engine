//! PC-only settings the original save file has no room for, kept in
//! `c2rs.cfg` in the data folder: the render distance, fog, blood and the
//! death camera.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// The last loaded or stored resolution slider, for the frame loop.
static RENDER_SCALE: AtomicU32 = AtomicU32::new(255);

/// The resolution scale the settings last loaded or stored ask for (see
/// [`PcSettings::resolution_scale`]).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn resolution_scale() -> f32 {
    scale_of(RENDER_SCALE.load(Ordering::Relaxed) as i32)
}

fn scale_of(slider: i32) -> f32 {
    0.5 + 0.5 * slider.clamp(0, 255) as f32 / 255.0
}

/// The farthest render distance, in cells (the original's longest view is
/// 104; the map is 1024 across).
pub const MAX_RENDER_CELLS: i32 = 384;

/// The farthest render distance with high-end view on: the whole map from
/// anywhere on it.
pub const HIGH_END_RENDER_CELLS: i32 = 1024;

/// The hide-HUD key's default: H (virtual-key code 72), free in the
/// original's default key map and among the hunt's own keys.
pub const DEFAULT_HIDE_HUD_KEY: i32 = 72;
/// The other hunt keys outside the hunter's key map (virtual-key codes).
pub const DEFAULT_DISMISS_KEY: i32 = 67; // C
pub const DEFAULT_BEAM_KEY: i32 = 75; // K
pub const DEFAULT_SWAP_KEY: i32 = 84; // T
pub const DEFAULT_FLY_KEY: i32 = 70; // F
pub const DEFAULT_RELOAD_KEY: i32 = 82; // R
pub const DEFAULT_MAP_KEY: i32 = 9; // Tab
pub const DEFAULT_SHIP_KEY: i32 = 71; // G
pub const DEFAULT_DODGE_KEY: i32 = 70; // F

/// `PcSettings::kill_card`: nothing after a kill, the kill notice, or the
/// trophy plaque.
pub const KILL_NONE: i32 = 0;
pub const KILL_NOTICE: i32 = 1;
pub const KILL_PLAQUE: i32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PcSettings {
    /// Render distance slider, 0..=255: 0 = the original view range, 255 =
    /// [`MAX_RENDER_CELLS`].
    pub render: i32,
    /// Fog: hunt at the original view range and fog, whatever `render`
    /// says (0 = off, 1 = on).
    pub fog: i32,
    /// Blood sprays and trails (1 = on, as in the original).
    pub blood: i32,
    /// The death camera (1 = on); off: a black screen and the prompt.
    pub death_anim: i32,
    /// Model distance slider, 0..=255: how far objects (trees, bushes,
    /// rocks) are drawn as models before their far sprite takes over.
    /// 0 = the original's 24 cells (`ctViewRM`), 255 = models out to the
    /// render distance, no sprites.
    pub model_distance: i32,
    /// The map shows which way the hunter looks (1 = on; not in the
    /// original, the 3DS map's tick).
    pub map_heading: i32,
    /// The map as the mobile game draws it: a yellow frame and a yellow
    /// cone for what the hunter sees (1 = on).
    pub map_mobile: i32,
    /// Opt-in mouse-wheel map zoom and right-drag panning.
    pub map_zoom: i32,
    /// Teleporting by the map (1 = on): open it, move the marker with the
    /// mouse, click; 5 s, then a minute's cooldown.
    pub teleport: i32,
    /// Button hints in the hunt (1 = on): map, binoculars, switch gun,
    /// jump, crouch, for the pad or the keys, whichever was used last. The
    /// exit and pause prompts show theirs either way.
    pub hints: i32,
    /// A fresh fire press requests a reload for an empty MEE weapon.
    pub fire_reloads_empty: i32,
    /// Rifle sway in a game built from the Android APK, whose original has
    /// none (1 = on; off by default). Other games always sway; the row is
    /// shown only in an APK-based game (`instance_rules::apk_base`).
    pub rifle_sway: i32,
    /// A kill of a land ambient with a trophy spot earns a trophy (0 = off:
    /// only scored animals do; trophies already kept stay either way).
    pub all_trophies: i32,
    /// The most characters placed in one hunt of a dialect game (the
    /// launcher's "Animals per hunt"; 256..=1014, 256 the original's).
    /// Multiplayer and the 3DS keep 256 ([`PcSettings::hunt_chars`]).
    pub animals_per_hunt: i32,
    /// Ammunition in a game built from the Android APK: 0 = bullet pictures,
    /// 1 = a count such as 6/6; either is drawn top left. The row is shown
    /// only in an APK-based game (`instance_rules::apk_base`).
    pub ammo_count: i32,
    /// Freeze gameplay while the weapon or call picker is open.
    pub pause_pickers: i32,
    /// Hide the HUD over a hunt (1 = hidden; off by default): everything
    /// but the way to the menu (`hunt_view::draw`).
    pub hide_hud: i32,
    /// What a kill puts up in a hunt: [`KILL_NONE`], [`KILL_NOTICE`] (points
    /// and range, 6 s) or [`KILL_PLAQUE`] (the trophy's record, 20 s; the
    /// default).
    pub kill_card: i32,
    /// Leaves the red "Tranquilized" stamp off a tranquilized kill's plaque.
    pub no_tranq_stamp: i32,
    /// A small dot at the view's exact middle in every hunt look (1 = on;
    /// off by default, not in the original): hidden with the rest of the
    /// HUD, in the binoculars, the scope and the map (`hunt_view::draw`).
    pub crosshair_dot: i32,
    /// The phone layout's own settings (`settings_touch`).
    pub touch: crate::settings_touch::TouchPrefs,
    /// The touch buttons' theme (`touch_theme`): empty = unset, else a theme
    /// id or `default`.
    pub touch_theme: crate::touch_theme::ThemeKey,
    /// The PC key (a Windows virtual-key code, as the hunter's key map
    /// holds) that flips `hide_hud` in a hunt; H by default. Kept here, not
    /// in the hunter's save, whose key table is the original's.
    pub hide_hud_key: i32,
    /// PC keys like `hide_hud_key`: C dismisses the kill notice and the
    /// trophy plaque, K the flashlight's beam, T swaps ammunition (stops
    /// time as an observer), F flies (observer).
    pub dismiss_key: i32,
    pub beam_key: i32,
    pub swap_key: i32,
    pub fly_key: i32,
    /// R reloads (and racks, the dialect weapons'), Tab opens the map, G
    /// calls the hardcore hunt's ship, F dodges with the knife.
    pub reload_key: i32,
    pub map_key: i32,
    pub ship_key: i32,
    pub dodge_key: i32,
    /// Which controller button does what (the CONTROLS tab's controller
    /// list); the PC layout until changed.
    pub pad_map: c2_pad::PadMap,
    /// The CONTROLS tab lists the controller's buttons (1) in place of the
    /// keyboard's keys (0).
    pub pad_controls: i32,
    /// Every huntable animal in the hunt menu (1 = on): a dialect game's
    /// roaming add-ons too, which their makers left out of the menu to be
    /// come across on their own maps; off, they only roam there.
    pub all_huntable: i32,
    /// Unselected huntable animals per map; zero disables them.
    pub secret_dinos: i32,
    /// Opt-in one-hour visual day/night cycle.
    pub dynamic_time: i32,
    /// The flashlight's beam last picked in a hunt (B toggles it there):
    /// 0 wide (the original), 1 narrow, with twice the reach.
    pub narrow_flashlight: i32,
    /// Multi ammo (1 = on): with the tranquilizer picked, the hunt menu asks
    /// Half tranq (rounds split between lethal and darts, swapped in the
    /// hunt) or Full tranq (darts only).
    pub multi_ammo: i32,
    /// That answer: 1 Half tranq, 0 Full tranq.
    pub half_tranq: i32,
    /// Advanced observer mode (1 = on): observing, unlimited instant
    /// teleports, flying and stopping time.
    pub advanced_observer: i32,
    /// Fish and Mosasaurus kinds on the radar (1 = on; off by default, not
    /// in the original, whose radar never shows them): for finding them
    /// when testing.
    pub radar_water: i32,
    /// Huntable animals nothing marks show on the radar, blue (1 = on, the
    /// default); off: the original's radar visibility (`game::radar`).
    pub secret_radar: i32,
    /// Hardcore survival kept beside Classic and Modded when the instance
    /// offers it (the launcher's setting; `survival_setup`): 1, the default,
    /// keeps it; 0 is the player turning it off. Stored as
    /// `hardcore_survival_enabled`: the earlier `hardcore_survival` key (the
    /// opt-in from before the launcher offered it) is not read.
    pub hardcore_survival: i32,
    /// "Map puts the gun away" (1 = on, the default; not in the original,
    /// which opens the map only with the weapon put away).
    pub map_holsters: i32,
    /// High-end view (1 = on; off by default, not in the original; on
    /// Android, experimental): render distance up to
    /// [`HIGH_END_RENDER_CELLS`] with the far ground in coarser levels, and
    /// objects fading between model and sprite instead of switching.
    pub high_end_view: i32,
    /// Pretty underwater view (1 = on, the default): fog and a half-strength
    /// tint in the water texture's mean colour, as the original's 3dfx
    /// renderer. Off keeps the plain scene.
    pub pretty_underwater: i32,
    /// Classic texture filter (1 = on, default off): point-sampled ground and
    /// model textures, as the original's software renderer. Off is bilinear.
    pub classic_filter: i32,
    /// Bounded fleeing (1 = on, default off; not in the original): scared
    /// animals aim inside the map and clear of cliffs and water, and a
    /// flight ends at a distance or time limit (`_FLEE.TXT`, else built-in
    /// defaults). Off is the original's fleeing.
    pub bounded_flee: i32,
    /// Resolution slider, 0..=255 (Android only, not in the original): the
    /// frame is drawn at [`PcSettings::resolution_scale`] of the screen's
    /// pixels and the phone scales it up. 255 = every pixel.
    pub render_scale: i32,
    /// The DinoHunt Corp terminal as the main menu and hunt setup (1 = on;
    /// off by default, not in the original). Never in Play Vanilla.
    pub dhc_terminal: i32,
    /// The terminal's CRT effects (1 = on; off by default, for reading).
    pub dhc_crt: i32,
    /// Which CRT layers the effects draw: 1 scanlines, 2 vignette,
    /// 4 noise (all by default; set in the file only).
    pub dhc_crt_layers: i32,
    /// The terminal's synthesized UI beeps (1 = on, the default).
    pub dhc_beeps: i32,
    /// The terminal's colour theme: an index into `menu::palette::THEMES`
    /// (0 green, the default).
    pub dhc_theme: i32,
    /// The field manual's files show the animal's 3D model, turning,
    /// instead of its picture (1 = on; off by default, so slower machines
    /// draw nothing more than the menu).
    pub dhc_models: i32,
    /// The Advanced DHC OS UI as the hunt preparation (1 = on; off by
    /// default, not in the original). Only while the terminal is on; an
    /// instance's "Always On" (`_RULES.TXT` `advanced_dhc_ui`) fixes it on.
    pub dhc_advanced: i32,
    /// The terminal's large sizes for small screens (1 = on; off by
    /// default). Android chooses by the screen's density instead.
    pub dhc_large_menu: i32,
    /// The hunt setup starts from the last hunt's picks (1 = on; off by
    /// default, not in the original).
    pub remember_hunt: i32,
    /// Animated waves (1 = on; off by default, not in the original, whose
    /// water is flat): the modernized Modder's Edition's three-sine swell
    /// on open water (`shaders/terrain.wgsl: wave_offset`).
    pub modern_waves: i32,
    /// Water depth tint (1 = on; off by default, not in the original):
    /// under water, the fog, the screen's wash and the ground darken with
    /// depth in the water's own hue (`water_tint`), in place of the pretty
    /// underwater view's even tint.
    pub modern_water_tint: i32,
    /// Sun and moon glow (1 = on; off by default, not in the original): a
    /// halo around the sun and the moon, a warm band along the day's
    /// horizon and a slightly darker zenith (`shaders/sky.wgsl: sky_glow`).
    pub modern_sky_glow: i32,
    /// RT MODE (1 = on; off by default, not in the original): the opt-in
    /// raster lighting preset (docs/DECISIONS.md "Overhauled graphics"). It is set in the
    /// launcher's Advanced settings, not in the game's menus, and does
    /// nothing on Android or on the GL backend (`crate::rt`). While it is
    /// on, the options it covers are hidden and their saved values kept.
    pub rt_mode: i32,
    /// RT MODE's quality tier (`rt::Tier`): 0 low, 1 standard, 2 high.
    pub rt_tier: i32,
    /// Pretty water (1 = on; off by default, not in the original; saved as
    /// `pretty_water`, formerly `modern_reflections`): the water mirrors
    /// the world over it and lets the bed and the animals in it show through
    /// (`render/reflection.rs`). The world is drawn a second time at half
    /// size: for faster machines and phones. With RT MODE on, the water also
    /// takes its depth colour, foam and soft shoreline (`rt::Look`).
    pub modern_reflections: i32,
    /// Sun through fog (1 = on; off by default, not in the original): looking
    /// towards the sun, the map's fog zones glow warm (the modernized
    /// Modder's Edition's fog forward-scatter, `shaders/fog_zones.wgsl`).
    pub modern_fog_glow: i32,
    /// Desaturated night (1 = on; off by default, not in the original):
    /// with night vision off at night, the world goes 60% grey and half as
    /// bright, the sky untouched (the modernized Modder's Edition's night,
    /// `shaders/common.wgsl: fogged`).
    pub desaturated_night: i32,
    /// Pitch black night (1 = on by default; not in the original, whose
    /// nights are always seen through night vision): with night vision off
    /// at night, the world darkens to 12%. Before 2026-11-16 this was part of
    /// dynamic time.
    pub pitch_black_night: i32,
    /// Original underwater fog (1 = on; off by default): under water, the
    /// fog thickens with depth and distance as the original's
    /// (`Hunt2.cpp: CalcFogLevel`, zone 127), in place of a fixed fog wall
    /// at 35% of the view.
    pub original_underwater_fog: i32,
    /// Underwater effects (1 = on; off by default, not in the original):
    /// the underwater fog and tint turn blue (`water_tint::blued`). Screen
    /// drops after surfacing are held back (`render::DROPLETS_ENABLED`).
    pub modern_underwater: i32,
}

impl Default for PcSettings {
    fn default() -> Self {
        Self {
            render: 0,
            fog: 0,
            blood: 1,
            death_anim: 1,
            model_distance: 0,
            map_heading: 0,
            map_mobile: 0,
            map_zoom: 0,
            teleport: 0,
            hints: 0,
            fire_reloads_empty: i32::from(cfg!(target_os = "android")),
            rifle_sway: 0,
            all_trophies: 0,
            animals_per_hunt: 256,
            ammo_count: 0,
            pause_pickers: 1,
            hide_hud: 0,
            kill_card: KILL_PLAQUE,
            no_tranq_stamp: 0,
            crosshair_dot: 0,
            touch: crate::settings_touch::TouchPrefs::default(),
            touch_theme: crate::touch_theme::ThemeKey::default(),
            hide_hud_key: DEFAULT_HIDE_HUD_KEY,
            dismiss_key: DEFAULT_DISMISS_KEY,
            beam_key: DEFAULT_BEAM_KEY,
            swap_key: DEFAULT_SWAP_KEY,
            fly_key: DEFAULT_FLY_KEY,
            reload_key: DEFAULT_RELOAD_KEY,
            map_key: DEFAULT_MAP_KEY,
            ship_key: DEFAULT_SHIP_KEY,
            dodge_key: DEFAULT_DODGE_KEY,
            pad_map: c2_pad::PadMap::pc_default(),
            pad_controls: 0,
            all_huntable: 0,
            secret_dinos: 10,
            dynamic_time: 0,
            narrow_flashlight: 0,
            multi_ammo: 0,
            half_tranq: 1,
            advanced_observer: 0,
            radar_water: 0,
            secret_radar: 0,
            hardcore_survival: 1,
            map_holsters: 1,
            high_end_view: 0,
            pretty_underwater: 1,
            classic_filter: 0,
            bounded_flee: 0,
            render_scale: 255,
            dhc_terminal: 0,
            dhc_crt: 0,
            dhc_crt_layers: crate::menu::CRT_ALL_LAYERS,
            dhc_beeps: 1,
            dhc_theme: 0,
            dhc_models: 0,
            dhc_advanced: 0,
            dhc_large_menu: 0,
            remember_hunt: 0,
            modern_waves: 0,
            modern_water_tint: 0,
            modern_sky_glow: 0,
            rt_mode: 0,
            rt_tier: crate::rt::DEFAULT_TIER,
            modern_reflections: 0,
            modern_fog_glow: 0,
            desaturated_night: 0,
            pitch_black_night: 1,
            original_underwater_fog: 0,
            modern_underwater: 0,
        }
    }
}

fn path() -> PathBuf {
    crate::save::data_dir().join("c2rs.cfg")
}

/// Whether the settings file at `file` may be overwritten. A file that
/// exists but cannot be read as text (damaged, or not ours) is copied to
/// `<name>.unreadable` first so a save never destroys it; when that copy
/// fails the file is left alone and the save is skipped (`false`).
fn keep_unreadable(file: &Path) -> bool {
    match std::fs::read_to_string(file) {
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(e) => {
            let mut name = file.as_os_str().to_owned();
            name.push(".unreadable");
            let backup = PathBuf::from(name);
            if backup.exists() {
                return true; // an earlier unreadable copy is already kept
            }
            match std::fs::copy(file, &backup) {
                Ok(_) => {
                    tracing::warn!(
                        "settings file unreadable ({e}); kept a copy as {}",
                        backup.display()
                    );
                    true
                }
                Err(c) => {
                    tracing::warn!(
                        "settings file unreadable ({e}) and could not be copied ({c}); not overwriting it"
                    );
                    false
                }
            }
        }
    }
}

/// Writes a settings file; one that can't be written waits to be tried again.
pub(crate) fn write_file(file: &Path, text: String) {
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // A newer write supersedes one still waiting.
    let mut pending = crate::save::pending::lock(crate::save::pending::queue());
    if !keep_unreadable(file) {
        return;
    }
    match std::fs::write(file, &text) {
        Ok(()) => pending.settings_written(file),
        Err(e) => {
            tracing::warn!("saving settings: {e}");
            pending.keep_settings(file.to_path_buf(), text);
        }
    }
}

impl PcSettings {
    /// Characters one dialect hunt may hold: [`Self::animals_per_hunt`],
    /// but a multiplayer session (`session`) always keeps the original's 256.
    pub fn hunt_chars(&self, session: bool) -> usize {
        if session {
            return c2_core::dino::MEE_CHARS_DEFAULT;
        }
        c2_core::dino::clamp_mee_chars(self.animals_per_hunt.max(0) as usize)
    }

    /// The saved settings, or the defaults (nothing changed from the
    /// original) if there are none or they can't be read.
    pub fn load() -> Self {
        let s = Self::default();
        let s = std::fs::read_to_string(path()).map_or(s, |text| Self::parse(&text));
        // The instance's own values of a few of them.
        let s = crate::settings_instance::load(s);
        // The settings the game's instance fixes (not stored, see `store`).
        let s = crate::instance_rules::apply(s, &crate::instance_rules::get());
        let s = if crate::instance_rules::dhc_only() {
            crate::instance_rules::fix_dhc_only(s)
        } else {
            s
        };
        // A Play Vanilla session: the enhancements at their defaults (not
        // stored either).
        let s = if crate::classic::on() {
            crate::classic::apply(s)
        } else {
            s
        };
        s.publish();
        s
    }

    /// Makes the settings the frame loop reads ([`resolution_scale`]) these.
    pub(crate) fn publish(&self) {
        RENDER_SCALE.store(self.render_scale as u32, Ordering::Relaxed);
        // The default layout is the frontends' own (its face-button swaps
        // stay in `Frame::pc_layout`).
        let custom = self.pad_map != c2_pad::PadMap::pc_default();
        c2_pad::set_map(custom.then_some(self.pad_map));
    }

    /// The share of the screen's pixels the frame is drawn at, per side:
    /// 50% to 100%.
    pub fn resolution_scale(&self) -> f32 {
        scale_of(self.render_scale)
    }

    pub(crate) fn parse(text: &str) -> Self {
        let mut s = Self::default();
        // Set once the file names `overhauled_graphics`, which then wins over
        // its former name, `rt_mode`.
        let mut overhauled_named = false;
        // The same for `pretty_water`, formerly `modern_reflections`.
        let mut pretty_water_named = false;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            if k.trim() == "pad_map" {
                if let Some(m) = c2_pad::PadMap::from_text(v) {
                    s.pad_map = m;
                }
                continue;
            }
            if k.trim() == "touch_theme" {
                s.touch_theme = crate::touch_theme::ThemeKey::parse(v);
                continue;
            }
            let v: i32 = v.trim().parse().unwrap_or(0);
            match k.trim() {
                "render_distance" => s.render = v.clamp(0, 255),
                "fog" => s.fog = i32::from(v != 0),
                "blood" => s.blood = i32::from(v != 0),
                "death_animation" => s.death_anim = i32::from(v != 0),
                "model_distance" => s.model_distance = v.clamp(0, 255),
                // The old on/off switch: off meant models all the way.
                "far_sprites" if v == 0 => s.model_distance = 255,
                "map_heading" => s.map_heading = i32::from(v != 0),
                "map_mobile" => s.map_mobile = i32::from(v != 0),
                "map_zoom" => s.map_zoom = i32::from(v != 0),
                "teleport" => s.teleport = i32::from(v != 0),
                "fire_reloads_empty" => s.fire_reloads_empty = i32::from(v != 0),
                "rifle_sway" => s.rifle_sway = i32::from(v != 0),
                "all_trophies" => s.all_trophies = i32::from(v != 0),
                "animals_per_hunt" => s.animals_per_hunt = v.clamp(256, 1014),
                "ammo_count" => s.ammo_count = i32::from(v != 0),
                "pause_pickers" => s.pause_pickers = i32::from(v != 0),
                "hide_hud" => s.hide_hud = i32::from(v != 0),
                "no_tranq_stamp" => s.no_tranq_stamp = i32::from(v != 0),
                "kill_card" => s.kill_card = v.clamp(KILL_NONE, KILL_PLAQUE),
                "crosshair_dot" => s.crosshair_dot = i32::from(v != 0),
                "hide_hud_key" if v > 0 => s.hide_hud_key = v,
                "dismiss_key" if v > 0 => s.dismiss_key = v,
                "beam_key" if v > 0 => s.beam_key = v,
                "swap_key" if v > 0 => s.swap_key = v,
                "fly_key" if v > 0 => s.fly_key = v,
                "reload_key" if v > 0 => s.reload_key = v,
                "map_key" if v > 0 => s.map_key = v,
                "ship_key" if v > 0 => s.ship_key = v,
                "dodge_key" if v > 0 => s.dodge_key = v,
                "controls_pad" => s.pad_controls = i32::from(v != 0),
                "button_hints" => s.hints = i32::from(v != 0),
                "narrow_flashlight" => s.narrow_flashlight = i32::from(v != 0),
                "multi_ammo" => s.multi_ammo = i32::from(v != 0),
                "half_tranq" => s.half_tranq = i32::from(v != 0),
                "advanced_observer" => s.advanced_observer = i32::from(v != 0),
                "radar_water" => s.radar_water = i32::from(v != 0),
                "secret_radar" => s.secret_radar = i32::from(v != 0),
                "dynamic_time" => s.dynamic_time = i32::from(v != 0),
                "hardcore_survival_enabled" => s.hardcore_survival = i32::from(v != 0),
                "map_holsters" => s.map_holsters = i32::from(v != 0),
                "pretty_underwater" => s.pretty_underwater = i32::from(v != 0),
                "classic_filter" => s.classic_filter = i32::from(v != 0),
                "bounded_flee" => s.bounded_flee = i32::from(v != 0),
                "high_end_view" => s.high_end_view = i32::from(v != 0),
                "render_scale" => s.render_scale = v.clamp(0, 255),
                "secret_dinos" => s.secret_dinos = v.clamp(0, 255),
                "all_huntable" => s.all_huntable = i32::from(v != 0),
                "dhc_terminal" => s.dhc_terminal = i32::from(v != 0),
                "dhc_crt" => s.dhc_crt = i32::from(v != 0),
                "dhc_beeps" => s.dhc_beeps = i32::from(v != 0),
                "dhc_theme" => {
                    s.dhc_theme = v.clamp(0, c2_core::dhc::theme::NAMES.len() as i32 - 1)
                }
                "dhc_models" => s.dhc_models = i32::from(v != 0),
                "dhc_advanced" => s.dhc_advanced = i32::from(v != 0),
                "dhc_large_menu" => s.dhc_large_menu = i32::from(v != 0),
                "dhc_crt_layers" => s.dhc_crt_layers = v.clamp(0, crate::menu::CRT_ALL_LAYERS),
                "remember_hunt" => s.remember_hunt = i32::from(v != 0),
                "modern_waves" => s.modern_waves = i32::from(v != 0),
                "modern_water_tint" => s.modern_water_tint = i32::from(v != 0),
                "modern_sky_glow" => s.modern_sky_glow = i32::from(v != 0),
                "overhauled_graphics" => {
                    s.rt_mode = i32::from(v != 0);
                    overhauled_named = true;
                }
                "rt_mode" if !overhauled_named => s.rt_mode = i32::from(v != 0),
                "rt_tier" => s.rt_tier = v.clamp(0, 2),
                "pretty_water" => {
                    s.modern_reflections = i32::from(v != 0);
                    pretty_water_named = true;
                }
                "modern_reflections" if !pretty_water_named => {
                    s.modern_reflections = i32::from(v != 0)
                }
                "modern_fog_glow" => s.modern_fog_glow = i32::from(v != 0),
                "desaturated_night" => s.desaturated_night = i32::from(v != 0),
                "pitch_black_night" => s.pitch_black_night = i32::from(v != 0),
                "original_underwater_fog" => s.original_underwater_fog = i32::from(v != 0),
                "modern_underwater" => s.modern_underwater = i32::from(v != 0),
                key => {
                    s.touch.parse(key, v);
                }
            }
        }
        s
    }

    pub fn store(&self) {
        self.publish();
        // A setting the instance fixes keeps the player's own value here.
        // So does one a Play Vanilla session fixes.
        let rules = crate::instance_rules::get();
        let dhc_only = crate::instance_rules::dhc_only();
        let global =
            std::fs::read_to_string(path()).map_or_else(|_| Self::default(), |t| Self::parse(&t));
        let s = if rules.locks.is_empty()
            && !rules.advanced_dhc_ui
            && !dhc_only
            && !crate::classic::on()
        {
            *self
        } else {
            let own = crate::settings_instance::load(global);
            let s = crate::instance_rules::unapply(*self, &own, &rules);
            let s = if dhc_only {
                crate::instance_rules::unfix_dhc_only(s, &own)
            } else {
                s
            };
            if crate::classic::on() {
                crate::classic::unapply(s, &own)
            } else {
                s
            }
        };
        // The instance's own values go to its file; this one keeps its own.
        let s = crate::settings_instance::store(s, &global);
        write_file(&path(), s.to_text());
    }

    /// The settings file's text for these settings.
    pub(crate) fn to_text(self) -> String {
        let s = self;
        format!(
            "render_distance = {}\nfog = {}\nblood = {}\ndeath_animation = {}\nmodel_distance = {}\n\
             map_heading = {}\nmap_mobile = {}\nmap_zoom = {}\nteleport = {}\nbutton_hints = {}\nall_huntable = {}\nsecret_dinos = {}\ndynamic_time = {}\nnarrow_flashlight = {}\nmulti_ammo = {}\nhalf_tranq = {}\nadvanced_observer = {}\nhardcore_survival_enabled = {}\nmap_holsters = {}\nhigh_end_view = {}\nrender_scale = {}\nfire_reloads_empty = {}\nrifle_sway = {}\nall_trophies = {}\nanimals_per_hunt = {}\nammo_count = {}\npause_pickers = {}\nhide_hud = {}\nradar_water = {}\nsecret_radar = {}\npretty_underwater = {}\nclassic_filter = {}\nbounded_flee = {}\ndhc_terminal = {}\ndhc_crt = {}\ndhc_crt_layers = {}\ndhc_beeps = {}\ndhc_theme = {}\ndhc_models = {}\ndhc_advanced = {}\nmodern_waves = {}\nmodern_water_tint = {}\nmodern_sky_glow = {}\npretty_water = {}\nmodern_fog_glow = {}\ndesaturated_night = {}\npitch_black_night = {}\noriginal_underwater_fog = {}\nmodern_underwater = {}\nremember_hunt = {}\ndhc_large_menu = {}\nhide_hud_key = {}\ncrosshair_dot = {}\nkill_card = {}\nno_tranq_stamp = {}\ndismiss_key = {}\nbeam_key = {}\nswap_key = {}\nfly_key = {}\nreload_key = {}\nmap_key = {}\nship_key = {}\ndodge_key = {}\n",
            s.render,
            s.fog,
            s.blood,
            s.death_anim,
            s.model_distance,
            s.map_heading,
            s.map_mobile,
            s.map_zoom,
            s.teleport,
            s.hints,
            s.all_huntable,
            s.secret_dinos,
            s.dynamic_time,
            s.narrow_flashlight,
            s.multi_ammo,
            s.half_tranq,
            s.advanced_observer,
            s.hardcore_survival,
            s.map_holsters,
            s.high_end_view,
            s.render_scale,
            s.fire_reloads_empty,
            s.rifle_sway,
            s.all_trophies,
            s.animals_per_hunt,
            s.ammo_count,
            s.pause_pickers,
            s.hide_hud,
            s.radar_water,
            s.secret_radar,
            s.pretty_underwater,
            s.classic_filter,
            s.bounded_flee,
            s.dhc_terminal,
            s.dhc_crt,
            s.dhc_crt_layers,
            s.dhc_beeps,
            s.dhc_theme,
            s.dhc_models,
            s.dhc_advanced,
            s.modern_waves,
            s.modern_water_tint,
            s.modern_sky_glow,
            s.modern_reflections,
            s.modern_fog_glow,
            s.desaturated_night,
            s.pitch_black_night,
            s.original_underwater_fog,
            s.modern_underwater,
            s.remember_hunt,
            s.dhc_large_menu,
            s.hide_hud_key,
            s.crosshair_dot,
            s.kill_card,
            s.no_tranq_stamp,
            s.dismiss_key,
            s.beam_key,
            s.swap_key,
            s.fly_key,
            s.reload_key,
            s.map_key,
            s.ship_key,
            s.dodge_key
        ) + &format!(
            "controls_pad = {}\noverhauled_graphics = {}\nrt_tier = {}\npad_map = {}\n",
            s.pad_controls,
            s.rt_mode,
            s.rt_tier,
            s.pad_map.to_text()
        )
            + &s.touch.to_text()
            + &s.touch_theme.to_text()
    }

    /// Cells out to which objects are models, given the cells drawn
    /// (`render`); `None`: models all the way, no sprites.
    pub fn model_cells(&self, render: i32) -> Option<f32> {
        if self.model_distance >= 255 {
            return None;
        }
        let base = c2_core::model::SPRITE_CELLS;
        let span = (render as f32 - base).max(0.0);
        Some(base + span * self.model_distance as f32 / 255.0)
    }

    /// Cells to draw, given the original view range `view` (cells).
    pub fn render_cells(&self, view: i32) -> i32 {
        if self.fog != 0 {
            return view;
        }
        let max = if self.high_end_view != 0 {
            HIGH_END_RENDER_CELLS
        } else {
            MAX_RENDER_CELLS
        };
        view + (max - view).max(0) * self.render / 255
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_settings_file_is_kept_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("c2rs-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("c2rs.cfg");
        // Missing and readable files may be written over.
        assert!(keep_unreadable(&file));
        std::fs::write(&file, "fog = 1\n").unwrap();
        assert!(keep_unreadable(&file));
        assert!(!dir.join("c2rs.cfg.unreadable").exists());
        // Invalid UTF-8 cannot be read as text: a copy is kept.
        std::fs::write(&file, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        assert!(keep_unreadable(&file));
        assert_eq!(
            std::fs::read(dir.join("c2rs.cfg.unreadable")).unwrap(),
            [0xff, 0xfe, 0x00, 0x80]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn controller_settings_default_and_parse_explicit_preferences() {
        let defaults = PcSettings::parse("");
        assert_eq!(
            defaults.fire_reloads_empty,
            i32::from(cfg!(target_os = "android"))
        );
        assert_eq!(defaults.pause_pickers, 1);
        let on = PcSettings::parse("fire_reloads_empty = 1\npause_pickers = 0\n");
        assert_eq!((on.fire_reloads_empty, on.pause_pickers), (1, 0));
        let off = PcSettings::parse("fire_reloads_empty = 0\npause_pickers = 1\n");
        assert_eq!((off.fire_reloads_empty, off.pause_pickers), (0, 1));
    }

    #[test]
    fn ammo_count_defaults_to_bullets_and_round_trips() {
        assert_eq!(PcSettings::parse("").ammo_count, 0);
        assert_eq!(PcSettings::parse("ammo_count = 1\n").ammo_count, 1);
        let on = PcSettings {
            ammo_count: 1,
            ..PcSettings::default()
        };
        assert_eq!(PcSettings::parse(&on.to_text()), on);
    }

    #[test]
    fn hide_hud_defaults_off_and_round_trips() {
        assert_eq!(PcSettings::parse("").hide_hud, 0);
        assert_eq!(PcSettings::parse("hide_hud = 1\n").hide_hud, 1);
        let on = PcSettings {
            hide_hud: 1,
            ..PcSettings::default()
        };
        assert_eq!(PcSettings::parse(&on.to_text()), on);
    }

    #[test]
    fn kill_card_defaults_to_the_plaque_and_round_trips() {
        assert_eq!(PcSettings::parse("").kill_card, KILL_PLAQUE);
        for v in [KILL_NONE, KILL_NOTICE, KILL_PLAQUE] {
            let s = PcSettings {
                kill_card: v,
                ..Default::default()
            };
            assert_eq!(PcSettings::parse(&s.to_text()).kill_card, v);
        }
        assert_eq!(PcSettings::parse("kill_card = 9\n").kill_card, KILL_PLAQUE);
        assert_eq!(PcSettings::parse("").no_tranq_stamp, 0);
        let off = PcSettings {
            no_tranq_stamp: 1,
            ..Default::default()
        };
        assert_eq!(PcSettings::parse(&off.to_text()).no_tranq_stamp, 1);
    }

    #[test]
    fn crosshair_dot_defaults_off_and_round_trips() {
        assert_eq!(PcSettings::parse("").crosshair_dot, 0);
        assert_eq!(PcSettings::parse("crosshair_dot = 1\n").crosshair_dot, 1);
        assert_eq!(PcSettings::parse("crosshair_dot = 7\n").crosshair_dot, 1);
        let on = PcSettings {
            crosshair_dot: 1,
            ..PcSettings::default()
        };
        assert_eq!(PcSettings::parse(&on.to_text()), on);
        // A config from before the dot keeps everything else and no dot.
        let old = PcSettings::parse("hide_hud = 1\nblood = 0\n");
        assert_eq!((old.crosshair_dot, old.hide_hud, old.blood), (0, 1, 0));
    }

    #[test]
    fn hide_hud_key_is_h_by_default_and_round_trips() {
        assert_eq!(DEFAULT_HIDE_HUD_KEY, 72);
        // A config from before the key, or with a bad value, has H.
        assert_eq!(PcSettings::parse("").hide_hud_key, 72);
        assert_eq!(PcSettings::parse("hide_hud = 1\n").hide_hud_key, 72);
        assert_eq!(PcSettings::parse("hide_hud_key = 0\n").hide_hud_key, 72);
        let bound = PcSettings {
            hide_hud_key: 113,
            ..PcSettings::default()
        };
        assert_eq!(PcSettings::parse(&bound.to_text()).hide_hud_key, 113);
    }

    #[test]
    fn animals_per_hunt_defaults_clamps_and_round_trips() {
        assert_eq!(PcSettings::parse("").animals_per_hunt, 256);
        assert_eq!(PcSettings::default().hunt_chars(false), 256);
        assert_eq!(
            PcSettings::parse("animals_per_hunt = 10\n").animals_per_hunt,
            256
        );
        assert_eq!(
            PcSettings::parse("animals_per_hunt = 9999\n").animals_per_hunt,
            1014
        );
        let big = PcSettings {
            animals_per_hunt: 700,
            ..PcSettings::default()
        };
        assert_eq!(PcSettings::parse(&big.to_text()), big);
        assert_eq!(big.hunt_chars(false), 700);
        assert_eq!(
            big.hunt_chars(true),
            256,
            "multiplayer keeps the original's"
        );
    }

    #[test]
    fn all_trophies_defaults_off_and_round_trips() {
        assert_eq!(PcSettings::parse("").all_trophies, 0);
        assert_eq!(PcSettings::parse("all_trophies = 1\n").all_trophies, 1);
        let on = PcSettings {
            all_trophies: 1,
            ..PcSettings::default()
        };
        assert_eq!(PcSettings::parse(&on.to_text()), on);
    }

    #[test]
    fn rifle_sway_defaults_off_and_round_trips() {
        assert_eq!(PcSettings::parse("").rifle_sway, 0);
        assert_eq!(PcSettings::parse("rifle_sway = 1\n").rifle_sway, 1);
        let on = PcSettings {
            rifle_sway: 1,
            ..PcSettings::default()
        };
        assert_eq!(PcSettings::parse(&on.to_text()), on);
    }

    /// The survival setup is the launcher's now: the in-game budget and
    /// the fixed-waves stopgap are gone, and the old opt-in to Hardcore no
    /// longer reads (the instance offers it; the player may turn it off).
    #[test]
    fn survival_keys_from_before_the_launcher_setup_are_not_read() {
        let old = PcSettings::parse(
            "survival_budget = 5000\nsurvival_fixed_waves = 1\nhardcore_survival = 0\n",
        );
        assert_eq!(old, PcSettings::default());
        let text = PcSettings::default().to_text();
        assert!(!text.contains("survival_budget") && !text.contains("survival_fixed_waves"));
        assert!(text.contains("hardcore_survival_enabled = 1\n"));
        let off = PcSettings::parse("hardcore_survival_enabled = 0\n");
        assert_eq!(off.hardcore_survival, 0);
        assert_eq!(PcSettings::parse(&off.to_text()), off);
    }

    #[test]
    fn dynamic_time_is_opt_in_for_existing_settings() {
        assert_eq!(PcSettings::parse("blood = 0\n").dynamic_time, 0);
        assert_eq!(PcSettings::parse("dynamic_time = 1\n").dynamic_time, 1);
        assert_eq!(PcSettings::parse("dynamic_time = 0\n").dynamic_time, 0);
    }

    #[test]
    fn map_zoom_is_opt_in_for_existing_settings() {
        assert_eq!(PcSettings::default().map_zoom, 0);
        assert_eq!(PcSettings::parse("map_mobile = 1\n").map_zoom, 0);
        assert_eq!(PcSettings::parse("map_zoom = 1\n").map_zoom, 1);
        assert_eq!(PcSettings::parse("map_zoom = 0\n").map_zoom, 0);
    }

    #[test]
    fn water_animals_on_the_radar_is_opt_in() {
        assert_eq!(PcSettings::default().radar_water, 0);
        assert_eq!(PcSettings::parse("radar_water = 1\n").radar_water, 1);
    }

    #[test]
    fn narrow_flashlight_is_opt_in() {
        assert_eq!(PcSettings::parse("dynamic_time = 1\n").narrow_flashlight, 0);
        assert_eq!(
            PcSettings::parse("narrow_flashlight = 1\n").narrow_flashlight,
            1
        );
        assert_eq!(
            PcSettings::parse("narrow_flashlight = 0\n").narrow_flashlight,
            0
        );
    }

    #[test]
    fn multi_ammo_and_advanced_observer_are_opt_in_and_round_trip() {
        let d = PcSettings::parse("");
        assert_eq!((d.multi_ammo, d.half_tranq, d.advanced_observer), (0, 1, 0));
        let s = PcSettings::parse("multi_ammo = 1\nhalf_tranq = 0\nadvanced_observer = 1\n");
        assert_eq!((s.multi_ammo, s.half_tranq, s.advanced_observer), (1, 0, 1));
    }

    #[test]
    fn model_distance_defaults_to_the_original_and_reads_the_old_switch() {
        let d = PcSettings::default();
        assert_eq!(d.model_cells(74), Some(c2_core::model::SPRITE_CELLS));
        assert_eq!(PcSettings::parse("far_sprites = 1\n").model_distance, 0);
        assert_eq!(PcSettings::parse("far_sprites = 0\n").model_cells(74), None);
        let s = PcSettings::parse("model_distance = 255\n");
        assert_eq!(s.model_cells(74), None);
        let half = PcSettings {
            model_distance: 128,
            ..d
        };
        let c = half.model_cells(384).unwrap_or(0.0);
        assert!(c > 200.0 && c < 210.0, "{c}");
    }

    #[test]
    fn resolution_defaults_to_every_pixel_and_halves_at_most() {
        let d = PcSettings::parse("blood = 1\n");
        assert_eq!(d.render_scale, 255);
        assert_eq!(d.resolution_scale(), 1.0);
        let low = PcSettings::parse("render_scale = 0\n");
        assert_eq!(low.resolution_scale(), 0.5);
    }

    #[test]
    fn fog_keeps_the_original_view() {
        let mut s = PcSettings::default();
        assert_eq!(s.render_cells(74), 74);
        s.render = 255;
        assert_eq!(s.render_cells(74), MAX_RENDER_CELLS);
        s.fog = 1;
        assert_eq!(s.render_cells(74), 74);
    }

    #[test]
    fn bounded_flee_is_opt_in_and_round_trips() {
        assert_eq!(PcSettings::default().bounded_flee, 0);
        assert_eq!(PcSettings::parse("bounded_flee = 1\n").bounded_flee, 1);
    }

    #[test]
    fn classic_filter_is_opt_in_and_parses() {
        assert_eq!(PcSettings::default().classic_filter, 0);
        assert_eq!(PcSettings::parse("classic_filter = 1\n").classic_filter, 1);
    }

    #[test]
    fn pretty_underwater_is_on_by_default_and_round_trips() {
        assert_eq!(PcSettings::default().pretty_underwater, 1);
        assert_eq!(
            PcSettings::parse("pretty_underwater = 0\n").pretty_underwater,
            0
        );
        assert_eq!(PcSettings::parse("").pretty_underwater, 1);
    }

    #[test]
    fn pitch_black_night_is_on_by_default_and_round_trips() {
        let d = PcSettings::default();
        assert_eq!(d.pitch_black_night, 1);
        let off = PcSettings::parse("pitch_black_night = 0\n");
        assert_eq!(off.pitch_black_night, 0);
        assert_eq!(PcSettings::parse(&off.to_text()), off);
        assert_eq!(PcSettings::parse("").pitch_black_night, 1);
    }

    #[test]
    fn modern_graphics_are_opt_in_and_round_trip() {
        let d = PcSettings::parse("blood = 1\n");
        assert_eq!(d, PcSettings::default());
        assert_eq!(
            (d.modern_waves, d.modern_water_tint, d.modern_sky_glow),
            (0, 0, 0)
        );
        assert_eq!(
            (d.modern_reflections, d.modern_fog_glow, d.modern_underwater),
            (0, 0, 0)
        );
        for key in [
            "modern_waves",
            "modern_water_tint",
            "modern_sky_glow",
            "overhauled_graphics",
            "pretty_water",
            "modern_fog_glow",
            "desaturated_night",
            "original_underwater_fog",
            "modern_underwater",
        ] {
            let on = PcSettings::parse(&format!("{key} = 1\n"));
            assert_ne!(on, d, "{key}");
            assert_eq!(PcSettings::parse(&on.to_text()), on, "{key}");
        }
    }

    #[test]
    fn overhauled_graphics_loads_from_either_key_and_saves_the_new_one() {
        for text in ["rt_mode = 1\n", "overhauled_graphics = 1\n"] {
            assert_eq!(PcSettings::parse(text).rt_mode, 1, "{text}");
        }
        // The new key wins, in either order.
        for text in [
            "rt_mode = 1\noverhauled_graphics = 0\n",
            "overhauled_graphics = 0\nrt_mode = 1\n",
        ] {
            assert_eq!(PcSettings::parse(text).rt_mode, 0, "{text}");
        }
        let saved = PcSettings::parse("rt_mode = 1\n").to_text();
        assert!(saved.lines().any(|l| l == "overhauled_graphics = 1"));
        assert!(!saved.lines().any(|l| l.starts_with("rt_mode")));
    }

    #[test]
    fn pretty_water_loads_from_either_key_and_saves_the_new_one() {
        for text in ["modern_reflections = 1\n", "pretty_water = 1\n"] {
            assert_eq!(PcSettings::parse(text).modern_reflections, 1, "{text}");
        }
        // The new key wins, in either order.
        for text in [
            "modern_reflections = 1\npretty_water = 0\n",
            "pretty_water = 0\nmodern_reflections = 1\n",
        ] {
            assert_eq!(PcSettings::parse(text).modern_reflections, 0, "{text}");
        }
        for old in [0, 1] {
            let saved = PcSettings::parse(&format!("modern_reflections = {old}\n")).to_text();
            assert!(saved.lines().any(|l| l == format!("pretty_water = {old}")));
            assert!(!saved.lines().any(|l| l.starts_with("modern_reflections")));
        }
    }

    #[test]
    fn large_menu_text_is_opt_in_for_existing_settings() {
        assert_eq!(PcSettings::parse("dhc_terminal = 1\n").dhc_large_menu, 0);
        let on = PcSettings::parse("dhc_large_menu = 1\n");
        assert_eq!(on.dhc_large_menu, 1);
        assert_eq!(PcSettings::parse(&on.to_text()), on);
    }

    #[test]
    fn high_end_view_is_opt_in_and_reaches_the_whole_map() {
        let mut s = PcSettings::parse("render_distance = 255\n");
        assert_eq!(s.high_end_view, 0);
        assert_eq!(s.render_cells(74), MAX_RENDER_CELLS);
        s = PcSettings::parse("render_distance = 255\nhigh_end_view = 1\n");
        assert_eq!(s.render_cells(74), HIGH_END_RENDER_CELLS);
        s.render = 0;
        assert_eq!(s.render_cells(74), 74);
    }

    #[test]
    fn the_terminal_theme_round_trips_and_stays_in_range() {
        assert_eq!(PcSettings::default().dhc_theme, 0);
        let s = PcSettings::parse("dhc_theme = 3\n");
        assert_eq!(s.dhc_theme, 3);
        assert_eq!(PcSettings::parse(&s.to_text()).dhc_theme, 3);
        assert_eq!(PcSettings::parse("dhc_theme = 99\n").dhc_theme, 4);
    }
}

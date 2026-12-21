//! The options screen: game, video, mouse and key rows.

use super::*;
pub(super) use crate::settings_touch::{
    ROW_COLOUR, ROW_FIRE, ROW_LEFTY, ROW_LOOK_INVERT, ROW_LOOK_SPEED, ROW_TAP_JUMP,
};

/// Options panel rows.
#[derive(Debug, Clone, Copy)]
pub(super) enum Opt {
    Slider(&'static str, fn(&mut Save) -> &mut i32),
    Toggle(&'static str, [&'static str; 2], fn(&mut Save) -> &mut i32),
    /// A slider for a PC-only setting (`settings::PcSettings`).
    PcSlider(&'static str, fn(&mut PcSettings) -> &mut i32),
    /// An on/off PC-only setting.
    PcToggle(&'static str, fn(&mut PcSettings) -> &mut i32),
    /// Removes every trophy not locked (asked first: a second click).
    ClearTrophies,
    /// Android only: opens the "Get from PC" download screen.
    GetFromPc,
    /// Runs a benchmark pass (PC and Android; asks twice, not over a hunt).
    Benchmark(crate::benchmark::Pass),
    /// A group's heading over the rows after it; not a setting.
    Header(&'static str),
}

pub(super) const GAME_OPTS: [Opt; 40] = [
    Opt::Slider("Aggressiveness", |s| &mut s.options.agres),
    Opt::Slider("Density", |s| &mut s.options.dens),
    Opt::Slider("Sensitivity", |s| &mut s.options.sens),
    Opt::Toggle("Measurement", ["Metric", "US"], |s| &mut s.options.sys),
    Opt::PcToggle("Blood", |p| &mut p.blood),
    Opt::PcToggle("Death animation", |p| &mut p.death_anim),
    Opt::PcToggle("All dinos huntable", |p| &mut p.all_huntable),
    Opt::PcToggle("Allow all dinos to be trophies", |p| &mut p.all_trophies),
    Opt::PcSlider("Total number of secret dinos on map", |p| {
        &mut p.secret_dinos
    }),
    Opt::PcToggle("Dynamic time", |p| &mut p.dynamic_time),
    Opt::PcToggle("Pitch black night", |p| &mut p.pitch_black_night),
    Opt::PcToggle("Map puts the gun away", |p| &mut p.map_holsters),
    Opt::PcToggle("Multi ammo", |p| &mut p.multi_ammo),
    Opt::PcToggle("Advanced observer mode", |p| &mut p.advanced_observer),
    Opt::PcToggle("Water animals on radar", |p| &mut p.radar_water),
    Opt::PcToggle("Show secret dinosaurs on radar", |p| &mut p.secret_radar),
    Opt::PcToggle(HARDCORE_SURVIVAL, |p| &mut p.hardcore_survival),
    Opt::PcToggle("Fire reloads when empty", |p| &mut p.fire_reloads_empty),
    Opt::PcToggle(RIFLE_SWAY, |p| &mut p.rifle_sway),
    Opt::PcToggle(AMMO_COUNT, |p| &mut p.ammo_count),
    Opt::PcToggle(HIDE_HUD, |p| &mut p.hide_hud),
    Opt::PcToggle(CROSSHAIR_DOT, |p| &mut p.crosshair_dot),
    Opt::PcToggle(KILL_CARD, |p| &mut p.kill_card),
    Opt::PcToggle(NO_TRANQ_STAMP, |p| &mut p.no_tranq_stamp),
    Opt::PcToggle(ROW_LEFTY, |p| &mut p.touch.lefty),
    Opt::PcToggle(ROW_FIRE, |p| &mut p.touch.fire),
    Opt::PcToggle(ROW_TAP_JUMP, |p| &mut p.touch.tap_jump),
    Opt::PcSlider(ROW_LOOK_SPEED, |p| &mut p.touch.look_speed),
    Opt::PcToggle(ROW_LOOK_INVERT, |p| &mut p.touch.look_invert),
    Opt::PcToggle(ROW_COLOUR, |p| &mut p.touch.colour),
    Opt::PcToggle("Pause weapon / call pickers", |p| &mut p.pause_pickers),
    Opt::PcToggle(DHC_TERMINAL, |p| &mut p.dhc_terminal),
    Opt::PcToggle("DHC OS CRT effects", |p| &mut p.dhc_crt),
    Opt::PcToggle("DHC OS sounds", |p| &mut p.dhc_beeps),
    Opt::PcToggle(DHC_THEME, |p| &mut p.dhc_theme),
    Opt::PcToggle(DHC_MODELS, |p| &mut p.dhc_models),
    Opt::PcToggle(ADVANCED_DHC_UI, |p| &mut p.dhc_advanced),
    Opt::PcToggle("Remember last hunt", |p| &mut p.remember_hunt),
    Opt::GetFromPc,
    Opt::ClearTrophies,
];

/// The switch that turns off the instance's Hardcore survival: shown only
/// when the instance offers it (the launcher's survival setup).
pub(super) const HARDCORE_SURVIVAL: &str = crate::survival_setup::HARDCORE_SURVIVAL;

/// The rifle sway switch: shown only in a game built from the Android APK,
/// whose original has no sway (`instance_rules::apk_base`).
pub(super) const RIFLE_SWAY: &str = crate::instance_rules::RIFLE_SWAY;

/// Bullet pictures or a count: shown only in an APK-based game.
pub(super) const AMMO_COUNT: &str = crate::instance_rules::AMMO_COUNT;

/// Hides the HUD over a hunt but the way to the menu (not instance-locked:
/// a presentation choice, like the ammunition count).
pub(super) const HIDE_HUD: &str = "Hide HUD (menu only)";

/// A small dot at the view's middle, in every look (the HUD's hide switch
/// hides it too).
pub(super) const CROSSHAIR_DOT: &str = "Crosshair dot";

/// What a kill puts up in a hunt: nothing, the kill notice or the trophy
/// plaque (steps through the words of `settings_touch::choices`).
pub(crate) const KILL_CARD: &str = "Kill confirmation";

/// Leaves the red "Tranquilized" stamp off a tranquilized kill's plaque.
pub(crate) const NO_TRANQ_STAMP: &str = "Disable tranq notice";

/// The terminal's switch (its rows are hidden in Play Vanilla).
pub(super) const DHC_TERMINAL: &str = "DHC OS terminal";

/// The terminal's colour theme: steps through `palette::THEMES`.
pub(crate) const DHC_THEME: &str = "DHC OS colour theme";

/// The theme words, in the order of `palette::THEMES`.
pub(crate) const THEME_NAMES: [&str; 5] = c2_core::dhc::theme::NAMES;

/// The field manual's 3D specimens (off: the pictures).
pub(super) const DHC_MODELS: &str = "DHC OS 3D specimens";

/// The Advanced DHC OS UI's switch: shown only while the terminal is on,
/// and hidden when the instance fixes it on (the launcher's Always On).
pub(super) const ADVANCED_DHC_UI: &str = crate::instance_rules::ADVANCED_DHC_UI;

/// The terminal's compact sizes: on the PC the only way, on Android a way
/// to force them on a large screen (only the DHC OS tab lists the row;
/// `option_rows::game_rows`).
pub(super) const LARGE_MENU: Opt =
    Opt::PcToggle("DHC OS large menu text", |p| &mut p.dhc_large_menu);

/// Whether row `name` belongs to the DHC OS settings (their own tab in
/// the terminal's look).
pub(super) fn is_dhc_row(name: &str) -> bool {
    name.starts_with("DHC OS") || name == ADVANCED_DHC_UI
}

/// Experimental on Android: phones vary far more than PCs.
pub(super) const HIGH_END_VIEW: &str = if cfg!(target_os = "android") {
    "High-end view (experimental)"
} else {
    "High-end view"
};

/// The heading of the looks taken from the modernized Modder's Edition,
/// each its own switch, all off by default.
pub(super) const MODERN_GRAPHICS: &str = "Modern graphics";
/// The heading over the benchmark rows.
pub(super) const BENCHMARK: &str = "Benchmark";

/// The original's "3D shadows": animals' and the hunter's body's, kept in
/// the hunter's save.
pub(super) const SHADOWS: &str = "3D shadows";

/// The Android-only Resolution row (the phone scales the frame up).
pub const RESOLUTION: &str = "Resolution";

#[cfg(not(target_os = "android"))]
pub(super) const VIDEO_OPTS: [Opt; 25] = [
    Opt::Slider("View range", |s| &mut s.options.view_r),
    Opt::PcSlider("Render distance", |p| &mut p.render),
    Opt::Slider("Brightness", |s| &mut s.options.brightness),
    Opt::PcSlider("Foliage distance", |p| &mut p.model_distance),
    Opt::PcToggle("Mobile radar", |p| &mut p.map_mobile),
    Opt::PcToggle("Map: where you look", |p| &mut p.map_heading),
    Opt::PcToggle("Map zoom / pan", |p| &mut p.map_zoom),
    Opt::PcToggle("Teleport (map)", |p| &mut p.teleport),
    Opt::PcToggle(HIGH_END_VIEW, |p| &mut p.high_end_view),
    Opt::PcToggle("Pretty underwater view", |p| &mut p.pretty_underwater),
    Opt::PcToggle("Original underwater fog", |p| {
        &mut p.original_underwater_fog
    }),
    Opt::PcToggle("Classic texture filter", |p| &mut p.classic_filter),
    Opt::Toggle(SHADOWS, ["Off", "On"], |s| &mut s.options.shadows),
    Opt::PcToggle("Bounded fleeing", |p| &mut p.bounded_flee),
    Opt::Header(MODERN_GRAPHICS),
    Opt::PcToggle("Animated waves", |p| &mut p.modern_waves),
    Opt::PcToggle("Water depth tint", |p| &mut p.modern_water_tint),
    Opt::PcToggle("Sun and moon glow", |p| &mut p.modern_sky_glow),
    Opt::PcToggle("Water reflections", |p| &mut p.modern_reflections),
    Opt::PcToggle("Sun through fog", |p| &mut p.modern_fog_glow),
    Opt::PcToggle("Desaturated night", |p| &mut p.desaturated_night),
    Opt::PcToggle("Underwater effects", |p| &mut p.modern_underwater),
    Opt::Header(BENCHMARK),
    Opt::Benchmark(crate::benchmark::Pass::Fast),
    Opt::Benchmark(crate::benchmark::Pass::Full),
];

#[cfg(target_os = "android")]
pub(super) const VIDEO_OPTS: [Opt; 26] = [
    Opt::Slider("View range", |s| &mut s.options.view_r),
    Opt::PcSlider("Render distance", |p| &mut p.render),
    Opt::Slider("Brightness", |s| &mut s.options.brightness),
    Opt::PcSlider("Foliage distance", |p| &mut p.model_distance),
    Opt::PcToggle("Mobile radar", |p| &mut p.map_mobile),
    Opt::PcToggle("Map: where you look", |p| &mut p.map_heading),
    Opt::PcToggle("Map zoom / pan", |p| &mut p.map_zoom),
    Opt::PcToggle("Teleport (map)", |p| &mut p.teleport),
    Opt::PcToggle(HIGH_END_VIEW, |p| &mut p.high_end_view),
    Opt::PcToggle("Pretty underwater view", |p| &mut p.pretty_underwater),
    Opt::PcToggle("Original underwater fog", |p| {
        &mut p.original_underwater_fog
    }),
    Opt::PcToggle("Classic texture filter", |p| &mut p.classic_filter),
    Opt::Toggle(SHADOWS, ["Off", "On"], |s| &mut s.options.shadows),
    Opt::PcToggle("Bounded fleeing", |p| &mut p.bounded_flee),
    Opt::PcSlider(RESOLUTION, |p| &mut p.render_scale),
    Opt::Header(MODERN_GRAPHICS),
    Opt::PcToggle("Animated waves", |p| &mut p.modern_waves),
    Opt::PcToggle("Water depth tint", |p| &mut p.modern_water_tint),
    Opt::PcToggle("Sun and moon glow", |p| &mut p.modern_sky_glow),
    Opt::PcToggle("Water reflections", |p| &mut p.modern_reflections),
    Opt::PcToggle("Sun through fog", |p| &mut p.modern_fog_glow),
    Opt::PcToggle("Desaturated night", |p| &mut p.desaturated_night),
    Opt::PcToggle("Underwater effects", |p| &mut p.modern_underwater),
    Opt::Header(BENCHMARK),
    Opt::Benchmark(crate::benchmark::Pass::Fast),
    Opt::Benchmark(crate::benchmark::Pass::Full),
];

pub(super) const MOUSE_OPTS: [Opt; 3] = [
    Opt::Slider("Mouse sensitivity", |s| &mut s.options.mouse_sens),
    Opt::Toggle("Reverse mouse", ["Off", "On"], |s| {
        &mut s.options.reverse_mouse
    }),
    Opt::PcToggle("Button hints", |p| &mut p.hints),
];

/// A PC toggle row's value after a click: the next, back to the first
/// after the last (most are On and Off; a few have more words).
pub(super) fn toggle_next(label: &str, v: i32) -> i32 {
    match crate::settings_touch::choices(label) {
        Some(c) => (v + 1) % c.len() as i32,
        None => i32::from(v == 0),
    }
}

/// A PC toggle row's value as words.
pub(super) fn toggle_word(label: &str, v: i32) -> &'static str {
    match crate::settings_touch::choices(label) {
        Some(c) => c.get(v.max(0) as usize).copied().unwrap_or(c[0]),
        None => ["Off", "On"][usize::from(v != 0)],
    }
}

/// Bindable actions, in `KeyMap` order.
/// Picks one binding out of the key map.
pub(super) type KeyField = fn(&mut KeyMap) -> &mut i32;

/// Picks one PC-only key out of the settings.
pub(super) type PcKeyField = fn(&mut PcSettings) -> &mut i32;

/// Where a bindable action's key is kept.
#[derive(Clone, Copy)]
pub(super) enum Slot {
    /// The hunter's key map, the original's table (in the save).
    Key(KeyField),
    /// A PC-only key kept in `PcSettings` (hide HUD, dismiss the kill
    /// card, ...), outside the save; the second is the default.
    Pc(PcKeyField, fn(&PcSettings) -> i32),
}

/// How many of `ACTIONS` this build lists: the last ones are the PC
/// keyboard's, so the Android build leaves them out; the dodge's, the
/// last, is listed only when the instance enables the knife.
pub(super) fn action_count() -> usize {
    count_with(crate::instance_rules::get().hunt.knife)
}

fn count_with(knife: bool) -> usize {
    if cfg!(target_os = "android") {
        ACTIONS.len() - PC_ONLY_KEYS
    } else if knife {
        ACTIONS.len()
    } else {
        ACTIONS.len() - 1
    }
}

/// The room under the key rows on the original screen: the mouse rows and
/// a gap.
const KEYS_TAIL: f32 = 12.0 + 3.0 * OPT_ROW;

/// A key row's height on the original screen: 17 at most, less as more
/// rows are listed (`rows`, the Controls row included) so all of them and
/// the mouse rows fit the keys panel.
fn key_row_for(rows: usize) -> f32 {
    ((KEYS_PANEL.3 - KEYS_TAIL) / rows as f32).clamp(14.0, 17.0)
}

/// The Controls row's switch: the CONTROLS tab lists the keyboard's keys or
/// the controller's buttons (steps through `settings_touch::choices`).
pub(crate) const CONTROLS_LIST: &str = "Controls";
pub(super) const CONTROLS_MODE: Opt = Opt::PcToggle(CONTROLS_LIST, |p| &mut p.pad_controls);

/// How many rows the CONTROLS tab lists under its Controls row: the
/// controller's buttons or the keyboard's keys.
pub(super) fn control_count(pc: &PcSettings) -> usize {
    if pc.pad_controls != 0 {
        c2_pad::Action::ALL.len()
    } else {
        action_count()
    }
}

/// Binding row `i`'s label.
pub(super) fn control_label(pc: &PcSettings, i: usize) -> &'static str {
    if pc.pad_controls != 0 {
        c2_pad::Action::ALL[i].name()
    } else {
        ACTIONS[i].0
    }
}

/// The trailing `ACTIONS` rows kept in `PcSettings`.
const PC_ONLY_KEYS: usize = 9;

pub(super) const ACTIONS: [(&str, Slot); 26] = [
    ("Forward", Slot::Key(|k| &mut k.forward)),
    ("Backward", Slot::Key(|k| &mut k.backward)),
    ("Look up", Slot::Key(|k| &mut k.up)),
    ("Look down", Slot::Key(|k| &mut k.down)),
    ("Turn left", Slot::Key(|k| &mut k.left)),
    ("Turn right", Slot::Key(|k| &mut k.right)),
    ("Fire", Slot::Key(|k| &mut k.fire)),
    ("Get weapon", Slot::Key(|k| &mut k.show)),
    ("Step left", Slot::Key(|k| &mut k.strafe_left)),
    ("Step right", Slot::Key(|k| &mut k.strafe_right)),
    ("Strafe", Slot::Key(|k| &mut k.strafe)),
    ("Jump", Slot::Key(|k| &mut k.jump)),
    ("Run", Slot::Key(|k| &mut k.run)),
    ("Crouch", Slot::Key(|k| &mut k.crouch)),
    ("Call", Slot::Key(|k| &mut k.call)),
    ("Change call", Slot::Key(|k| &mut k.change_call)),
    ("Binoculars", Slot::Key(|k| &mut k.binoculars)),
    (
        "Hide HUD",
        Slot::Pc(|p| &mut p.hide_hud_key, |d| d.hide_hud_key),
    ),
    (
        "Dismiss kill card",
        Slot::Pc(|p| &mut p.dismiss_key, |d| d.dismiss_key),
    ),
    (
        "Flashlight beam",
        Slot::Pc(|p| &mut p.beam_key, |d| d.beam_key),
    ),
    (
        "Swap ammo / stop time",
        Slot::Pc(|p| &mut p.swap_key, |d| d.swap_key),
    ),
    (
        "Fly (observer)",
        Slot::Pc(|p| &mut p.fly_key, |d| d.fly_key),
    ),
    (
        "Reload / Rack",
        Slot::Pc(|p| &mut p.reload_key, |d| d.reload_key),
    ),
    ("Map", Slot::Pc(|p| &mut p.map_key, |d| d.map_key)),
    (
        "Call ship / Escape",
        Slot::Pc(|p| &mut p.ship_key, |d| d.ship_key),
    ),
    // Last: listed only when the instance enables the knife.
    (
        "Dodge (knife)",
        Slot::Pc(|p| &mut p.dodge_key, |d| d.dodge_key),
    ),
];

impl Menu {
    /// How far right of a key row's left edge its key name starts, at text
    /// size `px`: `base`, or past the widest listed label when that is
    /// longer ("Swap ammo / stop time" would run into the key's name).
    pub(super) fn key_value_offset(&self, px: f32, base: f32) -> f32 {
        let widest = (0..control_count(&self.pc))
            .map(|i| self.text_width(px, control_label(&self.pc, i)))
            .fold(0.0, f32::max);
        base.max(widest + 12.0)
    }

    /// Binding row `i`'s key or button as words (`keys`: the hunter's key
    /// map).
    pub(super) fn control_value(&self, i: usize, keys: &mut KeyMap) -> String {
        if self.pc.pad_controls != 0 {
            self.pc
                .pad_map
                .button_of(c2_pad::Action::ALL[i])
                .name()
                .into()
        } else {
            keys::name(self.key_of(i, keys))
        }
    }

    /// A key row's height with the rows now listed.
    pub(super) fn key_row(&self) -> f32 {
        key_row_for(control_count(&self.pc) + 1)
    }

    /// The key bound to action `a` (`keys`: the hunter's key map).
    pub(super) fn key_of(&self, a: usize, keys: &mut KeyMap) -> i32 {
        match ACTIONS[a].1 {
            Slot::Key(f) => *f(keys),
            Slot::Pc(f, _) => *f(&mut self.pc.clone()),
        }
    }

    /// Binds action `a` to `vk`.
    fn set_key(&mut self, a: usize, vk: i32) {
        match ACTIONS[a].1 {
            Slot::Key(f) => {
                if let Some(s) = self.me_mut() {
                    *f(&mut s.options.keys) = vk;
                }
            }
            Slot::Pc(f, _) => *f(&mut self.pc) = vk,
        }
    }

    /// Leaving the options opened over a hunt: the PC settings are kept and
    /// the hunt told ([`Menu::settings_done`]); the hunter's save is the
    /// hunt's to write. False in the main menu's options.
    pub(super) fn finish_settings(&mut self) -> bool {
        if !self.settings_only {
            return false;
        }
        self.pc.store();
        self.drag = None;
        self.binding = None;
        self.settings_done = true;
        true
    }

    /// The option rows of each panel with their rectangles.
    pub(super) fn option_rows(&self) -> Vec<(Opt, Rect)> {
        if self.terminal_style() {
            return self.term_option_rows();
        }
        let mut out = Vec::new();
        let (game, video) = (
            option_scroll::shown(&GAME_OPTS, &self.pc, self.settings_only),
            option_scroll::shown(&VIDEO_OPTS, &self.pc, self.settings_only),
        );
        for (panel, opts) in [(GAME_PANEL, &game[..]), (VIDEO_PANEL, &video[..])] {
            let first = if panel == GAME_PANEL {
                self.game_scroll.first
            } else {
                self.video_scroll.first
            };
            out.extend(option_scroll::visible_rows(opts, panel, first));
        }
        let rows = control_count(&self.pc) + 1;
        let y0 = KEYS_PANEL.1 + rows as f32 * self.key_row() + 12.0;
        out.push((
            CONTROLS_MODE,
            (KEYS_PANEL.0, KEYS_PANEL.1, KEYS_PANEL.2, self.key_row()),
        ));
        for (i, o) in MOUSE_OPTS.iter().enumerate() {
            out.push((
                *o,
                (KEYS_PANEL.0, y0 + i as f32 * OPT_ROW, KEYS_PANEL.2, OPT_ROW),
            ));
        }
        out
    }

    /// The key-binding rows (index into `ACTIONS`) with their rectangles:
    /// the CONTROLS tab's in the terminal's look (none while the pad's
    /// layout shows there), else the keys panel.
    pub(super) fn key_rows(&self) -> Vec<(usize, Rect)> {
        if self.terminal_style() {
            return self.term_key_rows();
        }
        let row = self.key_row();
        (0..control_count(&self.pc))
            .map(|i| {
                // The Controls row is the first.
                let y = KEYS_PANEL.1 + (i + 1) as f32 * row;
                (i, (KEYS_PANEL.0, y, KEYS_PANEL.2, row))
            })
            .collect()
    }

    pub(super) fn slider_value(&self, r: Rect) -> Option<i32> {
        let (x, _) = self.cursor?;
        let x0 = r.0 + r.2 - 128.0 - 8.0;
        Some((((x - x0 - 4.0) / 120.0) * 255.0).clamp(0.0, 255.0) as i32)
    }

    /// The key binding waiting for action `a`'s key: the next key or mouse
    /// button, Escape keeping the old one. A finger and the pad are never
    /// the key: on the terminal's panel a finger answers only its Cancel
    /// button, on the original screen a new touch cancels.
    fn update_binding(&mut self, a: usize, input: &Input) {
        let term = self.terminal_style();
        if self.pc.pad_controls != 0 {
            self.update_pad_binding(a, input, term);
            return;
        }
        if input.pressed(KeyCode::Escape) || term && self.tapped(terminal::BIND_CANCEL) {
            self.binding = None;
            return;
        }
        // A press on Cancel is not the mouse button wanted.
        if term && input.clicked && inside(self.cursor, terminal::BIND_CANCEL) {
            return;
        }
        if !input.taps.is_empty() && !term {
            self.binding = None;
        }
        if input.touching() || input.from_pad {
            return;
        }
        let vk = if input.clicked && input.cursor.is_some() {
            Some(keys::VK_LBUTTON)
        } else if input.right_clicked {
            Some(keys::VK_RBUTTON)
        } else {
            input.last_pressed.and_then(keys::vk_of)
        };
        if let Some(vk) = vk {
            self.set_key(a, vk);
            self.binding = None;
        }
    }

    /// The controller binding waiting for action `a`'s button: the next
    /// one pressed, which takes the action (swapping with the button that
    /// did it). The keyboard, a click or a touch cancels: the pad's own
    /// buttons are the ones to bind.
    fn update_pad_binding(&mut self, a: usize, input: &Input, term: bool) {
        let cancelled = input.pressed(KeyCode::Escape)
            || (term && self.tapped(terminal::BIND_CANCEL))
            || (!term && !input.taps.is_empty());
        if cancelled {
            self.binding = None;
            return;
        }
        if let Some(b) = input.pad.button {
            self.pc.pad_map.bind(c2_pad::Action::ALL[a], b);
            self.pc.publish();
            self.binding = None;
        }
    }

    pub(super) fn update_options(&mut self, input: &Input, region: u8) {
        if let Some(a) = self.binding {
            self.update_binding(a, input);
            return;
        }
        if self.terminal_style() {
            self.update_term_options(input);
            return;
        }
        if self.kit.is_some() {
            self.update_kit_options(input);
            return;
        }
        if input.pressed(KeyCode::Escape) || (input.clicked && region == 4) {
            if self.finish_settings() {
                return;
            }
            self.store_me();
            self.pc.store();
            self.go_home();
            return;
        }
        if !input.mouse_down {
            self.drag = None;
        }
        self.scroll_options(input, false);
        let rows = self.option_rows();
        if input.clicked {
            let on_clear = rows
                .iter()
                .any(|(o, r)| matches!(o, Opt::ClearTrophies) && inside(self.cursor, *r));
            if on_clear {
                if self.clear_armed {
                    if let Some(s) = self.me_mut() {
                        c2_core::profile::clear_unlocked(s);
                    }
                    self.store_me();
                }
                self.clear_armed = !self.clear_armed;
                return;
            }
            self.clear_armed = false;
            self.bench_armed = None;
            for (i, r) in self.key_rows() {
                if inside(self.cursor, r) {
                    self.binding = Some(i);
                    return;
                }
            }
            for (o, r) in &rows {
                if !inside(self.cursor, *r) {
                    continue;
                }
                match o {
                    Opt::Slider(..) | Opt::PcSlider(..) => self.drag = Some(*o),
                    Opt::Toggle(_, _, f) => {
                        if let Some(s) = self.me_mut() {
                            let v = f(s);
                            *v = i32::from(*v == 0);
                        }
                    }
                    Opt::PcToggle(name, f) => {
                        let v = f(&mut self.pc);
                        *v = toggle_next(name, *v);
                        self.offer_animals();
                    }
                    Opt::GetFromPc => {
                        self.store_me();
                        self.pc.store();
                        self.open_from_pc = true;
                    }
                    Opt::Benchmark(pass) => self.benchmark_press(*pass),
                    Opt::ClearTrophies | Opt::Header(_) => {}
                }
            }
        }
        if let Some(Opt::PcSlider(name, f)) = self.drag {
            let r = rows.iter().find_map(|(o, r)| match o {
                Opt::PcSlider(n, _) if *n == name => Some(*r),
                _ => None,
            });
            if let Some(v) = r.and_then(|r| self.slider_value(r)) {
                *f(&mut self.pc) = v;
            }
        }
        if let Some(Opt::Slider(name, f)) = self.drag {
            let r = rows.iter().find_map(|(o, r)| match o {
                Opt::Slider(n, _) if *n == name => Some(*r),
                _ => None,
            });
            if let Some(v) = r.and_then(|r| self.slider_value(r)) {
                if let Some(s) = self.me_mut() {
                    *f(s) = v;
                }
            }
        }
    }

    /// A toggle row: the label, and the value at the value column, or
    /// pulled left to end inside the panel when its words are long; the
    /// label shrinks to the room left so the two never overlap.
    fn toggle_row(
        &self,
        out: &mut Vec<Sprite>,
        r: Rect,
        label_c: [f32; 4],
        value_c: [f32; 4],
        name: &str,
        value: &str,
    ) {
        let vw = self.text_width(12.0, value);
        let vx = (r.0 + SLIDER_X).min(r.0 + r.2 - 6.0 - vw);
        let room = vx - r.0 - 6.0;
        let lw = self.text_width(12.0, name);
        let px = if lw > room {
            (12.0 * room / lw).max(7.0)
        } else {
            12.0
        };
        self.text(out, r.0, r.1 + 4.0 + (12.0 - px) / 2.0, px, label_c, name);
        self.text(out, vx, r.1 + 4.0, 12.0, value_c, value);
    }

    pub(super) fn draw_options(&self, out: &mut Vec<Sprite>, region: u8) {
        if self.terminal_style() {
            self.draw_term_options(out);
            return;
        }
        let (label_c, hover_c, value_c) = ([0.85, 0.7, 0.5, 1.0], SAND, SAND);
        self.board(out, &self.options, &[region]);
        if self.kit.is_some() {
            self.draw_kit_options(out);
            return;
        }
        let Some(s) = self.me() else { return };
        let mut copy = s.clone();
        self.draw_option_scroll(out, false);
        let slider = |out: &mut Vec<Sprite>, x0: f32, y: f32, v: i32| {
            self.image_native(out, self.slider, x0, y);
            let kx = x0 + 4.0 + v.clamp(0, 255) as f32 * 120.0 / 255.0 - 4.0;
            self.image_native(out, self.knob, kx, y + 1.0);
        };
        for (o, r) in self.option_rows() {
            let hover = inside(self.cursor, r);
            let color = if hover { hover_c } else { label_c };
            match o {
                Opt::Header(name) => self.text(out, r.0, r.1 + 4.0, 12.0, value_c, name),
                Opt::Slider(name, f) => {
                    self.text(out, r.0, r.1 + 4.0, 12.0, color, name);
                    let v = *f(&mut copy);
                    let x0 = r.0 + r.2 - 128.0 - 8.0;
                    slider(out, x0, r.1 + 4.0, v);
                }
                Opt::PcSlider(name, f) => {
                    let secret = name == "Total number of secret dinos on map";
                    self.text(
                        out,
                        r.0,
                        r.1 + 4.0,
                        if secret { 10.0 } else { 12.0 },
                        color,
                        name,
                    );
                    let v = *f(&mut self.pc.clone());
                    let slider_y = r.1 + if secret { 20.0 } else { 4.0 };
                    if secret {
                        let value = if v == 0 {
                            "Off (selected dinos only)".into()
                        } else {
                            v.to_string()
                        };
                        self.text(out, r.0, slider_y, 10.0, value_c, &value);
                    }
                    let x0 = r.0 + r.2 - 128.0 - 8.0;
                    slider(out, x0, slider_y, v);
                }
                Opt::Toggle(name, labels, f) => {
                    let v = labels[usize::from(*f(&mut copy) != 0)];
                    self.toggle_row(out, r, color, value_c, name, v);
                }
                Opt::PcToggle(name, f) => {
                    let v = toggle_word(name, *f(&mut self.pc.clone()));
                    self.toggle_row(out, r, color, value_c, name, v);
                }
                Opt::GetFromPc => self.text(out, r.0, r.1 + 4.0, 12.0, color, "Get game from PC"),
                Opt::Benchmark(pass) => {
                    let (t, c) = self.benchmark_row(pass, color);
                    self.text(out, r.0, r.1 + 4.0, 12.0, c, &t);
                }
                Opt::ClearTrophies => {
                    let n = copy
                        .bodies
                        .iter()
                        .filter(|b| b.ctype != 0 && !b.locked())
                        .count();
                    let t = if self.clear_armed {
                        format!("Click again: remove {n}")
                    } else {
                        "Remove unlocked trophies".into()
                    };
                    let c = if self.clear_armed { PICKED } else { color };
                    self.text(out, r.0, r.1 + 4.0, 12.0, c, &t);
                }
            }
        }
        let value_dx = self.key_value_offset(12.0, 170.0);
        for (i, r) in self.key_rows() {
            let name = control_label(&self.pc, i);
            let y = r.1;
            let hover = inside(self.cursor, r);
            let color = if hover { hover_c } else { label_c };
            self.text(out, r.0, y + 4.0, 12.0, color, name);
            let key = if self.binding == Some(i) {
                if self.pc.pad_controls != 0 {
                    "press a button...".to_string()
                } else {
                    "press a key...".to_string()
                }
            } else {
                self.control_value(i, &mut copy.options.keys)
            };
            let kc = if self.binding == Some(i) {
                PICKED
            } else {
                value_c
            };
            self.text(out, r.0 + value_dx, y + 4.0, 12.0, kc, &key);
        }
    }
}

impl Menu {
    /// A benchmark row pressed: the first press asks, the second starts it
    /// (the settings are kept first, the run replaces the menu).
    pub(super) fn benchmark_press(&mut self, pass: crate::benchmark::Pass) {
        if self.bench_armed == Some(pass) {
            self.bench_armed = None;
            self.store_me();
            self.pc.store();
            self.start_bench = Some(pass);
        } else {
            self.bench_armed = Some(pass);
        }
    }

    /// The run of `pass` on this game, as the scene that replaces the menu.
    pub(super) fn benchmark_scene(&self, pass: crate::benchmark::Pass) -> crate::scene::MakeScene {
        let game_dir = self.game_dir.clone();
        let reg = self.me().map_or(0, |s| s.reg_number);
        Box::new(move |gpu| {
            let (areas, fallback_areas) =
                crate::benchmark::pick_areas(&game_dir.join("HUNTDAT").join("AREAS"));
            anyhow::ensure!(!areas.is_empty(), "the game has no areas to run");
            let out =
                crate::benchmark::scene::new_run_dir(&crate::save::data_dir().join("benchmarks"))?;
            let cfg = crate::benchmark::scene::Config {
                game_dir,
                reg,
                pass,
                areas,
                fallback_areas,
                measure_s: crate::benchmark::MEASURE_S,
                shots_only: false,
                out_dir: out,
            };
            let capped = cfg!(target_os = "android");
            Ok(Box::new(crate::benchmark::scene::BenchScene::new(
                gpu, cfg, None, capped,
            )) as Box<dyn crate::scene::Scene>)
        })
    }

    /// A benchmark row's words and colour.
    pub(super) fn benchmark_row(
        &self,
        pass: crate::benchmark::Pass,
        color: [f32; 4],
    ) -> (String, [f32; 4]) {
        if self.bench_armed == Some(pass) {
            (format!("Click again to start: {}", pass.label()), PICKED)
        } else {
            (pass.label().to_string(), color)
        }
    }
}

#[cfg(test)]
mod key_panel_tests {
    use super::*;

    /// Every listed key row and the mouse rows stay inside the panel, in
    /// both counts (the dodge's row shown or not).
    #[test]
    fn the_keys_panel_holds_every_row() {
        for knife in [false, true] {
            let n = count_with(knife);
            let row = key_row_for(n + 1);
            let end = (n + 1) as f32 * row + KEYS_TAIL;
            assert!(end <= KEYS_PANEL.3 + 0.01, "knife {knife}: {end}");
            assert!(row >= 14.0);
        }
    }
}

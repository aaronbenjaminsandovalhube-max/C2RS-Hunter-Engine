//! The settings over a hunt (PC and Android): the options screen of the
//! menus, opened from the pause menu (the phone's OPTIONS hexagon, DHC OS's
//! SETTINGS button) as a child scene. While it is open the view hands it
//! the frame and the hunt stands still underneath; leaving it returns to
//! the menu it was opened from.
//!
//! What it changes applies as it is changed. The hunter's save is not
//! written from here (the hunt's own end writes it, `flow::Flow::finish`),
//! so the changes are copied into the hunt's save, which that write carries;
//! the PC settings are stored as the screen closes. The rows that set what a
//! hunt is made of are left out (`menu::option_scroll::hidden_in_hunt`).

use c2_formats::sav::Options;

use super::new_hunt::instance_options;
use super::*;
use crate::menu::Menu;
use crate::settings::PcSettings;

impl HuntView {
    /// The settings screen has the frame.
    pub(super) fn settings_open(&self) -> bool {
        self.settings.is_some()
    }

    /// Asks for the settings: they open as the next frame starts, which has
    /// the GPU the screen is built with.
    pub(super) fn want_settings(&mut self) {
        self.settings_wanted = true;
    }

    /// Opens the settings if they were asked for.
    pub(super) fn open_settings(&mut self, gpu: &Gpu) {
        if !std::mem::take(&mut self.settings_wanted) || self.settings.is_some() {
            return;
        }
        match Menu::open_settings(gpu, &self.setup.game_dir, &self.hunt.room, self.setup.pc) {
            Ok(menu) => {
                self.settings = Some(Box::new(menu));
                self.settings_edge = true;
                self.reset_pointing();
            }
            Err(e) => {
                tracing::error!("settings: {e:#}");
                self.message = Some(("The settings could not open.".into(), 2.5));
            }
        }
    }

    /// The pointing state the hunt's own screens keep, dropped as control
    /// passes between them and the settings: no press, tap or held pick
    /// carries over, and fire and jump wait to be let go.
    fn reset_pointing(&mut self) {
        self.pointer = Default::default();
        self.touch = Default::default();
        self.held_pick = None;
        self.release_wait = true;
    }

    /// A frame of the settings: their input, then what they changed.
    pub(super) fn update_settings(&mut self, gpu: &Gpu, dt: f32, input: &Input) {
        let Some(menu) = self.settings.as_mut() else {
            return;
        };
        menu.update(gpu, dt, input);
        let (done, pc) = (menu.settings_done(), menu.settings_pc());
        let options = menu.settings_save().map(|s| s.options);
        if let Some(o) = options {
            self.apply_settings(&o, pc);
        }
        if done {
            self.settings = None;
            self.settings_edge = true;
            self.settings_closed = true;
            self.reset_pointing();
        }
    }

    /// Makes the hunt follow `options` (the hunter's) and `pc`, if they
    /// differ from what it follows.
    pub(super) fn apply_settings(&mut self, options: &Options, pc: PcSettings) {
        if self.hunt.room.options == *options && self.setup.pc == pc {
            return;
        }
        self.hunt.room.options = *options;
        self.setup.pc = pc;
        self.kept_options = Some(*options);
        self.follow_settings();
    }

    /// Re-reads the settings the hunt took at its start: the hunt's own
    /// options, the view's range, fog, brightness and looks, the map's.
    /// Hardcore survival and what the instance fixes stay as the rules say.
    pub(super) fn follow_settings(&mut self) {
        let pc = self.setup.pc;
        pc.publish();
        let fresh = instance_options(&self.hunt.room.options, &self.setup);
        let o = &mut self.hunt.opts;
        o.view_r = fresh.view_r;
        o.render_r = fresh.render_r;
        o.opt_sens = fresh.opt_sens;
        o.secret_radar = fresh.secret_radar;
        o.blood = fresh.blood;
        o.death_anim = fresh.death_anim;
        o.teleport = fresh.teleport;
        o.map_holsters = fresh.map_holsters;
        o.rifle_sway = crate::instance_rules::sways(self.kit.is_some(), &pc);
        o.apply_session_rules();
        self.map_heading = pc.map_heading != 0;
        self.map_mobile = pc.map_mobile != 0 || self.kit.is_some();
        load::fit_view(&mut self.view, &self.hunt, &self.setup);
    }

    /// A new hunt reloads the hunter's save from disk, which lacks what the
    /// settings changed since this hunt began: it takes them again.
    pub(super) fn keep_settings(&mut self) {
        if let Some(o) = self.kept_options {
            self.hunt.room.options = o;
            self.follow_settings();
        }
    }

    /// The input of a frame while the settings are open or have just
    /// opened or closed. True: the frame is theirs and the hunt's own
    /// input handling is skipped.
    pub(super) fn settings_input(&mut self, input: &mut Input) -> bool {
        let edge = std::mem::take(&mut self.settings_edge);
        let closed = std::mem::take(&mut self.settings_closed);
        let open = self.settings.is_some();
        if let Some(menu) = self.settings.as_mut() {
            menu.before_update(input);
        }
        if closed {
            // The tap that left them is not a tap on the menu below.
            input.clicked = false;
        }
        // The pad's pointer starts afresh on each side of the change.
        if edge {
            input.pad_direct = true;
            input.pad_nav = false;
        }
        open || closed
    }
}

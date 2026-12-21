//! The menus as a `Scene`: input dispatch, drawing and the next scene.

use super::*;

impl Menu {
    /// Script mods' sounds (`crate::look::Look::sounds`), for the player:
    /// the menus have no world, so where a sound is placed is not heard.
    /// Over a hunt (its settings) the hunt's audio plays them.
    fn script_sounds(&mut self) {
        if self.settings_only {
            return;
        }
        let sounds = crate::look::with(|l| std::mem::take(&mut l.sounds));
        if sounds.is_empty() {
            return;
        }
        let audio = self
            .script_audio
            .get_or_insert_with(crate::audio::Audio::new);
        for s in sounds {
            if audio.voices_full() {
                break;
            }
            if let Some(c) = crate::audio::Clip::from_samples(&s.samples, s.rate, s.channels) {
                audio.play_script(&c, None, s.volume.clamp(0.0, 1.0) * 256.0, s.radius);
            }
        }
    }
}

impl Scene for Menu {
    fn title(&self) -> String {
        "C2RS".into()
    }

    fn wants_text(&self) -> bool {
        // A pad player in the DHC OS look types on its own keyboard.
        let pad = self.terminal_style() && self.pad_used;
        let search = self.screen == Screen::Terminal
            && self.term.as_ref().is_some_and(|v| {
                v.term.screen == c2_core::dhc::terminal::Screen::Specimens
                    && v.term.index_searching()
            });
        // Nor the system's keyboard over ours.
        let ours = self.terminal_style() && self.ui.keyboard.is_some();
        #[cfg(feature = "multiplayer")]
        let mp = self.screen == Screen::Multiplayer;
        #[cfg(not(feature = "multiplayer"))]
        let mp = false;
        (matches!(self.screen, Screen::Register) || search || mp) && !pad && !ours
    }

    fn before_update(&mut self, input: &mut Input) {
        // The terminal is driven by the D-pad, not by a pointer arrow.
        input.pad_nav = self.terminal_style();
        // Script mods see the keys first.
        #[cfg(feature = "lua")]
        crate::scripts::input(input, None);
    }

    fn update(&mut self, gpu: &Gpu, dt: f32, input: &Input) {
        #[cfg(feature = "lua")]
        {
            let stage = match self.screen {
                Screen::Main | Screen::Terminal => c2_script::Stage::MenuMain,
                Screen::Setup => c2_script::Stage::MenuHunt,
                Screen::Options => c2_script::Stage::MenuOptions,
                Screen::Credits => c2_script::Stage::MenuAbout,
                Screen::Loading => c2_script::Stage::Loading,
                _ => c2_script::Stage::Other,
            };
            // Scripts may give the signed-in player credits: kept with the
            // save. Not over a hunt's settings: that save is the hunt's.
            let me = if self.settings_only {
                None
            } else {
                self.me_mut()
            };
            if crate::scripts::menu_frame(stage, dt, me.map(|p| &mut p.score)) {
                self.store_me();
            }
        }
        self.script_sounds();
        self.refresh_metrics();
        if input.pad.active() || input.from_pad {
            self.pad_used = true;
        } else if input.last_pressed.is_some() || input.clicked || !input.taps.is_empty() {
            self.pad_used = false;
        }
        let (s, ox, oy) = self.canvas();
        let cursor = input.cursor.map(|(x, y)| ((x - ox) / s, (y - oy) / s));
        self.ui.moved = cursor != self.cursor;
        self.cursor = cursor;
        if input.touching() {
            self.ui.finger = true;
        } else if input.last_pressed.is_some() || input.clicked {
            self.ui.finger = false;
        }
        if self.terminal_style() {
            self.gesture_frame(input, dt);
        } else {
            self.ui.gesture = Default::default();
        }
        // A finger covers more than the board's small buttons: it lands on
        // the nearest one within reach.
        if input.touch_mode {
            if let (Some(p), Some(b)) = (self.cursor, self.pointed_board()) {
                let slots = self.more_page_buttons();
                let live = |r: u8| {
                    slots.as_ref().is_none_or(|s| {
                        s.get(usize::from(r).wrapping_sub(1))
                            .is_some_and(Option::is_some)
                    })
                };
                self.cursor = Some(b.snap(p, TOUCH_REACH, live));
            }
        }
        let p = self.cursor;
        match self.screen {
            Screen::Register | Screen::Waiver | Screen::Delete if self.terminal_style() => {
                self.update_term_login(dt, input)
            }
            Screen::Register => {
                let r = self.reg.region(p);
                self.update_register(input, r);
            }
            Screen::Waiver => {
                let r = self.waiver.region(p);
                self.update_waiver(input, r);
            }
            Screen::Delete => {
                let r = self.delete.region(p);
                self.update_delete(input, r);
            }
            Screen::Main => {
                let r = self.main_board().region(p);
                self.update_main(input, r);
            }
            Screen::Quit if self.terminal_style() => self.update_term_quit(input),
            Screen::Quit => {
                let r = self.quit_board.region(p);
                if (input.clicked && r == 1) || input.pressed(KeyCode::KeyY) {
                    self.quit = true;
                } else if (input.clicked && r == 2)
                    || input.pressed(KeyCode::KeyN)
                    || input.pressed(KeyCode::Escape)
                {
                    self.go_home();
                }
            }
            Screen::Credits => {
                if input.clicked || input.pressed(KeyCode::Escape) || input.pressed(KeyCode::Enter)
                {
                    self.screen = Screen::Main;
                }
            }
            Screen::Setup | Screen::Terminal if self.tranq_ask => self.update_tranq_ask(input),
            Screen::Setup if self.mobile.is_some() => self.update_mobile(input),
            Screen::Setup => {
                let r = self.setup.region(p);
                self.update_setup(input, r);
            }
            Screen::Options => {
                // The terminal's look has no board: none of its regions.
                let r = if self.terminal_style() {
                    0
                } else {
                    self.options.region(p)
                };
                self.update_options(input, r);
            }
            Screen::Loading => {}
            Screen::Terminal => self.update_terminal(gpu, dt, input),
            #[cfg(feature = "multiplayer")]
            Screen::Multiplayer => self.update_multiplayer(input),
        }
    }

    fn clear_color(&self) -> [f64; 3] {
        [0.0; 3]
    }

    fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, screen: (u32, u32)) {
        self.screen_size = screen;
        self.refresh_metrics();
        self.crt_frame.set(false);
        let out = self.compose();
        self.hud.draw(gpu, pass, screen, &out);
        // The field manual's 3D specimen, in its panel under the CRT layers.
        if let Some(r) = self.viewer_rect() {
            if let Some(w) = &mut self.viewer {
                w.draw(gpu, pass, r, screen);
            }
        }
        // The Advanced DHC OS UI's 3D previews, the carousel's items.
        for (tab, item, r, clip, light) in self.prep_view_rects() {
            if let Some(w) = self
                .term
                .as_mut()
                .and_then(|v| v.previews.viewer(tab, item))
            {
                w.draw_clipped(gpu, pass, r, clip, light, screen);
            }
        }
        if self.crt_frame.get() && self.pc.dhc_crt != 0 {
            let scale = self.canvas().0;
            let layers = self.pc.dhc_crt_layers;
            let crt = self.crt.get_or_insert_with(|| terminal::crt::Crt::new(gpu));
            crt.draw(gpu, pass, screen, scale, layers);
        }
    }

    /// The app is suspended or closing: the options, the terminal's and the
    /// original screen's, are saved as they stand (they are otherwise saved
    /// on leaving).
    fn suspend(&mut self) {
        if self.screen == Screen::Options {
            self.store_me();
            self.pc.store();
        }
    }

    fn handles_escape(&self) -> bool {
        true
    }

    fn wants_exit(&self) -> bool {
        self.quit
    }

    fn next(&mut self) -> Option<MakeScene> {
        #[cfg(target_os = "android")]
        if self.open_from_pc {
            self.open_from_pc = false;
            return Some(crate::from_pc::menu_scene());
        }
        if let Some(pass) = self.start_bench.take() {
            return Some(self.benchmark_scene(pass));
        }
        if !self.shown_loading {
            return None;
        }
        let setup = self.launch.take()?;
        #[cfg(feature = "multiplayer")]
        let mp_session = self.take_mp_session();
        Some(Box::new(move |gpu| {
            #[cfg(feature = "multiplayer")]
            let view = HuntView::load_session(gpu, setup, mp_session)?;
            #[cfg(not(feature = "multiplayer"))]
            let view = HuntView::load(gpu, setup)?;
            Ok(Box::new(view) as Box<dyn Scene>)
        }))
    }
}

impl Menu {
    /// This frame's sprites: the shown screen's, with the question over it.
    pub(super) fn compose(&mut self) -> Vec<Sprite> {
        let mut out = Vec::new();
        let p = self.cursor;
        super::palette::set_theme(self.pc.dhc_theme);
        match self.screen {
            Screen::Register | Screen::Waiver | Screen::Delete if self.terminal_style() => {
                self.draw_term_login(&mut out)
            }
            Screen::Register => self.draw_register(&mut out, self.reg.region(p)),
            Screen::Waiver => self.board(&mut out, &self.waiver, &[self.waiver.region(p)]),
            Screen::Delete => {
                self.board(&mut out, &self.delete, &[self.delete.region(p)]);
                if let Some(name) = self.picked.and_then(|i| self.players.get(i)) {
                    let t = format!("Delete {}?", name.player_name());
                    let x = 400.0 - self.text_width(14.0, &t) / 2.0;
                    self.text(&mut out, x, 388.0, 14.0, BLUE, &t);
                }
            }
            Screen::Main => self.draw_main(&mut out, self.main_board().region(p)),
            Screen::Quit if self.terminal_style() => self.draw_term_quit(&mut out),
            Screen::Quit => {
                let r = self.quit_board.region(p);
                self.board(&mut out, &self.quit_board, &[r]);
            }
            Screen::Credits => self.board(&mut out, &self.credits, &[]),
            Screen::Setup if self.mobile.is_some() => self.draw_mobile(&mut out),
            Screen::Setup => self.draw_setup(&mut out, self.setup.region(p)),
            Screen::Options if self.terminal_style() => self.draw_options(&mut out, 0),
            Screen::Options => self.draw_options(&mut out, self.options.region(p)),
            Screen::Loading => {
                if self.term_loading.is_some() {
                    self.draw_term_loading(&mut out);
                } else {
                    self.draw_loading(&mut out);
                }
                self.shown_loading = true;
            }
            Screen::Terminal => self.draw_terminal(&mut out),
            #[cfg(feature = "multiplayer")]
            Screen::Multiplayer => self.draw_multiplayer(&mut out),
        }
        if self.tranq_ask && matches!(self.screen, Screen::Setup | Screen::Terminal) {
            self.draw_tranq_ask(&mut out);
        }
        out
    }
}

impl Menu {
    /// The board a pointer works on in the shown screen, when it is a
    /// picture's (not the terminal's look, not the phone's setup).
    fn pointed_board(&self) -> Option<&Board> {
        if self.terminal_style() {
            return None;
        }
        match self.screen {
            Screen::Register => Some(&self.reg),
            Screen::Waiver => Some(&self.waiver),
            Screen::Delete => Some(&self.delete),
            Screen::Main => Some(self.main_board()),
            Screen::Quit => Some(&self.quit_board),
            Screen::Setup if self.mobile.is_none() => Some(&self.setup),
            Screen::Options => Some(&self.options),
            _ => None,
        }
    }

    /// The classic MORE page's buttons by slot (region 1 to 5) while it is
    /// shown; `None` on any other board, whose every region is a button.
    /// The page has the main board's hit map, but only the slots it fills
    /// are buttons: a blank slot (and region 6) has no hit area.
    fn more_page_buttons(&self) -> Option<[Option<super::actions::MenuEntry>; 5]> {
        (self.screen == Screen::Main && self.more && self.kit.is_none())
            .then(|| self.more_page_slots())
    }
}

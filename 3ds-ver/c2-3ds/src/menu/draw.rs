//! Drawing both screens: the save notice, the top screen (the title's
//! art, the picks' summary) and the bottom screen (the step's grid and
//! the hunt options).

use super::{
    hunter_row, pick_rect, terminal_look, terminal_pal, Cell, Item, Menu, Pick, Step, TitleButton,
    BACK, BAR_Y, BG, CLASSIC_LOOK, CLASSIC_PAL, DIM, DIMMED, EXTRA_AMMO, GOLD, NEXT, O_AMBIENT,
    O_FLEE, O_FRIENDLY, O_RANDOM, O_SECRET, O_SPEED_BAR, O_SPEED_DOWN, O_SPEED_UP, O_SPRITES,
    O_STEALTH, PAGE_NEXT, PAGE_PREV, PANEL, TEXT, TIMES,
};
use crate::draw2d::{Canvas, Rgba, WHITE};
use crate::gpu::{Gpu, TOP_W};
use c2_formats::bits::Bits;

impl Menu {
    /// The save notice, over both screens' drawing: call after [`draw`].
    ///
    /// [`draw`]: Self::draw
    pub fn draw_save_notice(&mut self, gpu: &mut Gpu) {
        crate::save_notice::draw(&mut self.c, gpu, crate::gpu::TOP_H as f32);
    }

    /// Both screens for this frame (call between `Gpu::begin` and `end`).
    pub fn draw(&mut self, gpu: &mut Gpu) {
        self.c.new_frame();
        if self.terminal_active() || self.terminal_booting() {
            let mut c = std::mem::replace(&mut self.c, Canvas::new(None));
            gpu.begin_2d(None);
            self.term_draw_top(&mut c, gpu);
            c.flush(gpu);
            gpu.begin_2d(Some([1, 6, 3]));
            self.term_draw_bottom(&mut c, gpu);
            c.flush(gpu);
            self.c = c;
            return;
        }
        if self.dhc_page() {
            self.draw_dhc_page(gpu);
            return;
        }
        if self.guide_active() {
            self.draw_guide(gpu);
            return;
        }
        if self.missions_active() {
            self.draw_missions(gpu);
            return;
        }
        if self.settings.dhc_terminal && self.step == Step::Settings {
            // The settings in the terminal's colours, on both screens.
            let mut c = std::mem::replace(&mut self.c, Canvas::new(None));
            let look = &terminal_look();
            gpu.begin_2d(None);
            c.rect([0.0, 0.0, TOP_W as f32, 240.0], look.bg);
            c.flush(gpu);
            self.draw_settings_top(&mut c, gpu, look);
            c.flush(gpu);
            gpu.begin_2d(Some([look.bg[0], look.bg[1], look.bg[2]]));
            self.draw_settings(&mut c, gpu, look);
            c.flush(gpu);
            self.c = c;
            return;
        }
        self.draw_top(gpu);
        self.draw_bottom(gpu);
    }

    fn draw_hex_item(c: &mut Canvas, gpu: &mut Gpu, cell: Cell, it: &Item, on: bool, afford: bool) {
        let (cx, cy, r) = cell;
        if r <= 0.0 {
            return;
        }
        if on {
            c.hex(cx, cy, r + 3.0, GOLD);
        }
        c.hex(cx, cy, r, PANEL);
        c.flush(gpu);
        let tint = if afford || on { WHITE } else { DIMMED };
        if let Some(t) = &it.pic {
            // Pictures are 357x208 fitted to 128 (or 256) wide: their top
            // 0.58 of the canvas; show the middle 2/3 of their width.
            c.hex_image(gpu, t, cell, [0.17, 0.0, 0.83, 0.58], tint);
        } else {
            let short: String = it.name.chars().take(8).collect();
            c.text_c(gpu, cx, cy - 4.0, 1.0, tint, &short);
        }
        if it.price > 0 {
            let p = format!("{}", it.price);
            let w = p.len() as f32 * 8.0 + 4.0;
            c.rect(
                [cx - w / 2.0, cy + r * 0.866 - 11.0, w, 10.0],
                [0, 0, 0, 170],
            );
            c.text_c(
                gpu,
                cx,
                cy + r * 0.866 - 10.0,
                1.0,
                if afford || on { GOLD } else { DIM },
                &p,
            );
        }
    }

    /// Sun, sunset or moon, drawn with shapes.
    fn time_icon(c: &mut Canvas, (cx, cy, r): Cell, which: usize) {
        match which {
            0 => {
                // Sunset: half a sun on the horizon.
                c.disc(cx, cy + 4.0, r * 0.6, [250, 140, 50, 255]);
                c.rect([cx - r, cy + 4.0, 2.0 * r, r * 0.7], [70, 40, 50, 255]);
                c.rect([cx - r, cy + 3.0, 2.0 * r, 2.0], [250, 190, 90, 255]);
            }
            1 => {
                for k in 0..8 {
                    let a = k as f32 / 8.0 * std::f32::consts::TAU;
                    let (s, co) = a.sin_cos();
                    c.disc(
                        cx + co * r * 0.8,
                        cy + s * r * 0.8,
                        2.5,
                        [250, 220, 80, 255],
                    );
                }
                c.disc(cx, cy, r * 0.5, [255, 230, 90, 255]);
            }
            _ => {
                c.disc(cx, cy, r * 0.6, [220, 225, 240, 255]);
                c.disc(cx + r * 0.3, cy - r * 0.2, r * 0.55, PANEL);
            }
        }
    }

    fn draw_bottom(&mut self, gpu: &mut Gpu) {
        let themed = self.settings.dhc_terminal && self.step == Step::Options;
        let pal = if themed { terminal_pal() } else { CLASSIC_PAL };
        let bg = if themed { crate::dhc_look::BG() } else { BG };
        gpu.begin_2d(Some([bg[0], bg[1], bg[2]]));
        let left = self.remaining();
        let step = self.step;
        let mut c = std::mem::replace(&mut self.c, Canvas::new(None));
        match step {
            Step::Title if self.survival_pick => {
                let modes = self.survival_modes();
                for i in 0..modes.len() {
                    let r = pick_rect(i);
                    c.rect([r[0] - 2.0, r[1] - 2.0, r[2] + 4.0, r[3] + 4.0], GOLD);
                    c.rect(r, PANEL);
                }
                c.flush(gpu);
                c.text_c(gpu, 160.0, 18.0, 1.0, TEXT, "Which survival?");
                for (i, (_, label)) in modes.iter().enumerate() {
                    let r = pick_rect(i);
                    c.text_c(gpu, r[0] + r[2] / 2.0, r[1] + 11.0, 1.0, WHITE, label);
                }
                c.text_c(gpu, 160.0, 220.0, 1.0, DIMMED, "Tap elsewhere to go back");
            }
            Step::Title => {
                let buttons: Vec<_> = self
                    .title_layout()
                    .into_iter()
                    .map(|(b, r)| {
                        let label = match b {
                            TitleButton::Play => "PLAY",
                            TitleButton::Survival => "SURVIVAL",
                            TitleButton::Trophies => "TROPHIES",
                            TitleButton::Settings => "SETTINGS",
                            TitleButton::Quit => "QUIT",
                            TitleButton::Profile => "PROFILE",
                            TitleButton::FieldGuide => "FIELD GUIDE",
                            TitleButton::Missions => "MISSIONS",
                        };
                        (r, label, self.title_enabled(b))
                    })
                    .collect();
                for &(r, _, on) in &buttons {
                    c.rect(
                        [r[0] - 2.0, r[1] - 2.0, r[2] + 4.0, r[3] + 4.0],
                        if on { GOLD } else { DIM },
                    );
                    c.rect(r, PANEL);
                }
                c.flush(gpu);
                for (r, label, on) in buttons {
                    let col = if on { WHITE } else { DIM };
                    // Half-width buttons and long labels smaller.
                    let k = if label.len() * 16 > r[2] as usize {
                        1.0
                    } else {
                        2.0
                    };
                    c.text_c(
                        gpu,
                        r[0] + r[2] / 2.0,
                        r[1] + r[3] / 2.0 - 4.0 * k,
                        k,
                        col,
                        label,
                    );
                }
                let (line, hint) = self.title_line();
                let col = if hint { DIMMED } else { TEXT };
                c.text_c(gpu, 160.0, 224.0, 1.0, col, &line);
                self.c = c;
                return;
            }
            Step::Settings => {
                self.draw_settings(&mut c, gpu, &CLASSIC_LOOK);
                self.c = c;
                return;
            }
            // Drawn by `draw_guide` and `draw_missions`.
            Step::Guide | Step::Missions => {
                self.c = c;
                return;
            }
            Step::Hunters => {
                let list = crate::save::hunters();
                let me = crate::save::hunter();
                let mut rows: Vec<(String, bool)> = list
                    .iter()
                    .map(|(n, name)| (name.clone(), *n == me))
                    .collect();
                if crate::save::free_slot().is_some() {
                    rows.push(("+ New profile".into(), false));
                }
                for (i, (_, on)) in rows.iter().enumerate() {
                    let r = hunter_row(i);
                    if *on {
                        c.rect([r[0] - 2.0, r[1] - 2.0, r[2] + 4.0, r[3] + 4.0], GOLD);
                    }
                    c.rect(r, PANEL);
                }
                c.rect(BACK, PANEL);
                c.flush(gpu);
                for (i, (name, _)) in rows.iter().enumerate() {
                    let r = hunter_row(i);
                    let n: String = name.chars().take(26).collect();
                    c.text_c(gpu, r[0] + r[2] / 2.0, r[1] + 9.0, 1.0, WHITE, &n);
                }
                c.text_c(
                    gpu,
                    BACK[0] + BACK[2] / 2.0,
                    BAR_Y + 8.0,
                    1.0,
                    WHITE,
                    "Back",
                );
                if let Some(m) = self.message.clone() {
                    let m: String = m.chars().take(38).collect();
                    c.text_c(gpu, 160.0, 200.0, 1.0, TEXT, &m);
                }
                self.c = c;
                return;
            }
            Step::Area => {
                for (i, cell) in self.area_cells().into_iter().enumerate() {
                    let it = &self.areas[i].1;
                    let afford = it.price <= self.points();
                    Self::draw_hex_item(&mut c, gpu, cell, it, i == self.area, afford);
                }
                for (i, cell) in Self::time_cells().into_iter().enumerate() {
                    // A time of day the instance or the area's island
                    // doesn't offer isn't shown.
                    if !self.time_offered(i) {
                        continue;
                    }
                    let (cx, cy, r) = cell;
                    if i == self.time {
                        c.hex(cx, cy, r + 3.0, GOLD);
                    }
                    c.hex(cx, cy, r, PANEL);
                    Self::time_icon(&mut c, cell, i);
                }
                c.flush(gpu);
            }
            Step::Animals => {
                for (i, cell) in self.dino_cells().into_iter().enumerate() {
                    let on = self.picked_dinos.has(i);
                    let (pick, item) = &self.dinos[i];
                    // Roaming add-ons: a blue rim.
                    if matches!(pick, Pick::Roamer(_)) && !on {
                        c.hex(cell.0, cell.1, cell.2 + 2.0, [60, 120, 230, 255]);
                    }
                    let offered = self.island_offers(Step::Animals, i, false);
                    Self::draw_hex_item(&mut c, gpu, cell, item, on, item.price <= left && offered);
                }
            }
            Step::Options => self.draw_options(&mut c, gpu),
            Step::Gear => {
                let (nw, ne) = (self.weapons.len(), self.equip.len());
                for (i, cell) in self.gear_cells().into_iter().enumerate() {
                    if i >= nw + ne {
                        self.draw_extra_ammo(&mut c, gpu, cell, left);
                        continue;
                    }
                    let (it, on) = if i < nw {
                        (&self.weapons[i], self.picked_weapons.has(i))
                    } else {
                        (&self.equip[i - nw], self.picked_equip.has(i - nw))
                    };
                    let offered = if i < nw {
                        self.island_offers(Step::Gear, i, false)
                    } else {
                        self.island_offers(Step::Gear, i - nw, true)
                    };
                    Self::draw_hex_item(&mut c, gpu, cell, it, on, it.price <= left && offered);
                }
                let tranq = self.save.options.tranq != 0;
                let toggles = match self.survival {
                    // A survival: its kind in their place.
                    Some(k) => vec![(
                        [
                            Self::TRANQ[0],
                            Self::TRANQ[1],
                            Self::OBSERVE[0] + Self::OBSERVE[2] - Self::TRANQ[0],
                            Self::TRANQ[3],
                        ],
                        true,
                        k.name(),
                    )],
                    None if self.tranq_ask => vec![
                        (Self::TRANQ, self.settings.half_tranq, "Half tranq"),
                        (Self::OBSERVE, !self.settings.half_tranq, "Full tranq"),
                    ],
                    None => vec![
                        (
                            Self::TRANQ,
                            tranq,
                            if tranq && self.half_tranq() {
                                "Tranq 1/2"
                            } else {
                                "Tranq"
                            },
                        ),
                        (Self::OBSERVE, self.observer, "Observe"),
                    ],
                };
                for (r, on, label) in toggles {
                    c.rect(r, if on { GOLD } else { PANEL });
                    c.flush(gpu);
                    let col = if on { [0, 0, 0, 255] } else { WHITE };
                    c.text_c(gpu, r[0] + r[2] / 2.0, r[1] + 8.0, 1.0, col, label);
                }
            }
        }
        // What was tapped, or a message; then the bar.
        let line = self.message.clone().or_else(|| self.focus.clone());
        if let Some(l) = line {
            let col = if self.message.is_some() {
                pal.red
            } else {
                pal.text
            };
            let l: String = l.chars().take(38).collect();
            // On the gear screen the Tranq / Observe buttons sit there: the
            // line goes above them, on a dark strip.
            let y = if step == Step::Gear { 164.0 } else { 200.0 };
            if step == Step::Gear {
                c.rect([4.0, y - 3.0, 312.0, 13.0], [0, 0, 0, 200]);
                c.flush(gpu);
            }
            c.text_c(gpu, 160.0, y, 1.0, col, &l);
        }
        let next = match step {
            Step::Area if self.trophy() => "Enter",
            Step::Options => "HUNT",
            _ => "Next",
        };
        if step != Step::Area {
            c.rect(BACK, pal.panel);
        }
        let ready = step != Step::Options || self.can_hunt().is_ok();
        c.rect(NEXT, if ready { pal.on } else { pal.panel });
        c.flush(gpu);
        if step != Step::Area {
            c.text_c(
                gpu,
                BACK[0] + BACK[2] / 2.0,
                BAR_Y + 8.0,
                1.0,
                pal.white,
                "Back",
            );
        }
        c.text_c(
            gpu,
            NEXT[0] + NEXT[2] / 2.0,
            BAR_Y + 8.0,
            1.0,
            pal.white,
            next,
        );
        let g = self.grid_of(step);
        let pts = if g.pages > 1 {
            c.rect(PAGE_PREV, pal.panel);
            c.rect(PAGE_NEXT, pal.panel);
            c.flush(gpu);
            for (r, t) in [(PAGE_PREV, "<"), (PAGE_NEXT, ">")] {
                c.text_c(gpu, r[0] + r[2] / 2.0, BAR_Y + 8.0, 1.0, pal.white, t);
            }
            format!("{}/{} {left} pts", g.page + 1, g.pages)
        } else {
            format!("{left} pts")
        };
        c.text_c(
            gpu,
            160.0,
            BAR_Y + 8.0,
            1.0,
            if left < 0 { pal.red } else { pal.gold },
            &pts,
        );
        self.c = c;
    }

    /// The extra ammo hexagon: "x1".."x3" when picked, the next tier's
    /// price otherwise.
    fn draw_extra_ammo(&self, c: &mut Canvas, gpu: &mut Gpu, (cx, cy, r): Cell, left: i32) {
        let on = self.extra_ammo > 0;
        if on {
            c.hex(cx, cy, r + 3.0, GOLD);
        }
        c.hex(cx, cy, r, PANEL);
        c.flush(gpu);
        if let Some(t) = &self.ammo_pic {
            c.hex_image(gpu, t, (cx, cy, r), [0.17, 0.0, 0.83, 0.58], WHITE);
        } else {
            // A few cartridges.
            for k in 0..3 {
                let x = cx - 9.0 + k as f32 * 9.0;
                c.rect([x - 2.5, cy - 16.0, 5.0, 12.0], [200, 160, 60, 255]);
                c.rect([x - 2.5, cy - 20.0, 5.0, 4.0], [170, 90, 50, 255]);
            }
            c.flush(gpu);
        }
        if let Some((_, n, _)) = self.extra() {
            c.text_c(gpu, cx, cy - 1.0, 2.0, WHITE, &format!("x{n}"));
        } else {
            c.text_c(gpu, cx, cy, 1.0, WHITE, "Ammo+");
            let next = EXTRA_AMMO[0].0;
            let col = if next <= left { GOLD } else { DIM };
            c.text_c(gpu, cx, cy + r * 0.866 - 10.0, 1.0, col, &next.to_string());
        }
    }

    /// The hunt options (bottom; the bar is drawn after), in the DHC OS
    /// terminal's colours when it is on.
    fn draw_options(&self, c: &mut Canvas, gpu: &mut Gpu) {
        let s = self.settings;
        let themed = s.dhc_terminal;
        let pal = if themed { terminal_pal() } else { CLASSIC_PAL };
        let on_fill = if themed {
            crate::dhc_look::LO()
        } else {
            [60, 110, 60, 255]
        };
        let edge = crate::dhc_look::LINE();
        let boxed = |c: &mut Canvas, r: [f32; 4], fill: Rgba| {
            if themed {
                crate::dhc_look::frame(c, r, fill, edge);
            } else {
                c.rect(r, fill);
            }
        };
        boxed(c, O_SPEED_BAR, pal.panel);
        let f = (s.run_pct - 50) as f32 / 50.0;
        c.rect(
            [
                O_SPEED_BAR[0],
                O_SPEED_BAR[1],
                O_SPEED_BAR[2] * f.max(0.02),
                O_SPEED_BAR[3],
            ],
            on_fill,
        );
        for r in [O_SPEED_DOWN, O_SPEED_UP] {
            boxed(c, r, pal.panel);
        }
        let mut toggles = vec![(O_AMBIENT, s.ambient, "Ambient animals")];
        if self.random_ambients_offered() {
            toggles.push((O_RANDOM, s.random_ambients, "Random ambients (4)"));
        }
        toggles.push((O_FRIENDLY, s.friendly, "3DS friendly"));
        toggles.push((O_STEALTH, s.stealth, "Stealth"));
        toggles.push((O_SPRITES, s.tree_sprites, "Sprites"));
        toggles.push((O_FLEE, s.bounded_flee, "Bounded fleeing (exp)"));
        for (r, on, _) in &toggles {
            boxed(c, *r, if *on { on_fill } else { pal.panel });
        }
        let secrets = self.secrets_offered();
        if secrets {
            boxed(c, O_SECRET, pal.panel);
        }
        c.flush(gpu);
        // Text centred in its rectangle (the rows differ in height).
        let mid = |r: [f32; 4]| r[1] + (r[3] - 8.0) / 2.0;
        if secrets {
            let (r, t) = (O_SECRET, self.secrets_label());
            c.text_c(gpu, r[0] + r[2] / 2.0, mid(r), 1.0, pal.white, &t);
        }
        c.text_c(
            gpu,
            160.0,
            6.0,
            1.0,
            pal.text,
            &format!("Animal run speed {}%", s.run_pct),
        );
        for (r, t) in [(O_SPEED_DOWN, "-"), (O_SPEED_UP, "+")] {
            c.text_c(gpu, r[0] + 18.0, r[1] + 6.0, 2.0, pal.white, t);
        }
        for (r, on, name) in toggles {
            // Ambient animals on: as many as the memory plan leaves.
            let state = match (on, r == O_AMBIENT) {
                (true, true) => "AUTO",
                (true, false) => "ON",
                (false, _) => "OFF",
            };
            let t = format!("{name}: {state}");
            c.text_c(gpu, r[0] + r[2] / 2.0, mid(r), 1.0, pal.white, &t);
        }
    }

    /// The title: the main menu's art, the hunter's record over its
    /// painted buttons.
    fn draw_title_top(&mut self, c: &mut Canvas, gpu: &mut Gpu) {
        if let Some(t) = &self.title {
            c.image(
                gpu,
                t,
                [0.0, 0.0, 400.0, 240.0],
                [0.0, 0.0, 400.0 / 512.0, 240.0 / 256.0],
                WHITE,
            );
        }
        // Over the painted Hunt / Options / Trophy / Credits / Quit.
        c.rect([0.0, 74.0, 168.0, 166.0], [10, 14, 10, 255]);
        c.flush(gpu);
        let name = String::from_utf8_lossy(&self.save.player_name_raw)
            .trim_end_matches('\0')
            .to_string();
        let ranks = ["Beginner", "Advanced", "Expert"];
        let rank = ranks
            .get(self.save.rank.clamp(0, 2) as usize)
            .unwrap_or(&"");
        let trophies = self.save.bodies.iter().filter(|b| b.ctype != 0).count();
        let lines = [
            (name, WHITE),
            (rank.to_string(), TEXT),
            (format!("Score   {}", self.save.score), GOLD),
            (format!("Trophies {trophies}"), WHITE),
            (format!("Kills   {}", self.save.total.success), WHITE),
        ];
        let r = &self.record;
        let mut lines = lines.to_vec();
        if let Some(k) = r.longest() {
            lines.push((format!("Longest {:.0} m", k.range), TEXT));
        }
        if let Some(k) = r.best() {
            lines.push((format!("Best    {} {}", k.score, k.animal), TEXT));
        }
        if r.best_wave > 0 {
            lines.push((format!("Wave    {}", r.best_wave), TEXT));
        }
        for (i, (l, col)) in lines.iter().enumerate() {
            let l: String = l.chars().take(18).collect();
            c.text(gpu, 12.0, 92.0 + 16.0 * i as f32, 1.0, *col, &l);
        }
    }

    fn draw_top(&mut self, gpu: &mut Gpu) {
        gpu.begin_2d(None);
        let mut c = std::mem::replace(&mut self.c, Canvas::new(None));
        let themed = self.settings.dhc_terminal && self.step == Step::Options;
        let pal = if themed { terminal_pal() } else { CLASSIC_PAL };
        if themed {
            c.rect([0.0, 0.0, TOP_W as f32, 240.0], crate::dhc_look::BG());
            c.rect([0.0, 15.0, TOP_W as f32, 1.0], crate::dhc_look::LINE());
            c.flush(gpu);
        }
        if matches!(self.step, Step::Title | Step::Hunters) {
            self.draw_title_top(&mut c, gpu);
            self.c = c;
            return;
        }
        if self.step == Step::Settings {
            self.draw_settings_top(&mut c, gpu, &CLASSIC_LOOK);
            self.c = c;
            return;
        }
        let name = String::from_utf8_lossy(&self.save.player_name_raw)
            .trim_end_matches('\0')
            .to_string();
        let ranks = ["Beginner", "Advanced", "Expert"];
        let rank = ranks
            .get(self.save.rank.clamp(0, 2) as usize)
            .unwrap_or(&"");
        c.text(gpu, 8.0, 6.0, 1.0, pal.text, &format!("{name} ({rank})"));
        let pts = if self.settings.test_points {
            "Points: test (unlimited)".to_string()
        } else {
            format!("Points: {} / {}", self.remaining(), self.save.score)
        };
        c.text(
            gpu,
            TOP_W as f32 - 8.0 - pts.len() as f32 * 8.0,
            6.0,
            1.0,
            pal.gold,
            &pts,
        );

        // The area and the time of day (a survival has its own).
        let survival = self.survival.is_some() && !self.trophy();
        if survival {
            c.rect([8.0, 22.0, 192.0, 112.0], pal.panel);
            c.flush(gpu);
            let t = "Survival: Mount Ravan, daylight, shotgun";
            c.text(gpu, 8.0, 140.0, 1.0, pal.white, t);
        } else if let Some((_, a)) = self.areas.get(self.area) {
            if let Some(t) = &a.pic {
                c.image(
                    gpu,
                    t,
                    [8.0, 22.0, 192.0, 112.0],
                    [0.0, 0.0, 1.0, 0.58],
                    pal.white,
                );
            } else {
                c.rect([8.0, 22.0, 192.0, 112.0], pal.panel);
            }
            let n: String = a.name.chars().take(24).collect();
            c.text(gpu, 8.0, 140.0, 1.0, pal.white, &n);
        }
        if !self.trophy() && !survival {
            Self::time_icon(&mut c, (24.0, 168.0, 16.0), self.time);
            c.flush(gpu);
            c.text(gpu, 46.0, 164.0, 1.0, pal.white, TIMES[self.time].1);
            // A roaming add-on picked (blue in the list): it has no call.
            if !self.observer && self.roamer_picked() {
                c.text(gpu, 8.0, 192.0, 1.0, pal.gold, "No calls supplied,");
                c.text(gpu, 8.0, 202.0, 1.0, pal.gold, "proceed with caution");
                c.text(gpu, 8.0, 212.0, 1.0, pal.blue, "(+10% score)");
            }
        }

        // What is picked, with prices.
        let mut y = 22.0;
        // Items: name, price, colour.
        let mut list =
            |c: &mut Canvas, gpu: &mut Gpu, head: &str, items: Vec<(String, i32, Rgba)>| {
                c.text(gpu, 212.0, y, 1.0, pal.text, head);
                y += 10.0;
                if items.is_empty() {
                    c.text(gpu, 220.0, y, 1.0, pal.dim, "-");
                    y += 10.0;
                }
                for (n, p, col) in items {
                    // The plan's line is at the foot: what doesn't fit
                    // is left out rather than drawn over it.
                    if y > 206.0 {
                        break;
                    }
                    let n: String = n.chars().take(16).collect();
                    c.text(gpu, 220.0, y, 1.0, col, &n);
                    if p > 0 {
                        let ps = p.to_string();
                        c.text(gpu, 392.0 - ps.len() as f32 * 8.0, y, 1.0, pal.gold, &ps);
                    }
                    y += 9.0;
                }
                y += 4.0;
            };
        if self.trophy() {
            list(&mut c, gpu, "Your trophies", Vec::new());
        } else if self.observer {
            // The picked animals are placed (no prices: observing is free).
            let dinos = self
                .dinos
                .iter()
                .enumerate()
                .filter(|(i, _)| self.picked_dinos.has(*i))
                .map(|(_, d)| (d.1.name.clone(), 0, pal.white))
                .collect();
            list(&mut c, gpu, "Observer: just watch", dinos);
        } else {
            let pick = |items: &[Item], mask: Bits| -> Vec<(String, i32, Rgba)> {
                items
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| mask.has(*i))
                    .map(|(_, it)| (it.name.clone(), it.price, pal.white))
                    .collect()
            };
            // Roaming add-ons in blue, as in the grid and on the map.
            let dinos: Vec<(String, i32, Rgba)> = self
                .dinos
                .iter()
                .enumerate()
                .filter(|(i, _)| self.picked_dinos.has(*i))
                .map(|(_, d)| match d.0 {
                    Pick::Roamer(_) => (d.1.name.clone(), d.1.price, pal.blue),
                    Pick::Slot(_) => (d.1.name.clone(), d.1.price, pal.white),
                })
                .collect();
            let head = self.survival.map_or("Animals", |k| k.name());
            let dinos = if survival {
                vec![("Random, dangerous".to_string(), 0, pal.white)]
            } else {
                dinos
            };
            list(&mut c, gpu, head, dinos);
            list(
                &mut c,
                gpu,
                "Weapons",
                pick(&self.weapons, self.picked_weapons),
            );
            let mut gear = pick(&self.equip, self.picked_equip);
            if self.save.options.tranq != 0 {
                gear.push(("Tranquilizer".into(), 0, pal.white));
            }
            if let Some((price, n, f)) = self.extra() {
                let pen = if f < 1.0 { " -5%" } else { "" };
                gear.push((format!("Ammo x{n}{pen}"), price, pal.white));
            }
            // A survival brings no gear (unlimited ammunition).
            if !survival {
                list(&mut c, gpu, "Gear", gear);
            }
        }

        // Will it fit? The memory plan: how many animals, and what is
        // to spare; a hunt that doesn't fit names the pick to drop.
        let over = !self.memory().fits;
        let ready = self.step == Step::Options || self.trophy();
        if let (true, Ok(()), Some(t)) = (ready, self.can_hunt(), self.plan_extras()) {
            c.text(gpu, 8.0, 178.0, 1.0, pal.dim, &t);
        }
        let (msg, col) = match (self.step, self.can_hunt()) {
            (_, Ok(())) if ready => (self.plan_line(), pal.text),
            (Step::Options, Err(_)) if over => (self.too_much_line(), pal.red),
            (Step::Options, Err(e)) => (e.to_string(), pal.dim),
            // Taken by the arm above.
            (Step::Options, Ok(())) => (String::new(), pal.dim),
            (Step::Area, _) => ("Pick a place and the time of day".into(), pal.dim),
            (Step::Animals, _) => ("Pick the animals to hunt".into(), pal.dim),
            (Step::Gear, _) => ("Pick weapons and gear".into(), pal.dim),
            (Step::Title | Step::Settings | Step::Hunters | Step::Guide | Step::Missions, _) => {
                (String::new(), pal.dim)
            }
        };
        c.text(gpu, 8.0, 226.0, 1.0, col, &msg);
        self.c = c;
    }
}

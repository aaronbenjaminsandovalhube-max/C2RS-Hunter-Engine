//! The hunt setup: area, animals, weapons and gear, picks and the hunt's start.

use super::*;

impl Menu {
    pub(super) fn picked_mask(&self, col: usize) -> Bits {
        let c = &self.choice;
        match col {
            0 => Bits::bit(c.area),
            1 => c.dinos,
            2 => Bits::from(c.weapons),
            _ => Bits::from(u128::from(c.equip)),
        }
    }

    /// Account left after paying for the choices.
    pub(super) fn remaining(&self) -> i32 {
        let score = self.me().map_or(0, |s| s.score);
        if self.choice.observer {
            return score;
        }
        if self.choice.survival.is_some() {
            return score
                - if self.pc.dynamic_time != 0 {
                    i32::from(self.choice.equip & 16 != 0) * 150
                        + i32::from(self.choice.equip & 32 != 0) * 15
                } else {
                    0
                };
        }
        let mut spent = 0;
        for (ci, c) in self.columns.iter().enumerate() {
            let mask = self.picked_mask(ci);
            for (i, p) in c.prices.iter().enumerate() {
                if mask.has(i) {
                    spent += p;
                }
            }
        }
        score - spent
    }

    pub(super) fn can_hunt(&self) -> bool {
        self.choice.area < self.areas.len()
            && (self.choice.observer
                || (!self.choice.dinos.is_empty() || self.choice.survival.is_some())
                    && self.choice.weapons != 0)
            && self.remaining() >= 0
            && self.within_picks()
            && !self.island_forbids()
    }

    /// The island rules (`_DHC.TXT`) of the area picked; none: the area
    /// is unrestricted, as in the original menu.
    pub(super) fn island(&self) -> Option<&c2_core::dhc::Island> {
        self.island_of(self.choice.area)
    }

    /// [`Self::island`] of area `a`.
    pub(super) fn island_of(&self, a: usize) -> Option<&c2_core::dhc::Island> {
        let stem = self
            .areas
            .get(a)
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        let name = self.columns[0].names.get(a).map_or("", String::as_str);
        c2_core::dhc::island_for(self.dhc.as_ref(), &stem, name)
    }

    /// Whether item `r` of list `col` may be picked on the area picked.
    /// A survival brings its own area and animals, so nothing is barred.
    pub(super) fn island_allows(&self, col: usize, r: usize) -> bool {
        if col == 0 || self.choice.survival.is_some() {
            return true;
        }
        let Some(names) = self.columns.get(col).map(|c| &c.names) else {
            return true;
        };
        if r >= names.len() {
            return true;
        }
        c2_core::dhc::island_allows_at(self.island(), c2_core::dhc::Tab::ALL[col.min(3)], names, r)
    }

    /// Whether time of day `t` (0 dawn, 1 day, 2 night) is offered: by
    /// the instance and by the area's island.
    pub(super) fn time_offered(&self, t: usize) -> bool {
        crate::instance_rules::get().time_allowed(t)
            && (self.choice.survival.is_some() || self.island().is_none_or(|i| i.allows_time(t)))
    }

    /// Whether the picks break the area's island rules (picks kept from
    /// another area or an earlier hunt, or a save edited by hand). An
    /// observer carries no weapons, so only their animals, gear and time
    /// count.
    pub(super) fn island_forbids(&self) -> bool {
        if self.choice.survival.is_some() {
            return false;
        }
        let Some(isl) = self.island() else {
            return false;
        };
        // An observer carries no weapons.
        let barred = |col: usize| {
            let mask = self.picked_mask(col);
            let skip = col == 2 && self.choice.observer;
            (0..self.columns[col].names.len())
                .any(|i| !skip && mask.has(i) && !self.island_allows(col, i))
        };
        !isl.allows_time(self.choice.time) || (1..=3).any(barred)
    }

    /// Drops the picks the area's island does not allow and moves the
    /// time of day to one it offers (day first), as the terminal does on
    /// arrival at an island.
    pub(super) fn prune_island(&mut self) {
        // The lists change with the area.
        self.drop_hidden();
        self.fit_scroll();
        if self.island().is_none() {
            return;
        }
        for i in 0..self.columns[1].names.len() {
            if !self.island_allows(1, i) {
                self.choice.dinos.clear(i);
            }
        }
        for col in [2, 3] {
            for i in 0..self.columns[col].names.len().min(128) {
                if !self.island_allows(col, i) {
                    let bit = 1u128 << i;
                    if col == 2 {
                        self.choice.weapons &= !bit;
                    } else {
                        self.choice.equip &= !(bit as u32);
                    }
                }
            }
        }
        if !self.time_offered(self.choice.time) {
            if let Some(t) = [1, 0, 2].into_iter().find(|&t| self.time_offered(t)) {
                self.choice.time = t;
            }
        }
    }

    /// The picks are within `--max-picks` (a survival brings its own
    /// animals and weapon, so it always is).
    pub(super) fn within_picks(&self) -> bool {
        let c = &self.choice;
        MAX_PICKS.get().is_none_or(|&cap| {
            c.survival.is_some()
                || (c.dinos.count() <= cap && c.weapons.count_ones() as usize <= cap)
        })
    }

    pub(super) fn row_at(&self, col: usize) -> Option<usize> {
        let c = &self.columns[col];
        let (_, y) = self.cursor?;
        if !inside(self.cursor, c.rect) {
            return None;
        }
        let r = ((y - c.rect.1 - 6.0) / ROW_H).floor();
        if r < 0.0 || r as usize >= c.visible() {
            return None;
        }
        self.listed(col).get(r as usize + c.scroll).copied()
    }

    pub(super) fn update_setup(&mut self, input: &Input, region: u8) {
        let on_mode = inside(self.cursor, MODE_RECT) && self.choice.survival.is_some();
        let region = if on_mode { 0 } else { region };
        if input.clicked && on_mode {
            // Cycle only modes available for this install.
            let all = self.survival_modes();
            if let Some(k) = self.choice.survival {
                let i = all.iter().position(|&a| a == k).unwrap_or(0);
                self.choice.survival = Some(all[(i + 1) % all.len()]);
            }
            return;
        }
        if input.pressed(KeyCode::Escape) || (input.clicked && region == 7) {
            self.save_equipment();
            self.screen = Screen::Main;
            return;
        }
        // The wheel scrolls the list under the cursor.
        if input.scroll != 0.0 {
            for col in 0..self.columns.len() {
                if inside(self.cursor, self.columns[col].rect) {
                    let step = if input.scroll > 0.0 { -1 } else { 1 };
                    self.scroll_list(col, step);
                }
            }
        }
        // Hovering a list item shows it.
        let survival = self.choice.survival.is_some();
        for col in 0..self.columns.len() {
            if let Some(r) = self.row_at(col).filter(|_| !survival || col == 2) {
                self.choice.focus = Some((col, r));
            }
        }
        if !input.clicked {
            return;
        }
        // Survival launches directly from its mode chooser.
        if survival {
            if region == 8 && self.can_hunt() {
                self.launch_hunt();
            } else if let Some(r) = self.row_at(2) {
                self.pick(2, r);
            }
            return;
        }
        match region {
            1..=3 if self.time_offered(region as usize - 1) => {
                self.choice.time = region as usize - 1
            }
            4 => {
                self.pc.fog = i32::from(self.pc.fog == 0);
                self.pc.store();
            }
            5 => self.toggle_tranq(),
            6 => {
                self.toggle_observer();
                if self.choice.observer {
                    self.choice.survival = None;
                }
            }
            8 if self.can_hunt() => self.launch_hunt(),
            _ => {}
        }
        for col in 0..self.columns.len() {
            if let Some(r) = self.row_at(col) {
                self.pick(col, r);
            }
        }
    }

    /// Observer mode on or off (off: picks the account can't pay go).
    pub(super) fn toggle_observer(&mut self) {
        self.choice.observer = !self.choice.observer;
        if !self.choice.observer && self.remaining() < 0 {
            self.choice.dinos = Bits::NONE;
            self.choice.weapons = 0;
            self.choice.equip = 0;
        }
    }

    /// Picks (or drops) item `r` of list `col`, unless the account can't
    /// pay for it.
    pub(super) fn pick(&mut self, col: usize, r: usize) {
        // Picks are bit masks; animals go to the hunt as bits 10 and up.
        let max = match col {
            0 => self.areas.len(),
            1 => Bits::LEN - 10,
            2 => 128,
            _ => 32,
        };
        if r >= max
            || self.hides(col, r)
            || (col == 3 && matches!(r, 4 | 5) && self.pc.dynamic_time == 0)
            || (col == 3 && r == 6 && !OFFERS_ADVANCED_BINOCULARS)
            || (col == 3 && r == 7 && !scuba_offered())
        {
            return;
        }
        let bit = 1u128.checked_shl(r as u32).unwrap_or(0);
        self.choice.full = None;
        self.choice.barred = false;
        // The area's island rules (`_DHC.TXT`): a barred item can't be
        // picked (one picked elsewhere can still be dropped).
        if !self.island_allows(col, r) && !self.picked_mask(col).has(r) {
            self.choice.focus = Some((col, r));
            self.choice.barred = true;
            return;
        }
        // A full list takes no more (dropping a pick is always allowed).
        let adding = match col {
            1 => !self.choice.dinos.has(r),
            2 => self.choice.weapons & bit == 0,
            _ => false,
        };
        let count = match col {
            1 => self.choice.dinos.count(),
            _ => self.choice.weapons.count_ones() as usize,
        };
        // The hardcore hunt ruleset: gear it leaves out, and its firearm cap.
        let hc = crate::instance_rules::get().hunt;
        if self.hardcore_applies() {
            let barred = [
                (1, hc.no_radar),
                (2, hc.no_cover_scent),
                (4, hc.no_night_vision),
            ];
            if col == 3 && barred.contains(&(r, true)) && self.choice.equip & bit as u32 == 0 {
                return;
            }
            if col == 2 && adding && hc.max_firearms.is_some_and(|n| count >= n as usize) {
                self.choice.focus = Some((col, r));
                self.choice.full = Some(col);
                return;
            }
        }
        if adding && MAX_PICKS.get().is_some_and(|&cap| count >= cap) {
            self.choice.focus = Some((col, r));
            self.choice.full = Some(col);
            return;
        }
        let price = self.columns[col].prices[r];
        let old = self.choice.clone();
        match col {
            0 => self.choice.area = r,
            1 => {
                if self.choice.dinos.has(r) {
                    self.choice.dinos.clear(r);
                } else {
                    self.choice.dinos.set(r);
                }
            }
            2 => self.choice.weapons ^= bit,
            _ => self.choice.equip ^= bit as u32,
        }
        // What the new area hides goes with it, so it is not paid for.
        if col == 0 {
            self.drop_hidden();
        }
        // Can't spend more than the account holds.
        if self.remaining() < 0 && price > 0 {
            self.choice = Choice {
                focus: Some((col, r)),
                ..old
            };
        }
        if col == 0 {
            self.prune_island();
        }
    }

    /// The note for a pick or start the island rules refuse.
    pub(super) fn island_note(&self) -> String {
        let area = self.columns[0].names.get(self.choice.area);
        format!(
            "Not allowed on {}",
            area.map_or("this area", String::as_str)
        )
    }

    /// Starts the hunt the choices describe.
    pub(super) fn launch_hunt(&mut self) {
        debug_assert!(self.within_picks(), "hunt started over --max-picks");
        if self.choice.survival.is_none() {
            self.save_equipment();
            self.remember_hunt();
        }
        let mut c = self.choice.clone();
        // Mobile survival: Mount Ravan (a standalone game: its last area),
        // daylight, shotgun, no equipment.
        if c.survival.is_some() {
            let stems: Vec<String> = self
                .areas
                .iter()
                .map(|p| {
                    p.file_stem()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                })
                .collect();
            c.area = c2_core::game::survival_area(&stems, self.classic_survival).unwrap_or(c.area);
            c.time = 1;
            c.dinos = Bits::ALL;
            c.equip = 0;
        }
        if c.survival.is_none() {
            c.time = crate::instance_rules::get().allowed_time(c.time);
        }
        let time = [TimeOfDay::Dusk, TimeOfDay::Day, TimeOfDay::Night][c.time];
        // Script mods may pick the time of the hunts from now on.
        #[cfg(feature = "lua")]
        let time = crate::scripts::next_time().unwrap_or(time);
        // An observer's picked animals are placed and shown on the radar;
        // with none picked, the original's random mix.
        let targets = c.dinos.up(10);
        let weapons = if c.observer { 0 } else { c.weapons };
        let map = self.areas[c.area].clone();
        let double = !c.observer && c.equip & 8 != 0;
        self.start(map, time, targets, weapons, double, c.observer);
        let hardcore = self.hardcore_applies();
        if let Some(l) = &mut self.launch {
            l.survival = c.survival;
            l.hardcore = hardcore;
        }
    }

    /// Whether the instance's hardcore hunt ruleset applies to the hunt
    /// being set up. A "Hardcore hunt" entry (`hardcore_entry`) asks for it and
    /// its regular "Hunt setup" never has it. The original menu has no
    /// second entry, so there an instance that turns the ruleset on
    /// plays every hunt by it. Survival never does.
    pub(super) fn hardcore_applies(&self) -> bool {
        self.choice.survival.is_none() && (self.choice.hardcore || !self.hardcore_entry())
    }

    /// Whether the menu has a Hardcore Hunt entry of its own to ask for the
    /// ruleset. Only the terminal does; the original and phone menus have
    /// none, so an instance-locked ruleset (and `--classic`, which plays the
    /// original menu) keeps applying to their every hunt.
    pub(super) fn hardcore_entry(&self) -> bool {
        self.terminal_style()
    }

    /// APK-independent modes, with Classic hidden for standalone rosters
    /// and Hardcore only when the instance offers it (the launcher) and the
    /// player has not turned it off. None unless survival is
    /// offered (the launcher's switch), so the menus show no survival.
    pub(super) fn survival_modes(&self) -> Vec<SurvivalKind> {
        let mut v = Vec::new();
        if !self.survival_offered {
            return v;
        }
        if self.classic_survival {
            v.push(SurvivalKind::Classic);
        }
        v.push(SurvivalKind::Modded);
        if crate::survival_setup::hardcore_offered(&crate::instance_rules::get(), &self.pc) {
            v.push(SurvivalKind::Hardcore);
        }
        v
    }

    /// The `i`-th of `n` buttons of the survival chooser.
    pub(super) fn pick_rect(i: usize, n: usize) -> Rect {
        let h = 44.0;
        let top = 300.0 - (n as f32 * h) / 2.0;
        (300.0, top + i as f32 * h, 424.0, 36.0)
    }

    pub(super) fn start_survival(&mut self, kind: SurvivalKind) {
        self.choice.survival = Some(kind);
        self.choice.observer = false;
        self.choice.focus = None;
        // The hunt picks it again by model (`hunt_view::load`).
        let named: Vec<(&str, &str)> = self.columns[2]
            .names
            .iter()
            .map(|n| (n.as_str(), ""))
            .collect();
        self.choice.weapons = c2_core::game::survival_weapon(&named).map_or(0, |i| 1u128 << i);
        self.choice.equip = 0;
        self.launch_hunt();
    }

    /// Keeps the accessory choice in the save, as the original does.
    pub(super) fn save_equipment(&mut self) {
        let e = self.choice.equip;
        if let Some(s) = self.me_mut() {
            let on = |bit: u32| i32::from(e & bit != 0);
            s.options.camo = on(1);
            s.options.radar = on(2);
            s.options.scent = on(4);
        }
        self.store_me();
    }

    pub(super) fn start(
        &mut self,
        map: PathBuf,
        time: TimeOfDay,
        targets: Bits,
        weapons: u128,
        double_ammo: bool,
        observer: bool,
    ) {
        let Some(reg) = self.me().map(|s| s.reg_number) else {
            return;
        };
        let (night_vision, flashlight) =
            crate::hunt_view::lights_bought(self.pc.dynamic_time != 0, self.choice.equip);
        self.launch = Some(HuntSetup {
            game_dir: self.game_dir.clone(),
            map,
            time,
            seed: None,
            targets,
            weapons,
            double_ammo,
            observer,
            survival: None,
            survival_budget: 0,
            hardcore: false,
            reg,
            from_menu: true,
            pc: self.pc,
            night_vision,
            flashlight,
            advanced_binoculars: OFFERS_ADVANCED_BINOCULARS
                && self.choice.equip & ADVANCED_BINOCULARS != 0,
            scuba: scuba_offered() && self.choice.equip & SCUBA != 0,
        });
        self.shown_loading = false;
        self.term_loading = None;
        self.screen = Screen::Loading;
        // The hunt opens its own sound output.
        self.beeper = None;
    }

    pub(super) fn draw_setup(&self, out: &mut Vec<Sprite>, region: u8) {
        let on_mode = inside(self.cursor, MODE_RECT) && self.choice.survival.is_some();
        // A time of day the instance doesn't offer doesn't light up.
        let barred = (1..=3).contains(&region) && !self.time_offered(region as usize - 1);
        let region = if on_mode || barred { 0 } else { region };
        let c = &self.choice;
        let mut lit = vec![region, c.time as u8 + 1];
        if self.tranq() {
            lit.push(5);
        }
        if c.observer {
            lit.push(6);
        }
        self.board(out, &self.setup, &lit);
        // The original's empty box beside the times of day: the fog toggle.
        let on = self.pc.fog != 0;
        let fc = if on || region == 4 { PICKED } else { DIM };
        self.text(
            out,
            301.0 - self.text_width(14.0, "FOG") / 2.0,
            304.0,
            14.0,
            fc,
            "FOG",
        );
        let score = self.me().map_or(0, |s| s.score);
        let left = self.remaining();
        for (x, v) in [(332.0, score), (408.0, left)] {
            let t = v.to_string();
            let col = if v < 0 { [1.0, 0.3, 0.2, 1.0] } else { TEXT };
            self.text(
                out,
                x + (62.0 - self.text_width(14.0, &t)) / 2.0,
                42.0,
                14.0,
                col,
                &t,
            );
        }
        let us = self.me().is_some_and(|s| s.options.sys != 0);
        for (ci, col) in self.columns.iter().enumerate() {
            // A survival: only the guns; the rest is random.
            if c.survival.is_some() && ci != 2 {
                let note = ["Mount Ravan", "Wave animals", "Shotgun only", "-"][ci.min(3)];
                let note = if ci == 1 { "Random, dangerous" } else { note };
                self.text(out, col.rect.0 + 6.0, col.rect.1 + 6.0, 12.0, DIM, note);
                continue;
            }
            let mask = self.picked_mask(ci);
            let hover_row = self.row_at(ci);
            let rows = self.listed(ci);
            let shown = col.scroll..col.scroll + col.visible();
            for (row, &i) in rows.iter().enumerate() {
                if !shown.contains(&row) {
                    continue;
                }
                let name = &col.names[i];
                let y = col.rect.1 + 6.0 + (row - col.scroll) as f32 * ROW_H;
                let picked = mask.has(i);
                let price = col.prices[i];
                let back = if ci == 0 { self.hidden_cost(i) } else { 0 };
                let affordable = c.observer || picked || left + back - price >= 0;
                let color = if picked {
                    PICKED
                } else if !affordable || !self.island_allows(ci, i) {
                    DIM
                } else if hover_row == Some(i) {
                    HOVER
                } else {
                    TEXT
                };
                let p = price.to_string();
                let w = self.text_width(12.0, &p);
                // Long names give way to the price.
                let room = col.rect.2 - 22.0 - w;
                let mut name = name.clone();
                while self.text_width(12.0, &name) > room && name.pop().is_some() {}
                self.text(out, col.rect.0 + 6.0, y, 12.0, color, &name);
                self.text(out, col.rect.0 + col.rect.2 - 8.0 - w, y, 12.0, color, &p);
            }
            // More rows above / below: scroll with the wheel.
            let mid = col.rect.0 + col.rect.2 / 2.0 - 4.0;
            if col.scroll > 0 {
                self.text(out, mid, col.rect.1 - 6.0, 12.0, TEXT, "^");
            }
            if col.scroll + col.visible() < rows.len() {
                self.text(out, mid, col.rect.1 + col.rect.3 - 8.0, 12.0, TEXT, "v");
            }
        }
        // Our survival switch (a survival only).
        let mode = c.survival.map_or("", |k| match k {
            SurvivalKind::Classic => "CLASSIC SURVIVAL",
            SurvivalKind::Modded => "MODDED SURVIVAL",
            SurvivalKind::Hardcore => "HARDCORE SURVIVAL",
        });
        let mc = if on_mode {
            HOVER
        } else if c.survival.is_some() {
            PICKED
        } else {
            DIM
        };
        let (mx, my, mw, _) = MODE_RECT;
        let mx = mx + (mw - self.text_width(14.0, mode)) / 2.0;
        self.text(out, mx, my + 8.0, 14.0, mc, mode);
        let mode_text: Vec<String> = [
            "Survival (click to change the kind).",
            "",
            "Waves of dangerous animals, picked",
            "at random, come for you, more each",
            "wave, in Mount Ravan's ravine. Health and",
            "ammunition come back between waves.",
            "Free; no trophies or score.",
            "Budget: twice cheapest attacker; +10% per round.",
            "Classic: base-game animals only.",
            "Modded: all eligible installed animals.",
        ]
        .map(String::from)
        .to_vec();
        // The view and info panels: the focused item, or a hovered toggle.
        let (pic, text): (Option<usize>, &[String]) = match region {
            _ if on_mode || (c.survival.is_some() && c.focus.is_none()) => (None, &mode_text),
            1..=3 => (None, &self.day_texts[region as usize - 1]),
            4 => (None, &self.fog_text),
            5 => (None, &self.tranq_text),
            6 => (None, &self.observe_text),
            _ => match c.focus {
                Some((ci, r)) => {
                    let col = &self.columns[ci];
                    let t = if us { &col.texts_us } else { &col.texts };
                    (
                        col.pics.get(r).copied().flatten(),
                        t.get(r).map_or(&[][..], |v| &v[..]),
                    )
                }
                None => (None, &self.day_texts[c.time]),
            },
        };
        self.image_native(out, pic, 38.0, 74.0);
        for (i, l) in text.iter().enumerate().take(11) {
            self.text(out, 416.0, 80.0 + i as f32 * 17.0, 12.0, TEXT, l);
        }
        let cap = MAX_PICKS.get().copied().unwrap_or(0);
        if !self.can_hunt() && region == 8 {
            let why = if !self.within_picks() {
                format!("At most {cap} animals and {cap} weapons")
            } else if self.island_forbids() {
                self.island_note()
            } else if self.choice.dinos.is_empty() && self.choice.survival.is_none() {
                "Choose dinosaurs to hunt".into()
            } else {
                "Choose a weapon".into()
            };
            self.text(out, 420.0, 566.0, 12.0, HOVER, &why);
        } else if c.barred {
            self.text(out, 420.0, 566.0, 12.0, HOVER, &self.island_note());
        } else if let Some(col) = c.full {
            let what = if col == 1 { "animals" } else { "weapons" };
            let hc = crate::instance_rules::get().hunt.max_firearms;
            let hc = hc.filter(|_| self.hardcore_applies());
            let cap = match hc.filter(|_| col == 2) {
                Some(n) if cap == 0 || (n as usize) < cap => n as usize,
                _ => cap,
            };
            let note = format!("Limit reached: {cap} {what} per hunt");
            self.text(out, 420.0, 566.0, 12.0, HOVER, &note);
        }
    }
}

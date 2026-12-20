//! The main menu, its statistics panel, and the MORE pages: the phone's,
//! and the classic board's (the main board relettered, `patch.rs`).

use super::actions::{region_action, MainAction, MenuEntry};
use super::*;

/// The original board's extra buttons, stacked under the first: the one
/// `action` takes among those the menu offers (survival,
/// multiplayer, more), or the first's place when it is not offered.
fn extra_button_rect(offer: &super::actions::Offer, action: &MainAction) -> Rect {
    let order = [
        (MainAction::Survival, offer.survival),
        (MainAction::Multiplayer, offer.multiplayer),
        (
            MainAction::Missions,
            offer.missions && !offer.options_is_more,
        ),
    ];
    let n = order
        .iter()
        .take_while(|(a, _)| a != action)
        .filter(|(_, on)| *on)
        .count();
    (
        SURVIVAL_BUTTON.0,
        SURVIVAL_BUTTON.1 + n as f32 * (SURVIVAL_BUTTON.3 + 6.0),
        SURVIVAL_BUTTON.2,
        SURVIVAL_BUTTON.3,
    )
}

impl Menu {
    /// A click on the classic MORE page: the button of the region under the
    /// cursor, if the page has it. Elsewhere does nothing (Escape closes).
    fn click_more_page(&mut self, region: u8, survival: bool) {
        if inside(self.cursor, (84.0, 4.0, 272.0, 34.0)) {
            self.name = self.me().map(|p| p.player_name()).unwrap_or_default();
            self.picked = self.player;
            self.more = false;
            self.screen = Screen::Register;
            return;
        }
        let slots = self.more_page_slots();
        let hit = usize::from(region)
            .checked_sub(1)
            .and_then(|i| slots.get(i))
            .and_then(Option::as_ref);
        match hit.map(|e| &e.action) {
            Some(MainAction::Options) => (self.more, self.screen) = (false, Screen::Options),
            Some(MainAction::Survival) => (self.more, self.survival_pick) = (false, survival),
            Some(MainAction::HardcoreHunt) => {
                self.more = false;
                self.choice.hardcore = true;
                self.open_setup();
            }
            Some(MainAction::Missions) => {
                self.more = false;
                self.open_missions_screen();
            }
            Some(MainAction::Back) => self.more = false,
            _ => {}
        }
    }

    /// The MORE page's wording over its erased art: the sprites of the
    /// buttons it has (lit under the cursor), a drawn badge for a button
    /// whose art could not be erased.
    fn draw_more_page_words(
        &self,
        out: &mut Vec<Sprite>,
        region: u8,
        slots: &[Option<MenuEntry>; 5],
    ) {
        let has = |r: u8| slots[usize::from(r) - 1].is_some();
        for &(r, rect, idle, hover) in &self.more_page.labels {
            if has(r) {
                self.image(out, Some(if r == region { hover } else { idle }), rect);
            }
        }
        for &(r, rect) in &self.more_page.badges {
            if let Some(e) = &slots[usize::from(r) - 1] {
                self.fill(out, rect, [0.0, 0.0, 0.0, 0.6]);
                let col = if r == region { HOVER } else { SAND };
                let x = rect.0 + (rect.2 - self.text_width(16.0, e.label)) / 2.0;
                self.text(out, x, rect.1 + (rect.3 - 16.0) / 2.0, 16.0, col, e.label);
            }
        }
    }

    pub(super) fn update_main(&mut self, input: &Input, region: u8) {
        if input.pressed(KeyCode::Escape) {
            if self.survival_pick {
                self.survival_pick = false;
            } else if self.more {
                (self.more, self.stats) = (false, false);
            } else {
                self.screen = Screen::Quit;
            }
            return;
        }
        if !input.clicked {
            return;
        }
        if self.survival_pick {
            // Which survival: a button each, elsewhere closes.
            let modes = self.survival_modes();
            let hit =
                (0..modes.len()).find(|&i| inside(self.cursor, Self::pick_rect(i, modes.len())));
            self.survival_pick = false;
            if let Some(i) = hit {
                self.start_survival(modes[i]);
            }
            return;
        }
        let offer = self.offer();
        let kit = offer.kit;
        let action = region_action(kit, region).filter(|a| offer.offers(a));
        // The patched board's OPTIONS region is MORE (Settings is on its page).
        let action = match action {
            Some(MainAction::Options) if offer.options_is_more => Some(MainAction::More),
            a => a,
        };
        if !kit && self.more {
            self.click_more_page(region, offer.survival);
            return;
        }
        let survive = if kit {
            action == Some(MainAction::Survival)
        } else {
            offer.survival
                && (action == Some(MainAction::Survival) || inside(self.cursor, SURVIVAL_BUTTON))
        };
        if survive {
            self.survival_pick = offer.survival;
            return;
        }
        // Where the art has no MORE, Missions is a button under the board.
        if !kit
            && offer.missions
            && !offer.options_is_more
            && inside(
                self.cursor,
                extra_button_rect(&offer, &MainAction::Missions),
            )
        {
            self.open_missions_screen();
            return;
        }
        #[cfg(feature = "multiplayer")]
        if !kit
            && offer.multiplayer
            && (action == Some(MainAction::Multiplayer)
                || inside(
                    self.cursor,
                    extra_button_rect(&offer, &MainAction::Multiplayer),
                ))
        {
            self.open_multiplayer();
            return;
        }
        // The name field: change hunter.
        if (!kit || self.more) && inside(self.cursor, (84.0, 4.0, 272.0, 34.0)) {
            self.name = self.me().map(|p| p.player_name()).unwrap_or_default();
            self.picked = self.player;
            self.screen = Screen::Register;
            return;
        }
        match action {
            Some(MainAction::Hunt) => self.open_setup(),
            Some(MainAction::Options) => self.screen = Screen::Options,
            Some(MainAction::Trophy) => {
                if let Some(trophy) =
                    find_file(&self.huntdat, "AREAS").and_then(|a| find_file(&a, "TROPHY.MAP"))
                {
                    self.start(trophy, TimeOfDay::Day, Bits::NONE, Bits::NONE, false, false);
                }
            }
            Some(MainAction::Credits) => self.screen = Screen::Credits,
            Some(MainAction::Quit) => self.screen = Screen::Quit,
            Some(MainAction::More) => (self.more, self.stats) = (true, false),
            Some(MainAction::Back) => (self.more, self.stats) = (false, false),
            Some(MainAction::Stats) => {
                self.stats = !self.stats;
                if let (true, Some(p)) = (self.stats, self.me()) {
                    self.record = crate::save::load_record(p.reg_number);
                }
            }
            _ => {}
        }
    }

    pub(super) fn main_board(&self) -> &Board {
        let more = self.offer().options_is_more;
        if self.stats {
            if more {
                &self.stats_more
            } else {
                &self.stats_board
            }
        } else if self.more && self.kit.is_some() {
            &self.more_board
        } else if self.more && more {
            &self.more_page.board
        } else if more {
            &self.main_more
        } else {
            &self.main
        }
    }

    pub(super) fn draw_main(&self, out: &mut Vec<Sprite>, region: u8) {
        let b = self.main_board();
        let classic_more = self.more && self.kit.is_none();
        let slots = classic_more.then(|| self.more_page_slots());
        let mut lit = vec![region];
        if let Some(slots) = &slots {
            // Only the buttons the page has light up.
            lit.retain(|&r| {
                slots
                    .get(usize::from(r).wrapping_sub(1))
                    .is_some_and(Option::is_some)
            });
        }
        if self.stats {
            lit.push(6);
        }
        self.board(out, b, &lit);
        if let Some(slots) = &slots {
            self.draw_more_page_words(out, region, slots);
        }
        let Some(p) = self.me() else { return };
        let kit = self.kit.is_some();
        if !kit || self.more {
            self.text(out, 92.0, 14.0, 16.0, SAND, &p.player_name());
            self.text(out, 474.0, 14.0, 16.0, SAND, &p.score.to_string());
        }
        // Survival: choose Classic/Modded, then launch immediately.
        let modes = self.survival_modes();
        let mut buttons = Vec::new();
        if self.survival_pick {
            self.fill(out, (0.0, 0.0, 1024.0, 768.0), [0.0, 0.0, 0.0, 0.5]);
            for (i, k) in modes.iter().enumerate() {
                let label = match k {
                    SurvivalKind::Classic => "CLASSIC",
                    SurvivalKind::Modded => "MODDED",
                    SurvivalKind::Hardcore => "HARDCORE",
                };
                buttons.push((Self::pick_rect(i, modes.len()), label));
            }
        } else if !kit && !self.more {
            // The buttons the original board has no region for.
            for e in self.main_entries() {
                match e.action {
                    // The patched art's MORE is in the picture; a badge stands
                    // in for it only where the art could not be patched.
                    MainAction::More if self.offer().options_is_more => {
                        if let Some(r) = self.more_badge {
                            buttons.push((r, e.label));
                        }
                    }
                    MainAction::Survival | MainAction::Missions | MainAction::Multiplayer => {
                        buttons.push((extra_button_rect(&self.offer(), &e.action), e.label));
                    }
                    _ => {}
                }
            }
        }
        for (r, label) in buttons {
            self.fill(out, r, [0.0, 0.0, 0.0, 0.6]);
            let col = if inside(self.cursor, r) { HOVER } else { SAND };
            let x = r.0 + (r.2 - self.text_width(16.0, label)) / 2.0;
            self.text(out, x, r.1 + 7.0, 16.0, col, label);
        }
        if !self.stats {
            return;
        }
        // The panel: the PC's at the right edge, the phone's wider.
        let (sx, sw) = if kit { (548.0, 252.0) } else { (612.0, 186.0) };
        let us = p.options.sys != 0;
        let rank = ["Beginner", "Advanced", "Expert"]
            .get(p.rank.clamp(0, 2) as usize)
            .copied()
            .unwrap_or("");
        for (y0, st, extra) in [
            (74.0, &p.last, None),
            (204.0, &p.total, Some(format!("Rank: {rank}"))),
        ] {
            // `path` is in half metres (distance / 128 units).
            let metres = st.path * 2.0;
            let path = if us {
                format!("{:.2} mi", metres / 1609.3)
            } else {
                format!("{:.2} km", metres / 1000.0)
            };
            let t = st.time.max(0.0) as i32;
            let lines = [
                format!("Path: {path}"),
                format!("Time: {}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
                format!("Shots: {}", st.shots_made),
                format!("Success: {}", st.success),
            ];
            for (i, l) in lines.iter().chain(extra.iter()).enumerate() {
                self.text(out, sx, y0 + i as f32 * 18.0, 12.0, SAND, l);
            }
        }
        // Records (ours: `trophy0N.rec`).
        use c2_core::record::Mode;
        let r = &self.record;
        let dist = |m: f32| {
            if us {
                format!("{:.0} ft", m / 0.3)
            } else {
                format!("{m:.0} m")
            }
        };
        let short = |s: &str| s.chars().take(12).collect::<String>();
        let mut lines = vec![("Records".to_string(), PICKED)];
        if let Some(k) = r.longest() {
            lines.push((format!("Longest: {}", dist(k.range)), SAND));
            lines.push((
                format!("  {} ({})", short(&k.animal), short(&k.weapon)),
                TEXT,
            ));
        }
        if let Some(k) = r.best() {
            lines.push((format!("Best kill: {}", k.score), SAND));
            lines.push((format!("  {}", short(&k.animal)), TEXT));
        }
        lines.push((format!("Kills: {} hunt", r.count(Mode::Hunt)), SAND));
        lines.push((format!("  {} survival", r.count(Mode::Survival)), SAND));
        lines.push((format!("Best wave: {}", r.best_wave), SAND));
        let h = lines.len() as f32 * 18.0 + 10.0;
        self.fill(out, (sx - 8.0, 322.0, sw, h), [0.0, 0.0, 0.0, 0.65]);
        for (i, (l, c)) in lines.iter().enumerate() {
            self.text(out, sx, 330.0 + i as f32 * 18.0, 12.0, *c, l);
        }
    }
}

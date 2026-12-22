//! The bottom screen's taps and buttons (Back, Start, Next), and the
//! hunter and settings changes they make.

use super::{
    hunter_row, pick_rect, title_layout, unstick, Cell, Menu, Step, TitleButton, BACK, EXTRA_AMMO,
    NEXT, O_AMBIENT, O_FLEE, O_FRIENDLY, O_RANDOM, O_SECRET, O_SPEED_BAR, O_SPEED_DOWN, O_SPEED_UP,
    O_SPRITES, O_STEALTH, PAGE_NEXT, PAGE_PREV,
};
use crate::draw2d::{in_hex, inside};
use crate::hunt::Setup;
use c2_core::game::SurvivalKind;

impl Menu {
    pub(super) const TRANQ: [f32; 4] = [56.0, 178.0, 96.0, 24.0];
    pub(super) const OBSERVE: [f32; 4] = [168.0, 178.0, 96.0, 24.0];

    /// A tap at bottom-screen (x, y); `Some` = start this hunt.
    pub fn tap(&mut self, x: f32, y: f32) -> Option<Setup> {
        self.message = None;
        if self.shadow_ask {
            self.settings_tap(x, y);
            return None;
        }
        if inside(BACK, x, y) {
            self.back();
            return None;
        }
        // Settings draws no Next button: its DHC toggle sits in that
        // corner and a tap there must reach it (A still leaves).
        if inside(NEXT, x, y) && self.step != Step::Settings {
            return self.next();
        }
        if self.grid_of(self.step).pages > 1 {
            if inside(PAGE_PREV, x, y) {
                self.flip_page(-1);
                return None;
            }
            if inside(PAGE_NEXT, x, y) {
                self.flip_page(1);
                return None;
            }
        }
        let hit = |cells: &[Cell]| {
            cells
                .iter()
                .position(|&(cx, cy, r)| in_hex(cx, cy, r, x, y))
        };
        match self.step {
            Step::Title if self.survival_pick => {
                // Which survival: a button each; elsewhere goes back.
                self.survival_pick = false;
                let modes = self.survival_modes();
                if let Some(&(kind, _)) = (0..modes.len())
                    .find(|&i| inside(pick_rect(i), x, y))
                    .map(|i| &modes[i])
                {
                    return self.start_survival(kind);
                }
            }
            Step::Title => match title_layout::hit(&self.title_layout(), x, y) {
                Some(TitleButton::Play) => self.open_setup(),
                Some(TitleButton::Survival) => self.survival_pick = true,
                Some(TitleButton::Trophies) if self.trophy_room => {
                    return Some(self.trophy_setup());
                }
                Some(TitleButton::Settings) => self.step = Step::Settings,
                Some(TitleButton::Profile) => self.step = Step::Hunters,
                Some(TitleButton::FieldGuide) => self.step = Step::Guide,
                Some(TitleButton::Missions) => self.open_missions(),
                Some(TitleButton::Quit) => self.quit = true,
                Some(TitleButton::Trophies) | None => {}
            },
            Step::Hunters => {
                let list = crate::save::hunters();
                if let Some(i) = (0..list.len() + 1).find(|&i| inside(hunter_row(i), x, y)) {
                    match list.get(i) {
                        Some(&(n, _)) => self.switch_hunter(n),
                        None if crate::save::free_slot().is_some() => self.want_name = true,
                        None => self.message = Some("Six profiles already".into()),
                    }
                }
            }
            Step::Settings => self.settings_tap(x, y),
            // Its own input (`guide_input`).
            Step::Guide | Step::Missions => {}
            Step::Area => {
                if let Some(i) = hit(&self.area_cells()) {
                    self.area = i;
                    self.prune_island();
                    let a = &self.areas[i].1;
                    self.focus = Some(format!("{}  {} pts", a.name, a.price));
                } else if let Some(t) = hit(&Self::time_cells()).filter(|&t| self.time_offered(t)) {
                    self.time = t;
                }
            }
            Step::Animals => {
                if let Some(i) = hit(&self.dino_cells()) {
                    self.focus = Some(self.toggle(Step::Animals, i, false));
                }
            }
            Step::Options => {
                let offered = self.random_ambients_offered();
                // The secret animals' row (`plan.rs`), taken below.
                let secret = inside(O_SECRET, x, y) && self.secrets_offered();
                let s = &mut self.settings;
                if secret {
                } else if inside(O_SPEED_DOWN, x, y) {
                    s.run_pct = (s.run_pct - 5).max(50);
                } else if inside(O_SPEED_UP, x, y) {
                    s.run_pct = (s.run_pct + 5).min(100);
                } else if inside(O_SPEED_BAR, x, y) {
                    let f = (x - O_SPEED_BAR[0]) / O_SPEED_BAR[2];
                    s.run_pct = (50 + (f * 50.0 / 5.0).round() as i32 * 5).clamp(50, 100);
                } else if inside(O_AMBIENT, x, y) {
                    s.ambient = !s.ambient;
                    self.focus = Some(if s.ambient {
                        format!(
                            "As many as memory leaves, up to {}",
                            crate::settings::AMBIENT_CAP
                        )
                    } else {
                        "No ambient animals".into()
                    });
                } else if inside(O_RANDOM, x, y) && offered {
                    s.random_ambients = !s.random_ambients;
                } else if inside(O_FRIENDLY, x, y) {
                    s.friendly = !s.friendly;
                    self.focus = Some(if s.friendly {
                        "Animals notice you from closer".into()
                    } else {
                        "Animals see you from the full 76 cells".into()
                    });
                } else if inside(O_SPRITES, x, y) {
                    s.tree_sprites = !s.tree_sprites;
                    self.focus = Some(if s.tree_sprites {
                        "Trees as flat sprites: faster forests".into()
                    } else {
                        "Trees as models near you".into()
                    });
                } else if inside(O_FLEE, x, y) {
                    s.bounded_flee = !s.bounded_flee;
                    self.focus = Some(if s.bounded_flee {
                        "Scared animals stay on the map (experimental)".into()
                    } else {
                        "Scared animals flee as in the original".into()
                    });
                } else if inside(O_STEALTH, x, y) {
                    s.stealth = !s.stealth;
                    self.focus = Some(if s.stealth {
                        "Crouch toggles; turn the 3DS to aim".into()
                    } else {
                        "Crouch while held".into()
                    });
                }
                if secret {
                    self.tap_secrets();
                }
            }
            Step::Gear => {
                if let Some(i) = hit(&self.gear_cells()) {
                    let (nw, ne) = (self.weapons.len(), self.equip.len());
                    self.focus = Some(if i < nw {
                        self.toggle(Step::Gear, i, false)
                    } else if i < nw + ne {
                        self.toggle(Step::Gear, i - nw, true)
                    } else {
                        self.cycle_extra_ammo()
                    });
                } else if self.survival.is_some()
                    && (inside(Self::TRANQ, x, y) || inside(Self::OBSERVE, x, y))
                {
                    let all: Vec<_> = self.survival_modes().into_iter().map(|(k, _)| k).collect();
                    let i = all
                        .iter()
                        .position(|&k| Some(k) == self.survival)
                        .unwrap_or(0);
                    let k = all[(i + 1) % all.len()];
                    self.survival = Some(k);
                    self.focus = Some(
                        match k {
                            SurvivalKind::Classic => "Stock animals; menu prices, +10% per wave",
                            // Not offered on the 3DS (PC only for now).
                            SurvivalKind::Modded | SurvivalKind::Hardcore => {
                                "All eligible animals; menu prices, +10% per wave"
                            }
                        }
                        .into(),
                    );
                } else if self.tranq_ask {
                    self.answer_tranq(x, y);
                } else if inside(Self::TRANQ, x, y) {
                    let t = &mut self.save.options.tranq;
                    *t = i32::from(*t == 0);
                    self.tranq_ask = *t != 0 && self.settings.multi_ammo;
                } else if inside(Self::OBSERVE, x, y) {
                    self.observer = !self.observer;
                }
            }
        }
        None
    }

    /// Extra ammo: off -> x1 -> x2 -> x3 -> off, skipping what can't be
    /// paid for.
    pub(super) fn cycle_extra_ammo(&mut self) -> String {
        let old = self.extra_ammo;
        loop {
            self.extra_ammo = (self.extra_ammo + 1) % (EXTRA_AMMO.len() + 1);
            if self.extra_ammo == 0 || self.remaining() >= 0 {
                break;
            }
        }
        if old == 0 && self.extra_ammo == 0 {
            self.message = Some("Not enough points".into());
        }
        match self.extra() {
            Some((price, n, f)) if f < 1.0 => {
                format!("{n} refill(s), {price} pts, -5% score")
            }
            Some((price, n, _)) => format!("{n} refills, {price} pts"),
            None => "Extra ammo: off".into(),
        }
    }

    /// B / the Back button.
    pub fn back(&mut self) {
        // B answers "Show shadows" with No.
        if self.shadow_ask {
            self.answer_shadows(false);
            return;
        }
        if matches!(self.step, Step::Settings | Step::Options) {
            self.reload = self.settings.all_huntable != self.on_disk.0.all_huntable;
            self.store_settings();
        }
        // The game options live in the save, as on PC.
        if self.step == Step::Settings && self.save.options != self.on_disk.1 {
            crate::save::store(&self.save);
            self.on_disk.1 = self.save.options;
        }
        self.step = match self.step {
            Step::Title | Step::Settings | Step::Area | Step::Hunters => Step::Title,
            Step::Guide => {
                self.guide = None;
                Step::Title
            }
            Step::Missions => {
                self.mission_screen = None;
                Step::Title
            }
            Step::Animals => Step::Area,
            Step::Gear if self.survival.is_some() => Step::Title,
            Step::Gear => Step::Animals,
            Step::Options => Step::Gear,
        };
    }

    /// START: back to the title, or quit from it.
    pub fn start_button(&mut self) {
        if self.shadow_ask {
            self.answer_shadows(false);
            return;
        }
        if self.step == Step::Title {
            self.quit = true;
        } else {
            self.back();
            self.step = Step::Title;
        }
    }

    /// A / the Next (or Hunt) button.
    pub fn next(&mut self) -> Option<Setup> {
        // A answers "Show shadows" with Yes.
        if self.shadow_ask {
            self.answer_shadows(true);
            return None;
        }
        match self.step {
            Step::Title => {
                self.drop_hidden();
                self.term_fit();
                self.step = Step::Area;
            }
            Step::Settings | Step::Hunters | Step::Guide | Step::Missions => self.back(),
            Step::Area if !self.trophy() => self.step = Step::Animals,
            Step::Animals => self.step = Step::Gear,
            Step::Gear => self.step = Step::Options,
            // Our survival: the guns, the options, then in.
            Step::Options if self.survival.is_some() => {
                self.store_settings();
                self.roll_survival();
                match self.can_hunt() {
                    Ok(()) => return Some(self.setup()),
                    Err(e) => self.message = Some(e.into()),
                }
            }
            _ => match self.can_hunt() {
                Ok(()) => {
                    self.store_equipment();
                    self.store_settings();
                    return Some(self.setup());
                }
                Err(e) => self.message = Some(e.into()),
            },
        }
        None
    }

    pub(super) fn store_settings(&mut self) {
        if self.settings == self.on_disk.0 {
            return;
        }
        match self.settings.store() {
            Ok(()) => self.on_disk.0 = self.settings,
            Err(e) => self.message = Some(format!("settings not saved: {e}")),
        }
    }

    /// Hunter `n` plays (its save and record), from now on and next time.
    fn switch_hunter(&mut self, n: i32) {
        crate::save::use_hunter(n);
        self.save = unstick(
            crate::save::load(self.rules.menu.start_points()),
            &self.rules.menu,
        );
        self.record = crate::save::load_record();
        self.on_disk.1 = self.save.options;
        let o = self.save.options;
        self.picked_equip = [o.camo, o.radar, o.scent]
            .iter()
            .enumerate()
            .filter(|(_, &on)| on != 0)
            .map(|(i, _)| i)
            .collect();
        self.settings.hunter = n;
        self.store_settings();
        self.step = Step::Title;
    }

    /// A new hunter called `name` (from the system keyboard).
    pub fn new_hunter(&mut self, name: &str) {
        let Some(n) = crate::save::free_slot() else {
            return;
        };
        let name = if name.is_empty() { "Hunter" } else { name };
        match crate::save::create(n, name, self.rules.menu.start_points()) {
            Ok(_) => self.switch_hunter(n),
            Err(e) => self.message = Some(format!("save failed: {e}")),
        }
    }

    pub fn set_message(&mut self, m: String) {
        self.message = Some(m);
    }
}

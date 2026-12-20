//! The Missions page: an Easy and a Hard tab of rows, one per mission, with
//! its pictures, locked guns and gear, and a bar (empty until completed,
//! then green; red once tried and failed). The rules are the shared
//! terminal's (`c2_core::dhc::terminal`, over `c2_core::dhc::missions`),
//! driven here by the pad and by touch; this file reads the game's missions,
//! draws them, starts a mission's hunt and stores an unlock in the hunter's
//! files (`menu_profile.rs`).
//!
//! The Wii U keeps every mission whose map, animals and weapons the game
//! lists: the 3DS's memory skip (`c2-cook`) does not apply here.

use super::{button, Action, Id, Menu, Page, BACK, EQUIPMENT_NAMES, MODE_HUNT};
use crate::hunt_setup::HuntChoice;
use crate::install::Install;
use crate::pick_mask::{PickMask, PICKS};
use crate::ui::{measure, rect, Canvas, Rect, Rgba, HEIGHT, WIDTH};
use alloc::{boxed::Box, format, string::String, vec::Vec};
use c2_core::dhc::missions::{Lock, Missions};
use c2_core::dhc::terminal::{Action as Act, Outcome, Screen, Terminal, UNLOCK_WARNING};
use c2_core::dhc::{Catalog, Item, Loadout, Rules};
use c2_core::game::{HuntRecord, MissionPlan, MissionUnlock};
use c2_core::save_file::Disk;

/// Rows on one screen, and where they are.
const VISIBLE: usize = 5;
const FIRST_ROW_Y: f32 = 156.0;
const ROW_H: f32 = 88.0;
const ROW_PITCH: f32 = 94.0;
const ROW_X: f32 = 40.0;
const ROW_W: f32 = WIDTH - 80.0;
const EASY_TAB: Rect = rect(40.0, 96.0, 190.0, 48.0);
const HARD_TAB: Rect = rect(240.0, 96.0, 190.0, 48.0);
const SCROLL_UP: Rect = rect(1090.0, 96.0, 70.0, 48.0);
const SCROLL_DOWN: Rect = rect(1170.0, 96.0, 70.0, 48.0);
const PANEL: Rect = rect(200.0, 150.0, 880.0, 420.0);
const ASK_HIDE: Rect = rect(240.0, 408.0, 460.0, 44.0);
const ASK_OK: Rect = rect(240.0, 480.0, 300.0, 60.0);
const ASK_CANCEL: Rect = rect(740.0, 480.0, 300.0, 60.0);

/// The page while it is open: the shared terminal, on its Missions screen,
/// and the first row shown.
pub struct Board {
    term: Terminal,
    first: usize,
}

/// A mission start waiting for its hunt, and the choice to give back.
#[derive(Default)]
pub struct Start {
    plan: Option<MissionPlan>,
    pub(super) prev: Option<HuntChoice>,
    /// An unlock changed the hunter's files that the card does not have.
    dirty: bool,
}

/// What a touch or a button on the page picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Tab(bool),
    Scroll(bool),
    Back,
    /// The row at this place on the screen.
    Row(usize),
    Unlock,
    Cancel,
    Hide,
}

/// The game's lists as the terminal reads them: the install's areas, its
/// listed animals and weapons (so a catalog index is the menu's own index)
/// and the six gear items, with the game's prices.
pub fn catalog(n: &Install) -> Catalog {
    let shown = n.animals.len() - n.hidden;
    let area_price = |k: usize| {
        n.rules
            .menu
            .areas
            .get(k.wrapping_sub(1))
            .map_or(0, |a| a.price)
    };
    Catalog {
        areas: n
            .areas
            .iter()
            .map(|a| Item {
                stem: a.file.clone(),
                ..Item::new(&a.name, area_price(a.number))
            })
            .collect(),
        animals: n
            .animals
            .iter()
            .take(shown)
            .map(|a| Item {
                key: a.key.clone(),
                ..Item::new(&a.name, a.price)
            })
            .collect(),
        weapons: n
            .weapons
            .iter()
            .enumerate()
            .map(|(i, w)| Item::new(w, n.rules.menu.weapons.get(i).map_or(0, |m| m.price)))
            .collect(),
        equipment: EQUIPMENT_NAMES
            .iter()
            .enumerate()
            .map(|(i, e)| {
                Item::new(
                    e,
                    n.rules.menu.accessory_prices.get(i).copied().unwrap_or(0),
                )
            })
            .collect(),
    }
}

/// The missions of the game's `_WORLD.TXT` this menu can play: every one
/// whose map, animals and weapons the lists have (and whose picks fit a
/// pick mask). No skip beyond that. `None`: there are none.
pub fn offered(n: &Install) -> Option<Box<Missions>> {
    let bytes = n.vfs.read(c2_formats::world::PATH).ok()?;
    let mut m = Missions::from_world(&c2_formats::world::World::parse(&bytes));
    playable(&mut m, &catalog(n));
    (!m.is_empty()).then(|| Box::new(m))
}

fn playable(m: &mut Missions, cat: &Catalog) {
    m.retain_playable(cat);
    let fits: Vec<bool> = (0..m.list.len())
        .map(|i| {
            m.loadout(i, cat)
                .is_some_and(|l| l.animals.iter().chain(&l.weapons).all(|&k| k < PICKS))
        })
        .collect();
    let mut it = fits.into_iter();
    m.list.retain(|_| it.next().unwrap_or(false));
}

/// The hunt choice for a mission's loadout, over the player's own `base`
/// (their settings stay): the mission's map, time, animals, weapons and
/// gear and nothing else.
pub fn mission_choice(base: HuntChoice, l: &Loadout) -> HuntChoice {
    let mut c = base;
    c.mode = MODE_HUNT;
    c.area = l.area as u32;
    c.time = l.time.min(2) as u32;
    c.animals = PickMask::NONE;
    c.weapons = PickMask::NONE;
    for &i in &l.animals {
        c.animals.set(i, true);
    }
    for &i in &l.weapons {
        c.weapons.set(i, true);
    }
    let has = |k: usize| u32::from(l.equipment.contains(&k));
    // EQUIPMENT_NAMES order.
    c.camo = has(0);
    c.radar = has(1);
    c.scent = has(2);
    c.double_ammo = has(3);
    c.night_vision = has(4);
    c.flashlight = has(5);
    c.tranq = 0;
    c.half_tranq = 0;
    c.observer = 0;
    c.free_observer = 0;
    c
}

/// A time as `m:ss`.
pub fn clock(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The colour `0xRRGGBB` as the canvas has it.
fn rgb(c: u32) -> Rgba {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
}

/// The row slot `i` (0 at the top of the list) on the screen.
fn row_rect(i: usize) -> Rect {
    rect(ROW_X, FIRST_ROW_Y + i as f32 * ROW_PITCH, ROW_W, ROW_H)
}

/// What a touch at (`x`, `y`) hits, with the question open or not.
pub fn hit(x: f32, y: f32, asking: bool) -> Option<Hit> {
    if asking {
        return [
            (ASK_OK, Hit::Unlock),
            (ASK_CANCEL, Hit::Cancel),
            (ASK_HIDE, Hit::Hide),
        ]
        .into_iter()
        .find(|(r, _)| r.contains(x, y))
        .map(|(_, h)| h);
    }
    let fixed = [
        (EASY_TAB, Hit::Tab(false)),
        (HARD_TAB, Hit::Tab(true)),
        (SCROLL_UP, Hit::Scroll(false)),
        (SCROLL_DOWN, Hit::Scroll(true)),
        (BACK, Hit::Back),
    ];
    if let Some((_, h)) = fixed.into_iter().find(|(r, _)| r.contains(x, y)) {
        return Some(h);
    }
    (0..VISIBLE)
        .find(|&i| row_rect(i).contains(x, y))
        .map(Hit::Row)
}

impl Menu {
    /// Opens the page: a terminal over the game's lists, with the hunter's
    /// points and records as they are now.
    pub(super) fn open_missions(&mut self) {
        let (Some(n), Some(list)) = (self.install.as_ref(), self.mission_list.as_deref()) else {
            return;
        };
        let rules = Rules {
            dhc: n.dhc.clone(),
            limits: Default::default(),
        };
        let mut term = Terminal::new(catalog(n), rules, self.room.score, false);
        term.offer_missions(list.clone(), self.record.missions.clone());
        let Some(at) = term
            .main_items()
            .iter()
            .position(|&m| m == c2_core::dhc::terminal::MainItem::Missions)
        else {
            return;
        };
        term.act(Act::Pick(at));
        if term.screen != Screen::Missions {
            return;
        }
        self.missions = Some(Box::new(Board { term, first: 0 }));
        self.page = Page::Missions;
        self.focus = Id::Back;
        self.full = true;
    }

    pub(super) fn close_missions(&mut self) {
        self.missions = None;
        self.go(Page::Title);
        self.focus = Id::Missions;
        self.full = true;
    }

    /// The title is open again: a mission's choice goes back to the
    /// player's own, and no start is left waiting.
    pub(super) fn reset_missions(&mut self) {
        self.missions = None;
        self.take_mission_plan();
    }

    /// The plan of the mission the hunt about to load plays (once), and the
    /// player's own choice back.
    pub fn take_mission_plan(&mut self) -> Option<MissionPlan> {
        if let Some(own) = self.mission_start.prev.take() {
            self.choice = own;
        }
        self.mission_start.plan.take()
    }

    /// The page's terminal while it is open.
    #[allow(dead_code)] // the host tests'
    pub fn mission_terminal(&self) -> Option<&Terminal> {
        self.missions.as_deref().map(|b| &b.term)
    }

    /// The first row shown.
    #[allow(dead_code)] // the host tests'
    pub fn mission_first(&self) -> usize {
        self.missions.as_deref().map_or(0, |b| b.first)
    }

    /// Button edges on the page; whether the screen changed.
    pub(super) fn mission_input(&mut self, buttons: u32) -> bool {
        use button::*;
        let Some(b) = self.missions.as_mut() else {
            return false;
        };
        b.term.notice = None;
        let asking = b.term.unlock_ask().is_some();
        let mut acts: Vec<Act> = Vec::new();
        if asking {
            if buttons & X != 0 {
                acts.push(Act::HideWarning);
            }
        } else {
            for (bit, a) in [
                (UP, Act::Up),
                (DOWN, Act::Down),
                (LEFT, Act::Left),
                (RIGHT, Act::Right),
                (L, Act::Left),
                (R, Act::Right),
            ] {
                if buttons & bit != 0 {
                    acts.push(a);
                }
            }
        }
        if buttons & A != 0 {
            acts.push(Act::Confirm);
        }
        if buttons & B != 0 {
            acts.push(Act::Back);
        }
        for a in acts {
            self.mission_act(a);
            if self.page != Page::Missions {
                break;
            }
        }
        self.full = true;
        true
    }

    /// A GamePad tap on the page; whether it hit anything.
    pub(super) fn mission_touch(&mut self, x: f32, y: f32) -> bool {
        let Some(b) = self.missions.as_mut() else {
            return false;
        };
        b.term.notice = None;
        let Some(h) = hit(x, y, b.term.unlock_ask().is_some()) else {
            return false;
        };
        let first = b.first;
        let tab = b.term.mission_hard();
        match h {
            Hit::Tab(hard) if hard != tab => {
                self.mission_act(if hard { Act::Right } else { Act::Left })
            }
            Hit::Tab(_) => {}
            Hit::Scroll(down) => {
                let rows = b.term.mission_rows().len();
                b.first = if down {
                    (first + 1).min(rows.saturating_sub(VISIBLE))
                } else {
                    first.saturating_sub(1)
                };
            }
            Hit::Back => self.mission_act(Act::Back),
            Hit::Row(i) => self.mission_act(Act::Pick(first + i)),
            Hit::Unlock => self.mission_act(Act::Pick(0)),
            Hit::Cancel => self.mission_act(Act::Pick(1)),
            Hit::Hide => self.mission_act(Act::Pick(2)),
        }
        self.full = true;
        true
    }

    /// One action for the terminal, then what it asks for.
    fn mission_act(&mut self, a: Act) {
        let Some(b) = self.missions.as_mut() else {
            return;
        };
        b.term.act(a);
        if b.term.screen != Screen::Missions {
            return self.close_missions();
        }
        // The focused row stays on the screen.
        let (row, rows) = (b.term.mission_row(), b.term.mission_rows().len());
        b.first = b.first.min(rows.saturating_sub(VISIBLE));
        if row < b.first {
            b.first = row;
        } else if row >= b.first + VISIBLE {
            b.first = row + 1 - VISIBLE;
        }
        match b.term.take_outcome() {
            Some(Outcome::Mission { index }) => self.start_mission(index),
            Some(Outcome::MissionUnlock { index, cost, hide }) => {
                self.unlock_mission(index, cost, hide)
            }
            _ => {}
        }
    }

    /// Starts mission `index`: its locked loadout as the hunt's choice, its
    /// plan for the hunt (`take_mission_plan`).
    fn start_mission(&mut self, index: usize) {
        let Some(b) = self.missions.as_ref() else {
            return;
        };
        let (Some(l), Some(plan)) = (
            b.term.mission_loadout(index),
            b.term.missions().and_then(|m| m.plan(index)),
        ) else {
            return;
        };
        let base = self.mission_start.prev.unwrap_or(self.choice);
        let choice = mission_choice(base, &l);
        if self
            .install
            .as_ref()
            .is_some_and(|i| crate::hunt_setup::too_many_models(i, &choice))
        {
            self.message = Some("Too many animals in this mission for one hunt");
            if let Some(b) = self.missions.as_mut() {
                b.term.notice = Some(c2_core::dhc::terminal::Notice::NoTargets);
            }
            return;
        }
        self.mission_start.prev = Some(base);
        self.choice = choice;
        self.mission_start.plan = Some(plan);
        self.action = Action::Hunt;
        self.loading = true;
    }

    /// Pays for mission `index` for good: the points leave the save, the
    /// unlock (and a ticked "Hide next time") goes into the hunter's record,
    /// and both files are written as soon as the card is at hand
    /// (`write_missions`).
    fn unlock_mission(&mut self, index: usize, cost: i32, hide: bool) {
        let Some(id) = self
            .missions
            .as_ref()
            .and_then(|b| b.term.missions())
            .and_then(|m| m.list.get(index))
            .map(|e| e.mission.id.clone())
        else {
            return;
        };
        self.room.score = self.room.score.saturating_sub(cost);
        HuntRecord {
            unlock: Some(MissionUnlock {
                id,
                hide_warning: hide,
            }),
            ..HuntRecord::default()
        }
        .apply(&mut self.record);
        self.changed(super::PROFILE_SAVE);
        self.changed(super::PROFILE_RECORD);
        self.mission_start.dirty = true;
        if let Some(b) = self.missions.as_mut() {
            b.term.apply_unlock(index, cost, hide);
        }
    }

    /// Writes the hunter's files if an unlock changed them; whether it did.
    /// A write that fails is kept and tried again (`retry_profiles`).
    pub fn write_missions(&mut self, disk: &mut dyn Disk) -> bool {
        if !core::mem::take(&mut self.mission_start.dirty) {
            return false;
        }
        self.save_profiles(disk);
        true
    }

    // ---- Drawing ------------------------------------------------------

    pub(super) fn draw_missions(&self, c: &mut Canvas) {
        let Some(b) = self.missions.as_deref() else {
            return;
        };
        let t = self.theme();
        let term = &b.term;
        self.header(c, "Missions");
        let hard = term.mission_hard();
        for (r, label, on) in [(EASY_TAB, "Easy", !hard), (HARD_TAB, "Hard", hard)] {
            c.fill(r, if on { t.focus } else { t.panel });
            c.frame(
                r,
                if on { 4.0 } else { 2.0 },
                if on { t.white } else { t.edge },
            );
            c.text_centered(
                &self.font,
                r,
                26.0,
                if on { t.white } else { t.text },
                label,
            );
        }
        let points = format!("Points: {}", term.score);
        c.text(&self.font, 460.0, 106.0, 26.0, t.gold, &points);
        for (r, label) in [(SCROLL_UP, "^"), (SCROLL_DOWN, "v")] {
            self.button(c, r, label, false, true);
        }
        let rows = term.mission_rows();
        let Some(list) = term.missions() else { return };
        let (done_ink, failed_ink) = (rgb(list.rules.done_color), rgb(list.rules.failed_color));
        for (slot, row) in rows.iter().skip(b.first).take(VISIBLE).enumerate() {
            let Some(e) = list.list.get(row.index) else {
                continue;
            };
            let at = row_rect(slot);
            let focused = b.first + slot == term.mission_row();
            let open = row.lock.is_none();
            c.fill(at, if focused { t.focus } else { t.panel });
            let edge = if row.failed {
                failed_ink
            } else if focused {
                t.white
            } else {
                t.edge
            };
            c.frame(at, if focused || row.failed { 3.0 } else { 2.0 }, edge);
            // The mission's animals, greyed once it is completed.
            let mut x = at.x + 10.0;
            for pic in self
                .mission_pictures(&e.mission.animals, &e.mission.kills)
                .into_iter()
                .take(3)
            {
                if let Some(img) = self.pic(pic) {
                    let bright = if row.done { 0.3 } else { 1.0 };
                    c.image_fit(
                        &mut self.tiles.borrow_mut(),
                        pic as u32,
                        img,
                        rect(x, at.y + 12.0, 64.0, 56.0),
                        bright,
                    );
                }
                x += 70.0;
            }
            let (tx, ink) = (at.x + 224.0, if open { t.white } else { t.dim });
            let name = if e.mission.title.is_empty() {
                &e.mission.id
            } else {
                &e.mission.title
            };
            c.text(&self.font, tx, at.y + 6.0, 26.0, ink, name);
            let join = |v: &[String], none: &str| {
                if v.is_empty() {
                    String::from(none)
                } else {
                    v.join(", ")
                }
            };
            let guns = format!("Guns: {}", join(&e.mission.weapons, "none"));
            c.text(
                &self.font,
                tx,
                at.y + 36.0,
                20.0,
                if open { t.text } else { t.dim },
                &guns,
            );
            let gear = format!("Gear: {}", join(&e.mission.equipment, "none"));
            c.text(
                &self.font,
                tx,
                at.y + 58.0,
                20.0,
                if open { t.text } else { t.dim },
                &gear,
            );
            // The status, right aligned: what the row is waiting for.
            let (status, tone) = match &row.lock {
                _ if row.done && row.best > 0 => (format!("DONE  {}", clock(row.best)), done_ink),
                _ if row.done => (String::from("DONE"), done_ink),
                Some(Lock::EasyFirst) => (String::from("Finish every easy mission first"), t.dim),
                Some(Lock::Requires(id)) => (format!("Needs mission {id}"), t.dim),
                None if row.cost > 0 => (format!("Unlock for {} pts", row.cost), t.gold),
                None if row.failed => (String::from("FAILED: try again"), failed_ink),
                None => (String::from("Open"), t.text),
            };
            let w = measure(&self.font, 22.0, &status);
            c.text(
                &self.font,
                at.x + at.w - 16.0 - w,
                at.y + 8.0,
                22.0,
                tone,
                &status,
            );
            // The bar: empty until completed, then green; red once failed.
            let bar = rect(tx, at.y + ROW_H - 14.0, at.w - (tx - at.x) - 16.0, 8.0);
            c.fill(bar, t.well);
            c.frame(bar, 1.0, t.edge);
            if row.done || row.failed {
                c.fill(bar.inset(1.0), if row.done { done_ink } else { failed_ink });
            }
        }
        c.fill(rect(0.0, 632.0, WIDTH, 2.0), t.edge);
        self.button(c, BACK, "Back", false, true);
        let hint = match term.notice {
            Some(n) => n.text(),
            None => String::from(
                "A: play or unlock   B: back   Left/Right or L/R: easy and hard   Up/Down: rows",
            ),
        };
        let ink = if term.notice.is_some() { t.gold } else { t.dim };
        c.text_centered(
            &self.font,
            rect(250.0, 660.0, 780.0, 26.0),
            20.0,
            ink,
            &hint,
        );
        if let Some(ask) = term.unlock_ask() {
            self.draw_unlock(c, ask.cost, ask.hide, term.score);
        }
    }

    /// The menu pictures of a mission's animals (its list, then the animals
    /// its kills name): slots in `pics`, each animal once.
    fn mission_pictures(
        &self,
        animals: &[String],
        kills: &[c2_formats::mission::Kill],
    ) -> Vec<usize> {
        let Some(n) = self.install.as_ref() else {
            return Vec::new();
        };
        let mut out: Vec<usize> = Vec::new();
        for name in animals
            .iter()
            .chain(kills.iter().map(|k| &k.name))
            .filter(|s| !s.is_empty())
        {
            let at = n
                .animals
                .iter()
                .position(|a| a.name.trim().eq_ignore_ascii_case(name.trim()));
            if let Some(i) = at
                .map(|i| self.bases.pic_dino + i)
                .filter(|i| self.pic(*i).is_some())
            {
                if !out.contains(&i) {
                    out.push(i);
                }
            }
        }
        out
    }

    /// The warning before an unlock is paid.
    fn draw_unlock(&self, c: &mut Canvas, cost: i32, hide: bool, score: i32) {
        let t = self.theme();
        c.fill(rect(0.0, 0.0, WIDTH, HEIGHT), [0, 0, 0, 170]);
        c.fill(PANEL, t.panel);
        c.frame(PANEL, 3.0, t.gold);
        self.shadowed(
            c,
            PANEL.x + 40.0,
            PANEL.y + 24.0,
            34.0,
            t.gold,
            "Unlock this mission",
        );
        let price = format!("Cost {cost} points of your {score}");
        c.text(
            &self.font,
            PANEL.x + 40.0,
            PANEL.y + 80.0,
            26.0,
            t.white,
            &price,
        );
        c.paragraph(
            &self.font,
            PANEL.x + 40.0,
            PANEL.y + 140.0,
            PANEL.w - 80.0,
            PANEL.y + 380.0,
            26.0,
            t.text,
            UNLOCK_WARNING,
        );
        let hide_box = rect(ASK_HIDE.x, ASK_HIDE.y + 4.0, 36.0, 36.0);
        c.frame(hide_box, 2.0, t.white);
        if hide {
            c.fill(hide_box.inset(7.0), t.gold);
        }
        c.text(
            &self.font,
            ASK_HIDE.x + 52.0,
            ASK_HIDE.y + 8.0,
            26.0,
            t.white,
            "Hide next time   (X)",
        );
        self.button(c, ASK_OK, "Unlock (A)", true, true);
        self.button(c, ASK_CANCEL, "Cancel (B)", false, true);
    }
}

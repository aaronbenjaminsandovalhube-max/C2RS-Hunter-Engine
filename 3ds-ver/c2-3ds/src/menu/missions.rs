//! The Missions tab on the 3DS (MISSIONS on the title page, both looks):
//! the pack's missions in an Easy and a Hard tab, the same rules, account
//! and records as PC and Android (`c2_core::dhc::missions`; the places and
//! the decisions are `missions_view`, tested on the host). The bottom
//! screen lists the rows; the top screen shows the focused mission's
//! animal (greyed once completed), its guns and equipment, and its goal.
//!
//! A hard mission is paid for once, from the hunter's points, after a
//! warning the hunter may hide (kept per hunter); playing and failing cost
//! nothing. An open mission starts its hunt with the mission's locked
//! loadout; how it ended is written with the hunter's record by the hunt's
//! own end (`c2_core::game::HuntRecord`).

use c2_core::dhc::missions::Lock;
use c2_core::game::{HuntRecord, MissionUnlock};
use c2_formats::bits::Bits;
use c2_vfs::Vfs;

use super::missions_view::{self as mv, Bar, DialogTap, RowView, Tap, Unlock};
use super::{Keys, Menu, Step, TIMES};
use crate::dhc_look::*;
use crate::draw2d::{Canvas, Rgba};
use crate::gpu::{Gpu, Texture, TOP_W};
use crate::hunt::Setup;
use crate::ui::load;

/// Green and red of the bars (the terminal's red is its alert colour).
const GREEN: Rgba = [84, 217, 138, 255];

/// A question waiting for its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Ask {
    /// Index into the missions' list.
    pub index: usize,
    pub cost: i32,
    /// "Hide next time" is ticked.
    pub hide: bool,
}

/// The screen's own state, built on entering it.
pub(super) struct Screen {
    /// The tab: false easy, true hard.
    pub hard: bool,
    pub focus: usize,
    /// The first row shown.
    pub top: usize,
    pub ask: Option<Ask>,
    pub notice: Option<String>,
    /// The picture shown: its path (empty: none) and the texture of it.
    pub pic: Option<(String, Option<Texture>)>,
}

impl Screen {
    fn new() -> Self {
        Screen {
            hard: false,
            focus: 0,
            top: 0,
            ask: None,
            notice: None,
            pic: None,
        }
    }
}

fn lock_text(l: &Lock) -> String {
    match l {
        Lock::EasyFirst => "FINISH THE EASY ONES".into(),
        Lock::Requires(id) => format!("NEEDS {}", id.to_uppercase()),
    }
}

impl Menu {
    /// Whether the pack has missions to list.
    pub(super) fn has_missions(&self) -> bool {
        !self.missions.is_empty()
    }

    pub fn missions_active(&self) -> bool {
        self.step == Step::Missions
    }

    fn mission_rows(&self, hard: bool) -> Vec<RowView> {
        mv::rows(&self.missions, &self.record.missions, &self.term.cat, hard)
    }

    pub(super) fn open_missions(&mut self) {
        self.mission_screen = Some(Box::new(Screen::new()));
        self.step = Step::Missions;
    }

    pub(super) fn close_missions(&mut self) {
        self.mission_screen = None;
        self.step = Step::Title;
    }

    /// The path of the picture of mission `index`: the animal it asks
    /// for, else the first it lists.
    fn mission_pic(&self, index: usize) -> String {
        let m = &self.missions.list[index].mission;
        let name = m
            .kills
            .iter()
            .map(|k| k.name.as_str())
            .chain(m.animals.iter().map(String::as_str))
            .find(|n| !n.trim().is_empty());
        name.and_then(|n| {
            self.term
                .cat
                .animals
                .iter()
                .position(|a| a.name.trim().eq_ignore_ascii_case(n.trim()))
        })
        .and_then(|k| self.dinos.get(k))
        .map(|d| d.1.pic_path.clone())
        .unwrap_or_default()
    }

    /// Loads the focused mission's picture when it changes.
    pub(super) fn missions_sync(&mut self, vfs: &Vfs) {
        let Some(s) = self.mission_screen.as_deref() else {
            return;
        };
        let rows = self.mission_rows(s.hard);
        let want = rows
            .get(s.focus)
            .map(|r| self.mission_pic(r.index))
            .unwrap_or_default();
        let Some(s) = self.mission_screen.as_deref_mut() else {
            return;
        };
        if s.pic.as_ref().map(|(p, _)| p) != Some(&want) {
            // The old picture goes before the new one loads.
            s.pic = None;
            let tex = (!want.is_empty()).then(|| load(vfs, &want)).flatten();
            s.pic = Some((want, tex));
        }
    }

    /// One frame of the screen's input. A started mission is returned.
    pub fn missions_input(&mut self, k: Keys, tap: Option<(f32, f32)>) -> Option<Setup> {
        let (hard, ask) = self.mission_screen.as_deref().map(|s| (s.hard, s.ask))?;
        if k.start {
            self.close_missions();
            return None;
        }
        if let Some(ask) = ask {
            return self.answer_unlock(ask, k, tap);
        }
        let n = self.mission_rows(hard).len();
        let s = self.mission_screen.as_deref_mut()?;
        s.notice = None;
        let mut pick = None;
        if k.b || k.l {
            self.close_missions();
            return None;
        }
        if k.up {
            s.focus = s.focus.saturating_sub(1);
        }
        if k.down {
            s.focus = (s.focus + 1).min(n.saturating_sub(1));
        }
        if k.left || k.right {
            let hard = k.right;
            if hard != s.hard {
                s.hard = hard;
                s.focus = 0;
                s.top = 0;
            }
        }
        if k.a {
            pick = Some(s.focus);
        }
        if let Some((x, y)) = tap {
            let slots = n.saturating_sub(s.top).min(mv::VISIBLE);
            match mv::hit(slots, x, y) {
                Some(Tap::Tab(hard)) if hard != s.hard => {
                    s.hard = hard;
                    s.focus = 0;
                    s.top = 0;
                }
                Some(Tap::Row(slot)) => {
                    s.focus = s.top + slot;
                    pick = Some(s.focus);
                }
                Some(Tap::Up) => s.focus = s.focus.saturating_sub(1),
                Some(Tap::Down) => s.focus = (s.focus + 1).min(n.saturating_sub(1)),
                Some(Tap::Back) => {
                    self.close_missions();
                    return None;
                }
                _ => {}
            }
        }
        let n_now = self
            .mission_rows(self.mission_screen.as_deref()?.hard)
            .len();
        let s = self.mission_screen.as_deref_mut()?;
        s.focus = s.focus.min(n_now.saturating_sub(1));
        s.top = mv::scroll(s.top, s.focus, n_now);
        let (hard, i) = (s.hard, pick?);
        let row = self.mission_rows(hard).into_iter().nth(i)?;
        self.choose_mission(&row)
    }

    /// A row was picked: refused, asked about, paid for, or started.
    fn choose_mission(&mut self, row: &RowView) -> Option<Setup> {
        if let Some(l) = &row.lock {
            self.mission_note(lock_text(l));
            return None;
        }
        let (cat, state, score) = (&self.term.cat, &self.record.missions, self.save.score);
        match mv::unlock(row, cat, state, score) {
            Unlock::Play => self.start_mission(row.index),
            Unlock::Funds => {
                self.mission_note(format!("NEED {} POINTS", row.cost));
                None
            }
            Unlock::Floor(f) => {
                self.mission_note(format!("KEEP {f} POINTS FOR A HUNT"));
                None
            }
            Unlock::Warn(cost) => {
                if let Some(s) = self.mission_screen.as_deref_mut() {
                    s.ask = Some(Ask {
                        index: row.index,
                        cost,
                        hide: false,
                    });
                }
                None
            }
            Unlock::Pay(cost) => {
                self.pay_unlock(row.index, cost, false);
                None
            }
        }
    }

    fn mission_note(&mut self, text: String) {
        if let Some(s) = self.mission_screen.as_deref_mut() {
            s.notice = Some(text);
        }
    }

    /// The warning's answer: A or its button pays, B or elsewhere cancels,
    /// X or the box ticks "Hide next time".
    fn answer_unlock(&mut self, ask: Ask, k: Keys, tap: Option<(f32, f32)>) -> Option<Setup> {
        let tapped = tap.map(|(x, y)| mv::dialog_hit(x, y));
        let tick = k.x || tapped == Some(DialogTap::Hide);
        let pay = k.a || tapped == Some(DialogTap::Pay);
        let cancel = k.b || k.l || tapped == Some(DialogTap::Cancel);
        let s = self.mission_screen.as_deref_mut()?;
        if tick {
            s.ask = Some(Ask {
                hide: !ask.hide,
                ..ask
            });
        } else if pay {
            s.ask = None;
            self.pay_unlock(ask.index, ask.cost, ask.hide);
        } else if cancel {
            s.ask = None;
        }
        None
    }

    /// Pays for mission `index`, once and for good: the account and the
    /// record's line are written together (or kept and tried again).
    fn pay_unlock(&mut self, index: usize, cost: i32, hide: bool) {
        let Some(id) = self.missions.list.get(index).map(|e| e.mission.id.clone()) else {
            return;
        };
        self.save.score = self.save.score.saturating_sub(cost);
        let lines = HuntRecord {
            unlock: Some(MissionUnlock {
                id: id.clone(),
                hide_warning: hide,
            }),
            ..HuntRecord::default()
        };
        let written = crate::save::hunt_end(Some(self.save.clone()), Some(lines));
        self.record.missions.unlock(&id);
        if hide {
            self.record.missions.hide_warning = true;
        }
        if !written {
            self.mission_note("NOT SAVED YET, WILL RETRY".into());
        }
    }

    /// The hunt of mission `index` with its locked loadout. It is paid by
    /// the unlock, not by the hunt's points.
    fn start_mission(&mut self, index: usize) -> Option<Setup> {
        let (Some(l), Some(plan)) = (
            self.missions.loadout(index, &self.term.cat),
            self.missions.plan(index),
        ) else {
            self.mission_note("CANNOT START HERE".into());
            return None;
        };
        let bits = |v: &[usize]| v.iter().fold(Bits::NONE, |b, &i| Bits::bit(i) | b);
        self.area = l.area;
        self.time = l.time.min(TIMES.len() - 1);
        self.picked_dinos = bits(&l.animals);
        self.picked_weapons = bits(&l.weapons);
        self.picked_equip = bits(&l.equipment);
        self.observer = false;
        self.survival = None;
        self.extra_ammo = 0;
        if self.island_forbids() || !self.memory().fits {
            self.mission_note("TOO MUCH FOR THIS CONSOLE".into());
            return None;
        }
        self.store_equipment();
        self.store_settings();
        let mut setup = self.setup();
        setup.mission = Some(plan);
        Some(setup)
    }

    /// Both screens.
    pub(super) fn draw_missions(&mut self, gpu: &mut Gpu) {
        let mut c = std::mem::replace(&mut self.c, Canvas::new(None));
        gpu.begin_2d(None);
        c.rect([0.0, 0.0, TOP_W as f32, 240.0], BG());
        c.rect([0.0, 15.0, TOP_W as f32, 1.0], LINE());
        c.flush(gpu);
        c.text(gpu, 4.0, 4.0, 1.0, HI(), "DHC-OS // MISSIONS");
        self.missions_top(&mut c, gpu);
        c.flush(gpu);
        gpu.begin_2d(Some([BG()[0], BG()[1], BG()[2]]));
        c.rect([0.0, 0.0, 320.0, 240.0], BG());
        self.missions_bottom(&mut c, gpu);
        c.flush(gpu);
        self.c = c;
    }

    fn missions_top(&self, c: &mut Canvas, gpu: &mut Gpu) {
        let Some(s) = self.mission_screen.as_deref() else {
            return;
        };
        let rows = self.mission_rows(s.hard);
        let Some(row) = rows.get(s.focus) else {
            c.text_c(gpu, 200.0, 112.0, 1.0, LO(), "NO MISSIONS HERE");
            return;
        };
        let pos = format!("{}/{}", s.focus + 1, rows.len());
        c.text(gpu, 396.0 - pos.len() as f32 * 8.0, 4.0, 1.0, LO(), &pos);
        let p = [8.0, 22.0, 160.0, 93.0];
        frame(
            c,
            [p[0] - 1.0, p[1] - 1.0, p[2] + 2.0, p[3] + 2.0],
            PANEL(),
            LINE(),
        );
        c.flush(gpu);
        // A completed mission's animal is greyed.
        let tint = if row.done {
            [70, 70, 70, 255]
        } else {
            [255; 4]
        };
        match s.pic.as_ref().and_then(|(_, t)| t.as_ref()) {
            Some(t) => c.image(gpu, t, p, [0.0, 0.0, 1.0, 0.58], tint),
            None => c.text_c(
                gpu,
                p[0] + p[2] / 2.0,
                p[1] + p[3] / 2.0 - 4.0,
                1.0,
                FAINT(),
                "NO IMAGE ON FILE",
            ),
        }
        let m = &self.missions.list[row.index].mission;
        let x = 176.0;
        let line = |i: usize| 22.0 + i as f32 * 12.0;
        let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
        c.text(
            gpu,
            x,
            line(0),
            1.0,
            HI(),
            &cut(&row.title.to_uppercase(), 27),
        );
        let status: (String, Rgba) = match (row.done, row.bar) {
            (true, _) if row.best > 0 => (
                format!("DONE {}:{:02}", row.best / 60, row.best % 60),
                GREEN,
            ),
            (true, _) => ("DONE".into(), GREEN),
            (_, Bar::Red) => ("FAILED".into(), RED),
            _ => ("NOT DONE".into(), LO()),
        };
        c.text(gpu, x, line(1), 1.0, status.1, &status.0);
        let time = if m.time_limit > 0 {
            format!("LIMIT {}:{:02}", m.time_limit / 60, m.time_limit % 60)
        } else {
            "NO TIME LIMIT".into()
        };
        c.text(gpu, x, line(2), 1.0, MD(), &time);
        let goal: Vec<String> = m
            .kills
            .iter()
            .map(|k| {
                let name = if k.name.trim().is_empty() {
                    "ANY"
                } else {
                    k.name.trim()
                };
                format!("{} {}", k.count, name.to_uppercase())
            })
            .collect();
        c.text(gpu, 8.0, 126.0, 1.0, LO(), "KILL");
        for (i, l) in mv::wrap(&goal.join(", "), 44).iter().take(3).enumerate() {
            c.text(gpu, 48.0, 126.0 + i as f32 * 12.0, 1.0, MD(), l);
        }
        c.text(gpu, 8.0, 168.0, 1.0, LO(), "CARRY");
        for (i, l) in mv::wrap(&row.gear.to_uppercase(), 42)
            .iter()
            .take(3)
            .enumerate()
        {
            c.text(gpu, 56.0, 168.0 + i as f32 * 12.0, 1.0, MD(), l);
        }
    }

    fn missions_bottom(&self, c: &mut Canvas, gpu: &mut Gpu) {
        let Some(s) = self.mission_screen.as_deref() else {
            return;
        };
        c.text(gpu, 4.0, 4.0, 1.0, HI(), "MISSIONS");
        let pts = format!("{} PTS", self.save.score);
        c.text(gpu, 316.0 - pts.len() as f32 * 8.0, 4.0, 1.0, AMBER, &pts);
        c.rect([0.0, 15.0, 320.0, 1.0], LINE());
        for (r, on, label) in [
            (mv::TAB_EASY, !s.hard, "EASY"),
            (mv::TAB_HARD, s.hard, "HARD"),
        ] {
            frame(
                c,
                r,
                if on { LO() } else { PANEL() },
                if on { MD() } else { LINE() },
            );
            c.flush(gpu);
            let col = if on { INV() } else { HI() };
            c.text_c(gpu, r[0] + r[2] / 2.0, r[1] + 6.0, 1.0, col, label);
        }
        let rows = self.mission_rows(s.hard);
        if rows.is_empty() {
            c.text_c(gpu, 160.0, 110.0, 1.0, LO(), "NONE ON THIS TAB");
        }
        for (slot, row) in rows.iter().skip(s.top).take(mv::VISIBLE).enumerate() {
            self.mission_row(c, gpu, mv::row_rect(slot), row, s.top + slot == s.focus);
        }
        for (r, label) in [(mv::BACK, "L BACK"), (mv::UP, "UP"), (mv::DOWN, "DOWN")] {
            frame(c, r, PANEL(), MD());
            c.flush(gpu);
            c.text(gpu, r[0] + 8.0, r[1] + 8.0, 1.0, HI(), label);
        }
        if let Some(n) = &s.notice {
            c.text_c(gpu, 160.0, mv::MESSAGE_Y, 1.0, AMBER, n);
        }
        if let Some(ask) = s.ask {
            Self::unlock_dialog(c, gpu, ask);
        }
    }

    fn mission_row(&self, c: &mut Canvas, gpu: &mut Gpu, r: [f32; 4], row: &RowView, on: bool) {
        frame(
            c,
            r,
            if on { LINE() } else { PANEL() },
            if on { HI() } else { LINE() },
        );
        c.flush(gpu);
        let dim = row.lock.is_some();
        let (name, gear) = (
            row.title
                .to_uppercase()
                .chars()
                .take(24)
                .collect::<String>(),
            row.gear.to_uppercase().chars().take(37).collect::<String>(),
        );
        c.text(
            gpu,
            r[0] + 6.0,
            r[1] + 4.0,
            1.0,
            if dim { FAINT() } else { HI() },
            &name,
        );
        // The price or lock, right aligned.
        let tag = match (&row.lock, row.cost) {
            (Some(Lock::EasyFirst), _) => Some(("LOCKED".to_string(), LO())),
            (Some(Lock::Requires(_)), _) => Some(("LOCKED".to_string(), LO())),
            (None, cost) if cost > 0 => Some((format!("{cost} PTS"), AMBER)),
            _ => None,
        };
        if let Some((t, col)) = tag {
            c.text(
                gpu,
                r[0] + r[2] - 6.0 - t.len() as f32 * 8.0,
                r[1] + 4.0,
                1.0,
                col,
                &t,
            );
        }
        c.text(gpu, r[0] + 6.0, r[1] + 15.0, 1.0, MD(), &gear);
        // The bar: empty until completed, then green; red once failed.
        let bar = [r[0] + 6.0, r[1] + r[3] - 8.0, r[2] - 12.0, 5.0];
        c.rect(bar, FAINT());
        match row.bar {
            Bar::Green => c.rect(bar, GREEN),
            Bar::Red => c.rect(bar, RED),
            Bar::Empty => {}
        }
        c.flush(gpu);
    }

    fn unlock_dialog(c: &mut Canvas, gpu: &mut Gpu, ask: Ask) {
        frame(c, mv::DIALOG, BG(), HI());
        c.flush(gpu);
        let d = mv::DIALOG;
        c.text(
            gpu,
            d[0] + 12.0,
            d[1] + 8.0,
            1.0,
            AMBER,
            &format!("UNLOCK FOR {} PTS", ask.cost),
        );
        for (i, l) in mv::wrap(mv::WARNING, mv::DIALOG_CHARS).iter().enumerate() {
            c.text(
                gpu,
                d[0] + 12.0,
                d[1] + 28.0 + i as f32 * 12.0,
                1.0,
                MD(),
                l,
            );
        }
        let b = mv::HIDE_BOX;
        let mark = if ask.hide { "[X]" } else { "[ ]" };
        c.text(
            gpu,
            b[0] + 4.0,
            b[1] + 6.0,
            1.0,
            HI(),
            &format!("{mark} HIDE NEXT TIME (X)"),
        );
        for (r, label) in [(mv::PAY, "A  UNLOCK"), (mv::CANCEL, "B  CANCEL")] {
            frame(c, r, PANEL(), MD());
            c.flush(gpu);
            c.text_c(gpu, r[0] + r[2] / 2.0, r[1] + 9.0, 1.0, HI(), label);
        }
    }
}

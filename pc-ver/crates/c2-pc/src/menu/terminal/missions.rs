//! The terminal's Missions screen on PC and Android: an Easy and a Hard
//! tab, then one row per mission. A row's top line is the mission's name
//! (the dinosaur pictures, from the built game's menu pictures, go to its
//! left; a mission with none shows the name alone), under it
//! the guns and equipment locked to it, and a bar: empty until the mission
//! is completed, then the recipe's green; a mission tried and failed glows
//! in the recipe's red. A completed mission's text is dimmed; it can be
//! replayed.

use c2_core::dhc::missions::{Entry, Lock};
use c2_core::dhc::terminal::MissionRow;
use c2_formats::mission::MissionRules;

use super::draw::PX;
use super::palette::{FAINT, HI, INV, LINE, LO, MD, PANEL};
use super::*;

const ROW_H: f32 = 64.0;
const TOP: f32 = 110.0;

/// `0xRRGGBB` as a colour.
fn rgb(c: u32) -> [f32; 4] {
    [
        ((c >> 16) & 0xff) as f32 / 255.0,
        ((c >> 8) & 0xff) as f32 / 255.0,
        (c & 0xff) as f32 / 255.0,
        1.0,
    ]
}

/// The bar colour and whether it is full, for a row.
fn bar(rules: &MissionRules, row: &MissionRow) -> (bool, [f32; 4]) {
    if row.done {
        (true, rgb(rules.done_color))
    } else if row.failed {
        (false, rgb(rules.failed_color))
    } else {
        (false, LINE())
    }
}

/// The line of locked guns and equipment.
fn gear_line(e: &Entry) -> String {
    let m = &e.mission;
    let mut parts = m.weapons.clone();
    parts.extend(m.equipment.iter().cloned());
    if parts.is_empty() {
        "NO GEAR".into()
    } else {
        parts.join(", ")
    }
}

fn status(row: &MissionRow) -> String {
    match &row.lock {
        Some(Lock::EasyFirst) => "LOCKED: CLEAR EVERY EASY MISSION".into(),
        Some(Lock::Requires(id)) => format!("LOCKED: COMPLETE {} FIRST", id.to_uppercase()),
        None if row.done && row.best > 0 => format!("BEST {}:{:02}", row.best / 60, row.best % 60),
        None if row.cost > 0 => format!("UNLOCK {} PTS", row.cost),
        None => "FREE".into(),
    }
}

impl Menu {
    /// The tab headers' rectangles: easy, then hard.
    pub(in crate::menu) fn mission_tab(&self, hard: bool) -> Rect {
        let g = self.geom();
        (
            g.main_x() + if hard { 170.0 } else { 0.0 },
            70.0,
            160.0,
            28.0,
        )
    }

    /// Row `i`'s rectangle.
    pub(in crate::menu) fn mission_row_rect(&self, i: usize) -> Rect {
        let g = self.geom();
        (
            g.main_x() - 24.0,
            TOP + i as f32 * ROW_H,
            520.0,
            ROW_H - 6.0,
        )
    }

    /// The menu picture ids of mission `e`'s animals, at most three.
    fn mission_pictures(&self, v: &TermView, e: &Entry) -> Vec<usize> {
        let t = &v.term;
        let mut ids = Vec::new();
        for name in e.mission.animals.iter() {
            let found = t
                .cat
                .animals
                .iter()
                .position(|a| a.name.trim().eq_ignore_ascii_case(name.trim()));
            let pic = found
                .and_then(|k| v.map[1].get(k))
                .and_then(|&ci| self.columns[1].pics.get(ci).copied().flatten())
                .filter(|&id| self.hud.image(id).is_some());
            if let Some(id) = pic {
                ids.push(id);
            }
        }
        ids.truncate(3);
        ids
    }

    pub(in crate::menu) fn draw_term_missions(&self, out: &mut Vec<Sprite>, v: &TermView) {
        let t = &v.term;
        let Some(m) = t.missions() else { return };
        for (hard, label) in [(false, "EASY"), (true, "HARD")] {
            let r = self.mission_tab(hard);
            let on = t.mission_hard() == hard;
            self.term_box(out, r, if on { MD() } else { PANEL() }, LINE());
            self.text(
                out,
                r.0 + 12.0,
                r.1 + 6.0,
                PX,
                if on { INV() } else { MD() },
                label,
            );
        }
        for (n, row) in t.mission_rows().iter().enumerate() {
            let Some(e) = m.list.get(row.index) else {
                continue;
            };
            let r = self.mission_row_rect(n);
            let focus = n == t.mission_row();
            let (full, colour) = bar(&m.rules, row);
            // The glow of a mission tried and failed: a red frame.
            let frame = if row.failed { colour } else { LINE() };
            self.term_box(out, r, if focus { FAINT() } else { PANEL() }, frame);
            let dim = if row.done || row.lock.is_some() {
                LO()
            } else {
                MD()
            };
            let name = if focus { HI() } else { dim };
            // The dinosaurs' pictures, greyed once the mission is done.
            let pics = self.mission_pictures(v, e);
            for (k, &id) in pics.iter().enumerate() {
                let at = (r.0 + 8.0 + k as f32 * 54.0, r.1 + 4.0, 50.0, 30.0);
                self.term_picture(out, Some(id), at);
                if row.done {
                    self.fill(out, at, [0.12, 0.12, 0.12, 0.6]);
                }
            }
            let tx = r.0 + 10.0 + pics.len() as f32 * 54.0;
            self.text(out, tx, r.1 + 4.0, PX, name, e.mission.label());
            let st = status(row);
            self.text(
                out,
                r.0 + r.2 - 12.0 - st.len() as f32 * 9.0,
                r.1 + 4.0,
                PX,
                dim,
                &st,
            );
            self.text(
                out,
                r.0 + 10.0,
                r.1 + 24.0,
                self.text_size(super::draw::SMALL),
                LO(),
                &gear_line(e),
            );
            let track = (r.0 + 10.0, r.1 + r.3 - 10.0, r.2 - 20.0, 6.0);
            self.fill(out, track, LINE());
            if full {
                self.fill(out, track, colour);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_formats::mission::{DONE_COLOR, FAILED_COLOR};

    fn row(done: bool, failed: bool) -> MissionRow {
        MissionRow {
            index: 0,
            lock: None,
            cost: 0,
            done,
            failed,
            best: 0,
        }
    }

    #[test]
    fn the_bar_is_empty_until_completed_and_failure_glows_red() {
        let rules = MissionRules::default();
        assert!(!bar(&rules, &row(false, false)).0);
        let (full, c) = bar(&rules, &row(true, false));
        assert!(full);
        assert_eq!(c, rgb(DONE_COLOR));
        let (full, c) = bar(&rules, &row(false, true));
        assert!(!full);
        assert_eq!(c, rgb(FAILED_COLOR));
    }

    #[test]
    fn colours_come_from_the_recipe_rules() {
        let rules = MissionRules {
            done_color: 0x00ff80,
            ..MissionRules::default()
        };
        assert_eq!(bar(&rules, &row(true, false)).1, rgb(0x00ff80));
        assert_eq!(rgb(0xff0000), [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_locked_row_names_what_it_waits_for() {
        let mut r = row(false, false);
        r.lock = Some(Lock::Requires("first".into()));
        assert!(status(&r).contains("FIRST"));
        r.lock = None;
        r.cost = 250;
        assert_eq!(status(&r), "UNLOCK 250 PTS");
    }
}

//! The Advanced DHC OS UI's right-hand panel (spec §3, §4; ref1): the
//! highlighted item's survey, its picture, name, permit, status,
//! description and facts.

use c2_core::dhc::prep::Stage;
use c2_core::dhc::specimen::{issued_on, Line};
use c2_core::dhc::{survey, Tab};

use super::draw::{PX, SMALL};
use super::palette::*;
use super::prep_draw::{PrepGeom, BLUE, WHITE};
use super::*;

impl Menu {
    /// The panel's survey of the highlighted item.
    pub(super) fn prep_info(&self, out: &mut Vec<Sprite>, v: &TermView, pg: PrepGeom) {
        match v.prep.stage.tab() {
            Tab::Area => self.prep_info_map(out, v, pg),
            _ => self.prep_info_dino(out, v, pg),
        }
    }

    /// The highlighted area's survey: the menu's picture, its name and
    /// permit, description, the dinosaurs (and how many are undiscovered)
    /// and the weapons.
    pub(super) fn prep_info_map(&self, out: &mut Vec<Sprite>, v: &TermView, pg: PrepGeom) {
        let t = &v.term;
        let p = pg.info;
        self.fill(out, p, BG);
        self.term_box(out, p, PANEL, LINE);
        let (x, w) = (p.0 + 10.0, p.2 - 20.0);
        self.text(out, x, p.1 + 8.0, SMALL, LO, "AREA SURVEY");
        let h = v.prep.highlight(t, Stage::Map);
        let (Some(it), Some(&k)) = (t.cat.areas.get(h), v.map[0].get(h)) else {
            return;
        };
        let col = &self.columns[0];
        let mut y = p.1 + 26.0;
        y += self.term_picture(out, col.pics.get(k).copied().flatten(), (x, y, w, 104.0)) + 8.0;
        self.term_text(out, x, y, PX, WHITE, &it.name.to_uppercase(), w);
        y += 18.0;
        self.text(out, x, y, SMALL, MD, &format!("PERMIT {} PTS", it.price));
        y += 16.0;
        let (allowed, afford) = (t.allowed(Tab::Area, h), t.affordable(Tab::Area, h));
        let status = if !allowed {
            ("RESTRICTED", AMBER)
        } else if h == t.area {
            ("IN YOUR LOADOUT", HI)
        } else if !afford {
            ("INSUFFICIENT FUNDS", RED)
        } else {
            ("AVAILABLE", MD)
        };
        self.text(out, x, y, SMALL, status.1, status.0);
        y += 18.0;
        let us = self.me().is_some_and(|s| s.options.sys != 0);
        let texts = if us { &col.texts_us } else { &col.texts };
        let desc = texts.get(k).map_or(&[][..], |d| &d[..]);
        let limit = p.1 + p.3 - 8.0;
        for l in wrap(&self.hud, SMALL, w, desc).iter().take(4) {
            self.text(out, x, y, SMALL, LO, l);
            y += 14.0;
        }
        y += 6.0;
        // The dinosaurs issued here, and the species with no permit that
        // may turn up: counted, never named (spec §3).
        let names = |tab: Tab| -> Option<Vec<String>> {
            issued_on(&t.cat, &t.rules, h, tab).map(|l| {
                l.iter()
                    .map(|&i| t.cat.list(tab)[i].name.trim().to_string())
                    .collect()
            })
        };
        let appear = self.specimens.appear.get(k).map_or(&[][..], |a| &a[..]);
        let unknown = survey::unknown(&t.cat, appear);
        for (head, tab, colour, all) in [
            ("DINOSAURS", Tab::Targets, BLUE, "ALL REGULAR SPECIES"),
            ("WEAPONS", Tab::Arms, WHITE, "ALL WEAPONS"),
        ] {
            if y + 30.0 > limit {
                break;
            }
            self.text(out, x, y, SMALL, LO, head);
            y += 15.0;
            let line = match names(tab) {
                None => vec![all.to_string()],
                Some(l) if l.is_empty() => vec!["NONE AUTHORISED".to_string()],
                Some(l) => wrap(&self.hud, SMALL, w, &[l.join(", ")]),
            };
            let room = if tab == Tab::Targets { 3 } else { 2 };
            for (i, l) in line.iter().enumerate().take(room) {
                let cut = i + 1 == room && line.len() > room;
                let l = if cut { format!("{l}...") } else { l.clone() };
                self.term_text(out, x, y, SMALL, colour, &l, w);
                y += 14.0;
            }
            if tab == Tab::Targets {
                let note = format!("Undiscovered dinosaurs on this map: {unknown}");
                for l in wrap(&self.hud, SMALL, w, &[note]) {
                    self.text(out, x, y, SMALL, MD, &l);
                    y += 14.0;
                }
            }
            y += 6.0;
        }
    }

    /// The highlighted dinosaur's sheet: the menu's picture, its name
    /// (blue) and permit, its status, the description and the hunt menu's
    /// facts (diet, length, weight), (its buttons are in the bottom bar).
    fn prep_info_dino(&self, out: &mut Vec<Sprite>, v: &TermView, pg: PrepGeom) {
        let t = &v.term;
        let p = pg.info;
        self.fill(out, p, BG);
        self.term_box(out, p, PANEL, LINE);
        let (x, w) = (p.0 + 10.0, p.2 - 20.0);
        self.text(out, x, p.1 + 8.0, SMALL, LO, "SPECIMEN SHEET");
        let h = v.prep.highlight(t, Stage::Dinos);
        let (Some(it), Some(&k)) = (t.cat.animals.get(h), v.map[1].get(h)) else {
            return;
        };
        let col = &self.columns[1];
        let mut y = p.1 + 26.0;
        y += self.term_picture(out, col.pics.get(k).copied().flatten(), (x, y, w, 104.0)) + 8.0;
        self.term_text(out, x, y, PX, BLUE, &it.name.trim().to_uppercase(), w);
        y += 18.0;
        self.text(out, x, y, SMALL, MD, &format!("PERMIT {} PTS", it.price));
        y += 16.0;
        let (allowed, afford) = (t.allowed(Tab::Targets, h), t.affordable(Tab::Targets, h));
        let picked = t.picked(Tab::Targets, h);
        let status = if !allowed {
            ("RESTRICTED", AMBER)
        } else if picked {
            ("ADDED TO YOUR HUNT", HI)
        } else if !afford {
            ("INSUFFICIENT FUNDS", RED)
        } else {
            ("AVAILABLE", MD)
        };
        self.text(out, x, y, SMALL, status.1, status.0);
        y += 18.0;
        let us = self.me().is_some_and(|s| s.options.sys != 0);
        let texts = if us { &col.texts_us } else { &col.texts };
        let desc = texts.get(k).map_or(&[][..], |d| &d[..]);
        let limit = p.1 + p.3 - 8.0;
        for l in wrap(&self.hud, SMALL, w, desc).iter().take(5) {
            self.text(out, x, y, SMALL, LO, l);
            y += 14.0;
        }
        y += 6.0;
        // The description is the hunt menu's own statistics; a species
        // without one gets the classification of its field manual file.
        if desc.is_empty() {
            let facts = self
                .specimens
                .facts
                .get(k)
                .map(|f| f.lines(&[], None, None, us));
            for line in facts.iter().flatten().skip(1) {
                let Line::Fact(label, value) = line else {
                    break;
                };
                if y + 14.0 > limit {
                    break;
                }
                self.text(out, x, y, SMALL, LO, label);
                self.term_text(out, x + 84.0, y, SMALL, WHITE, value, w - 84.0);
                y += 14.0;
            }
        }
    }
}

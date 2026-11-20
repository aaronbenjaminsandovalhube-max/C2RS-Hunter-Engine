//! The Advanced DHC OS UI's right-hand panel (spec §3, §4; ref1): the
//! highlighted item's survey, its picture, name, permit, status,
//! description and facts.

use c2_core::dhc::prep::Stage;
use c2_core::dhc::specimen::{issued_on, Line};
use c2_core::dhc::Tab;

use super::draw::{PX, SMALL};
use super::palette::*;
use super::prep_draw::{PrepGeom, BLUE, WHITE};
use super::*;

impl Menu {
    /// The panel's survey of the highlighted item.
    pub(super) fn prep_info(
        &self,
        out: &mut Vec<Sprite>,
        v: &TermView,
        pg: PrepGeom,
        stage: Stage,
    ) {
        match stage {
            Stage::World => self.prep_info_world(out, v, pg),
            _ if stage.tab() == Tab::Area => self.prep_info_map(out, v, pg),
            _ => self.prep_info_item(out, v, pg, stage),
        }
    }

    /// The highlighted area's survey: the menu's picture, its name and
    /// permit, description, the dinosaurs (and how many are undiscovered)
    /// and the weapons.
    pub(super) fn prep_info_map(&self, out: &mut Vec<Sprite>, v: &TermView, pg: PrepGeom) {
        let t = &v.term;
        let p = pg.info;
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
        let unknown = t.unknown(appear);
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
                let mut note = vec![format!("Undiscovered dinosaurs on this map: {unknown}")];
                note.extend(c2_core::dhc::survey::aquatic_line(t.guide.aquatic_on(h)));
                for l in wrap(&self.hud, SMALL, w, &note) {
                    self.text(out, x, y, SMALL, MD, &l);
                    y += 14.0;
                }
            }
            y += 6.0;
        }
    }

    /// The highlighted dinosaur's, gun's or equipment's sheet: the
    /// menu's picture, its name (a dinosaur's blue, the others white) and
    /// price, its status, the description (which carries the hunt menu's
    /// own statistics) and, without one, the field manual's specification
    /// lines. The buttons are in the bottom bar.
    pub(super) fn prep_info_item(
        &self,
        out: &mut Vec<Sprite>,
        v: &TermView,
        pg: PrepGeom,
        stage: Stage,
    ) {
        let t = &v.term;
        let p = pg.info;
        let tab = stage.tab();
        let (x, w) = (p.0 + 10.0, p.2 - 20.0);
        let (title, colour) = match stage {
            Stage::Dinos => ("SPECIMEN SHEET", BLUE),
            Stage::Guns => ("ARMOURY FILE", WHITE),
            _ => ("EQUIPMENT FILE", WHITE),
        };
        self.text(out, x, p.1 + 8.0, SMALL, LO, title);
        let h = v.prep.highlight(t, stage);
        let (Some(it), Some(&k)) = (t.cat.list(tab).get(h), v.map[tab.index()].get(h)) else {
            return;
        };
        let col = &self.columns[tab.index()];
        let mut y = p.1 + 26.0;
        y += self.term_picture(out, col.pics.get(k).copied().flatten(), (x, y, w, 104.0)) + 8.0;
        self.term_text(out, x, y, PX, colour, &it.name.trim().to_uppercase(), w);
        y += 18.0;
        self.text(out, x, y, SMALL, MD, &format!("PRICE {} PTS", it.price));
        y += 16.0;
        let (allowed, afford, picked) = (t.allowed(tab, h), t.affordable(tab, h), t.picked(tab, h));
        let status = if !allowed {
            ("RESTRICTED", AMBER)
        } else if picked {
            ("ADDED TO YOUR LOADOUT", HI)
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
        for l in wrap(&self.hud, SMALL, w, desc) {
            if y + 14.0 > limit {
                break;
            }
            self.text(out, x, y, SMALL, LO, &l);
            y += 14.0;
        }
        y += 6.0;
        if !desc.is_empty() {
            return;
        }
        let lines = match tab {
            Tab::Targets => self
                .specimens
                .facts
                .get(k)
                .map(|f| f.lines(&[], None, None, us)),
            Tab::Arms => self
                .specimens
                .arms
                .get(k)
                .map(|a| a.lines(&t.cat, &t.rules, h, None, us)),
            _ => None,
        };
        for line in lines.iter().flatten().skip(1) {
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

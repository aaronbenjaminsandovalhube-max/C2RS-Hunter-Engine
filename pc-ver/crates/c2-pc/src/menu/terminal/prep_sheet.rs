//! The Advanced DHC OS UI's item sheet (the right-hand panel on the
//! dinosaur, gun and equipment stages): the menu's picture, name, price
//! and status, the description (which the wheel scrolls) and, for a
//! dinosaur, its sense bars under the description. The bars set each
//! sense against every animal the game lists, modded ones too; the hunt
//! menu's own `Sight: ===^` meters are dropped from the description.

use c2_core::dhc::prep::Stage;
use c2_core::dhc::senses::{danger_of, without_meters, Ranges, Sense, Senses};
use c2_core::dhc::specimen::Line;
use c2_core::dhc::Tab;

use super::draw::{PX, SMALL};
use super::palette::*;
use super::prep_draw::{PrepGeom, BLUE, WHITE};
use super::*;

/// The picture's slot, so the text starts at the same place on every sheet.
const PIC_H: f32 = 104.0;
/// A description line's height.
const LINE_H: f32 = 14.0;
/// The sense section: a heading and three bars.
const SENSE_H: f32 = 64.0;
const BAR_ROW: f32 = 16.0;
/// Width of a bar's label.
const LABEL_W: f32 = 78.0;
/// Lines the wheel moves per notch.
pub(super) const WHEEL_LINES: usize = 2;

/// A bar's colour for `level` (0 least sensitive, 1 most): green, through
/// amber, to red.
pub(super) fn level_colour(level: f32) -> [f32; 4] {
    const GREEN: [f32; 4] = [0.25, 0.9, 0.4, 1.0];
    let l = level.clamp(0.0, 1.0);
    let (a, b, k) = if l < 0.5 {
        (GREEN, AMBER, l * 2.0)
    } else {
        (AMBER, RED, (l - 0.5) * 2.0)
    };
    let mut c = a;
    for i in 0..4 {
        c[i] = a[i] + (b[i] - a[i]) * k;
    }
    c
}

/// A sheet's text, wrapped to its panel and cut to what fits.
pub(super) struct Sheet {
    /// The description's lines, each with the colour its danger gives.
    lines: Vec<(String, [f32; 4])>,
    /// Lines that show at once, and the y of the first.
    rows: usize,
    top: f32,
    /// Where the sense section starts, if it has one, and its senses.
    senses: Option<(f32, Senses)>,
    /// The first line shown, within range.
    first: usize,
}

impl Sheet {
    /// The most the description can scroll.
    pub(super) fn max_scroll(&self) -> usize {
        self.lines.len().saturating_sub(self.rows)
    }
}

impl Menu {
    /// The sheet of the highlighted item of `stage`, scrolled `scroll`
    /// lines.
    pub(super) fn sheet(
        &self,
        v: &TermView,
        pg: PrepGeom,
        stage: Stage,
        scroll: usize,
    ) -> Option<Sheet> {
        let t = &v.term;
        let tab = stage.tab();
        let p = pg.info;
        let w = p.2 - 20.0;
        let h = v.prep.highlight(t, stage);
        let k = *v.map[tab.index()].get(h)?;
        let col = &self.columns[tab.index()];
        let us = self.me().is_some_and(|s| s.options.sys != 0);
        let texts = if us { &col.texts_us } else { &col.texts };
        let desc = texts.get(k).map_or(&[][..], |d| &d[..]);
        let desc = if tab == Tab::Targets {
            without_meters(desc)
        } else {
            desc.to_vec()
        };
        let lines: Vec<(String, [f32; 4])> = wrap(&self.hud, SMALL, w - 6.0, &desc)
            .into_iter()
            .map(|l| {
                let c = match danger_of(&l) {
                    Some(false) => WHITE,
                    Some(true) => RED,
                    None => LO(),
                };
                (l, c)
            })
            .collect();
        let bottom = p.1 + p.3 - 8.0;
        let senses = (tab == Tab::Targets)
            .then(|| self.specimens.facts.get(k)?.senses)
            .flatten()
            .map(|s| (bottom - SENSE_H, s));
        let top = p.1 + 26.0 + PIC_H + 8.0 + 18.0 + 16.0 + 18.0;
        let limit = senses.map_or(bottom, |(y, _)| y - 6.0);
        let rows = (((limit - top) / LINE_H) as usize).max(1);
        let mut sheet = Sheet {
            lines,
            rows,
            top,
            senses,
            first: 0,
        };
        sheet.first = scroll.min(sheet.max_scroll());
        Some(sheet)
    }

    /// How far the highlighted item's description can scroll.
    pub(super) fn sheet_scroll_max(&self, v: &TermView, stage: Stage) -> usize {
        if matches!(stage, Stage::World | Stage::Map) {
            return 0;
        }
        self.sheet(v, self.prep_geom(), stage, 0)
            .map_or(0, |s| s.max_scroll())
    }

    /// The highlighted dinosaur's, gun's or equipment's sheet: the menu's
    /// picture, its name (a dinosaur's blue, the others white) and price,
    /// its status, the description and, for a dinosaur, the sense bars.
    /// Without a description the field manual's specification lines stand
    /// in. The buttons are in the bottom bar.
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
        self.text(out, x, p.1 + 8.0, SMALL, LO(), title);
        let h = v.prep.highlight(t, stage);
        let (Some(it), Some(&k)) = (t.cat.list(tab).get(h), v.map[tab.index()].get(h)) else {
            return;
        };
        let col = &self.columns[tab.index()];
        let mut y = p.1 + 26.0;
        self.term_picture(out, col.pics.get(k).copied().flatten(), (x, y, w, PIC_H));
        y += PIC_H + 8.0;
        // A long name takes the small size rather than losing its end.
        let name = it.name.trim().to_uppercase();
        let px = if self.text_width(PX, &name) <= w {
            PX
        } else {
            SMALL
        };
        self.term_text(out, x, y, px, colour, &name, w);
        y += 18.0;
        self.text(out, x, y, SMALL, MD(), &format!("PRICE {} PTS", it.price));
        y += 16.0;
        let (allowed, afford, picked) = (t.allowed(tab, h), t.affordable(tab, h), t.picked(tab, h));
        let status = if !allowed {
            ("RESTRICTED", AMBER)
        } else if picked {
            ("ADDED TO YOUR LOADOUT", HI())
        } else if !afford {
            ("INSUFFICIENT FUNDS", RED)
        } else {
            ("AVAILABLE", MD())
        };
        self.text(out, x, y, SMALL, status.1, status.0);
        // Only the stage in front scrolls (the one sliding out stays put).
        let scroll = if stage == v.prep.stage {
            v.info_scroll
        } else {
            0
        };
        let Some(sheet) = self.sheet(v, pg, stage, scroll) else {
            return;
        };
        let mut y = sheet.top;
        for (l, c) in sheet.lines.iter().skip(sheet.first).take(sheet.rows) {
            self.text(out, x, y, SMALL, *c, l);
            y += LINE_H;
        }
        if sheet.max_scroll() > 0 {
            self.sheet_scrollbar(out, &sheet, p);
        }
        if let Some((sy, s)) = sheet.senses {
            self.sense_bars(out, (x, sy, w), &s);
        }
        if sheet.lines.is_empty() && sheet.senses.is_none() {
            self.sheet_facts(out, v, (x, sheet.top, w), (p.1 + p.3 - 8.0, h, k, tab));
        }
    }

    /// A thin scrollbar in the panel's right margin.
    fn sheet_scrollbar(&self, out: &mut Vec<Sprite>, s: &Sheet, p: Rect) {
        let track = (p.0 + p.2 - 7.0, s.top, 3.0, s.rows as f32 * LINE_H);
        self.fill(out, track, LINE());
        let total = s.lines.len() as f32;
        let th = (track.3 * s.rows as f32 / total).max(8.0);
        let ty = track.1 + (track.3 - th) * s.first as f32 / s.max_scroll() as f32;
        self.fill(out, (track.0, ty, track.2, th), MD());
    }

    /// The sense section: a bar for each of sight, scent and hearing, as
    /// full as the animal is sensitive among all the animals listed.
    fn sense_bars(&self, out: &mut Vec<Sprite>, (x, y, w): (f32, f32, f32), s: &Senses) {
        self.fill(out, (x, y, w, 1.0), LINE());
        self.text(out, x, y + 4.0, SMALL, LO(), "SENSES");
        let Some(ranges) = Ranges::of(
            self.specimens
                .facts
                .iter()
                .filter_map(|f| f.senses.as_ref()),
        ) else {
            return;
        };
        for (i, sense) in Sense::ALL.into_iter().enumerate() {
            let ry = y + 20.0 + i as f32 * BAR_ROW;
            self.text(out, x, ry, SMALL, MD(), sense.label());
            let track = (x + LABEL_W, ry + 2.0, w - LABEL_W, 9.0);
            self.term_box(out, track, [0.0, 0.0, 0.0, 0.4], LINE());
            let level = ranges.level(sense, s);
            let fill = ((track.2 - 4.0) * level).max(3.0);
            self.fill(
                out,
                (track.0 + 2.0, track.1 + 2.0, fill, track.3 - 4.0),
                level_colour(level),
            );
        }
    }

    /// The field manual's specification lines, for an item whose menu has
    /// no description.
    fn sheet_facts(
        &self,
        out: &mut Vec<Sprite>,
        v: &TermView,
        (x, mut y, w): (f32, f32, f32),
        (limit, h, k, tab): (f32, usize, usize, Tab),
    ) {
        let t = &v.term;
        let us = self.me().is_some_and(|s| s.options.sys != 0);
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
            if y + LINE_H > limit {
                break;
            }
            self.text(out, x, y, SMALL, LO(), label);
            self.term_text(out, x + 84.0, y, SMALL, WHITE, value, w - 84.0);
            y += LINE_H;
        }
    }
}

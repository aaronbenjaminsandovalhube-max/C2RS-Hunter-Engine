//! Drawing an open file of the field manual: its picture or 3D model
//! (`viewer.rs`), its notes from the game's files, and its facts
//! (`c2_core::dhc::{specimen, survey, armoury}`), scrolled. A fact that
//! opens another file (an area's animals and weapons, a weapon's areas) is
//! a link: hover or the arrows focus it, a click or Enter opens it.

use c2_core::dhc::specimen::{native_areas, unknown_lines, Line, Specimen};
use c2_core::dhc::{survey, Tab};

use super::draw::*;
use super::files::LINE_H;
use super::geom::{Geom, TOUCH};
use super::skin_box::{has_box, STRIP, STRIP_COMPACT};
use super::*;

/// The first fact line's top, below the file's name.
const FACTS_Y: f32 = 42.0;
/// A compact fact line that is not a link.
const COMPACT_LINE: f32 = 26.0;

/// A source line at least this long was broken to fit the original
/// menu's panel: the next line goes on with its paragraph.
const BROKEN: usize = 30;

/// A `Name   : value` line of a description's header.
fn is_field(l: &str) -> bool {
    l.find(':').is_some_and(|c| c <= 10)
}

/// The game's text files break their lines for the original menu's
/// panel: prose broken that way is one paragraph again, to wrap to the
/// notes panel. Short lines (a title, the `Name : value` fields) and blank
/// lines stay as they are.
fn paragraphs(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for l in lines.iter().map(|l| l.trim()) {
        match out.last_mut() {
            Some(p) if open && !l.is_empty() && !is_field(l) => {
                p.push(' ');
                p.push_str(l);
            }
            _ => out.push(l.to_string()),
        }
        open = l.chars().count() >= BROKEN && !is_field(l);
    }
    out
}

/// The height the fact lines have under the file's name.
fn facts_room(g: Geom) -> f32 {
    if g.compact {
        g.file_facts().3 - 50.0
    } else {
        ((484.0 - 52.0) / LINE_H).floor() * LINE_H
    }
}

/// A fact line's height: compact, a link is a finger's target.
fn line_height(g: Geom, l: &Line) -> f32 {
    match l {
        _ if !g.compact => LINE_H,
        Line::Link(..) => TOUCH,
        _ => COMPACT_LINE,
    }
}

/// The lines shown from line `first`, each with where it is.
pub(super) fn shown_lines(g: Geom, lines: &[Line], first: usize) -> Vec<(usize, Rect)> {
    let f = g.file_facts();
    let (mut y, end) = (0.0, facts_room(g));
    lines
        .iter()
        .enumerate()
        .skip(first)
        .map_while(|(i, l)| {
            let h = line_height(g, l);
            if y + h > end {
                return None;
            }
            let r = (f.0 + 8.0, f.1 + FACTS_Y - 2.0 + y, f.2 - 16.0, h);
            y += h;
            Some((i, r))
        })
        .collect()
}

/// The farthest the file scrolls: the first line from which the rest fit.
fn last_first(g: Geom, lines: &[Line]) -> usize {
    let mut used = 0.0;
    let fit = lines
        .iter()
        .rev()
        .take_while(|l| {
            used += line_height(g, l);
            used <= facts_room(g)
        })
        .count();
    lines.len() - fit
}

impl Menu {
    /// Where the 3D model draws this frame, in window pixels (none: no
    /// file showing, or it shows the picture).
    pub(in crate::menu) fn viewer_rect(&self) -> Option<(f32, f32, f32, f32)> {
        let v = self.term.as_ref()?;
        let shows = self.screen == Screen::Terminal
            && v.term.screen == TScreen::Specimen
            && !v.term.retrieving()
            && self.viewer.is_some();
        if !shows {
            return None;
        }
        let (s, ox, oy) = self.canvas();
        let r = self.geom().file_pic();
        let strip = self.model_strip(v);
        let (x, y, w, h) = (r.0 + 2.0, r.1 + 2.0, r.2 - 4.0, r.3 - strip);
        Some((ox + x * s, oy + y * s, w * s, h * s))
    }

    /// Whether figures are in US units for the hunter signed in.
    fn us_units(&self) -> bool {
        self.me().is_some_and(|p| p.options.sys != 0)
    }

    /// The shown file's lines.
    fn file_lines(&self, v: &TermView) -> Vec<Line> {
        let t = &v.term;
        let (kind, i) = (t.file_kind(), t.file());
        if let Some(u) = t.guide_unknown(i).filter(|_| kind == Tab::Targets) {
            let areas: Vec<String> = t.cat.areas.iter().map(|a| a.name.to_uppercase()).collect();
            return unknown_lines(&areas, &u.areas);
        }
        let Some(k) = self.item(v, kind, i) else {
            return Vec::new();
        };
        let (rec, us) = (self.rec(), self.us_units());
        match kind {
            Tab::Area => {
                let appear = self.specimens.appear.get(k).map_or(&[][..], |a| &a[..]);
                let identified: Vec<String> = t
                    .found_on(i)
                    .into_iter()
                    .filter_map(|j| Some(t.guide_item(Tab::Targets, j)?.name))
                    .collect();
                survey::lines(
                    &t.cat,
                    &t.rules,
                    i,
                    t.unknown(appear),
                    t.guide.aquatic_on(i),
                    &identified,
                    rec,
                )
            }
            Tab::Arms => self
                .specimens
                .arms
                .get(k)
                .map(|a| a.lines(&t.cat, &t.rules, i, rec, us))
                .unwrap_or_default(),
            _ => {
                let Some(f) = self.specimens.facts.get(k) else {
                    return Vec::new();
                };
                // The column's area items as the catalog's.
                let cat_area = |col: &usize| v.map[0].iter().position(|x| x == col);
                // An unlisted species turns up where the guide found it may.
                let unlisted = t.guide_unlisted(i);
                let found = unlisted
                    .then(|| t.guide.found.get(i - t.cat.animals.len()))
                    .flatten();
                let s = Specimen {
                    homes: f
                        .homes
                        .as_ref()
                        .map(|h| h.iter().filter_map(cat_area).collect()),
                    appears: match found {
                        Some(u) => u.areas.clone(),
                        None => f.appears.iter().filter_map(cat_area).collect(),
                    },
                    unlisted,
                    find: t.guide_find(i).unwrap_or_default(),
                    skins: t.file_skins().to_vec(),
                    skin_shown: t.file_skin(),
                    // A herd names only species the hunter has identified.
                    herding: f.herding.as_ref().map(|h| {
                        h.masked(|n| {
                            let same = |x: &str| x.trim().eq_ignore_ascii_case(n.trim());
                            t.cat.animals.iter().any(|a| same(&a.name))
                                || t.guide.found.iter().any(|u| same(&u.name))
                        })
                    }),
                    ..f.clone()
                };
                // An unlisted species is licensed nowhere: no island lists it.
                let native = (!s.unlisted)
                    .then(|| native_areas(&t.cat, &t.rules, i, s.homes.as_deref()))
                    .flatten();
                let areas: Vec<String> =
                    t.cat.areas.iter().map(|a| a.name.to_uppercase()).collect();
                s.lines(&areas, native.as_deref(), rec, us)
            }
        }
    }

    /// The first file line shown: the scroll, kept within the file and,
    /// for `keep_link`, scrolled to show the focused link.
    pub(super) fn file_first(&self, v: &TermView, keep_link: bool) -> usize {
        let g = self.geom();
        let lines = self.file_lines(v);
        let mut first = v.file_scroll;
        let at = v.term.file_link().and_then(|k| {
            lines
                .iter()
                .position(|l| matches!(l, Line::Link(j, _) if *j == k))
        });
        if let Some(at) = at.filter(|_| keep_link) {
            first = first.min(at);
            while first < at && !shown_lines(g, &lines, first).iter().any(|s| s.0 == at) {
                first += 1;
            }
        }
        first.min(last_first(g, &lines))
    }

    /// The open file's pointer targets: its links shown.
    pub(super) fn file_hits(&self, v: &TermView) -> Vec<(Rect, Hit)> {
        if v.term.retrieving() {
            return Vec::new();
        }
        // The skin box is modal: its tiles are the targets.
        if v.term.skin_picker().is_some() {
            return self.skin_hits(v);
        }
        let first = self.file_first(v, false);
        let button = has_box(v).then(|| (self.skin_button(), Hit::Skins));
        let lines = self.file_lines(v);
        shown_lines(self.geom(), &lines, first)
            .into_iter()
            .filter_map(|(i, r)| match lines[i] {
                Line::Link(k, _) => Some((r, Hit::Row(k))),
                _ => None,
            })
            .chain(button)
            .collect()
    }

    pub(super) fn draw_term_file(&self, out: &mut Vec<Sprite>, v: &TermView) {
        let t = &v.term;
        if t.retrieving() {
            self.draw_term_retrieval(out, t);
            return;
        }
        let g = self.geom();
        let (kind, i) = (t.file_kind(), t.file());
        let k = self.item(v, kind, i);
        let name = t.guide_item(kind, i).map(|a| a.name).unwrap_or_default();
        let (title, model, notes_head) = match kind {
            Tab::Area => ("SURVEY", "TERRAIN MODEL", "SURVEY NOTES"),
            Tab::Arms => ("ARMOURY FILE", "3D SCHEMATIC", "ARMOURY NOTES"),
            _ => ("SPECIMEN FILE", "3D SPECIMEN", "FIELD NOTES"),
        };
        // The picture panel: the 3D model (drawn after the sprites,
        // `viewer.rs`) or the picture.
        let p = g.file_pic();
        self.term_box(out, p, PANEL(), LINE());
        let strip = self.model_strip(v);
        if self.viewer.is_some() {
            self.fill(
                out,
                (p.0 + 2.0, p.1 + 2.0, p.2 - 4.0, p.3 - strip),
                [0.0, 0.0, 0.0, 0.6],
            );
            let s = format!("{model}  DRAG: TURN  WHEEL: ZOOM");
            let y = p.1 + p.3 - (strip - 6.0);
            let s = if g.compact || self.ui.finger {
                format!("{model}  DRAG: TURN  PINCH: ZOOM")
            } else {
                s
            };
            self.term_text(out, p.0 + 8.0, y, SMALL, LO(), &s, p.2 - 16.0);
        } else {
            let below = strip - self.sized(STRIP, STRIP_COMPACT);
            let pic_r = (p.0 + 10.0, p.1 + 10.0, p.2 - 20.0, p.3 - 20.0 - below);
            self.term_picture(out, self.pic_of(v, kind, i), pic_r);
        }
        if has_box(v) {
            self.draw_skin_button(out, v);
        }
        // The description from the game's files, or the skin box in its
        // place.
        if t.skin_picker().is_some() {
            self.draw_skin_box(out, v);
        } else {
            let d = g.file_text();
            self.term_box(out, d, PANEL(), LINE());
            self.text(out, d.0 + 10.0, d.1 + 8.0, SMALL, HI(), notes_head);
            let us = self.us_units();
            let sp = &self.specimens;
            let texts = match (kind, us) {
                (Tab::Area, _) => &sp.area_texts,
                (Tab::Arms, _) => &sp.arm_texts,
                (_, false) => &sp.texts,
                (_, true) => &sp.texts_us,
            };
            let notes = k.and_then(|k| texts.get(k)).map_or(&[][..], |v| &v[..]);
            let mut y = d.1 + 28.0;
            let (px, pitch) = (self.text_size(SMALL), self.sized(15.0, 22.0));
            for l in wrap(&self.hud, px, d.2 - 20.0, &paragraphs(notes)) {
                if y > d.1 + d.3 - pitch - 1.0 {
                    break;
                }
                self.text(out, d.0 + 10.0, y, SMALL, LO(), &l);
                y += pitch;
            }
        }
        // The facts, scrolled.
        let f = g.file_facts();
        self.term_box(out, f, PANEL(), LINE());
        let (x, w) = (f.0 + 12.0, f.2 - 24.0);
        let head = format!("{title}: {}", name.to_uppercase());
        self.term_text(out, x, f.1 + 10.0, PX, HI(), &head, w);
        self.fill(out, (x, f.1 + 32.0, w, 1.0), LINE());
        let lines = self.file_lines(v);
        let first = self.file_first(v, false);
        let focus = t.file_link();
        let shown = shown_lines(g, &lines, first);
        let value_x = self.value_x();
        for &(i, r) in &shown {
            let y = self.row_text_y(r, SMALL, 2.0);
            match &lines[i] {
                Line::Head(h) => self.text(out, x, y, SMALL, AMBER(), h),
                Line::Fact(label, value) => {
                    self.text(out, x + 8.0, y, SMALL, LO(), label);
                    self.term_text(out, x + value_x, y, SMALL, MD(), value, w - value_x);
                }
                Line::Item(s) => self.term_text(out, x + 8.0, y, SMALL, MD(), s, w - 8.0),
                Line::Link(k, s) => {
                    let c = if focus == Some(*k) {
                        self.fill(out, r, LO());
                        self.term_box(out, r, [0.0; 4], HI());
                        INV()
                    } else {
                        HI()
                    };
                    self.term_text(out, x + 8.0, y, SMALL, c, &format!("> {s}"), w - 8.0);
                }
                Line::Blank => {}
            }
        }
        if shown.last().is_some_and(|s| s.0 + 1 < lines.len()) {
            self.text(out, f.0 + f.2 - 24.0, f.1 + f.3 - 18.0, SMALL, LO(), "v");
        }
        if first > 0 {
            self.text(out, f.0 + f.2 - 24.0, f.1 + 40.0, SMALL, LO(), "^");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::paragraphs;

    #[test]
    fn notes_join_into_paragraphs_under_their_title() {
        let owned = |v: &[&str]| -> Vec<String> { v.iter().map(|s| s.to_string()).collect() };
        let area = owned(&[
            "Fort Ciskin",
            "",
            "A good sized area consisting of dense ",
            "pine forests encircling a murky swamp. ",
            "In the southwest corner lies an abandoned ",
            "",
            "Mild difficulty.",
        ]);
        assert_eq!(
            paragraphs(&area),
            owned(&[
                "Fort Ciskin",
                "",
                "A good sized area consisting of dense pine forests encircling a murky \
                 swamp. In the southwest corner lies an abandoned",
                "",
                "Mild difficulty.",
            ])
        );
        // A header of fields keeps its lines, however long.
        let fields = owned(&[
            "Weapon : Double-barelled shotgun with a long name",
            "Size   : length 5-8 meters",
            "Weight : up to 3 tonns",
            "",
            " Not dangerous.",
        ]);
        let want = owned(&[
            "Weapon : Double-barelled shotgun with a long name",
            "Size   : length 5-8 meters",
            "Weight : up to 3 tonns",
            "",
            "Not dangerous.",
        ]);
        assert_eq!(paragraphs(&fields), want);
    }
}

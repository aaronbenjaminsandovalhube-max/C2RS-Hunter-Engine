//! Drawing the field manual's index (the areas, animals or weapons beside
//! the focused one's picture) and a file's retrieval sequence. The open
//! file is `file_view.rs`; its model is `viewer.rs`.

use c2_core::dhc::filter::{Kind, Status};
use c2_core::dhc::specimen::archive;
use c2_core::dhc::terminal::{Action, Terminal, INDEX_TABS};
use c2_core::dhc::Tab;

use super::draw::*;
use super::geom::Geom;
use super::*;

/// A fact's line in the normal sizes.
pub(super) const LINE_H: f32 = 17.0;

/// The index's row `i` with `first` the first shown (none: scrolled out of
/// view).
fn index_rect(g: Geom, first: usize, i: usize) -> Option<Rect> {
    (i >= first && i < first + g.index_rows()).then(|| g.index_row(i - first))
}

/// The column's item behind item `i` of the guide's list `kind`: the
/// catalog's through `map` (per tab, catalog index to the column's item);
/// past the catalog's animals, an unlisted species found, whose facts
/// follow the column's items (`Specimens::unlisted_item`).
pub(super) fn item_of(
    map: &[Vec<usize>; 4],
    t: &Terminal,
    sp: &specimens::Specimens,
    kind: Tab,
    i: usize,
) -> Option<usize> {
    match map[kind.index()].get(i) {
        Some(&k) => Some(k),
        None if kind == Tab::Targets && t.guide_unlisted(i) => {
            sp.unlisted_item(&t.guide_item(kind, i)?.name)
        }
        None => None,
    }
}

/// An index list's tab label.
fn index_label(tab: Tab) -> &'static str {
    match tab {
        Tab::Area => "AREAS",
        Tab::Arms => "ARMOURY",
        _ => "ANIMALS",
    }
}

impl Menu {
    /// The index's pointer targets: its lists' tabs and its rows.
    pub(super) fn index_hits(&self, v: &TermView) -> Vec<(Rect, Hit)> {
        let g = self.geom();
        let tab = v.term.index_tab();
        let first = v.index_first[tab.index()];
        let tabs = INDEX_TABS
            .iter()
            .enumerate()
            .map(|(i, &t)| (g.tab(i), Hit::Tab(t)));
        let rows = (0..v.term.index_view(tab).len())
            .filter_map(|i| Some((index_rect(g, first, i)?, Hit::Row(i))));
        let mut bar = Vec::new();
        if v.term.index_search {
            bar.push((g.index_search(), Hit::Filter(Action::Search)));
            bar.push((g.index_clear(), Hit::Filter(Action::ClearFilters)));
        }
        if tab == Tab::Targets {
            let chips = [Action::CycleKind, Action::CycleStatus, Action::CycleMap];
            bar.extend(
                chips
                    .iter()
                    .enumerate()
                    .map(|(i, &a)| (g.index_chip(i), Hit::Filter(a))),
            );
        }
        tabs.chain(rows).chain(bar).collect()
    }

    /// A picture fitted into `w` x `max_h` at (`x`, `y`), framed, or the
    /// placeholder frame when there is none; the height it took.
    pub(super) fn term_picture(
        &self,
        out: &mut Vec<Sprite>,
        pic: Option<usize>,
        (x, y, w, max_h): Rect,
    ) -> f32 {
        let pic = pic.and_then(|id| self.hud.image(id).map(|im| (id, im.w as f32, im.h as f32)));
        match pic {
            Some((id, pw, ph)) if pw > 0.0 && ph > 0.0 => {
                let k = (w / pw).min(max_h / ph);
                let (dw, dh) = (pw * k, ph * k);
                let px = x + (w - dw) / 2.0;
                self.image(out, Some(id), (px, y, dw, dh));
                self.term_box(
                    out,
                    (px - 1.0, y - 1.0, dw + 2.0, dh + 2.0),
                    [0.0; 4],
                    LINE(),
                );
                dh
            }
            _ => {
                let h = max_h.min(120.0);
                self.term_box(out, (x, y, w, h), [0.0, 0.0, 0.0, 0.3], FAINT());
                let s = "NO IMAGE ON FILE";
                let tx = x + (w - self.text_width(SMALL, s)) / 2.0;
                self.text(out, tx, y + h / 2.0 - 6.0, SMALL, FAINT(), s);
                h
            }
        }
    }

    /// The column's item behind guide item `i` of list `kind`
    /// ([`item_of`]).
    pub(super) fn item(&self, v: &TermView, kind: Tab, i: usize) -> Option<usize> {
        item_of(&v.map, &v.term, &self.specimens, kind, i)
    }

    /// The picture of guide item `i` of list `kind` (an unlisted species
    /// has none).
    pub(super) fn pic_of(&self, v: &TermView, kind: Tab, i: usize) -> Option<usize> {
        let k = self.item(v, kind, i)?;
        self.columns
            .get(kind.index())?
            .pics
            .get(k)
            .copied()
            .flatten()
    }

    /// The hunter's record, when one is signed in.
    pub(super) fn rec(&self) -> Option<&c2_core::record::Record> {
        self.me().map(|_| &self.record)
    }

    /// What the hunter's record says of guide item `i` of list `kind`,
    /// in the index: kills of the animal or with the weapon, hunts on the
    /// area.
    fn tally(&self, t: &Terminal, kind: Tab, i: usize) -> (&'static str, usize) {
        let Some(rec) = self.rec() else {
            return ("KILLS", 0);
        };
        let Some(it) = t.guide_item(kind, i) else {
            return ("KILLS", 0);
        };
        match kind {
            Tab::Area => ("HUNTS", rec.hunts_on(&it.stem)),
            Tab::Arms => ("KILLS", rec.kills_with(&it.name).count()),
            _ => ("KILLS", rec.count_of(&it.name)),
        }
    }

    /// Where a fact's value starts after its label.
    pub(super) fn value_x(&self) -> f32 {
        self.sized(124.0, 176.0)
    }

    pub(super) fn draw_term_index(&self, out: &mut Vec<Sprite>, v: &TermView) {
        let t = &v.term;
        let g = self.geom();
        let kind = t.index_tab();
        for (i, &tab) in INDEX_TABS.iter().enumerate() {
            let r = g.tab(i);
            let label = format!("{} {}", i + 1, index_label(tab));
            let on = tab == kind;
            let line = if inside(self.cursor, r) { HI() } else { LINE() };
            self.term_box(out, r, if on { MD() } else { PANEL() }, line);
            let x = r.0 + (r.2 - self.text_width(PX, &label)) / 2.0;
            let y = self.row_text_y(r, PX, 6.0);
            self.text(out, x, y, PX, if on { INV() } else { MD() }, &label);
        }
        let list = g.index_list();
        self.term_box(out, list, PANEL(), LINE());
        let focus = t.index_row();
        self.draw_index_bar(out, v);
        if let Some(a) = self.bar_focus() {
            let r = self.bar_rect(a);
            self.term_box(out, r, [0.0; 4], HI());
            let inner = (r.0 + 2.0, r.1 + 2.0, r.2 - 4.0, r.3 - 4.0);
            self.term_box(out, inner, [0.0; 4], HI());
            let y = self.row_text_y(r, SMALL, 5.0);
            self.text(out, r.0 - 3.0, y, SMALL, AMBER(), ">");
        }
        // The rows are the filtered view's: `at` is the row, `i` the guide
        // item behind it.
        let view = t.index_view(kind);
        let items: Vec<(usize, Item)> = view
            .iter()
            .filter_map(|&i| Some((i, t.guide_item(kind, i)?)))
            .collect();
        for (at, (i, it)) in items.iter().enumerate() {
            let i = *i;
            let Some(r) = index_rect(g, v.index_first[kind.index()], at) else {
                continue;
            };
            let right = match self.tally(t, kind, i) {
                (_, 0) => String::new(),
                (what, n) => format!("{n} {what}"),
            };
            let (c, rc) = if at == focus {
                self.fill(out, r, LO());
                (INV(), INV())
            } else {
                (MD(), LO())
            };
            let rw = self.text_width(SMALL, &right);
            // An unlisted species found: marked, past the numbered list;
            // an unidentified one: only its `???`.
            let label = if t.guide_unknown(i).is_some() {
                format!(" ?  {}", it.name)
            } else if t.guide_unlisted(i) {
                match t.guide_find(i).and_then(|f| f.label()) {
                    Some(class) => format!(" *  {} ({class})", it.name.to_uppercase()),
                    None => format!(" *  {}", it.name.to_uppercase()),
                }
            } else {
                format!("{:>2}  {}", i + 1, it.name.to_uppercase())
            };
            let y = self.row_text_y(r, SMALL, 4.0);
            if at == focus && self.ui.bar.is_none() {
                self.term_mark(out, r, y, SMALL);
            }
            self.term_text(out, r.0 + 16.0, y, SMALL, c, &label, r.2 - rw - 34.0);
            self.text(out, r.0 + r.2 - rw - 6.0, y, SMALL, rc, &right);
        }
        if items.is_empty() {
            let s = if t.index_filter().active() {
                "NOTHING MATCHES"
            } else {
                "NOTHING ON FILE"
            };
            let y = g.index_row(0).1 + 4.0;
            self.text(out, list.0 + 12.0, y, SMALL, LO(), s);
            return;
        }
        // The focused item: its picture and the file's headline.
        let d = g.index_detail();
        self.term_box(out, d, PANEL(), LINE());
        let Some((focus, it)) = items.get(focus).map(|(i, it)| (*i, it)) else {
            return;
        };
        let (x, w) = (d.0 + 10.0, d.2 - 20.0);
        let mut y = d.1 + 10.0;
        let pic = self.pic_of(v, kind, focus);
        let max_pic = self.sized(220.0, 160.0);
        y += self.term_picture(out, pic, (x, y, w, max_pic)) + self.sized(14.0, 8.0);
        self.term_text(out, x, y, PX, HI(), &it.name.to_uppercase(), w);
        y += 26.0;
        let price = if kind == Tab::Arms { "PRICE" } else { "PERMIT" };
        let permit = if t.guide_unknown(focus).is_some() {
            "UNIDENTIFIED".to_string()
        } else if t.guide_unlisted(focus) {
            "NOT ISSUED".to_string()
        } else {
            format!("{} PTS", it.price)
        };
        let mut lines = vec![(price, permit)];
        if kind == Tab::Targets {
            let k = self.item(v, kind, focus);
            if let Some(s) = k.and_then(|k| self.specimens.facts.get(k)?.score) {
                lines.push(("BOUNTY", format!("{s} PTS")));
            }
        }
        let (what, n) = self.tally(t, kind, focus);
        lines.push((what, n.to_string()));
        for (label, value) in lines {
            self.text(out, x, y, SMALL, LO(), label);
            self.text(out, x + self.value_x(), y, SMALL, MD(), &value);
            y += self.sized(LINE_H, 22.0);
        }
        let open = if self.pad_used {
            "[A] OPEN FILE"
        } else if g.compact {
            "TAP A ROW: OPEN FILE"
        } else {
            "[ENTER] OPEN FILE"
        };
        self.text(out, x, d.1 + d.3 - 26.0, SMALL, HI(), open);
    }

    /// The search box and the filter chips over the index's rows.
    fn draw_index_bar(&self, out: &mut Vec<Sprite>, v: &TermView) {
        let t = &v.term;
        let g = self.geom();
        let f = t.index_filter();
        let hot = |r: Rect| if inside(self.cursor, r) { HI() } else { LINE() };
        if t.index_search {
            let r = g.index_search();
            let typing = t.index_searching();
            self.term_box(out, r, PANEL(), if typing { HI() } else { hot(r) });
            let cursor = if typing && ((t.clock() * 2.0) as u32).is_multiple_of(2) {
                "_"
            } else {
                ""
            };
            let (text, c) = match (f.query.is_empty(), typing) {
                (true, false) if self.pad_used => ("SEARCH".to_string(), FAINT()),
                (true, false) => ("SEARCH  [/]".to_string(), FAINT()),
                _ => (format!("> {}{cursor}", f.query.to_uppercase()), HI()),
            };
            let y = self.row_text_y(r, SMALL, 5.0);
            self.term_text(out, r.0 + 6.0, y, SMALL, c, &text, r.2 - 12.0);
            let x = g.index_clear();
            self.term_box(out, x, PANEL(), hot(x));
            let c = if f.active() { MD() } else { FAINT() };
            let (tx, ty) = (x.0 + self.sized(10.0, 20.0), self.row_text_y(x, SMALL, 5.0));
            self.text(out, tx, ty, SMALL, c, "X");
        }
        if t.index_tab() != Tab::Targets {
            return;
        }
        let map = f
            .map
            .and_then(|m| t.cat.areas.get(m))
            .map_or("ALL".to_string(), |a| a.name.to_uppercase());
        let chips = [
            ("KIND", f.kind.label().to_string(), f.kind != Kind::All),
            ("", f.status.label().to_string(), f.status != Status::All),
            ("MAP", map, f.map.is_some()),
        ];
        for (i, (label, value, on)) in chips.iter().enumerate() {
            let r = g.index_chip(i);
            self.term_box(out, r, if *on { MD() } else { PANEL() }, hot(r));
            let s = if label.is_empty() {
                value.clone()
            } else {
                format!("{label}: {value}")
            };
            let c = if *on { INV() } else { MD() };
            let y = self.row_text_y(r, SMALL, 5.0);
            self.term_text(out, r.0 + 6.0, y, SMALL, c, &s, r.2 - 12.0);
        }
    }

    /// The retrieval sequence: its log so far over a progress bar.
    pub(super) fn draw_term_retrieval(&self, out: &mut Vec<Sprite>, t: &Terminal) {
        let x = self.geom().l + 44.0;
        self.text(out, x, 84.0, PX, HI(), archive(t.file_kind()));
        let log = t.retrieve_log();
        for (i, l) in log.iter().take(t.retrieve_shown()).enumerate() {
            let c = if i + 1 == log.len() { HI() } else { MD() };
            self.text(out, x, 130.0 + i as f32 * 28.0, PX, c, l);
        }
        let p = (t.clock() / c2_core::dhc::specimen::RETRIEVE_S).clamp(0.0, 1.0);
        let bar = (200.0, 400.0, 400.0, 14.0);
        self.term_box(out, bar, PANEL(), LINE());
        self.fill(
            out,
            (bar.0 + 2.0, bar.1 + 2.0, (bar.2 - 4.0) * p, bar.3 - 4.0),
            HI(),
        );
    }
}

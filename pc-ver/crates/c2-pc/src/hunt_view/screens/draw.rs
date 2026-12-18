//! Drawing the DHC OS hunt screens, the evacuation countdown and the touch
//! menu tab, in the terminal's colours.

use c2_core::area::TimeOfDay;
use c2_core::dhc::hunt_end::{countdown, Page, RecapRow, RecapText};
use c2_core::game::Ending;

use super::layout::{layout, menu_tab, Layout, Rect, Shape, LIST_Y, ROWS, ROW_H};
use crate::hud::Sprite;
use crate::hunt_view::HuntView;
use crate::menu::palette::{AMBER, BG, FAINT, HI, LINE, LO, MD, RED};

/// The blinking line's dim phase: still readable.
const DIM: f32 = 0.5;

/// Where the recap's columns begin, in design units, and how wide they are.
const ANIMAL: (f32, f32) = (20.0, 208.0);
const WEAPON: (f32, f32) = (236.0, 96.0);
const RANGE: (f32, f32) = (340.0, 66.0);
const TROPHY: (f32, f32) = (414.0, 128.0);
const POINTS_RIGHT: f32 = 582.0;

impl HuntView {
    /// `text` cut to `w` pixels, ending ".." when cut.
    fn cut(&self, px: f32, w: f32, text: &str) -> String {
        if self.hud.label_width(px, text) <= w {
            return text.to_string();
        }
        let mut s = text.to_string();
        while s.pop().is_some() && self.hud.label_width(px, &s) + self.hud.label_width(px, "..") > w
        {
        }
        s + ".."
    }

    /// `text` broken into lines no wider than `w` pixels; a word too long
    /// for a line (a path) is broken too.
    fn wrapped(&self, px: f32, w: f32, text: &str) -> Vec<String> {
        let fits = |s: &str| self.hud.label_width(px, s) <= w;
        let mut lines = Vec::new();
        let mut line = String::new();
        for word in text.split_whitespace() {
            let joined = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if fits(&joined) {
                line = joined;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            for c in word.chars() {
                line.push(c);
                if !fits(&line) {
                    line.pop();
                    lines.push(std::mem::replace(&mut line, c.to_string()));
                }
            }
        }
        lines.push(line);
        lines
    }

    /// Text at `(x, y)` of the panel, design units, cut to `w` units.
    #[allow(clippy::too_many_arguments)]
    fn panel_text(
        &self,
        lay: &Layout,
        (x, y): (f32, f32),
        size: f32,
        w: f32,
        c: [f32; 4],
        text: &str,
        out: &mut Vec<Sprite>,
    ) {
        let (px, py, w, _) = lay.at(x, y, w, 0.0);
        let size = size * lay.k;
        let t = self.cut(size, w, text);
        out.extend(self.hud.label(px, py, size, c, &t));
    }

    /// Text centred across the panel at `y`.
    fn centred(
        &self,
        lay: &Layout,
        y: f32,
        size: f32,
        c: [f32; 4],
        text: &str,
        out: &mut Vec<Sprite>,
    ) {
        let size = size * lay.k;
        let t = self.cut(size, lay.panel.2 - 24.0 * lay.k, text);
        let x = lay.panel.0 + (lay.panel.2 - self.hud.label_width(size, &t)) / 2.0;
        out.extend(self.hud.label(x, lay.panel.1 + y * lay.k, size, c, &t));
    }

    fn fill(&self, (x, y, w, h): Rect, c: [f32; 4], out: &mut Vec<Sprite>) {
        out.extend(self.hud.rect(x, y, w, h, c));
    }

    /// A box with a frame `t` pixels thick.
    fn boxed(&self, r: Rect, t: f32, fill: [f32; 4], line: [f32; 4], out: &mut Vec<Sprite>) {
        let (x, y, w, h) = r;
        self.fill(r, fill, out);
        for side in [
            (x, y, w, t),
            (x, y + h - t, w, t),
            (x, y, t, h),
            (x + w - t, y, t, h),
        ] {
            self.fill(side, line, out);
        }
    }

    /// The countdown to leaving, and the tab that opens the field menu by
    /// touch (a game without the phone's own buttons): drawn while no screen
    /// is open.
    pub(in crate::hunt_view) fn draw_dhc_overlay(&self, screen: (u32, u32), out: &mut Vec<Sprite>) {
        crate::menu::palette::set_theme(self.setup.pc.dhc_theme);
        if self.flow.screens.dialog().is_some() || self.hunt.death.is_some() {
            return;
        }
        let k = super::layout::unit(screen);
        let (sw, sh) = (screen.0 as f32, screen.1 as f32);
        if let Some(c) = countdown(&self.hunt) {
            let (w, h) = (360.0 * k, 78.0 * k);
            let (x, y) = ((sw - w) / 2.0, sh * 0.12);
            self.boxed(
                (x, y, w, h),
                k.max(1.0),
                [BG()[0], BG()[1], BG()[2], 0.75],
                LINE(),
                out,
            );
            let seconds = format!("{} seconds left", c.seconds);
            for (t, size, dy, colour) in [
                (c.title, 14.0, 8.0, MD()),
                (seconds.as_str(), 24.0, 28.0, HI()),
                (c.note, 10.0, 60.0, LO()),
            ] {
                let size = size * k;
                let tx = (sw - self.hud.label_width(size, t)) / 2.0;
                out.extend(self.hud.label(tx, y + dy * k, size, colour, t));
            }
        }
        if self.touch_last && self.kit.is_none() && self.touch_art.is_none() && !self.hunt.paused {
            let r = menu_tab(screen);
            self.boxed(r, k.max(1.0), [BG()[0], BG()[1], BG()[2], 0.7], MD(), out);
            let size = 16.0 * k;
            let tx = r.0 + (r.2 - self.hud.label_width(size, "MENU")) / 2.0;
            out.extend(
                self.hud
                    .label(tx, r.1 + (r.3 - size) / 2.0, size, HI(), "MENU"),
            );
        }
    }

    /// The layout of the open screen.
    pub(in crate::hunt_view) fn dialog_layout(&self, screen: (u32, u32)) -> Option<Layout> {
        let d = self.flow.screens.dialog()?;
        Some(layout(
            screen,
            d.page(),
            &self.flow.screens.buttons(&self.hunt),
        ))
    }

    /// The open screen, over everything else.
    pub(in crate::hunt_view) fn draw_dialog(&self, screen: (u32, u32), out: &mut Vec<Sprite>) {
        crate::menu::palette::set_theme(self.setup.pc.dhc_theme);
        let (Some(d), Some(lay)) = (self.flow.screens.dialog(), self.dialog_layout(screen)) else {
            return;
        };
        let k = lay.k;
        // The live menu leaves the animals in sight.
        let dim = if lay.shape == Shape::Menu { 0.25 } else { 0.55 };
        self.fill(
            (0.0, 0.0, screen.0 as f32, screen.1 as f32),
            [0.0, 0.0, 0.0, dim],
            out,
        );
        self.boxed(
            lay.panel,
            k.max(1.0),
            [BG()[0], BG()[1], BG()[2], 0.94],
            LINE(),
            out,
        );
        let width = lay.panel.2 / k;
        let text = self.flow.screens.text(&self.hunt);
        self.panel_text(&lay, (16.0, 12.0), 11.0, 200.0, LO(), text.header, out);
        // The field menu's status has a line of its own.
        let menu = lay.shape == Shape::Menu;
        if !menu && !text.status.is_empty() {
            let size = 11.0 * k;
            let x = lay.panel.0 + lay.panel.2 - 16.0 * k - self.hud.label_width(size, text.status);
            out.extend(
                self.hud
                    .label(x, lay.panel.1 + 12.0 * k, size, AMBER(), text.status),
            );
        }
        self.fill(lay.at(12.0, 28.0, width - 24.0, 1.0), LINE(), out);
        match d.page() {
            Page::Menu => {
                let at = (20.0, 38.0);
                self.panel_text(&lay, at, 11.0, width - 40.0, AMBER(), text.status, out);
                for (i, line) in text.lines.iter().enumerate() {
                    let y = 56.0 + 18.0 * i as f32;
                    self.panel_text(&lay, (20.0, y), 13.0, width - 40.0, MD(), line, out);
                }
            }
            Page::Recap { summary, .. } => {
                let colour = if summary.ending == Ending::Died {
                    RED()
                } else {
                    HI()
                };
                self.draw_recap(&lay, &summary.recap(), colour, out);
            }
            _ => {
                self.centred(&lay, 46.0, 20.0, AMBER(), text.title, out);
                let size = 13.0 * k;
                let lines = text
                    .lines
                    .iter()
                    .flat_map(|l| self.wrapped(size, lay.panel.2 - 40.0 * k, l));
                for (i, line) in lines.take(5).enumerate() {
                    self.centred(&lay, 80.0 + 15.0 * i as f32, 13.0, MD(), &line, out);
                }
            }
        }
        let buttons = self.flow.screens.buttons(&self.hunt);
        let focus = d.focused(&buttons);
        for (i, (b, &(_, r))) in buttons.iter().zip(&lay.buttons).enumerate() {
            let on = i == focus;
            let (fill, line) = if on {
                ([LINE()[0], LINE()[1], LINE()[2], 0.8], HI())
            } else {
                ([BG()[0], BG()[1], BG()[2], 0.6], LINE())
            };
            self.boxed(r, if on { 2.0 * k } else { k }.max(1.0), fill, line, out);
            let colour = if on { HI() } else { MD() };
            // A long label is set smaller rather than cut.
            let room = r.2 - 36.0 * k;
            let full = 15.0 * k;
            let size = full * (room / self.hud.label_width(full, b.label)).min(1.0);
            let y = r.1 + (r.3 - size) / 2.0;
            let label = b.label;
            let x = if lay.shape == Shape::Menu {
                r.0 + 28.0 * k
            } else {
                r.0 + (r.2 - self.hud.label_width(size, label)) / 2.0
            };
            // A mark as well as the colour.
            if on {
                out.extend(self.hud.label(x - 16.0 * k, y, size, HI(), ">"));
            }
            let end = x + self.hud.label_width(size, label);
            out.extend(self.hud.label(x, y, size, colour, label));
            if !b.note.is_empty() {
                let small = 11.0 * k;
                let note = self.cut(small, r.0 + r.2 - end - 28.0 * k, &b.note);
                let x = r.0 + r.2 - 14.0 * k - self.hud.label_width(small, &note);
                let y = r.1 + (r.3 - small) / 2.0;
                out.extend(self.hud.label(x, y, small, LO(), &note));
            }
        }
        let bottom = lay.panel.3 / k;
        if let Page::Recap { summary, .. } = d.page() {
            // It blinks, and stays readable between: the title and the words
            // say the same without it.
            if let Some(line) = summary.recap().vitals {
                let alpha = if d.blink_bright() { 1.0 } else { DIM };
                let c = [AMBER()[0], AMBER()[1], AMBER()[2], alpha];
                self.centred(&lay, bottom - 40.0, 12.0, c, line, out);
            }
        }
        let hint = self.dialog_hint(d.page());
        self.centred(&lay, bottom - 18.0, 10.0, LO(), &hint, out);
    }

    fn draw_recap(&self, lay: &Layout, recap: &RecapText, title: [f32; 4], out: &mut Vec<Sprite>) {
        let width = lay.panel.2 / lay.k;
        self.centred(lay, 34.0, 26.0, title, recap.title, out);
        if let Some(death) = &recap.death {
            self.centred(lay, 64.0, 13.0, MD(), death, out);
        }
        let time = match self.setup.time {
            TimeOfDay::Dusk => "DAWN",
            TimeOfDay::Day => "DAY",
            TimeOfDay::Night => "NIGHT",
        };
        let stats = format!("{}  {time}   {}", recap.area, recap.stats);
        self.centred(lay, 82.0, 11.0, LO(), &stats, out);
        self.fill(lay.at(12.0, 98.0, width - 24.0, 1.0), LINE(), out);
        let first = self.flow.screens.dialog().map_or(0, |d| d.first_row(ROWS));
        let n = recap.rows.len();
        if let Some(heading) = recap.heading {
            self.panel_text(lay, (ANIMAL.0, 104.0), 11.0, 300.0, AMBER(), heading, out);
        } else if n > 0 {
            let mut columns = vec![(ANIMAL, "ANIMAL"), (WEAPON, "WEAPON"), (RANGE, "RANGE")];
            if recap.trophies {
                columns.push((TROPHY, "TROPHY"));
            }
            for ((x, w), name) in columns {
                self.panel_text(lay, (x, 104.0), 11.0, w, FAINT(), name, out);
            }
            if recap.points && n <= ROWS {
                self.right(lay, 104.0, 11.0, FAINT(), "POINTS", out);
            }
        }
        if n > ROWS {
            let shown = format!("{}-{} OF {n}", first + 1, first + ROWS);
            self.right(lay, 104.0, 11.0, MD(), &shown, out);
        }
        if let Some(empty) = recap.empty {
            self.centred(lay, LIST_Y + 60.0, 13.0, MD(), empty, out);
        }
        for (i, row) in recap.rows.iter().skip(first).take(ROWS).enumerate() {
            self.draw_row(lay, LIST_Y + 4.0 + ROW_H * i as f32, row, out);
        }
        let end = LIST_Y + ROW_H * ROWS as f32 + 2.0;
        self.fill(lay.at(12.0, end, width - 24.0, 1.0), LINE(), out);
        for (i, line) in recap.totals.iter().enumerate().take(3) {
            let y = end + 8.0 + 15.0 * i as f32;
            self.panel_text(lay, (ANIMAL.0, y), 13.0, width - 40.0, HI(), line, out);
        }
    }

    /// Text ending at the points column's edge.
    fn right(
        &self,
        lay: &Layout,
        y: f32,
        size: f32,
        c: [f32; 4],
        text: &str,
        out: &mut Vec<Sprite>,
    ) {
        let size = size * lay.k;
        let x = lay.panel.0 + POINTS_RIGHT * lay.k - self.hud.label_width(size, text);
        out.extend(self.hud.label(x, lay.panel.1 + y * lay.k, size, c, text));
    }

    fn draw_row(&self, lay: &Layout, y: f32, row: &RecapRow, out: &mut Vec<Sprite>) {
        // The tags follow the name, which gives way to them.
        let tags = row.tags.join(" ");
        let tag_w = if tags.is_empty() {
            0.0
        } else {
            self.hud.label_width(10.0, &tags) + 6.0
        };
        let name = self.cut(12.0, ANIMAL.1 - tag_w, &row.animal);
        let name_w = self.hud.label_width(12.0, &name);
        self.panel_text(lay, (ANIMAL.0, y), 12.0, ANIMAL.1, HI(), &name, out);
        if !tags.is_empty() {
            let at = (ANIMAL.0 + name_w + 6.0, y + 2.0);
            self.panel_text(lay, at, 10.0, tag_w, AMBER(), &tags, out);
        }
        for ((x, w), t) in [
            (WEAPON, &row.weapon),
            (RANGE, &row.range),
            (TROPHY, &row.trophy),
        ] {
            self.panel_text(lay, (x, y), 12.0, w, MD(), t, out);
        }
        if !row.points.is_empty() {
            self.right(lay, y, 12.0, HI(), &row.points, out);
        }
    }

    /// The controls of the last input used.
    fn dialog_hint(&self, page: &Page) -> String {
        if self.touch_last {
            return match page {
                Page::Recap { .. } => "TAP A BUTTON   DRAG THE LIST TO SCROLL",
                _ => "TAP A BUTTON",
            }
            .into();
        }
        let pause = if self.key_bound(80) { "PAUSE" } else { "P" };
        match (page, self.pad_last) {
            (Page::Menu, true) => "[A] SELECT   [B] RESUME   [START] PAUSE".into(),
            (Page::Menu, false) => {
                format!("ENTER SELECT   ESC RESUME   {pause} PAUSE   Y LEAVE   R RESTART")
            }
            (Page::Recap { summary, .. }, pad) => {
                let again = if summary.ending == Ending::Died {
                    "RETRY"
                } else {
                    "TRY AGAIN"
                };
                if pad {
                    format!("[A] SELECT   [Y] {again}   [B] EXIT   D-PAD UP/DOWN SCROLL")
                } else {
                    format!("ENTER SELECT   R {again}   ESC EXIT   UP/DOWN SCROLL")
                }
            }
            (_, true) => "[A] SELECT   [B] BACK".into(),
            (_, false) => "ENTER SELECT   ESC BACK".into(),
        }
    }
}

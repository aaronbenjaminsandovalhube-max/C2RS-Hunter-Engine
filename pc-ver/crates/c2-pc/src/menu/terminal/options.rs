//! The options screen in the terminal's look: the same rows, sliders and
//! key bindings as the original screen, split over tabs instead of three
//! panels over the original's board (`option_rows.rs`). The tabs' rows are
//! one full-width column with the values on the right; the normal CONTROLS
//! tab has the keys left and the mouse right. A pad player sees the pad's
//! fixed layout in place of the keys. How it is operated is
//! `options_input.rs`.

use super::draw::{PX, SMALL};
use super::help;
use super::option_rows::{self, Item, OptTab, Placed, ROW};
use super::options_input::{slider_track, Target};
use super::palette::*;
use super::*;

/// The tab keys, from `1`.
const TAB_KEYS: [KeyCode; 5] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
];

/// The help line's top in the normal sizes, between the last row and the
/// status bar.
const HELP_Y: f32 = 546.0;

/// The key binding's panel and its Cancel button.
const BIND_PANEL: Rect = (170.0, 180.0, 460.0, 230.0);
pub(in crate::menu) const BIND_CANCEL: Rect = (300.0, 320.0, 200.0, 56.0);

/// The pad's hunt controls (`pc-ver/CONTROLLER.md`), which are fixed.
const PAD_LAYOUT: [(&str, &str); 13] = [
    ("LEFT / RIGHT STICK", "Move / look"),
    ("RIGHT TRIGGER", "Fire"),
    ("LEFT TRIGGER", "Draw / holster"),
    ("A", "Jump"),
    ("B", "Firing mode"),
    ("X", "Call (hold: choose)"),
    ("Y", "Next weapon (hold)"),
    ("LB / RB", "Binoculars / map"),
    ("D-PAD UP / DOWN", "Crouch / next call"),
    ("D-PAD LEFT / RIGHT", "Reload / rack"),
    ("LEFT STICK CLICK", "Sprint"),
    ("RIGHT STICK CLICK", "Lights"),
    ("START / SELECT", "Pause / leave"),
];

impl Menu {
    /// The shown tab's rows and where they are.
    pub(in crate::menu) fn term_rows(&self) -> Vec<Placed> {
        option_rows::rows(
            self.geom(),
            self.term_opt_tab,
            &self.pc,
            crate::classic::on(),
            self.ui.opt_first,
            self.pad_used,
        )
    }

    /// The option rows shown.
    pub(in crate::menu) fn term_option_rows(&self) -> Vec<(Opt, Rect)> {
        self.term_rows()
            .into_iter()
            .filter_map(|p| match (p.item, p.rect) {
                (Item::Row(o), Some(r)) => Some((o, r)),
                _ => None,
            })
            .collect()
    }

    /// The key-binding rows shown.
    pub(in crate::menu) fn term_key_rows(&self) -> Vec<(usize, Rect)> {
        self.term_rows()
            .into_iter()
            .filter_map(|p| match (p.item, p.rect) {
                (Item::Key(i), Some(r)) => Some((i, r)),
                _ => None,
            })
            .collect()
    }

    /// The tab shown.
    fn shown_tab(&self) -> OptTab {
        let tabs = option_rows::tabs(self.ui.compact);
        tabs[self.term_opt_tab.min(tabs.len() - 1)]
    }

    /// Switches tabs by a click on one, `1`..`5`, or Tab (Shift+Tab
    /// back; the pad's shoulders). True when the input was taken.
    pub(in crate::menu) fn term_options_tabs(&mut self, input: &Input) -> bool {
        let n = option_rows::tabs(self.ui.compact).len();
        let g = self.geom();
        let clicked = (0..n).find(|&i| self.tapped(g.opt_tab(i)));
        let key = TAB_KEYS.iter().take(n).position(|&k| input.pressed(k));
        let cycle = input.pressed(KeyCode::Tab).then(|| {
            let back = input.held(KeyCode::ShiftLeft) || input.held(KeyCode::ShiftRight);
            (self.term_opt_tab + if back { n - 1 } else { 1 }) % n
        });
        let Some(t) = clicked.or(key).or(cycle) else {
            return false;
        };
        self.term_opt_tab = t;
        (self.ui.opt_focus, self.ui.opt_first) = (0, 0);
        self.drag = None;
        true
    }

    /// Whether the CONTROLS tab shows the pad's layout in place of the
    /// keys (the pad is in use).
    pub(in crate::menu) fn pad_layout_shown(&self) -> bool {
        self.pad_used && self.shown_tab() == OptTab::Controls
    }

    /// The frame, title, tabs and panel the option rows are drawn into.
    fn draw_term_options_frame(&self, out: &mut Vec<Sprite>) {
        self.term_frame(out);
        let g = self.geom();
        // Compact, the tabs take the title's row.
        if !g.compact {
            let title = "SYSTEM OPTIONS";
            let w = self.text_width(PX, title);
            self.text(out, g.right() - w, 50.0, PX, HI, title);
        }
        for (i, tab) in option_rows::tabs(g.compact).iter().enumerate() {
            let r = g.opt_tab(i);
            let label = if g.compact {
                tab.title().to_string()
            } else {
                format!("{} {}", i + 1, tab.title())
            };
            let on = i == self.term_opt_tab;
            let hover = inside(self.cursor, r);
            self.term_box(
                out,
                r,
                if on { MD } else { PANEL },
                if hover { HI } else { LINE },
            );
            let x = r.0 + (r.2 - self.text_width(PX, &label)) / 2.0;
            let y = self.row_text_y(r, PX, 6.0);
            self.text(out, x, y, PX, if on { INV } else { MD }, &label);
        }
        self.term_box(out, g.opt_panel(), PANEL, LINE);
    }

    /// The options screen: the shown tab's rows, the focused one marked,
    /// and its help line.
    pub(in crate::menu) fn draw_term_options(&self, out: &mut Vec<Sprite>) {
        self.draw_term_options_frame(out);
        // Compact, the bottom bar holds the help line instead of the keys.
        let hints = match (self.ui.compact, self.pad_used) {
            (true, _) => "",
            (false, true) => "[B] BACK  [L]/[R] TABS  D-PAD MOVE, LEFT/RIGHT CHANGE  [A] SELECT",
            (false, false) => "[ESC] BACK  1-4 / TAB: TABS  ARROWS MOVE AND CHANGE  ENTER SELECT",
        };
        let Some(save) = self.me() else {
            self.term_status(out, hints, "");
            return;
        };
        let mut copy = save.clone();
        let targets = self.term_option_targets();
        let focus = self.ui.opt_focus.min(targets.len().saturating_sub(1));
        let focused = targets.get(focus).copied();
        if let Some((_, Some(r))) = focused {
            self.term_focus_row(out, r);
        }
        for (o, r) in self.option_rows() {
            self.draw_term_option(out, &mut copy, o, r);
        }
        for (i, r) in self.key_rows() {
            let (name, f) = &ACTIONS[i];
            let y = self.row_text_y(r, SMALL, 4.0);
            self.text(out, r.0, y, SMALL, MD, name);
            let key = keys::name(*f(&mut copy.options.keys));
            let x = r.0 + self.sized(170.0, r.2 - 268.0);
            self.text(out, x, y, SMALL, HI, &key);
        }
        if self.pad_layout_shown() {
            self.draw_pad_layout(out);
        }
        self.draw_option_scrolled(out);
        self.term_status(out, hints, "");
        if let Some((target, _)) = focused {
            self.draw_option_help(out, target);
        }
        if let Some(a) = self.binding {
            self.draw_binding(out, ACTIONS[a].0);
        }
        if let Some(remove) = self.ui.clear_confirm {
            self.fill(out, self.cover(), [0.0, 0.0, 0.0, 0.75]);
            self.fill(out, self.geom().prompt_panel(), INV);
            let n = self.unlocked_trophies();
            let lines = [
                "REMOVE UNLOCKED TROPHIES".to_string(),
                String::new(),
                format!("TROPHIES TO REMOVE: {n}"),
                String::new(),
                "Locked trophies stay. This cannot be undone.".into(),
            ];
            self.draw_term_prompt(out, &lines, "[Y] REMOVE", "[N] KEEP", true, remove);
        }
    }

    /// The focused row: filled, framed and marked, not told by colour
    /// alone.
    pub(in crate::menu) fn term_focus_row(&self, out: &mut Vec<Sprite>, r: Rect) {
        let outer = (r.0 - 16.0, r.1, r.2 + 20.0, r.3);
        self.term_box(out, outer, [0.17, 0.58, 0.34, 0.35], HI);
        let y = r.1 + (r.3 - self.text_size(SMALL)) / 2.0 - 1.0;
        self.text(out, r.0 - 12.0, y, SMALL, HI, ">");
    }

    /// Marks that the compact tab has rows above or below those shown.
    fn draw_option_scrolled(&self, out: &mut Vec<Sprite>) {
        let rows = self.term_rows();
        let p = self.geom().opt_panel();
        let x = p.0 + p.2 - 16.0;
        if rows.first().is_some_and(|r| r.rect.is_none()) {
            self.text(out, x, p.1 + 4.0, SMALL, HI, "^");
        }
        if rows.last().is_some_and(|r| r.rect.is_none()) {
            self.text(out, x, p.1 + p.3 - 22.0, SMALL, HI, "v");
        }
    }

    /// The slider on row `r`, its bar `y` units down, set to `v`
    /// (0..=255).
    fn term_slider(&self, out: &mut Vec<Sprite>, r: Rect, y: f32, v: i32) {
        let track = slider_track(self.geom(), r);
        let (x0, w) = (track.0, track.2);
        let h = self.sized(10.0, 20.0);
        self.term_box(out, (x0, r.1 + y + 1.0, w, h), [0.0, 0.0, 0.0, 0.4], LINE);
        let filled = (w - 4.0) * v.clamp(0, 255) as f32 / 255.0;
        self.fill(out, (x0 + 2.0, r.1 + y + 3.0, filled, h - 4.0), MD);
    }

    /// One option row: its label, and its value or slider at the right
    /// (`copy`: the save the values are read from).
    fn draw_term_option(&self, out: &mut Vec<Sprite>, copy: &mut Save, o: Opt, r: Rect) {
        // The values line up with the sliders, at the right.
        let x0 = slider_track(self.geom(), r).0;
        let y = self.row_text_y(r, SMALL, 4.0);
        let bar = self.sized(4.0, 17.0);
        let label = |out: &mut Vec<Sprite>, name: &str| {
            self.term_text(out, r.0, y, SMALL, MD, name, x0 - r.0 - 8.0)
        };
        let value = |out: &mut Vec<Sprite>, v: &str| self.text(out, x0, y, SMALL, HI, v);
        match o {
            Opt::Header(name) => self.text(out, r.0, y, SMALL, HI, name),
            Opt::Slider(name, f) => {
                label(out, name);
                self.term_slider(out, r, bar, *f(copy));
            }
            Opt::PcSlider(name, f) => {
                let budget = name == "Survival starting budget";
                let two = budget || name == "Total number of secret dinos on map";
                let v = *f(&mut self.pc.clone());
                if two {
                    let text = if budget && v == 0 {
                        "Automatic".into()
                    } else if v == 0 {
                        "Off (selected dinos only)".into()
                    } else {
                        v.to_string()
                    };
                    // The label has the line to itself, over the slider.
                    let (up, down) = (self.sized(4.0, 7.0), self.sized(20.0, 31.0));
                    self.text(out, r.0, r.1 + up, 10.0, MD, name);
                    self.text(out, r.0, r.1 + down, 10.0, HI, &text);
                } else {
                    label(out, name);
                }
                let v = if budget { v / 10 } else { v };
                let bar = if two { self.sized(20.0, 29.0) } else { bar };
                self.term_slider(out, r, bar, v);
            }
            Opt::Toggle(name, labels, f) => {
                label(out, name);
                value(out, labels[usize::from(*f(copy) != 0)]);
            }
            Opt::PcToggle(name, f) => {
                label(out, name);
                value(
                    out,
                    ["Off", "On"][usize::from(*f(&mut self.pc.clone()) != 0)],
                );
            }
            Opt::ClearTrophies => label(out, "Remove unlocked trophies"),
        }
    }

    /// The pad's layout: in the keys' column, or compact under the
    /// mouse's rows.
    fn draw_pad_layout(&self, out: &mut Vec<Sprite>) {
        let g = self.geom();
        let (x, y, w, split) = if g.compact {
            let w = g.opt_wide();
            let top = w.1 + MOUSE_OPTS.len() as f32 * g.opt_row() + 6.0;
            (w.0, top, w.2, 300.0)
        } else {
            let c = g.opt_cols()[0];
            // The descriptions may use part of the gap to the mouse's column.
            (c.0, c.1 + 4.0, c.2 + 40.0, 190.0)
        };
        self.text(out, x, y, SMALL, HI, "CONTROLLER (FIXED LAYOUT)");
        let pitch = self.sized(ROW, 19.0);
        for (i, (button, does)) in PAD_LAYOUT.iter().enumerate() {
            let y = y + self.sized(24.0, 22.0) + i as f32 * pitch;
            self.text(out, x, y, SMALL, LO, button);
            self.term_text(out, x + split, y, SMALL, MD, does, w - split);
        }
    }

    /// The focused row's help: its line in the panel, or compact beside the
    /// Back button.
    fn draw_option_help(&self, out: &mut Vec<Sprite>, target: Target) {
        let text = match target {
            Target::Key(i) => help::key_help(ACTIONS[i].0),
            Target::Row(Opt::ClearTrophies) => help::clear_help(self.unlocked_trophies()),
            Target::Row(o) => option_rows::label_of(&o)
                .map(help::option_help)
                .unwrap_or_default()
                .into(),
        };
        let g = self.geom();
        if !g.compact {
            let p = g.opt_panel();
            self.term_text(out, p.0 + 20.0, HELP_Y, SMALL, AMBER, &text, p.2 - 40.0);
            return;
        }
        let back = self.back_rect();
        let x = back.0 + back.2 + 14.0;
        let px = self.text_size(SMALL);
        let lines = wrap(&self.hud, px, g.right() - x, std::slice::from_ref(&text));
        for (i, l) in lines.iter().take(2).enumerate() {
            self.text(out, x, 550.0 + i as f32 * 24.0, SMALL, AMBER, l);
        }
    }

    /// "Press a key", over the options.
    fn draw_binding(&self, out: &mut Vec<Sprite>, action: &str) {
        self.fill(out, self.cover(), [0.0, 0.0, 0.0, 0.75]);
        let p = BIND_PANEL;
        self.term_box(out, p, INV, HI);
        for (line, dy, c) in [
            ("PRESS A KEY".to_string(), 24.0, HI),
            (format!("FOR: {}", action.to_uppercase()), 56.0, MD),
            ("A mouse button works too.".into(), 90.0, LO),
        ] {
            let w = self.text_width(PX, &line);
            self.text(out, p.0 + (p.2 - w) / 2.0, p.1 + dy, PX, c, &line);
        }
        self.term_choice(out, BIND_CANCEL, "CANCEL", true, false);
        let keys = if self.pad_used {
            "[B] CANCELS"
        } else {
            "ESC CANCELS"
        };
        let w = self.text_width(SMALL, keys);
        let (x, y) = (p.0 + (p.2 - w) / 2.0, p.1 + p.3 - 26.0);
        self.text(out, x, y, SMALL, LO, keys);
    }
}

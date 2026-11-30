//! The options screen in the terminal's look: the same rows, sliders and
//! key bindings as the original screen, split over four tabs (GAME, VIDEO,
//! CONTROLS, DHC OS) instead of three panels over the original's board.
//! GAME, VIDEO and DHC OS are one full-width column with the values on the
//! right; CONTROLS has the keys left and the mouse right (a pad player sees
//! the pad's fixed layout in place of the keys). The DHC OS rows have a tab
//! of their own so GAME fits above the help line. How it is operated is
//! `options_input.rs`.

use super::draw::{PX, SMALL};
use super::geom::Geom;
use super::help;
use super::options_input::Target;
use super::palette::*;
use super::*;

/// The tabs' titles, in order (`Menu::term_opt_tab`).
const TABS: [&str; 4] = ["GAME", "VIDEO", "CONTROLS", "DHC OS"];
/// The tab keys, `1`..`4`.
const TAB_KEYS: [KeyCode; 4] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
];
/// The CONTROLS tab.
const CONTROLS: usize = 2;

/// A row's height (the original's key rows' 20, so GAME fits one column).
const ROW: f32 = 20.0;
/// The help line's top, between the last row and the status bar.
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

/// A row's height: the two labelled sliders take two lines.
fn row_height(o: &Opt) -> f32 {
    match o {
        Opt::PcSlider("Total number of secret dinos on map" | "Survival starting budget", _) => {
            38.0
        }
        _ => ROW,
    }
}

/// Stacks `opts` down column `col` from its top.
fn stack(opts: &[Opt], col: Rect) -> Vec<(Opt, Rect)> {
    let mut y = col.1;
    opts.iter()
        .map(|o| {
            let h = row_height(o);
            let r = (col.0, y, col.2, h);
            y += h;
            (*o, r)
        })
        .collect()
}

/// Key-binding rows: an index into `ACTIONS` and its rectangle.
type KeyRows = Vec<(usize, Rect)>;

/// The GAME rows (`dhc`: false) or the DHC OS tab's (true), in a Play
/// Vanilla session (`classic`) or not.
fn game_rows(pc: &PcSettings, dhc: bool, classic: bool) -> Vec<Opt> {
    option_scroll::shown_in(&GAME_OPTS, pc, classic)
        .into_iter()
        .filter(|o| match o {
            Opt::PcToggle(n, _) | Opt::PcSlider(n, _) => is_dhc_row(n) == dhc,
            _ => !dhc,
        })
        .collect()
}

/// Tab `tab`'s option rows and key-binding rows (index into `ACTIONS`),
/// with their rectangles (`pc`: the settings, which decide the rows shown).
pub(in crate::menu) fn term_layout(
    g: Geom,
    tab: usize,
    pc: &PcSettings,
) -> (Vec<(Opt, Rect)>, KeyRows) {
    term_layout_in(g, tab, pc, crate::classic::on())
}

/// [`term_layout`] for a Play Vanilla session (`classic`) or not.
fn term_layout_in(
    g: Geom,
    tab: usize,
    pc: &PcSettings,
    classic: bool,
) -> (Vec<(Opt, Rect)>, KeyRows) {
    match tab {
        0 => (
            stack(&game_rows(pc, false, classic), g.opt_wide()),
            Vec::new(),
        ),
        1 => (
            stack(
                &option_scroll::shown_in(&VIDEO_OPTS, pc, classic),
                g.opt_wide(),
            ),
            Vec::new(),
        ),
        3 => (
            stack(&game_rows(pc, true, classic), g.opt_wide()),
            Vec::new(),
        ),
        _ => {
            let cols = g.opt_cols();
            let c = cols[0];
            let keys = (0..ACTIONS.len())
                .map(|i| (i, (c.0, c.1 + i as f32 * ROW, c.2, ROW)))
                .collect();
            (stack(&MOUSE_OPTS, cols[1]), keys)
        }
    }
}

impl Menu {
    /// Switches tabs by a click on one, `1`..`4`, or Tab (Shift+Tab
    /// back; the pad's shoulders). True when the input was taken.
    pub(in crate::menu) fn term_options_tabs(&mut self, input: &Input) -> bool {
        let n = TABS.len();
        let g = self.geom();
        let clicked = (0..n).find(|&i| input.clicked && inside(self.cursor, g.opt_tab(i)));
        let key = TAB_KEYS.iter().position(|&k| input.pressed(k));
        let cycle = input.pressed(KeyCode::Tab).then(|| {
            let back = input.held(KeyCode::ShiftLeft) || input.held(KeyCode::ShiftRight);
            (self.term_opt_tab + if back { n - 1 } else { 1 }) % n
        });
        let Some(t) = clicked.or(key).or(cycle) else {
            return false;
        };
        self.term_opt_tab = t;
        self.ui.opt_focus = 0;
        self.drag = None;
        true
    }

    /// Whether the CONTROLS tab shows the pad's layout in place of the
    /// keys (the pad is in use).
    pub(in crate::menu) fn pad_layout_shown(&self) -> bool {
        self.pad_used && self.term_opt_tab == CONTROLS
    }

    /// The frame, title, tabs and panel the option rows are drawn into.
    fn draw_term_options_frame(&self, out: &mut Vec<Sprite>) {
        self.term_frame(out);
        let g = self.geom();
        let title = "SYSTEM OPTIONS";
        let w = self.text_width(PX, title);
        self.text(out, g.right() - w, 50.0, PX, HI, title);
        for (i, name) in TABS.iter().enumerate() {
            let r = g.opt_tab(i);
            let label = format!("{} {name}", i + 1);
            let on = i == self.term_opt_tab;
            let hover = inside(self.cursor, r);
            self.term_box(
                out,
                r,
                if on { MD } else { PANEL },
                if hover { HI } else { LINE },
            );
            let x = r.0 + (r.2 - self.text_width(PX, &label)) / 2.0;
            self.text(out, x, r.1 + 6.0, PX, if on { INV } else { MD }, &label);
        }
        self.term_box(out, g.opt_panel(), PANEL, LINE);
    }

    /// The options screen: the shown tab's rows, the focused one marked,
    /// and its help line.
    pub(in crate::menu) fn draw_term_options(&self, out: &mut Vec<Sprite>) {
        self.draw_term_options_frame(out);
        let hints = if self.pad_used {
            "[B] BACK  [L]/[R] TABS  D-PAD MOVE, LEFT/RIGHT CHANGE  [A] SELECT"
        } else {
            "[ESC] BACK  1-4 / TAB: TABS  ARROWS MOVE AND CHANGE  ENTER SELECT"
        };
        let Some(save) = self.me() else {
            self.term_status(out, hints, "");
            return;
        };
        let mut copy = save.clone();
        let targets = self.term_option_targets();
        let focus = self.ui.opt_focus.min(targets.len().saturating_sub(1));
        if let Some(&(_, r)) = targets.get(focus) {
            self.term_focus_row(out, r);
        }
        for (o, r) in self.option_rows() {
            self.draw_term_option(out, &mut copy, o, r);
        }
        for (i, r) in self.key_rows() {
            let (name, f) = &ACTIONS[i];
            self.text(out, r.0, r.1 + 4.0, SMALL, MD, name);
            let key = keys::name(*f(&mut copy.options.keys));
            self.text(out, r.0 + 170.0, r.1 + 4.0, SMALL, HI, &key);
        }
        if self.pad_layout_shown() {
            self.draw_pad_layout(out);
        }
        if let Some(&(target, _)) = targets.get(focus) {
            self.draw_option_help(out, target);
        }
        self.term_status(out, hints, "");
        if let Some(a) = self.binding {
            self.draw_binding(out, ACTIONS[a].0);
        }
        if let Some(remove) = self.ui.clear_confirm {
            self.fill(out, self.cover(), [0.0, 0.0, 0.0, 0.75]);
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
        self.text(
            out,
            r.0 - 12.0,
            r.1 + (r.3 - SMALL) / 2.0 - 1.0,
            SMALL,
            HI,
            ">",
        );
    }

    /// A slider at `x0`, `y` (128 wide, as the original's picture) set to
    /// `v` (0..=255).
    fn term_slider(&self, out: &mut Vec<Sprite>, x0: f32, y: f32, v: i32) {
        self.term_box(out, (x0, y + 1.0, 128.0, 10.0), [0.0, 0.0, 0.0, 0.4], LINE);
        let w = 124.0 * v.clamp(0, 255) as f32 / 255.0;
        self.fill(out, (x0 + 2.0, y + 3.0, w, 6.0), MD);
    }

    /// One option row: its label, and its value or slider at the right
    /// (`copy`: the save the values are read from).
    fn draw_term_option(&self, out: &mut Vec<Sprite>, copy: &mut Save, o: Opt, r: Rect) {
        // The values line up with the sliders, at the right.
        let x0 = r.0 + r.2 - 128.0 - 8.0;
        let y = r.1 + 4.0;
        let label = |out: &mut Vec<Sprite>, px, name| self.text(out, r.0, y, px, MD, name);
        let value = |out: &mut Vec<Sprite>, v: &str| self.text(out, x0, y, SMALL, HI, v);
        match o {
            Opt::Header(name) => self.text(out, r.0, y, SMALL, HI, name),
            Opt::Slider(name, f) => {
                label(out, SMALL, name);
                self.term_slider(out, x0, y, *f(copy));
            }
            Opt::PcSlider(name, f) => {
                let budget = name == "Survival starting budget";
                let two = budget || name == "Total number of secret dinos on map";
                label(out, if two { 10.0 } else { SMALL }, name);
                let v = *f(&mut self.pc.clone());
                let slider_y = r.1 + if two { 20.0 } else { 4.0 };
                if two {
                    let text = if budget && v == 0 {
                        "Automatic".into()
                    } else if v == 0 {
                        "Off (selected dinos only)".into()
                    } else {
                        v.to_string()
                    };
                    self.text(out, r.0, slider_y, 10.0, HI, &text);
                }
                let v = if budget { v / 10 } else { v };
                self.term_slider(out, x0, slider_y, v);
            }
            Opt::Toggle(name, labels, f) => {
                label(out, SMALL, name);
                value(out, labels[usize::from(*f(copy) != 0)]);
            }
            Opt::PcToggle(name, f) => {
                label(out, SMALL, name);
                value(
                    out,
                    ["Off", "On"][usize::from(*f(&mut self.pc.clone()) != 0)],
                );
            }
            Opt::ClearTrophies => label(out, SMALL, "Remove unlocked trophies"),
        }
    }

    fn draw_pad_layout(&self, out: &mut Vec<Sprite>) {
        let c = self.geom().opt_cols()[0];
        self.text(out, c.0, c.1 + 4.0, SMALL, HI, "CONTROLLER (FIXED LAYOUT)");
        for (i, (button, does)) in PAD_LAYOUT.iter().enumerate() {
            let y = c.1 + 28.0 + i as f32 * ROW;
            self.text(out, c.0, y, SMALL, LO, button);
            self.term_text(out, c.0 + 160.0, y, SMALL, MD, does, c.2 - 160.0);
        }
    }

    fn draw_option_help(&self, out: &mut Vec<Sprite>, target: Target) {
        let text = match target {
            Target::Key(i) => help::key_help(ACTIONS[i].0),
            Target::Row(Opt::ClearTrophies) => help::clear_help(self.unlocked_trophies()),
            Target::Row(
                Opt::Slider(n, _)
                | Opt::Toggle(n, _, _)
                | Opt::PcSlider(n, _)
                | Opt::PcToggle(n, _)
                | Opt::Header(n),
            ) => help::option_help(n).into(),
        };
        let p = self.geom().opt_panel();
        self.term_text(out, p.0 + 20.0, HELP_Y, SMALL, AMBER, &text, p.2 - 40.0);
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
        self.text(
            out,
            p.0 + (p.2 - w) / 2.0,
            p.1 + p.3 - 24.0,
            SMALL,
            LO,
            keys,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(o: &Opt) -> &'static str {
        match o {
            Opt::Slider(n, _)
            | Opt::Toggle(n, _, _)
            | Opt::PcSlider(n, _)
            | Opt::PcToggle(n, _)
            | Opt::Header(n) => n,
            Opt::ClearTrophies => "clear trophies",
        }
    }

    /// Every option and key shows on exactly one tab, inside the panel,
    /// with no rows overlapping and none under the help line.
    #[test]
    fn tabs_show_every_row_once_inside_the_panel() {
        for win in [800.0, 1600.0, 2400.0] {
            check_layout(Geom::for_width(win));
        }
    }

    /// DHC OS on (the terminal's look), so every row shows.
    fn dhc_on() -> PcSettings {
        PcSettings {
            dhc_terminal: 1,
            ..PcSettings::default()
        }
    }

    fn check_layout(g: Geom) {
        let pc = dhc_on();
        let panel = g.opt_panel();
        let mut names = Vec::new();
        let mut keys = Vec::new();
        for tab in 0..TABS.len() {
            let (rows, key_rows) = term_layout_in(g, tab, &pc, false);
            let mut rects: Vec<Rect> = rows.iter().map(|(_, r)| *r).collect();
            rects.extend(key_rows.iter().map(|(_, r)| *r));
            for r in &rects {
                assert!(r.0 >= panel.0 && r.0 + r.2 <= panel.0 + panel.2);
                assert!(r.1 >= panel.1 && r.1 + r.3 <= panel.1 + panel.3);
                assert!(r.1 + r.3 <= HELP_Y, "a row under the help line");
            }
            for (i, a) in rects.iter().enumerate() {
                for b in &rects[i + 1..] {
                    let apart = a.0 + a.2 <= b.0
                        || b.0 + b.2 <= a.0
                        || a.1 + a.3 <= b.1
                        || b.1 + b.3 <= a.1;
                    assert!(apart, "rows overlap on tab {tab}: {a:?} {b:?}");
                }
            }
            names.extend(rows.iter().map(|(o, _)| name(o)));
            keys.extend(key_rows.iter().map(|(i, _)| *i));
        }
        let want: Vec<&str> = game_rows(&pc, false, false)
            .iter()
            .chain(&option_scroll::shown_in(&VIDEO_OPTS, &pc, false))
            .chain(&MOUSE_OPTS)
            .chain(&game_rows(&pc, true, false))
            .map(name)
            .collect();
        assert_eq!(names, want);
        let mut every: Vec<&str> = option_scroll::shown_in(&GAME_OPTS, &pc, false)
            .iter()
            .chain(&option_scroll::shown_in(&VIDEO_OPTS, &pc, false))
            .chain(&MOUSE_OPTS)
            .map(name)
            .collect();
        let mut got = names.clone();
        every.sort_unstable();
        got.sort_unstable();
        assert_eq!(got, every, "each row on exactly one tab");
        assert_eq!(keys, (0..ACTIONS.len()).collect::<Vec<_>>());
    }

    /// The Advanced DHC OS UI's row is on the DHC OS tab while the
    /// terminal is on, and nowhere while it is off.
    #[test]
    fn the_advanced_row_shows_only_with_dhc_os() {
        let g = Geom::for_width(800.0);
        let has = |pc: &PcSettings, tab: usize| {
            term_layout_in(g, tab, pc, false)
                .0
                .iter()
                .any(|(o, _)| name(o) == ADVANCED_DHC_UI)
        };
        let on = dhc_on();
        assert!(has(&on, 3) && !has(&on, 0));
        let off = PcSettings::default();
        assert!((0..TABS.len()).all(|t| !has(&off, t)));
        assert!(!option_scroll::shown_in(&GAME_OPTS, &off, false)
            .iter()
            .any(|o| name(o) == ADVANCED_DHC_UI));
        // Play Vanilla shows no DHC OS rows at all.
        assert!(term_layout_in(g, 3, &on, true).0.is_empty());
    }
}

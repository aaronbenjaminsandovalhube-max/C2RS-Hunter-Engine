//! The hunter list, the waiver and deleting a hunter in the terminal's look
//! ("hunter authentication"). The saves are handled as the original screens
//! handle them (`register.rs`); only the drawing and the keys differ. A pad
//! player moves over the records and a NEW HUNTER entry, types a name on the
//! on-screen keyboard (`keyboard.rs`) and deletes with X, after asking.

use c2_core::dhc::terminal::{Action, Screen as TScreen};

use super::draw::{AMBER, FAINT, HI, INV, LINE, LO, MD, PANEL, PX, RED, SMALL};
use super::keyboard::{Field, Keyboard};
use super::prompt;
use super::*;

/// The waiver, ours (the original's is a picture).
const WAIVER: [&str; 10] = [
    "DINOHUNT CORP // HUNTING LICENCE AND LIABILITY WAIVER",
    "",
    "The bearer is licensed to hunt on DinoHunt Corp islands",
    "under the terms of the permits issued for each hunt.",
    "",
    "The animals on these islands are wild and dangerous.",
    "DinoHunt Corp accepts no liability for injury or death",
    "of the bearer, howsoever caused, on or off the islands.",
    "",
    "Accept these terms to open a hunter record.",
];

/// The pad's focus on the hunter list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Record(usize),
    /// The NEW HUNTER entry under the records.
    New,
    /// A name typed that no record is picked for.
    Name,
}

impl Menu {
    /// The hunter list's entry `i` (the records, then the pad's NEW HUNTER;
    /// none: scrolled out of view).
    fn record_rect(&self, i: usize) -> Option<Rect> {
        let g = self.geom();
        let row = i.checked_sub(self.ui.records_first)?;
        (row < g.record_rows()).then(|| g.record_row(row))
    }

    /// Keeps entry `i` of the hunter list in view.
    fn show_record(&mut self, i: usize) {
        let rows = self.geom().record_rows();
        self.ui.records_first = self.ui.records_first.clamp((i + 1).saturating_sub(rows), i);
    }

    /// A vertical drag scrolls the hunter list.
    fn drag_records(&mut self) {
        let g = self.geom();
        let rows = self.ui.gesture.rows(g.records(), g.row_of_records());
        let entries = self.players.len() + usize::from(self.pad_used && self.can_register());
        let max = entries.saturating_sub(g.record_rows());
        self.ui.records_first = self.ui.records_first.saturating_add_signed(rows).min(max);
    }

    /// The quit prompt (the terminal's LOG OFF).
    pub(in crate::menu) fn update_term_quit(&mut self, input: &Input) {
        match self.screen_prompt_answer(input) {
            Some(true) => self.quit = true,
            Some(false) => self.go_home(),
            None => {}
        }
    }

    pub(in crate::menu) fn draw_term_quit(&self, out: &mut Vec<Sprite>) {
        self.term_frame(out);
        let lines = [
            "LOG OFF",
            "",
            "Close the DinoHunt Corp terminal and leave the game?",
            "Your account and trophies are saved.",
        ];
        let focus = self.screen_prompt_focus();
        self.draw_term_prompt(out, &lines, "[Y] LOG OFF", "[N] STAY", false, focus);
        self.term_status(out, prompt::hints(self.pad_used), "");
    }

    /// The picked hunter's name in the field (or nothing picked).
    fn pick_hunter(&mut self, i: Option<usize>) {
        self.ui.login_new = false;
        self.picked = i.filter(|&i| i < self.players.len());
        if let Some(i) = self.picked {
            self.name = self.players[i].player_name();
        }
    }

    pub(in crate::menu) fn update_term_login(&mut self, dt: f32, input: &Input) {
        // The boot log, before the first screen of the run.
        if let Some(v) = self
            .term
            .as_mut()
            .filter(|v| v.term.screen == TScreen::Boot)
        {
            v.term.step(dt);
            if input.last_pressed.is_some() || input.clicked || !input.taps.is_empty() {
                v.term.act(Action::Skip);
            }
            return;
        }
        match self.screen {
            Screen::Waiver => match self.screen_prompt_answer(input) {
                Some(true) => self.accept_waiver(),
                Some(false) => self.screen = Screen::Register,
                None => {}
            },
            Screen::Delete => match self.screen_prompt_answer(input) {
                Some(true) => self.delete_picked(),
                Some(false) => self.screen = Screen::Register,
                None => {}
            },
            _ => self.update_term_records(input),
        }
    }

    /// Whether a hunter record is free.
    fn can_register(&self) -> bool {
        (self.players.len() as i32) < save::MAX_PLAYERS
    }

    /// Where a pad's A acts on the hunter list.
    fn login_focus(&self) -> Focus {
        match self.picked {
            _ if self.ui.login_new && self.can_register() => Focus::New,
            Some(i) => Focus::Record(i),
            None if !self.name.trim().is_empty() => Focus::Name,
            None if self.players.is_empty() => Focus::New,
            None => Focus::Record(0),
        }
    }

    /// The pad's focus a record down (`down` false: up).
    fn step_login(&mut self, down: bool) {
        let n = self.players.len();
        let entries = n + usize::from(self.can_register());
        let Some(last) = entries.checked_sub(1) else {
            return;
        };
        let at = match self.login_focus() {
            Focus::Record(i) => Some(i),
            Focus::New => Some(n),
            Focus::Name => None,
        };
        let to = match (at, down) {
            (Some(i), true) => (i + 1).min(last),
            (Some(i), false) => i.saturating_sub(1),
            (None, true) => 0,
            (None, false) => last,
        };
        if to < n {
            self.pick_hunter(Some(to));
        } else {
            self.picked = None;
            self.name.clear();
            self.ui.login_new = true;
        }
        self.show_record(to);
    }

    /// Opens the on-screen keyboard for a new hunter's name.
    fn open_name_keyboard(&mut self) {
        let before = std::mem::take(&mut self.name);
        self.picked = None;
        self.ui.login_new = true;
        self.ui.keyboard = Some(Keyboard::new(Field::Name, before));
    }

    /// The hunter list: the pad's frames, or the keyboard's and pointer's.
    fn update_term_records(&mut self, input: &Input) {
        if self.ui.keyboard.is_some() {
            self.update_name_keyboard(input);
            return;
        }
        let back = input.pressed(KeyCode::Escape) || self.tapped(self.back_rect());
        if back && self.player.is_some() {
            self.go_home();
            return;
        }
        if input.from_pad {
            self.update_pad_records(input);
            return;
        }
        self.drag_records();
        self.type_name(input);
        if !input.typed.is_empty() {
            self.ui.login_new = false;
        }
        let n = self.players.len();
        let down = input.pressed(KeyCode::ArrowDown) || input.scroll < 0.0;
        let up = input.pressed(KeyCode::ArrowUp) || input.scroll > 0.0;
        let to = if down {
            Some(self.picked.map_or(0, |i| (i + 1).min(n.saturating_sub(1))))
        } else if up {
            Some(self.picked.map_or(0, |i| i.saturating_sub(1)))
        } else {
            None
        };
        if let Some(i) = to.filter(|_| n > 0) {
            self.pick_hunter(Some(i));
            self.show_record(i);
        }
        let on = |i: usize| self.record_rect(i).is_some_and(|r| self.tapped(r));
        if let Some(i) = (0..n).find(|&i| on(i)) {
            if self.picked == Some(i) {
                // A second click on the same hunter logs in.
                self.submit_name();
                return;
            }
            self.pick_hunter(Some(i));
        }
        // A finger on the name field: the on-screen keyboard (Android has
        // the system's).
        let finger = self.ui.gesture.tap.is_some_and(|t| t.touch);
        if !cfg!(target_os = "android") && finger && self.tapped(self.geom().id_field()) {
            self.open_name_keyboard();
            return;
        }
        if input.pressed(KeyCode::Enter)
            || input.pressed(KeyCode::NumpadEnter)
            || self.tapped(self.geom().login())
        {
            self.submit_name();
        } else if self.picked.is_some()
            && (input.pressed(KeyCode::Delete) || self.tapped(self.geom().delete()))
        {
            self.screen = Screen::Delete;
        }
    }

    /// The pad: up and down move, A logs in or opens the keyboard, X
    /// deletes (asked first), Y types a new name.
    fn update_pad_records(&mut self, input: &Input) {
        if input.pressed(KeyCode::ArrowDown) {
            self.step_login(true);
        } else if input.pressed(KeyCode::ArrowUp) {
            self.step_login(false);
        }
        // The triggers move a page.
        let down = input.pressed(KeyCode::PageDown);
        if down || input.pressed(KeyCode::PageUp) {
            for _ in 1..self.geom().record_rows() {
                self.step_login(down);
            }
        }
        let focus = self.login_focus();
        if input.pressed(KeyCode::Enter) {
            match focus {
                Focus::Record(i) => {
                    self.pick_hunter(Some(i));
                    self.submit_name();
                }
                Focus::New => self.open_name_keyboard(),
                Focus::Name => self.submit_name(),
            }
        } else if input.pressed(KeyCode::KeyT) {
            if let Focus::Record(i) = focus {
                self.pick_hunter(Some(i));
                if self.picked.is_some() {
                    self.screen = Screen::Delete;
                }
            }
        } else if input.pressed(KeyCode::KeyO) && self.can_register() {
            self.open_name_keyboard();
        }
    }

    /// The on-screen keyboard types the name; OK logs it in or registers
    /// it. Typing on a real keyboard closes it.
    fn update_name_keyboard(&mut self, input: &Input) {
        let Some(mut kb) = self.ui.keyboard.take() else {
            return;
        };
        if !input.typed.is_empty() && !input.from_pad {
            self.type_name(input);
            self.ui.login_new = false;
            return;
        }
        let tap = self.ui.gesture.tap;
        match kb.press_all(input, tap, &mut self.name) {
            Some(true) if !self.name.trim().is_empty() => {
                self.ui.login_new = false;
                self.submit_name();
            }
            Some(false) => self.name = kb.before,
            _ => self.ui.keyboard = Some(kb),
        }
    }

    pub(in crate::menu) fn draw_term_login(&self, out: &mut Vec<Sprite>) {
        self.term_frame(out);
        if let Some(v) = self
            .term
            .as_ref()
            .filter(|v| v.term.screen == TScreen::Boot)
        {
            self.draw_term_boot(out, &v.term);
            self.term_status(out, "ANY KEY: SKIP", "");
            return;
        }
        let focus = self.screen_prompt_focus();
        let (hints, right) = match self.screen {
            Screen::Waiver => {
                self.draw_term_prompt(out, &WAIVER, "[Y] ACCEPT", "[N] DECLINE", false, focus);
                (prompt::hints(self.pad_used), String::new())
            }
            Screen::Delete => {
                let name = self
                    .picked
                    .and_then(|i| self.players.get(i))
                    .map(|p| p.player_name().to_uppercase())
                    .unwrap_or_default();
                let lines = [
                    "DELETE HUNTER RECORD".to_string(),
                    String::new(),
                    format!("HUNTER: {name}"),
                    String::new(),
                    "The record, its account and its trophies are erased.".into(),
                    "This cannot be undone.".into(),
                ];
                self.draw_term_prompt(out, &lines, "[Y] DELETE", "[N] CANCEL", true, focus);
                (prompt::hints(self.pad_used), String::new())
            }
            _ => {
                self.draw_term_records(out);
                if let Some(kb) = &self.ui.keyboard {
                    self.draw_keyboard(out, kb, &self.name);
                    return;
                }
                let back = match (self.player.is_some(), self.pad_used) {
                    (false, _) => "",
                    (true, false) => "[ESC] BACK",
                    (true, true) => "[B] BACK",
                };
                let hints = if self.pad_used {
                    "[A] LOG IN   D-PAD SELECT   [X] DELETE   [Y] NEW HUNTER"
                } else {
                    "TYPE A NAME   UP/DOWN SELECT   ENTER LOG IN   DEL DELETE"
                };
                (hints, back.to_string())
            }
        };
        self.term_status(out, hints, &right);
    }

    /// Multi ammo's Half / Full tranq question in the terminal's style:
    /// a phosphor panel over a dimmed screen, the last answer lit.
    pub(in crate::menu) fn draw_term_tranq_ask(
        &self,
        out: &mut Vec<Sprite>,
        panel: Rect,
        buttons: [Rect; 2],
    ) {
        // Over the whole window: the terminal's screens reach past the 4:3
        // canvas on a wide one.
        self.fill(out, self.cover(), [0.0, 0.0, 0.0, 0.6]);
        self.term_box(out, panel, INV(), HI());
        let title = "TRANQUILIZER AMMO";
        let x = panel.0 + (panel.2 - self.text_width(PX, title)) / 2.0;
        self.text(out, x, panel.1 + 16.0, PX, HI(), title);
        // The notes, wrapped to the panel.
        let notes = [
            "HALF: LETHAL ROUNDS AND DARTS, SWAPPED IN THE HUNT".to_string(),
            "FULL: DARTS ONLY, AS THE ORIGINAL".to_string(),
        ];
        let (px, pitch) = (self.text_size(SMALL), self.sized(18.0, 24.0));
        let mut y = panel.1 + self.sized(46.0, 50.0);
        for note in notes {
            for l in wrap(&self.hud, px, panel.2 - 48.0, std::slice::from_ref(&note)) {
                let x = panel.0 + (panel.2 - self.text_width(SMALL, &l)) / 2.0;
                self.text(out, x, y, SMALL, MD(), &l);
                y += pitch;
            }
        }
        for (i, (b, label)) in buttons.iter().zip(["HALF TRANQ", "FULL TRANQ"]).enumerate() {
            self.term_choice(out, *b, label, i == self.ui.tranq_focus, false);
        }
        let keys = match (self.pad_used, self.ui.compact) {
            (true, false) => "LEFT/RIGHT CHOOSE   [A] ANSWER   [B] NO TRANQUILIZER",
            (true, true) => "[A] ANSWER   [B] NO TRANQUILIZER",
            (false, false) => "LEFT/RIGHT, ENTER OR H / F ANSWER   ESC NO TRANQUILIZER",
            (false, true) => "TAP OUTSIDE: NO TRANQUILIZER",
        };
        let w = self.text_width(SMALL, keys).min(panel.2 - 20.0);
        let x = panel.0 + (panel.2 - w) / 2.0;
        let y = panel.1 + panel.3 - self.sized(22.0, 36.0);
        self.term_text(out, x, y, SMALL, LO(), keys, panel.2 - 20.0);
    }

    pub(super) fn term_button(
        &self,
        out: &mut Vec<Sprite>,
        r: Rect,
        label: &str,
        on: bool,
        danger: bool,
    ) {
        let hover = on && inside(self.cursor, r);
        let (fill, line, tc) = match (on, hover, danger) {
            (false, _, _) => (PANEL(), LINE(), FAINT()),
            (true, true, true) => (RED(), RED(), INV()),
            (true, true, false) => (HI(), HI(), INV()),
            (true, false, true) => (PANEL(), RED(), RED()),
            (true, false, false) => (MD(), HI(), INV()),
        };
        self.term_box(out, r, fill, line);
        let x = r.0 + (r.2 - self.text_width(PX, label)) / 2.0;
        self.text(out, x, r.1 + (r.3 - PX) / 2.0, PX, tc, label);
    }

    fn draw_term_records(&self, out: &mut Vec<Sprite>) {
        let g = self.geom();
        let (records, id_panel, field) = (g.records(), g.id_panel(), g.id_field());
        // Compact, the records start where the title is.
        if !g.compact {
            self.text(out, g.l, 50.0, PX, HI(), "HUNTER AUTHENTICATION");
        }
        self.term_box(out, records, PANEL(), LINE());
        self.text(
            out,
            records.0 + 10.0,
            records.1 + 10.0,
            SMALL,
            LO(),
            "HUNTER RECORDS",
        );
        let focus = self.pad_used.then(|| self.login_focus());
        for (i, p) in self.players.iter().enumerate() {
            let Some(r) = self.record_rect(i) else {
                continue;
            };
            let picked = match focus {
                Some(f) => f == Focus::Record(i),
                None => self.picked == Some(i),
            };
            let hover = inside(self.cursor, r);
            let c = if picked {
                self.fill(out, r, MD());
                INV()
            } else if hover {
                HI()
            } else {
                MD()
            };
            let score = format!("{} PTS", p.score);
            let w = self.text_width(SMALL, &score);
            let mark = if picked { ">" } else { " " };
            let name = format!("{:>2}  {}", i + 1, p.player_name().to_uppercase());
            let y = self.row_text_y(r, PX, 6.0);
            self.text(out, r.0 + 4.0, y, PX, c, mark);
            self.term_text(out, r.0 + 18.0, y, PX, c, &name, r.2 - w - 40.0);
            let y = self.row_text_y(r, SMALL, 7.0);
            self.text(out, r.0 + r.2 - w - 8.0, y, SMALL, c, &score);
        }
        let new = focus
            .filter(|_| self.can_register())
            .and_then(|_| self.record_rect(self.players.len()));
        if let Some(r) = new {
            let on = focus == Some(Focus::New);
            if on {
                self.fill(out, r, MD());
            }
            let c = if on { INV() } else { MD() };
            let t = if on {
                "> + NEW HUNTER"
            } else {
                "  + NEW HUNTER"
            };
            let y = self.row_text_y(r, PX, 6.0);
            self.text(out, r.0 + 4.0, y, PX, c, t);
        }
        if self.players.is_empty() && focus.is_none() {
            let t = "NO RECORDS ON FILE";
            self.text(out, records.0 + 10.0, records.1 + 40.0, SMALL, FAINT(), t);
        }
        // The ID field and what it will do.
        self.term_box(out, id_panel, PANEL(), LINE());
        self.text(
            out,
            id_panel.0 + 12.0,
            id_panel.1 + 14.0,
            SMALL,
            LO(),
            "HUNTER ID",
        );
        self.term_box(out, field, [0.0, 0.0, 0.0, 0.5], HI());
        let caret = if (self.frame_time() * 2.0) as i32 % 2 == 0 {
            "_"
        } else {
            ""
        };
        let shown = format!("{}{caret}", self.name.to_uppercase());
        let y = self.row_text_y(field, PX, 8.0);
        self.term_text(out, field.0 + 8.0, y, PX, HI(), &shown, field.2 - 16.0);
        let name = self.name.trim();
        let known = self.players.iter().position(|p| p.player_name() == name);
        let mut y = field.1 + field.3 + 20.0;
        let pitch = self.sized(22.0, 28.0);
        let mut line = |t: &str, c: [f32; 4]| {
            self.term_text(out, id_panel.0 + 12.0, y, PX, c, t, id_panel.2 - 24.0);
            y += pitch;
        };
        match known.and_then(|i| self.players.get(i)) {
            Some(p) => {
                let rank = ["BEGINNER", "ADVANCED", "EXPERT"]
                    .get(p.rank.clamp(0, 2) as usize)
                    .copied()
                    .unwrap_or("");
                line("RECORD FOUND", HI());
                line(&format!("ACCOUNT  {} PTS", p.score), MD());
                line(&format!("RANK     {rank}"), MD());
                if self.player == known {
                    line("LOGGED IN NOW", LO());
                }
            }
            None if name.is_empty() && self.pad_used => {
                line("Pick NEW HUNTER to type a", LO());
                line("hunter ID.", LO());
            }
            None if name.is_empty() => {
                line("Type a new hunter ID, or pick", LO());
                line("a record on the left.", LO());
            }
            None if self.players.len() as i32 >= save::MAX_PLAYERS => {
                line("ALL HUNTER RECORDS IN USE", AMBER());
                line("Delete one to register.", LO());
            }
            None => {
                line("NEW HUNTER", AMBER());
                line(&format!("Opening account: {} PTS", self.start_score), MD());
                line("A liability waiver follows.", LO());
            }
        }
        let (enter, del) = if self.pad_used {
            ("A", "X")
        } else {
            ("ENTER", "DEL")
        };
        let label = if known.is_some() || name.is_empty() {
            format!("[{enter}] LOG IN")
        } else {
            format!("[{enter}] REGISTER")
        };
        self.term_button(out, g.login(), &label, !name.is_empty(), false);
        let del = format!("[{del}] DELETE");
        self.term_button(out, g.delete(), &del, self.picked.is_some(), true);
    }

    /// A centred notice with two answers (waiver, delete).
    pub(super) fn draw_term_prompt<S: AsRef<str>>(
        &self,
        out: &mut Vec<Sprite>,
        lines: &[S],
        yes: &str,
        no: &str,
        danger: bool,
        focus_yes: bool,
    ) {
        let g = self.geom();
        let r = g.prompt_panel();
        self.term_box(out, r, PANEL(), LINE());
        // The title on its own line, the rest wrapped to the box.
        let w = r.2 - 40.0;
        let mut y = r.1 + self.sized(24.0, 18.0);
        if let Some(t) = lines.first() {
            // Compact, a long title takes a second line.
            let title = [t.as_ref().to_string()];
            let rows = if g.compact {
                wrap(&self.hud, self.text_size(PX), w, &title)
            } else {
                title.to_vec()
            };
            for l in &rows {
                self.term_text(out, r.0 + 20.0, y, PX, HI(), l, w);
                y += self.sized(30.0, 24.0);
            }
            y += self.sized(0.0, 4.0);
        }
        let rest: Vec<String> = lines
            .iter()
            .skip(1)
            .map(|l| l.as_ref().to_string())
            .collect();
        for l in wrap(&self.hud, self.text_size(PX), w, &rest) {
            self.text(out, r.0 + 20.0, y, PX, MD(), &l);
            y += 22.0;
        }
        self.term_choice(out, g.yes(), yes, focus_yes, danger);
        self.term_choice(out, g.no(), no, !focus_yes, false);
    }
}

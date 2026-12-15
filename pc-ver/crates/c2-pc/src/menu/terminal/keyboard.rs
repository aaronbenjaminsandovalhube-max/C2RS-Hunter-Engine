//! The on-screen keyboard: for typing a hunter's name (or the Field
//! Guide's search) with a controller. The D-pad moves over the keys, A
//! presses one, X erases, Y types a space, the shoulders change case,
//! Start accepts and B cancels; a click or a tap presses a key too.

use super::draw::{PX, SMALL};
use super::gesture::Tap;
use super::palette::*;
use super::*;

/// The longest text the keys type (a hunter's name and the search).
const MAX_TEXT: usize = 24;
/// Keys across, and rows of characters.
const COLS: usize = 10;
const CHARS: [&str; 4] = ["ABCDEFGHIJ", "KLMNOPQRST", "UVWXYZ-'._", "0123456789"];
/// The row of commands under the characters, each two keys wide.
const COMMANDS: [Key; 5] = [Key::Shift, Key::Space, Key::Erase, Key::Ok, Key::Cancel];
const ROWS: usize = CHARS.len() + 1;

/// The panel, and where its keys start.
const PANEL: Rect = (60.0, 100.0, 680.0, 420.0);
const KEYS_Y: f32 = 190.0;
const KEY_W: f32 = 66.0;
const KEY_H: f32 = 60.0;

/// A key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::menu) enum Key {
    Char(char),
    Shift,
    Space,
    Erase,
    Ok,
    Cancel,
}

/// What the keys edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::menu) enum Field {
    /// The hunter's name.
    Name,
    /// The Field Guide index's search.
    Search,
}

#[derive(Debug, Clone)]
pub(in crate::menu) struct Keyboard {
    pub field: Field,
    /// The focused key: its row, and its place along the row.
    row: usize,
    col: usize,
    /// Letters come out capital: forced on or off, or by the text (a
    /// word's first letter is capital).
    shift: Option<bool>,
    /// The text when it opened, which Cancel brings back.
    pub before: String,
}

impl Keyboard {
    pub(in crate::menu) fn new(field: Field, before: String) -> Self {
        Self {
            field,
            row: 0,
            col: 0,
            shift: None,
            before,
        }
    }

    /// Keys along row `row`.
    fn len(row: usize) -> usize {
        if row < CHARS.len() {
            COLS
        } else {
            COMMANDS.len()
        }
    }

    /// The key at `row`, `col`; a letter's case from `capital`.
    fn key(row: usize, col: usize, capital: bool) -> Key {
        match CHARS.get(row).and_then(|r| r.chars().nth(col)) {
            Some(c) if capital => Key::Char(c),
            Some(c) => Key::Char(c.to_ascii_lowercase()),
            None => COMMANDS[col.min(COMMANDS.len() - 1)],
        }
    }

    /// Whether a letter typed after `text` is capital.
    pub(in crate::menu) fn capital(&self, text: &str) -> bool {
        self.shift
            .unwrap_or_else(|| text.is_empty() || text.ends_with(' '))
    }

    /// The focused key.
    pub(in crate::menu) fn focused(&self, text: &str) -> Key {
        Self::key(self.row, self.col, self.capital(text))
    }

    /// Moves the focus `dx` keys and `dy` rows, wrapping. Between the
    /// characters and the commands it stays under the same keys.
    pub(in crate::menu) fn step(&mut self, dx: isize, dy: isize) {
        let row = (self.row as isize + dy).rem_euclid(ROWS as isize) as usize;
        if Self::len(row) != Self::len(self.row) {
            self.col = if Self::len(row) == COLS {
                self.col * 2
            } else {
                self.col / 2
            };
        }
        self.row = row;
        self.col = (self.col as isize + dx).rem_euclid(Self::len(row) as isize) as usize;
    }

    /// Where the key at `row`, `col` is.
    fn rect(row: usize, col: usize) -> Rect {
        let wide = COLS as f32 / Self::len(row) as f32;
        let x0 = PANEL.0 + (PANEL.2 - COLS as f32 * KEY_W) / 2.0;
        (
            x0 + col as f32 * wide * KEY_W + 2.0,
            KEYS_Y + row as f32 * KEY_H + 2.0,
            wide * KEY_W - 4.0,
            KEY_H - 4.0,
        )
    }

    /// Every key's rectangle, with its place.
    pub(in crate::menu) fn rects() -> impl Iterator<Item = ((usize, usize), Rect)> {
        (0..ROWS)
            .flat_map(|row| (0..Self::len(row)).map(move |col| ((row, col), Self::rect(row, col))))
    }

    /// Focuses the key at `at`.
    pub(in crate::menu) fn focus(&mut self, at: (usize, usize)) {
        (self.row, self.col) = at;
    }

    /// The case key: capitals on, then off.
    pub(in crate::menu) fn toggle_shift(&mut self, text: &str) {
        self.shift = Some(!self.capital(text));
    }

    /// A character went in: a forced capital was for one letter.
    pub(in crate::menu) fn typed(&mut self) {
        if self.shift == Some(true) {
            self.shift = None;
        }
    }

    /// Presses this frame's keys on `text`; `Some(true)` for OK,
    /// `Some(false)` for Cancel.
    pub(in crate::menu) fn press_all(
        &mut self,
        input: &Input,
        tap: Option<Tap>,
        text: &mut String,
    ) -> Option<bool> {
        for key in self.input(input, tap, text) {
            match key {
                Key::Char(c) if text.len() < MAX_TEXT => {
                    text.push(c);
                    self.typed();
                }
                Key::Space if !text.is_empty() && text.len() < MAX_TEXT => text.push(' '),
                Key::Erase => {
                    text.pop();
                }
                Key::Shift => self.toggle_shift(text),
                Key::Ok => return Some(true),
                Key::Cancel => return Some(false),
                Key::Char(_) | Key::Space => {}
            }
        }
        None
    }

    /// The keys this frame, as presses.
    fn input(&mut self, input: &Input, tap: Option<Tap>, text: &str) -> Vec<Key> {
        let pressed = |k| input.pressed(k);
        for (k, dx, dy) in [
            (KeyCode::ArrowLeft, -1, 0),
            (KeyCode::ArrowRight, 1, 0),
            (KeyCode::ArrowUp, 0, -1),
            (KeyCode::ArrowDown, 0, 1),
        ] {
            if pressed(k) {
                self.step(dx, dy);
            }
        }
        let mut out = Vec::new();
        let tapped = tap.and_then(|t| {
            Self::rects().find(|(_, r)| inside(Some(t.start), *r) && inside(Some(t.end), *r))
        });
        if let Some((at, _)) = tapped {
            self.focus(at);
            out.push(self.focused(text));
        }
        for (k, key) in [
            (KeyCode::Enter, None),
            (KeyCode::NumpadEnter, None),
            (KeyCode::Escape, Some(Key::Cancel)),
            (KeyCode::Backspace, Some(Key::Erase)),
            (KeyCode::KeyT, Some(Key::Erase)),
            (KeyCode::KeyO, Some(Key::Space)),
            (KeyCode::F5, Some(Key::Ok)),
            (KeyCode::Tab, Some(Key::Shift)),
        ] {
            // The letters stand for the pad's X and Y only; typed on a
            // keyboard they are text.
            let letter = matches!(k, KeyCode::KeyT | KeyCode::KeyO);
            // The pad's left shoulder is Shift+Tab: one change of case.
            if pressed(k) && (input.from_pad || !letter) {
                out.push(key.unwrap_or_else(|| self.focused(text)));
            }
        }
        out
    }
}

impl Menu {
    /// The keyboard over the screen, with `text` as typed so far.
    pub(in crate::menu) fn draw_keyboard(&self, out: &mut Vec<Sprite>, kb: &Keyboard, text: &str) {
        self.fill(out, self.cover(), [0.0, 0.0, 0.0, 0.75]);
        self.term_box(out, PANEL, INV(), HI());
        let title = match kb.field {
            Field::Name => "HUNTER ID",
            Field::Search => "SEARCH",
        };
        self.text(out, PANEL.0 + 20.0, PANEL.1 + 14.0, SMALL, LO(), title);
        let field = (PANEL.0 + 20.0, PANEL.1 + 34.0, PANEL.2 - 40.0, 36.0);
        self.term_box(out, field, [0.0, 0.0, 0.0, 0.5], HI());
        // The text as typed: names keep their case.
        let shown = format!("{text}_");
        self.term_text(
            out,
            field.0 + 10.0,
            field.1 + 11.0,
            PX,
            HI(),
            &shown,
            field.2 - 20.0,
        );
        for (at, r) in Keyboard::rects() {
            let key = Keyboard::key(at.0, at.1, kb.capital(text));
            let label = match key {
                Key::Char(c) => c.to_string(),
                Key::Shift => "SHIFT".into(),
                Key::Space => "SPACE".into(),
                Key::Erase => "ERASE".into(),
                Key::Ok => "OK".into(),
                Key::Cancel => "CANCEL".into(),
            };
            self.term_choice(out, r, &label, at == (kb.row, kb.col), false);
        }
        let hints = match (self.pad_used, self.ui.compact) {
            (true, false) => "[A] TYPE  [X] ERASE  [Y] SPACE  [L]/[R] CASE  [START] OK  [B] CANCEL",
            (true, true) => "[X] ERASE  [Y] SPACE  [L]/[R] CASE  [START] OK  [B] CANCEL",
            (false, _) => "CLICK A KEY   ENTER PRESSES THE LIT KEY   ESC CANCEL",
        };
        self.term_status(out, hints, "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_focus_wraps_and_stays_under_the_same_keys() {
        let mut k = Keyboard::new(Field::Name, String::new());
        assert_eq!(k.focused(""), Key::Char('A'));
        k.step(-1, 0);
        assert_eq!(k.focused("x"), Key::Char('j'));
        // Up from the top row is the commands, under the same keys.
        k.step(0, -1);
        assert_eq!(k.focused("x"), Key::Cancel);
        k.step(0, 1);
        assert_eq!(k.focused("x"), Key::Char('i'));
        k.step(0, 3);
        assert_eq!(k.focused("x"), Key::Char('8'));
    }

    #[test]
    fn a_words_first_letter_is_capital_until_the_case_key() {
        let mut k = Keyboard::new(Field::Name, String::new());
        assert!(k.capital("") && k.capital("Dan ") && !k.capital("Dan"));
        k.toggle_shift("Dan");
        assert!(k.capital("Dan"));
        k.typed();
        assert!(!k.capital("DanA"));
        // Capitals off stays off.
        k.toggle_shift("");
        k.typed();
        assert!(!k.capital(""));
    }

    #[test]
    fn the_keys_fit_the_panel_without_overlapping() {
        let rects: Vec<Rect> = Keyboard::rects().map(|(_, r)| r).collect();
        assert_eq!(rects.len(), 45);
        for (i, a) in rects.iter().enumerate() {
            assert!(a.0 >= PANEL.0 && a.0 + a.2 <= PANEL.0 + PANEL.2);
            assert!(a.1 >= PANEL.1 && a.1 + a.3 <= PANEL.1 + PANEL.3);
            assert!(a.2 >= 56.0 && a.3 >= 56.0);
            for b in &rects[i + 1..] {
                let apart =
                    a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1;
                assert!(apart, "{a:?} {b:?}");
            }
        }
    }
}

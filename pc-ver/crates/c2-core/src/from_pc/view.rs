//! What a screen shows, for each app to draw its own way: a title, some text
//! and a list of buttons, with a keypad for typing numbers. Every screen works
//! with a D-pad and two buttons, and by touch.

use alloc::{string::String, vec::Vec};
use core::ops::Range;

/// The keypad's width.
pub const KEY_COLUMNS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Up,
    Down,
    Left,
    Right,
    /// The focused button.
    Select,
    Back,
    /// A button was touched: its place in [`View::items`].
    Pick(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    /// A greyed button can be focused but does nothing.
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    pub title: String,
    /// Text under the title; an app wraps long lines.
    pub lines: Vec<String>,
    /// The number being typed.
    pub entry: Option<String>,
    /// The buttons. The first [`keys`](Self::keys) are a keypad,
    /// [`KEY_COLUMNS`] wide; the rest are a list below it.
    pub items: Vec<Item>,
    pub keys: usize,
    pub focus: usize,
    /// Done and total, for a progress bar.
    pub progress: Option<(u64, u64)>,
}

/// What the player's input asked of a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Act {
    Chose(usize),
    Back,
}

impl View {
    pub(crate) fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    pub(crate) fn line(mut self, text: impl Into<String>) -> Self {
        self.lines.push(text.into());
        self
    }

    pub(crate) fn button(self, label: impl Into<String>) -> Self {
        self.item(label, true)
    }

    pub(crate) fn item(mut self, label: impl Into<String>, enabled: bool) -> Self {
        self.items.push(Item {
            label: label.into(),
            enabled,
        });
        self
    }

    /// Adds keypad keys; call before any [`button`](Self::button).
    pub(crate) fn keypad(mut self, keys: &[&str]) -> Self {
        for k in keys {
            self = self.button(*k);
        }
        self.keys = self.items.len();
        self
    }

    /// Moves the focus, or says what was chosen.
    pub(crate) fn steer(&mut self, input: Input) -> Option<Act> {
        let n = self.items.len();
        let keys = self.keys.min(n);
        let at = self.focus.min(n.saturating_sub(1));
        match input {
            Input::Back => return Some(Act::Back),
            Input::Select => return self.chosen(at),
            Input::Pick(i) if i < n => {
                self.focus = i;
                return self.chosen(i);
            }
            Input::Pick(_) => {}
            _ if n == 0 => {}
            Input::Left if at < keys => self.focus = at.saturating_sub(1),
            Input::Right if at < keys => self.focus = (at + 1).min(keys - 1),
            Input::Left | Input::Right => {}
            Input::Up => {
                self.focus = if at < keys {
                    at.checked_sub(KEY_COLUMNS).unwrap_or(at)
                } else if at == keys && keys > 0 {
                    // Back up into the keypad's last row.
                    (keys - 1) / KEY_COLUMNS * KEY_COLUMNS
                } else {
                    at.checked_sub(1).unwrap_or(n - 1)
                };
            }
            Input::Down => {
                self.focus = if at < keys {
                    if at / KEY_COLUMNS < (keys - 1) / KEY_COLUMNS {
                        (at + KEY_COLUMNS).min(keys - 1)
                    } else {
                        keys.min(n - 1)
                    }
                } else if at + 1 < n {
                    at + 1
                } else {
                    0
                };
            }
        }
        None
    }

    fn chosen(&self, i: usize) -> Option<Act> {
        self.items
            .get(i)
            .is_some_and(|item| item.enabled)
            .then_some(Act::Chose(i))
    }

    /// The listed buttons (after the keypad) to show when only `rows` fit:
    /// a window that keeps the focused one in sight.
    pub fn visible(&self, rows: usize) -> Range<usize> {
        let (first, n) = (self.keys.min(self.items.len()), self.items.len());
        if n - first <= rows {
            return first..n;
        }
        let at = self.focus.saturating_sub(first);
        let start = first + at.saturating_sub(rows / 2).min(n - first - rows);
        start..start + rows
    }
}

/// `text` in lines of at most `width` characters, broken at spaces where it
/// can be.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0;
    for word in text.split_whitespace() {
        let n = word.chars().count();
        if used > 0 && used + 1 + n > width {
            lines.push(core::mem::take(&mut line));
            used = 0;
        }
        if used > 0 {
            line.push(' ');
            used += 1;
        }
        for c in word.chars() {
            if used == width {
                lines.push(core::mem::take(&mut line));
                used = 0;
            }
            line.push(c);
            used += 1;
        }
    }
    if used > 0 {
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_focus_walks_a_keypad_and_the_list_under_it() {
        let mut v = View::new("code")
            .keypad(&["1", "2", "3", "4", "5", "6", "7", "8", "9", "<", "0", "C"])
            .button("OK")
            .button("Back");
        for (input, focus) in [
            (Input::Right, 1),
            (Input::Down, 4),
            (Input::Down, 7),
            (Input::Down, 10),
            (Input::Down, 12),
            (Input::Down, 13),
            (Input::Down, 0),
            (Input::Up, 0),
            (Input::Left, 0),
        ] {
            assert_eq!(v.steer(input), None);
            assert_eq!(v.focus, focus, "{input:?}");
        }
        v.focus = 12;
        v.steer(Input::Up);
        assert_eq!(v.focus, 9);
        assert_eq!(v.steer(Input::Select), Some(Act::Chose(9)));
        assert_eq!(v.steer(Input::Pick(13)), Some(Act::Chose(13)));
        assert_eq!(v.steer(Input::Pick(99)), None);
    }

    #[test]
    fn a_greyed_button_does_nothing() {
        let mut v = View::new("x").item("no", false).button("yes");
        assert_eq!(v.steer(Input::Select), None);
        v.steer(Input::Down);
        assert_eq!(v.steer(Input::Select), Some(Act::Chose(1)));
        // Nothing to focus is not a crash.
        assert_eq!(View::new("e").steer(Input::Down), None);
        assert_eq!(View::new("e").steer(Input::Select), None);
    }

    #[test]
    fn text_wraps_at_spaces_or_cuts_a_long_word() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("abcdefghij k", 4), ["abcd", "efgh", "ij k"]);
        assert!(wrap("  ", 4).is_empty());
    }

    #[test]
    fn a_long_list_scrolls_with_the_focus() {
        let mut v = View::new("list");
        for i in 0..20 {
            v = v.button(alloc::format!("{i}"));
        }
        assert_eq!(v.visible(30), 0..20);
        assert_eq!(v.visible(5), 0..5);
        v.focus = 10;
        assert_eq!(v.visible(5), 8..13);
        v.focus = 19;
        assert_eq!(v.visible(5), 15..20);
    }
}

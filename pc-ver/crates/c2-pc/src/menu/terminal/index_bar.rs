//! The Field Guide index's search and filters without a pointer: Up from
//! the list's first row moves the focus to a row of them above the list,
//! where left and right move along it, Enter or the pad's A uses one, and
//! Down (or Escape, B) goes back. A pad player types the search on the
//! on-screen keyboard.

use c2_core::dhc::terminal::{Action, Screen as TScreen, Terminal};
use c2_core::dhc::Tab;

use super::keyboard::{Field, Keyboard};
use super::*;

/// The row's entries on the list shown, in order.
pub(super) fn entries(t: &Terminal) -> Vec<Action> {
    let mut v = Vec::new();
    if t.index_search {
        v.extend([Action::Search, Action::ClearFilters]);
    }
    if t.index_tab() == Tab::Targets {
        v.extend([Action::CycleKind, Action::CycleStatus, Action::CycleMap]);
    }
    v
}

impl Menu {
    /// Where entry `a` of the row is.
    pub(super) fn bar_rect(&self, a: Action) -> Rect {
        let g = self.geom();
        match a {
            Action::Search => g.index_search(),
            Action::ClearFilters => g.index_clear(),
            Action::CycleKind => g.index_chip(0),
            Action::CycleStatus => g.index_chip(1),
            _ => g.index_chip(2),
        }
    }

    /// The row's focused entry, while it has the focus.
    pub(super) fn bar_focus(&self) -> Option<Action> {
        let t = &self.term.as_ref()?.term;
        let list = entries(t);
        let last = list.len().checked_sub(1)?;
        self.ui.bar.map(|k| list[k.min(last)])
    }

    /// This frame's keys for the index's row of filters: the actions they
    /// give, or none when the keys are the list's.
    pub(super) fn index_bar_keys(&mut self, input: &Input) -> Option<Vec<Action>> {
        let moved = self.ui.moved && !input.touching();
        let t = &self.term.as_ref()?.term;
        if t.screen != TScreen::Specimens || t.index_searching() {
            self.ui.bar = None;
            return None;
        }
        let list = entries(t);
        let top = t.index_row() == 0;
        let key = |k| input.pressed(k);
        let Some(last) = list.len().checked_sub(1) else {
            self.ui.bar = None;
            return None;
        };
        let Some(at) = self.ui.bar else {
            if top && key(KeyCode::ArrowUp) {
                self.ui.bar = Some(0);
                return Some(Vec::new());
            }
            return None;
        };
        let mut at = at.min(last);
        // The pointer over a row takes the focus back to the list.
        let over_list = moved && inside(self.cursor, self.geom().index_list());
        if key(KeyCode::ArrowDown) || key(KeyCode::Escape) || over_list {
            self.ui.bar = None;
            return Some(Vec::new());
        }
        if key(KeyCode::ArrowLeft) {
            at = at.saturating_sub(1);
        }
        if key(KeyCode::ArrowRight) {
            at = (at + 1).min(last);
        }
        self.ui.bar = Some(at);
        // The shoulders and the number keys still change the list.
        if key(KeyCode::Tab) {
            let back = input.held(KeyCode::ShiftLeft) || input.held(KeyCode::ShiftRight);
            return Some(vec![if back { Action::Left } else { Action::Right }]);
        }
        let enter = [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space]
            .into_iter()
            .any(key);
        if enter {
            return Some(vec![list[at]]);
        }
        // Anything else (a tap, a typed shortcut) is handled as usual.
        let arrows = [KeyCode::ArrowUp, KeyCode::ArrowLeft, KeyCode::ArrowRight];
        arrows.into_iter().any(key).then(Vec::new)
    }

    /// The pad's search: the on-screen keyboard's presses as the index's
    /// typing. True while it has the input.
    pub(super) fn search_keyboard(&mut self, input: &Input) -> bool {
        let Some(t) = self.term.as_ref().map(|v| &v.term) else {
            return false;
        };
        let searching = t.screen == TScreen::Specimens && t.index_searching();
        let query = t.index_filter().query.clone();
        let open = self.ui.keyboard.take();
        // Typing on a real keyboard, or the search ending, closes it.
        if !searching || !input.typed.is_empty() && !input.from_pad {
            return false;
        }
        let Some(mut kb) = open else {
            if self.pad_used {
                self.ui.keyboard = Some(Keyboard::new(Field::Search, query));
            }
            return self.pad_used;
        };
        let mut text = query.clone();
        let end = kb.press_all(input, self.ui.gesture.tap, &mut text);
        if end == Some(false) {
            text.clone_from(&kb.before);
        }
        let Some(v) = &mut self.term else {
            return false;
        };
        if text != query {
            for _ in query.chars() {
                v.term.act(Action::Erase);
            }
            for c in text.chars() {
                v.term.act(Action::Type(c));
            }
        }
        match end {
            Some(_) => v.term.act(Action::Confirm),
            None => self.ui.keyboard = Some(kb),
        }
        true
    }
}

//! The terminal's two-answer prompts (the waiver, deleting a hunter,
//! logging off, removing trophies): one answer is always focused, the safe
//! one first. Left and right move the focus, as does the pointer; Enter or
//! the pad's A answers it; Y and N still answer directly, and Escape or B
//! is No.

use super::*;

/// The prompts' key line.
pub(super) fn hints(pad: bool) -> &'static str {
    if pad {
        "[A] ANSWER   D-PAD LEFT/RIGHT CHOOSE   [B] BACK"
    } else {
        "LEFT/RIGHT CHOOSE   ENTER ANSWER   Y / N   ESC BACK"
    }
}

impl Menu {
    /// This frame's answer to a prompt whose focused answer is `focus`
    /// (true: Yes), moving the focus first.
    pub(in crate::menu) fn prompt_input(
        &mut self,
        input: &Input,
        focus: &mut bool,
    ) -> Option<bool> {
        if input.pressed(KeyCode::ArrowLeft) {
            *focus = true;
        } else if input.pressed(KeyCode::ArrowRight) {
            *focus = false;
        } else if input.pressed(KeyCode::Tab) {
            *focus = !*focus;
        }
        // The pointer moves the same focus.
        let (yes, no) = (self.geom().yes(), self.geom().no());
        if self.ui.moved && !input.touching() {
            if inside(self.cursor, yes) {
                *focus = true;
            } else if inside(self.cursor, no) {
                *focus = false;
            }
        }
        let enter = [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space]
            .into_iter()
            .any(|k| input.pressed(k));
        if input.pressed(KeyCode::KeyY) || self.tapped(yes) {
            Some(true)
        } else if input.pressed(KeyCode::KeyN)
            || input.pressed(KeyCode::Escape)
            || self.tapped(no)
            || self.tapped(self.back_rect())
        {
            Some(false)
        } else {
            enter.then_some(*focus)
        }
    }

    /// The focused answer of the prompt screen shown: the waiver starts on
    /// Accept, the others on their safe answer.
    pub(in crate::menu) fn screen_prompt_focus(&self) -> bool {
        match self.ui.prompt {
            Some((screen, yes)) if screen == self.screen => yes,
            _ => self.screen == Screen::Waiver,
        }
    }

    /// [`Menu::prompt_input`] for the prompt that is a screen of its own.
    pub(in crate::menu) fn screen_prompt_answer(&mut self, input: &Input) -> Option<bool> {
        let mut focus = self.screen_prompt_focus();
        let answer = self.prompt_input(input, &mut focus);
        self.ui.prompt = answer.is_none().then_some((self.screen, focus));
        answer
    }

    /// A button a focus can rest on: the focused one is filled, framed
    /// twice and marked `>`.
    pub(in crate::menu) fn term_choice(
        &self,
        out: &mut Vec<Sprite>,
        r: Rect,
        label: &str,
        focused: bool,
        danger: bool,
    ) {
        use super::draw::PX;
        use super::palette::*;
        let accent = if danger { RED() } else { HI() };
        let (fill, line, ink) = match (focused, danger) {
            (true, _) => (accent, accent, INV()),
            (false, true) => (PANEL(), RED(), RED()),
            (false, false) => (PANEL(), LINE(), MD()),
        };
        self.term_box(out, r, fill, line);
        if focused {
            let inner = (r.0 + 3.0, r.1 + 3.0, r.2 - 6.0, r.3 - 6.0);
            self.term_box(out, inner, [0.0; 4], INV());
        }
        let text = if focused {
            format!("> {label}")
        } else {
            label.to_string()
        };
        let w = self.text_width(PX, &text).min(r.2 - 4.0);
        self.term_text(
            out,
            r.0 + (r.2 - w) / 2.0,
            r.1 + (r.3 - self.text_size(PX)) / 2.0,
            PX,
            ink,
            &text,
            r.2 - 4.0,
        );
    }
}

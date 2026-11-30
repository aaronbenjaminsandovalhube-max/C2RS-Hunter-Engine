//! Multi ammo's question (a setting; not in the original): picking the
//! tranquilizer asks **Half tranq** (each weapon's rounds split between
//! lethal ones and darts, swapped in the hunt) or **Full tranq** (darts
//! only, as the original's tranquilizer). The answer is kept in
//! `c2rs.cfg` (`half_tranq`).

use winit::keyboard::KeyCode;

use super::{inside, Menu, Rect, Screen, DIM, HOVER, PICKED, SAND, SHADOW, TEXT};
use crate::hud::Sprite;
use crate::input::Input;

/// The panel and its two buttons (Half, Full), canvas units.
const PANEL: Rect = (220.0, 210.0, 360.0, 170.0);
const BUTTONS: [Rect; 2] = [(245.0, 300.0, 145.0, 50.0), (410.0, 300.0, 145.0, 50.0)];
/// The terminal's wider panel (its notes are longer, in capitals).
const TERM_PANEL: Rect = (150.0, 200.0, 500.0, 190.0);
const TERM_BUTTONS: [Rect; 2] = [(180.0, 295.0, 200.0, 44.0), (420.0, 295.0, 200.0, 44.0)];
/// The compact terminal's.
const COMPACT_PANEL: Rect = (80.0, 130.0, 640.0, 330.0);
const COMPACT_BUTTONS: [Rect; 2] = [(110.0, 312.0, 280.0, 72.0), (410.0, 312.0, 280.0, 72.0)];

impl Menu {
    /// The tranquilizer on or off; turned on with multi ammo, it asks
    /// which.
    pub(super) fn toggle_tranq(&mut self) {
        let on = self.tranq();
        if let Some(s) = self.me_mut() {
            s.options.tranq = i32::from(!on);
        }
        self.tranq_ask = !on && self.pc.multi_ammo != 0;
        // The terminal's question starts on the last answer.
        self.ui.tranq_focus = usize::from(self.pc.half_tranq == 0);
    }

    /// The question's input: a button or H / F (1 / 2); Escape, or a click
    /// outside, takes the tranquilizer back off.
    pub(super) fn update_tranq_ask(&mut self, input: &Input) {
        let (panel_r, buttons) = if self.screen == Screen::Terminal {
            self.term_tranq_rects()
        } else {
            (PANEL, BUTTONS)
        };
        // The terminal's answers take a focus: left and right (or the
        // pointer) move it, Enter or the pad's A answers it.
        let mut focused = None;
        if self.screen == Screen::Terminal {
            if input.pressed(KeyCode::ArrowLeft) {
                self.ui.tranq_focus = 0;
            } else if input.pressed(KeyCode::ArrowRight) {
                self.ui.tranq_focus = 1;
            } else if input.pressed(KeyCode::Tab) {
                self.ui.tranq_focus ^= 1;
            }
            let over = buttons.iter().position(|&b| inside(self.cursor, b));
            if let Some(i) = over.filter(|_| self.ui.moved && !input.touching()) {
                self.ui.tranq_focus = i;
            }
            let enter = [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space]
                .into_iter()
                .any(|k| input.pressed(k));
            focused = enter.then_some(self.ui.tranq_focus == 0);
        }
        let pick = if focused.is_some() {
            focused
        } else if input.pressed(KeyCode::KeyH) || input.pressed(KeyCode::Digit1) {
            Some(true)
        } else if input.pressed(KeyCode::KeyF) || input.pressed(KeyCode::Digit2) {
            Some(false)
        } else if let Some(at) = self.tranq_pointer(input) {
            match buttons.iter().position(|&b| inside(Some(at), b)) {
                Some(i) => Some(i == 0),
                None if !inside(Some(at), panel_r) => {
                    self.cancel_tranq_ask();
                    return;
                }
                None => None,
            }
        } else {
            None
        };
        if input.pressed(KeyCode::Escape) {
            self.cancel_tranq_ask();
            return;
        }
        if let Some(half) = pick {
            self.pc.half_tranq = i32::from(half);
            self.pc.store();
            self.tranq_ask = false;
        }
    }

    /// Where the pointer answers this frame: a tap on the terminal (down
    /// and up on the same button, or both outside them), a click on the
    /// original screen.
    fn tranq_pointer(&self, input: &Input) -> Option<(f32, f32)> {
        if self.screen != Screen::Terminal {
            return self.cursor.filter(|_| input.clicked);
        }
        let tap = self.ui.gesture.tap?;
        let (panel, buttons) = self.term_tranq_rects();
        let part = |p| {
            let button = buttons.iter().position(|&b| inside(Some(p), b));
            (button, inside(Some(p), panel))
        };
        (part(tap.start) == part(tap.end)).then_some(tap.end)
    }

    /// The terminal's panel and buttons (Half, Full).
    pub(super) fn term_tranq_rects(&self) -> (Rect, [Rect; 2]) {
        if self.ui.compact {
            (COMPACT_PANEL, COMPACT_BUTTONS)
        } else {
            (TERM_PANEL, TERM_BUTTONS)
        }
    }

    fn cancel_tranq_ask(&mut self) {
        if let Some(s) = self.me_mut() {
            s.options.tranq = 0;
        }
        self.tranq_ask = false;
    }

    pub(super) fn draw_tranq_ask(&self, out: &mut Vec<Sprite>) {
        if self.screen == Screen::Terminal {
            let (panel, buttons) = self.term_tranq_rects();
            self.draw_term_tranq_ask(out, panel, buttons);
            return;
        }
        self.fill(out, (0.0, 0.0, 800.0, 600.0), [0.0, 0.0, 0.0, 0.5]);
        self.fill(out, PANEL, [0.05, 0.07, 0.04, 0.95]);
        let title = "Tranquilizer ammo";
        let x = PANEL.0 + (PANEL.2 - self.text_width(16.0, title)) / 2.0;
        self.text(out, x, PANEL.1 + 18.0, 16.0, SAND, title);
        let note = "Half: swap lethal / darts in the hunt";
        let x = PANEL.0 + (PANEL.2 - self.text_width(12.0, note)) / 2.0;
        self.text(out, x, PANEL.1 + 52.0, 12.0, TEXT, note);
        let last = self.pc.half_tranq != 0;
        for (i, (b, label)) in BUTTONS.iter().zip(["Half tranq", "Full tranq"]).enumerate() {
            let hover = inside(self.cursor, *b);
            let border = if hover {
                HOVER
            } else if (i == 0) == last {
                PICKED
            } else {
                DIM
            };
            self.fill(out, *b, border);
            self.fill(out, (b.0 + 2.0, b.1 + 2.0, b.2 - 4.0, b.3 - 4.0), SHADOW);
            let x = b.0 + (b.2 - self.text_width(14.0, label)) / 2.0;
            self.text(out, x, b.1 + b.3 / 2.0 - 7.0, 14.0, border, label);
        }
        let keys = "H / F, Esc: no tranquilizer";
        let x = PANEL.0 + (PANEL.2 - self.text_width(11.0, keys)) / 2.0;
        self.text(out, x, PANEL.1 + PANEL.3 - 20.0, 11.0, DIM, keys);
    }
}

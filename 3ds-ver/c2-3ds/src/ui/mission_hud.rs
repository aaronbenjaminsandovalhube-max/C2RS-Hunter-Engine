//! The mission HUD on the bottom screen: a "Mission" button on the map's
//! top right, shown during a mission hunt, which swaps the screen for the
//! mission's status in the terminal look (`dhc_look`); Back swaps it back.
//! The hunt runs on meanwhile. The figures and lines are
//! `c2_core::game::mission_hud`; this draws them and places the buttons.
//!
//! ```text
//! +------------------------------+
//! | First Blood                  |
//! | Kill Rex: 1/2                |
//! | Time: 2:05 of 5:00           |
//! | ...                          |
//! | [ Back ]                     |
//! +------------------------------+
//! ```

use super::*;
use crate::dhc_look as look;
use c2_core::game::mission_hud::Line;
use c2_core::game::HudView;

/// The button over the map (top right).
pub(super) const BUTTON: [f32; 4] = [MAP[0] + MAP[2] - 62.0, 3.0, 60.0, 20.0];
/// Back, on the status screen.
const BACK: [f32; 4] = [4.0, 212.0, 76.0, 24.0];
/// Characters across the status screen at 8 px.
const WIDTH: usize = 36;
const LINE_H: f32 = 11.0;

/// A tap while the HUD is involved: the button on the hunt screen, Back
/// (and nothing else) on the status screen. `None`: not the HUD's.
pub(super) fn tap(view: HudView, h: &Hunt, x: f32, y: f32) -> Option<Option<Tap>> {
    match view.now(h.mission_hud_shown()) {
        HudView::Status => Some(inside(BACK, x, y).then_some(Tap::MissionBack)),
        HudView::Normal if h.mission_hud_shown() && inside(BUTTON, x, y) => {
            Some(Some(Tap::MissionHud))
        }
        HudView::Normal => None,
    }
}

/// The button's panel and label, drawn over the map (before the canvas's
/// flush for the panel; the label is drawn with the other labels).
pub(super) fn button(c: &mut Canvas, gpu: &mut Gpu, h: &Hunt) {
    if !h.mission_hud_shown() {
        return;
    }
    look::frame(c, BUTTON, look::BG(), look::HI());
    c.text_c(gpu, BUTTON[0] + BUTTON[2] / 2.0, BUTTON[1] + 6.0, 1.0, look::HI(), "Mission");
}

/// `text` broken into lines of at most `WIDTH` characters, at spaces.
fn wrap(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match out.last_mut() {
            Some(l) if l.chars().count() + 1 + word.chars().count() <= WIDTH => {
                l.push(' ');
                l.push_str(word);
            }
            _ => out.push(word.chars().take(WIDTH).collect()),
        }
    }
    out
}

/// The status screen's text lines, wrapped, with their colours.
fn rows(lines: &[Line]) -> Vec<(String, Rgba)> {
    let mut out = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let col = match l.met {
            _ if i == 0 => look::AMBER,
            Some(true) => look::HI(),
            Some(false) => look::RED,
            None => look::MD(),
        };
        for (k, t) in wrap(&l.text).into_iter().enumerate() {
            out.push((if k > 0 { format!("  {t}") } else { t }, col));
        }
    }
    out
}

/// The status screen over the whole bottom screen.
pub(super) fn draw(c: &mut Canvas, gpu: &mut Gpu, h: &Hunt) {
    c.rect([0.0, 0.0, 320.0, BOTTOM_H as f32], look::BG());
    look::frame(c, BACK, look::BG(), look::HI());
    c.flush(gpu);
    let Some(status) = h.mission_status() else {
        return;
    };
    let mut y = 6.0;
    for (text, col) in rows(&status.lines()) {
        if y + 8.0 > BACK[1] - 2.0 {
            break;
        }
        c.text(gpu, 6.0, y, 1.0, col, &text);
        y += LINE_H;
    }
    c.text_c(gpu, BACK[0] + BACK[2] / 2.0, BACK[1] + 8.0, 1.0, look::HI(), "Back");
}

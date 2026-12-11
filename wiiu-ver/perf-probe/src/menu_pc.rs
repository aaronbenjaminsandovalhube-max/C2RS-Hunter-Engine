//! X on the title page leaves the game for the PC screens (`from_pc.rs`),
//! where the app can be updated or a game downloaded. It asks first.

use super::{button, Action, Menu, Page};
use crate::ui::{rect, Canvas, Rect};

const ASK: &str = "X again: leave the game for your PC";
const HINT: &str = "X: update this app from your PC";

/// Where the title page's second footer line goes.
pub(super) const LINE: Rect = rect(60.0, 682.0, 760.0, 34.0);

impl Menu {
    /// Handles X on the title page; any other button takes the question back.
    pub(super) fn pc_input(&mut self, buttons: u32) -> bool {
        let asked = core::mem::take(&mut self.pc_asked);
        if self.page != Page::Title || buttons & button::X == 0 {
            return false;
        }
        if asked {
            self.action = Action::FromPc;
        } else {
            self.pc_asked = true;
            self.message = Some(ASK);
        }
        true
    }

    /// The hint under the title's buttons, or what the menu has to say.
    pub(super) fn draw_pc_line(&self, c: &mut Canvas) {
        let t = self.theme();
        let (line, color) = match self.message {
            Some(m) => (m, t.gold),
            None => (HINT, t.dim),
        };
        c.text(&self.font, 72.0, 688.0, 20.0, color, line);
    }
}

//! Dismissing the cards a kill puts up: the kill notice (points, range)
//! and the trophy plaque. Both stay for several seconds (6 s and 20 s);
//! C (when the hunter has not bound it) or a tap on a card clears them
//! at once. The trophy room's own plaque is left alone.

use super::*;

impl HuntView {
    /// The rectangles `(x, y, w, h)` of the kill cards on screen now.
    pub(super) fn kill_card_rects(&self) -> Vec<[f32; 4]> {
        let screen = self.screen;
        let scale = (screen.1 as f32 / 480.0).floor().max(1.0);
        let mut out = Vec::new();
        if let Some(lines) = self.kill_lines() {
            if let Some(k) = &self.kit {
                let lines: Vec<_> = lines.into_iter().map(|l| (l, [1.0; 4])).collect();
                out.extend(k.kill_box(screen, &lines).map(|(_, r)| r));
            } else {
                let px = 8.0 * scale;
                let w = lines
                    .iter()
                    .map(|l| self.hud.label_width(px, l))
                    .fold(0.0, f32::max)
                    + 16.0 * scale;
                let h = (lines.len() as f32 * 12.0 + 12.0) * scale;
                let (x, y) = (
                    screen.0 as f32 - w - 12.0 * scale,
                    screen.1 as f32 - h - 12.0 * scale,
                );
                out.push([x, y, w, h]);
            }
        }
        if self.hunt.trophy_body.is_some() {
            let image = self
                .plaque_img
                .and_then(|i| self.hud.image(i).map(|im| (im.w as f32, im.h as f32)));
            if let Some((w, h)) = image {
                let (w, h) = (w * scale, h * scale);
                let y = screen.1 as f32 - h - 12.0 * scale;
                out.push([(screen.0 as f32 - w) / 2.0, y, w, h]);
            } else if self.kit.is_some() {
                out.push(HuntKit::plaque_box(screen, false));
            }
        }
        out
    }

    /// Clears the kill notice and the plaque of the kill just made.
    pub(super) fn dismiss_kill_cards(&mut self) {
        self.kill = None;
        self.hunt.dismiss_trophy_card();
    }

    /// C, or a tap on a card, dismisses the cards; once a frame while the
    /// hunt is live (`update_extras`).
    pub(super) fn update_kill_cards(&mut self, input: &Input) {
        if self.kill.is_none() && self.hunt.trophy_body.is_none() {
            return;
        }
        let rects = self.kill_card_rects();
        let tapped = input.taps.iter().any(|&(tx, ty)| {
            rects
                .iter()
                .any(|&[x, y, w, h]| tx >= x && tx <= x + w && ty >= y && ty <= y + h)
        });
        if tapped || self.tap(input, KeyCode::KeyC) {
            self.dismiss_kill_cards();
        }
    }
}

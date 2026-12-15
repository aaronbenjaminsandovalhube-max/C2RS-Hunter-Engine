//! The cards a kill puts up (`PcSettings::kill_card`: none, the kill
//! notice or the trophy plaque) and their dismissal: the kill notice (points, range)
//! and the trophy plaque. Both stay for several seconds (6 s and 20 s);
//! C (when the hunter has not bound it) or a tap on a card clears them
//! at once. The trophy room's own plaque is left alone.

use super::*;
use crate::settings::KILL_PLAQUE;
use c2_formats::sav::TrophyItem;

impl HuntView {
    /// A kill was scored: puts up the card the setting asks for. The
    /// notice is set where the kill is read; a trophy's plaque comes with
    /// the trophy and is hidden unless chosen; a kill that kept no trophy
    /// (tranquilized, no stand) gets a plaque of its own when chosen.
    pub(super) fn kill_card_chosen(&mut self, kept: bool) {
        let choice = self.setup.pc.kill_card;
        if kept && choice != KILL_PLAQUE {
            self.hunt.dismiss_trophy_card();
        }
        if choice != KILL_PLAQUE || kept {
            return;
        }
        let Some(k) = self.hunt.kills.last() else {
            return;
        };
        let (y, mo, d, h, mi) = self.hunt.clock;
        let mut item = TrophyItem {
            ctype: k.ctype as i32,
            scale: k.scale,
            weapon: k.weapon as i32,
            score: k.score,
            time: (h << 10) + mi,
            date: (y << 20) + (mo << 10) + d,
            range: k.range,
            ..Default::default()
        };
        item.set_area(self.hunt.area_no);
        self.kill_plaque = Some((item, 20.0, k.tranq));
    }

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
        out.extend(self.hunt_plaque_rect());
        out
    }

    /// Where the plaque shows over a hunt, `(x, y, w, h)`, when one does.
    pub(super) fn hunt_plaque_rect(&self) -> Option<[f32; 4]> {
        self.shown_plaque()?;
        let screen = self.screen;
        let scale = (screen.1 as f32 / 480.0).floor().max(1.0);
        let image = self
            .plaque_img
            .and_then(|i| self.hud.image(i).map(|im| (im.w as f32, im.h as f32)));
        if let Some((w, h)) = image {
            let (w, h) = (w * scale, h * scale);
            let y = screen.1 as f32 - h - 12.0 * scale;
            Some([(screen.0 as f32 - w) / 2.0, y, w, h])
        } else {
            self.kit
                .is_some()
                .then(|| HuntKit::plaque_box(screen, false))
        }
    }

    /// Whether the plaque shown is a tranquilized kill's, and wears the stamp.
    pub(super) fn plaque_stamped(&self) -> bool {
        self.setup.pc.no_tranq_stamp == 0
            && self.hunt.trophy_body.is_none()
            && self.kill_plaque.is_some_and(|(_, _, tranq)| tranq)
    }

    /// Clears the kill notice and the plaque of the kill just made.
    pub(super) fn dismiss_kill_cards(&mut self) {
        self.kill = None;
        self.kill_plaque = None;
        self.hunt.dismiss_trophy_card();
    }

    /// C, or a tap on a card, dismisses the cards; once a frame while the
    /// hunt is live (`update_extras`).
    pub(super) fn update_kill_cards(&mut self, input: &Input) {
        if self.shown_plaque().is_none() && self.kill.is_none() {
            return;
        }
        let rects = self.kill_card_rects();
        let tapped = input.taps.iter().any(|&(tx, ty)| {
            rects
                .iter()
                .any(|&[x, y, w, h]| tx >= x && tx <= x + w && ty >= y && ty <= y + h)
        });
        if tapped || self.tap_vk(input, self.setup.pc.dismiss_key) {
            self.dismiss_kill_cards();
        }
    }
}

//! The kill notice and the trophy plaque in the DHC OS terminal's look
//! (`HuntView::dhc`): the same size, place and rows as the original's, in the
//! theme's phosphor colours instead of the game's picture and yellow.

use super::*;
use crate::menu::palette::{set_theme, AMBER, BG, FAINT, HI, LINE, LO, MD};
use c2_formats::sav::TrophyItem;

/// The original plaque picture's size, in pixels at scale 1.
const PLAQUE_SIZE: (f32, f32) = (210.0, 124.0);

/// A frame `t` pixels thick around `[x, y, w, h]`, over a fill.
fn framed(hud: &Hud, [x, y, w, h]: [f32; 4], t: f32, fill: [f32; 4], out: &mut Vec<Sprite>) {
    out.extend(hud.rect(x, y, w, h, fill));
    for (sx, sy, sw, sh) in [
        (x, y, w, t),
        (x, y + h - t, w, t),
        (x, y, t, h),
        (x + w - t, y, t, h),
    ] {
        out.extend(hud.rect(sx, sy, sw, sh, LINE()));
    }
}

impl HuntView {
    /// The plaque picture's size: the game's, or the original's where the
    /// game has none (a phone kit with no `TROPHY.TGA`).
    pub(super) fn plaque_art_size(&self) -> Option<(f32, f32)> {
        let image = self
            .plaque_img
            .and_then(|i| self.hud.image(i).map(|im| (im.w as f32, im.h as f32)));
        image.or_else(|| self.dhc().then_some(PLAQUE_SIZE))
    }

    /// The plaque's rectangle: bottom centre over a hunt, bottom right in
    /// the trophy room.
    pub(super) fn plaque_rect(&self, screen: (u32, u32), scale: f32) -> Option<[f32; 4]> {
        let (w, h) = self.plaque_art_size()?;
        let y = screen.1 as f32 - (h + 12.0) * scale;
        let x = if self.hunt.opts.trophy {
            screen.0 as f32 - (w + 16.0) * scale
        } else {
            (screen.0 as f32 - w * scale) / 2.0
        };
        Some([x, y, w * scale, h * scale])
    }

    /// `DrawTrophyText` in the terminal's colours: the rows where the
    /// original puts them, labels dim and values bright.
    pub(super) fn draw_dhc_plaque(
        &self,
        item: &TrophyItem,
        [x, y, w, h]: [f32; 4],
        scale: f32,
        out: &mut Vec<Sprite>,
    ) {
        set_theme(self.setup.pc.dhc_theme);
        let t = scale.max(1.0);
        framed(
            &self.hud,
            [x, y, w, h],
            t,
            [BG()[0], BG()[1], BG()[2], 0.85],
            out,
        );
        let px = 8.0 * scale;
        out.extend(self.hud.label(
            x + 16.0 * scale,
            y + 5.0 * scale,
            px,
            FAINT(),
            "TROPHY RECORD",
        ));
        out.extend(self.hud.rect(
            x + 8.0 * scale,
            y + 15.0 * scale,
            w - 16.0 * scale,
            t,
            FAINT(),
        ));
        let room = w - 28.0 * scale;
        for (i, parts) in self.plaque_lines(item).iter().enumerate() {
            let ly = y + (22.0 + 16.0 * i as f32) * scale;
            // A long area name or weapon shrinks its row to stay in the box.
            let row: f32 = parts
                .iter()
                .map(|(l, v)| self.hud.label_width(px, l) + self.hud.label_width(px, v))
                .sum();
            let rpx = px * (room / row).min(1.0);
            let ly = ly + (px - rpx) / 2.0;
            let mut lx = x + 16.0 * scale;
            for (label, value) in parts {
                for (text, c) in [(*label, LO()), (value.as_str(), HI())] {
                    out.extend(self.hud.label(lx, ly, rpx, c, text));
                    lx += self.hud.label_width(rpx, text);
                }
            }
        }
    }

    /// The kill notice's box, bottom right, in the terminal's colours.
    pub(super) fn draw_dhc_kill_notice(
        &self,
        lines: &[String; 4],
        [x, y, w, h]: [f32; 4],
        scale: f32,
        out: &mut Vec<Sprite>,
    ) {
        set_theme(self.setup.pc.dhc_theme);
        let tranq = self.kill.as_ref().is_some_and(|k| k.3);
        framed(
            &self.hud,
            [x, y, w, h],
            scale.max(1.0),
            [BG()[0], BG()[1], BG()[2], 0.85],
            out,
        );
        let px = 8.0 * scale;
        for (i, l) in lines.iter().enumerate() {
            let c = match i {
                1 => HI(),
                3 if tranq => AMBER(),
                _ => MD(),
            };
            let ly = y + (6.0 + 12.0 * i as f32) * scale;
            out.extend(self.hud.label(x + 8.0 * scale, ly, px, c, l));
        }
    }
}

//! The Advanced DHC OS UI's equipment stage (spec §7; ref3): there are no
//! 3D models for equipment, so the middle panel is a list (touch-sized
//! rows) with the time of day and the tranquilizer under it and the
//! total score multiplier at the foot; the picture and description are in
//! the right-hand panel (`prep_info.rs`), the launch buttons in the bar
//! (`prep_bar.rs`).

use c2_core::dhc::prep::Stage;
use c2_core::dhc::terminal::Terminal;
use c2_core::dhc::Tab;

use super::draw::{PX, SMALL};
use super::palette::*;
use super::prep::PrepHit;
use super::prep_draw::{PrepGeom, WHITE};
use super::*;

const HEAD: f32 = 30.0;
const ROW_H: f32 = 32.0;
/// Rows shown at once.
pub(super) const VISIBLE: usize = 8;
const CHIP_H: f32 = 42.0;

const TIMES: [&str; 3] = ["DAWN", "DAY", "NIGHT"];

/// The first row shown with row `h` highlighted.
pub(super) fn first_row(h: usize) -> usize {
    (h + 1).saturating_sub(VISIBLE)
}

impl PrepGeom {
    /// Row `k` (from the first shown) of the equipment list.
    pub(super) fn gear_row(self, k: usize) -> Rect {
        let c = self.carousel;
        (c.0 + 8.0, c.1 + HEAD + k as f32 * ROW_H, c.2 - 16.0, ROW_H)
    }

    /// The time-of-day chip (0) and the tranquilizer's (1).
    pub(super) fn gear_chip(self, i: usize) -> Rect {
        let c = self.carousel;
        let w = (c.2 - 24.0) / 2.0;
        let y = c.1 + HEAD + VISIBLE as f32 * ROW_H + 8.0;
        (c.0 + 8.0 + i as f32 * (w + 8.0), y, w, CHIP_H)
    }

    /// The total score multiplier's box.
    pub(super) fn gear_multiplier(self) -> Rect {
        let (c, chip) = (self.carousel, self.gear_chip(0));
        let y = chip.1 + CHIP_H + 8.0;
        (c.0 + 8.0, y, c.2 - 16.0, c.1 + c.3 - 8.0 - y)
    }
}

impl Menu {
    /// The equipment stage's pointer targets: a row picks it, the chips
    /// change the time and the tranquilizer.
    pub(super) fn gear_hits(&self, v: &TermView, pg: PrepGeom) -> Vec<(Rect, PrepHit)> {
        let t = &v.term;
        let n = t.cat.equipment.len();
        let first = first_row(v.prep.highlight(t, Stage::Gear));
        let mut out: Vec<_> = (0..VISIBLE.min(n.saturating_sub(first)))
            .map(|k| (pg.gear_row(k), PrepHit::Row(first + k)))
            .collect();
        out.push((pg.gear_chip(0), PrepHit::Time));
        out.push((pg.gear_chip(1), PrepHit::Tranq));
        out
    }

    /// The middle panel: the equipment, the time and tranquilizer chips,
    /// the multiplier.
    pub(super) fn prep_gear(&self, out: &mut Vec<Sprite>, v: &TermView, pg: PrepGeom) {
        let t = &v.term;
        let c = pg.carousel;
        self.term_box(out, c, PANEL, LINE);
        let list = &t.cat.equipment;
        let h = v.prep.highlight(t, Stage::Gear);
        let head = format!("EQUIPMENT  {}/{}", (h + 1).min(list.len()), list.len());
        self.text(out, c.0 + 12.0, c.1 + 10.0, SMALL, LO, &head);
        if list.is_empty() {
            self.text(
                out,
                c.0 + 12.0,
                c.1 + HEAD + 8.0,
                SMALL,
                LO,
                "NOTHING ON FILE",
            );
        }
        let first = first_row(h);
        for (k, it) in list.iter().enumerate().skip(first).take(VISIBLE) {
            let r = pg.gear_row(k - first);
            let (picked, allowed, afford) = (
                t.picked(Tab::Gear, k),
                t.allowed(Tab::Gear, k),
                t.affordable(Tab::Gear, k),
            );
            let focus = k == h;
            if focus {
                self.fill(out, r, LO);
            }
            let (text_c, price_c) = match (focus, allowed, afford) {
                (true, _, _) => (INV, INV),
                (_, false, _) => (FAINT, FAINT),
                (_, _, false) => (FAINT, RED),
                _ if picked => (HI, HI),
                _ => (WHITE, MD),
            };
            let right = if allowed {
                it.price.to_string()
            } else {
                "RESTRICTED".to_string()
            };
            let rw = self.text_width(SMALL, &right);
            let mark = if picked { "[x]" } else { "[ ]" };
            let y = r.1 + (r.3 - 12.0) / 2.0;
            self.term_text(
                out,
                r.0 + 8.0,
                y,
                SMALL,
                text_c,
                &format!("{mark} {}", it.name.trim()),
                r.2 - rw - 28.0,
            );
            self.text(out, r.0 + r.2 - rw - 8.0, y, SMALL, price_c, &right);
        }
        self.prep_chips(out, t, pg);
        self.prep_multiplier(out, t, pg.gear_multiplier());
    }

    /// The time of day and the tranquilizer, each a touch-sized button.
    fn prep_chips(&self, out: &mut Vec<Sprite>, t: &Terminal, pg: PrepGeom) {
        let pad = self.pad_used;
        let time = format!("TIME: {}", TIMES[t.time.min(2)]);
        let tranq = format!("TRANQUILIZER: {}", if t.tranq { "ON" } else { "OFF" });
        let chips = [
            (time, if pad { "(Y)" } else { "(T)" }),
            (tranq, if pad { "(SELECT)" } else { "(Q)" }),
        ];
        for (i, (label, hint)) in chips.iter().enumerate() {
            let r = pg.gear_chip(i);
            let hot = inside(self.cursor, r);
            self.term_box(
                out,
                r,
                if hot { PANEL } else { BG },
                if hot { HI } else { LINE },
            );
            self.button_label(out, r, label, hint, if hot { HI } else { MD });
        }
    }

    /// The total score multiplier the equipment and the tranquilizer give
    /// (`Terminal::earnings`), as it will be in the hunt.
    fn prep_multiplier(&self, out: &mut Vec<Sprite>, t: &Terminal, r: Rect) {
        self.term_box(out, r, PANEL, LINE);
        let k = t.earnings();
        self.text(
            out,
            r.0 + 10.0,
            r.1 + 8.0,
            SMALL,
            WHITE,
            "TOTAL SCORE MULTIPLIER",
        );
        let (colour, note) = if k > 1.0001 {
            (HI, "BONUS SCORE")
        } else if k < 0.9999 {
            (AMBER, "REDUCED SCORE")
        } else {
            (WHITE, "NORMAL SCORE")
        };
        self.text(out, r.0 + 10.0, r.1 + 28.0, PX, colour, &format!("x{k:.2}"));
        let w = self.text_width(SMALL, note);
        self.text(out, r.0 + r.2 - w - 10.0, r.1 + 30.0, SMALL, colour, note);
    }
}

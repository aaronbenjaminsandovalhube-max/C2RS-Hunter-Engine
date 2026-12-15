//! The Advanced DHC OS UI's bottom bar (spec §7, §8; ref4): the points
//! remaining, the permits and earnings and the last refusal at the left;
//! at the right the stage's buttons. A red one adds (USE THIS MAP, ADD TO
//! HUNT, REMOVE) and a plain one goes on (NEXT); on the equipment stage
//! the two launch buttons, BEGIN HUNT (red) and the observation probe
//! (yellow).

use c2_core::dhc::prep::Stage;
use c2_core::dhc::terminal::Terminal;

use super::draw::{PX, SMALL};
use super::palette::*;
use super::prep_draw::{points_colour, PrepGeom, BUTTON, BUTTON_HI, WHITE, YELLOW};
use super::*;

/// The observation probe button's fills.
const PROBE: [f32; 4] = [0.55, 0.42, 0.08, 1.0];
const PROBE_HI: [f32; 4] = [0.72, 0.55, 0.12, 1.0];

impl Menu {
    /// The points remaining (orange towards red as the balance is spent),
    /// the permits and earnings, the last refusal, and the buttons.
    pub(super) fn prep_bottom(
        &self,
        out: &mut Vec<Sprite>,
        t: &Terminal,
        pg: PrepGeom,
        stage: Stage,
    ) {
        let b = pg.bottom;
        self.term_panel(out, b);
        let left = t.remaining();
        let pts = format!("POINTS REMAINING: {left}");
        self.text(
            out,
            b.0 + 12.0,
            b.1 + 10.0,
            PX,
            points_colour(t.score, left),
            &pts,
        );
        let k = t.earnings();
        let line = format!("PERMITS -{}   EARNINGS x{k:.2}", t.spent());
        self.text(out, b.0 + 12.0, b.1 + 32.0, SMALL, WHITE, &line);
        if let Some(n) = t.notice {
            let room = pg.buttons_left(stage) - b.0 - 24.0;
            self.term_text(
                out,
                b.0 + 12.0,
                b.1 + 52.0,
                SMALL,
                AMBER,
                &format!("! {}", n.text()),
                room,
            );
        }
        self.prep_actions(out, t, pg, stage);
    }

    /// The bar's buttons. With the button hints on, each shows its key (the
    /// pad's button while a pad is in use) in parentheses under its label.
    fn prep_actions(&self, out: &mut Vec<Sprite>, t: &Terminal, pg: PrepGeom, stage: Stage) {
        let h = t.rows[t.tab.index()];
        let (allowed, afford, picked) = (
            t.allowed(t.tab, h),
            t.affordable(t.tab, h),
            t.picked(t.tab, h),
        );
        let pad = self.pad_used;
        let key = |kb: &'static str, pd: &'static str| if pad { pd } else { kb };
        match stage {
            Stage::World => {
                let hint = key("(ENTER)", "(A)");
                self.prep_button(out, pg.button(stage), true, "USE THIS WORLD", hint);
            }
            Stage::Map => {
                let hint = key("(ENTER)", "(A)");
                let b = pg.button(stage);
                self.prep_button(out, b, allowed && afford, "USE THIS MAP", hint);
            }
            Stage::Dinos | Stage::Guns => {
                let add = if stage == Stage::Dinos {
                    "ADD TO HUNT"
                } else {
                    "ADD TO LOADOUT"
                };
                let label = if picked { "REMOVE" } else { add };
                let ok = allowed && (afford || picked);
                self.prep_button(out, pg.button(stage), ok, label, key("(SPACE)", "(A)"));
                if let Some(n) = pg.side_button(stage) {
                    let hot = inside(self.cursor, n);
                    self.term_box(out, n, if hot { PANEL() } else { BG() }, MD());
                    let c = if hot { HI() } else { WHITE };
                    self.button_label(out, n, "NEXT", key("(ENTER)", "(R)"), c);
                }
            }
            Stage::Gear => {
                let hunt = pg.button(stage);
                self.prep_button(out, hunt, true, "BEGIN HUNT", key("(F)", "(START)"));
                if let Some(p) = pg.side_button(stage) {
                    let label = if self.pc.advanced_observer != 0 {
                        "DEPLOY OBSERVATION PROBE"
                    } else {
                        "BEGIN OBSERVER MODE"
                    };
                    let fill = if inside(self.cursor, p) {
                        PROBE_HI
                    } else {
                        PROBE
                    };
                    self.term_box(out, p, fill, YELLOW);
                    self.button_label(out, p, label, key("(O)", "(Y)"), WHITE);
                }
            }
        }
    }

    /// A red action button, greyed when it can't be used.
    pub(super) fn prep_button(
        &self,
        out: &mut Vec<Sprite>,
        b: Rect,
        ok: bool,
        label: &str,
        hint: &str,
    ) {
        let fill = match (ok, inside(self.cursor, b)) {
            (false, _) => PANEL(),
            (true, true) => BUTTON_HI,
            (true, false) => BUTTON,
        };
        self.term_box(out, b, fill, if ok { RED } else { LINE() });
        self.button_label(out, b, label, hint, if ok { WHITE } else { FAINT() });
    }

    /// A button's label, centred; its key under it in parentheses when
    /// the button hints are on.
    pub(super) fn button_label(
        &self,
        out: &mut Vec<Sprite>,
        b: Rect,
        label: &str,
        hint: &str,
        c: [f32; 4],
    ) {
        let hinted = self.pc.hints != 0;
        let y = if hinted {
            b.1 + 10.0
        } else {
            b.1 + (b.3 - 14.0) / 2.0
        };
        let x = |t: &str, px| b.0 + (b.2 - self.text_width(px, t).min(b.2 - 8.0)) / 2.0;
        self.term_text(out, x(label, PX), y, PX, c, label, b.2 - 8.0);
        if hinted {
            self.text(out, x(hint, SMALL), y + 22.0, SMALL, c, hint);
        }
    }
}

//! The hunt setup's right side in the compact sizes: the focused item's
//! picture, the account, the time, tranquilizer and observer buttons and
//! DEPLOY. The tabs and the list are drawn as the normal setup's
//! (`draw.rs`), at the compact geometry.

use c2_core::dhc::terminal::Terminal;

use super::draw::{item_status, PX, TIMES};
use super::palette::*;
use super::*;

impl Menu {
    pub(super) fn draw_compact_side(
        &self,
        out: &mut Vec<Sprite>,
        v: &TermView,
        focus: Option<usize>,
    ) {
        let t = &v.term;
        let g = self.geom();
        let d = g.detail();
        self.term_box(out, d, PANEL(), LINE());
        let (x, w) = (d.0 + 10.0, d.2 - 20.0);
        let ti = t.tab.index();
        if let Some((focus, &ci)) = focus.and_then(|f| Some((f, v.map[ti].get(f)?))) {
            let pic = self.columns[ti].pics.get(ci).copied().flatten();
            self.term_picture(out, pic, (x, d.1 + 8.0, w, 148.0));
            let it = &t.cat.list(t.tab)[focus];
            let price = format!("{} PTS", it.price);
            let pw = self.text_width(PX, &price);
            let name = it.name.to_uppercase();
            self.term_text(out, x, d.1 + 164.0, PX, HI(), &name, w - pw - 12.0);
            self.text(out, x + w - pw, d.1 + 164.0, PX, MD(), &price);
            let (status, c) = item_status(t, focus);
            self.term_text(out, x, d.1 + 188.0, PX, c, status, w);
        }
        self.draw_compact_account(out, t, d);
        for (r, label, value, on) in [
            (g.time(), "TIME", TIMES[t.time.min(2)], false),
            (g.tranq(), "TRANQ", on_off(t.tranq), t.tranq),
            (g.observer(), "OBSERVER", on_off(t.observer), t.observer),
        ] {
            let hover = inside(self.cursor, r);
            self.term_box(out, r, PANEL(), if hover { HI() } else { LINE() });
            for (line, dy, c) in [
                (label, 8.0, LO()),
                (value, 31.0, if on { AMBER() } else { MD() }),
            ] {
                let w = self.text_width(PX, line).min(r.2 - 4.0);
                self.term_text(out, r.0 + (r.2 - w) / 2.0, r.1 + dy, PX, c, line, r.2 - 4.0);
            }
        }
        let ready = t.deploy_problem().is_none();
        let r = g.deploy();
        let (fill, line, ink) = match ready {
            true => (MD(), HI(), INV()),
            false => (PANEL(), LINE(), FAINT()),
        };
        self.term_box(out, r, fill, line);
        let label = if self.pad_used {
            "[START] DEPLOY"
        } else {
            "DEPLOY"
        };
        let w = self.text_width(PX, label);
        self.text(
            out,
            r.0 + (r.2 - w) / 2.0,
            r.1 + (r.3 - 18.0) / 2.0,
            PX,
            ink,
            label,
        );
    }

    /// The account after the permits, and under it the last refusal, else
    /// the earnings factor.
    fn draw_compact_account(&self, out: &mut Vec<Sprite>, t: &Terminal, d: Rect) {
        let (x, w) = (d.0, d.2);
        let y = d.1 + d.3 + 8.0;
        let left = t.remaining();
        let line = format!("BALANCE {left} OF {}", t.score);
        let c = if left < 0 { RED() } else { MD() };
        self.term_text(out, x, y, PX, c, &line, w);
        let (line, c) = match t.notice {
            Some(n) => (format!("! {}", n.text()), AMBER()),
            None => {
                let k = t.earnings();
                let hard = if t.hardcore { "HARDCORE  " } else { "" };
                let c = if k < 1.0 || t.hardcore { AMBER() } else { MD() };
                (format!("{hard}EARNINGS x{k:.2}"), c)
            }
        };
        self.term_text(out, x, y + 26.0, PX, c, &line, w);
    }
}

fn on_off(on: bool) -> &'static str {
    if on {
        "ON"
    } else {
        "OFF"
    }
}

//! Feeding the terminal's tap-and-drag recogniser (`gesture.rs`) from the
//! frame's input, and asking it what landed where.

use c2_core::dhc::prep::Stage;
use c2_core::dhc::terminal::Screen as TScreen;

use super::gesture::Sample;
use super::*;
use super::{files, skin_box};

/// What tells one page from another: a press that came down on one does
/// nothing on the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::menu) struct Page {
    screen: Screen,
    /// The terminal's screen, its list (a setup, index or options tab) and
    /// the Advanced DHC OS UI's stage.
    term: Option<(TScreen, usize, Stage)>,
    options_tab: usize,
    /// The popups open over it.
    popups: [bool; 5],
}

impl Menu {
    fn page(&self) -> Page {
        let term = self.term.as_ref().map(|v| {
            let t = &v.term;
            let list = match t.screen {
                TScreen::Setup => t.tab.index(),
                TScreen::Specimens => t.index_tab().index(),
                TScreen::Specimen => t.files().len(),
                _ => 0,
            };
            (t.screen, list, v.prep.stage)
        });
        let skins = self
            .term
            .as_ref()
            .is_some_and(|v| v.term.skin_picker().is_some());
        Page {
            screen: self.screen,
            term,
            options_tab: self.term_opt_tab,
            popups: [
                self.tranq_ask,
                self.binding.is_some(),
                self.ui.clear_confirm.is_some(),
                self.ui.keyboard.is_some(),
                skins,
            ],
        }
    }

    /// This frame's pointer: the first finger, else the left mouse button
    /// (a click while a finger is down is the finger's).
    pub(in crate::menu) fn gesture_frame(&mut self, input: &Input, dt: f32) {
        let (s, ox, oy) = self.canvas();
        let canvas = |p: (f32, f32)| ((p.0 - ox) / s, (p.1 - oy) / s);
        let finger = |f: &crate::input::Finger, up: bool| Sample {
            finger: Some(f.id),
            at: canvas(f.at),
            start: canvas(f.start),
            up,
        };
        let cursor = input.cursor.map(canvas);
        let page = self.page();
        let followed = self.ui.gesture.followed();
        let held = match followed {
            Some(Some(id)) => {
                let on = input.fingers.iter().find(|f| f.id == id);
                on.map(|f| finger(f, false)).or_else(|| {
                    let off = input.lifted.iter().find(|f| f.id == id);
                    off.map(|f| finger(f, true))
                })
            }
            Some(None) => cursor.or(self.ui.gesture.position()).map(|at| Sample {
                finger: None,
                at,
                start: at,
                up: !input.mouse_down,
            }),
            None => None,
        };
        let new = followed.is_none().then(|| {
            let down = input.fingers.iter().find(|f| f.new);
            // Down and up again within the frame.
            let quick = input.lifted.iter().find(|f| input.taps.contains(&f.start));
            down.map(|f| finger(f, false))
                .or_else(|| quick.map(|f| finger(f, true)))
                .or_else(|| {
                    cursor
                        .filter(|_| input.clicked && !input.touching())
                        .map(|at| Sample {
                            finger: None,
                            at,
                            start: at,
                            up: !input.mouse_down,
                        })
                })
        });
        let still = input.fingers.len() <= 1;
        self.ui.gesture.step(page, held, new.flatten(), still, dt);
    }

    /// Scrolls the list a vertical drag came down on.
    pub(super) fn drag_scroll(&mut self) {
        let g = self.geom();
        // A fact's line is not a fixed height compact; a drag moves by one
        // about as tall as most.
        let line = self.sized(files::LINE_H, 36.0);
        let (_, tile) = self.skin_tile_size();
        let skin_vis = self.skin_rows_visible();
        let Some(v) = &mut self.term else { return };
        let t = &v.term;
        let gesture = &mut self.ui.gesture;
        let moved = |first: &mut usize, rows: isize, max: usize| {
            if rows != 0 {
                *first = first.saturating_add_signed(rows).min(max);
            }
        };
        match t.screen {
            TScreen::Setup => {
                let n = t.listed(t.tab).len();
                let rows = gesture.rows(g.list(), g.row());
                let max = n.saturating_sub(g.list_rows());
                moved(&mut v.first[t.tab.index()], rows, max);
            }
            TScreen::Specimens => {
                let tab = t.index_tab();
                let n = t.index_view(tab).len();
                let rows = gesture.rows(g.index_list(), g.row());
                let max = n.saturating_sub(g.index_rows());
                moved(&mut v.index_first[tab.index()], rows, max);
            }
            TScreen::Specimen if t.skin_picker().is_some() => {
                let n = t.file_slots().len();
                let rows = gesture.rows(g.file_text(), tile + skin_box::TILE_GAP);
                let all = n.div_ceil(c2_core::dhc::terminal::SKIN_COLS);
                moved(&mut v.skin_first, rows, all.saturating_sub(skin_vis));
            }
            // The facts are kept within the file by `file_first`.
            TScreen::Specimen => {
                let rows = gesture.rows(g.file_facts(), line);
                moved(&mut v.file_scroll, rows, usize::MAX);
            }
            _ => {}
        }
    }

    /// A press landed in `r`: it came down and lifted inside it.
    pub(in crate::menu) fn tapped(&self, r: Rect) -> bool {
        self.ui
            .gesture
            .tap
            .is_some_and(|t| inside(Some(t.start), r) && inside(Some(t.end), r))
    }
}

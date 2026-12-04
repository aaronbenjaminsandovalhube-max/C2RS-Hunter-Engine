//! Where the terminal's panels go. The design is 768 canvas units of
//! content between 16-unit margins; on a window wider than the 4:3 canvas
//! the content stretches to the window's edges (the centre stays at 400),
//! so the terminal fills a phone or a widescreen instead of sitting in a
//! letterboxed 800x600 box. Heights stay as designed.
//!
//! The compact sizes (`metrics.rs` chooses them) are for small screens:
//! list rows and tabs [`TOUCH`] units tall, main buttons [`PRIMARY`], text
//! [`COMPACT_TEXT`], and a Back button at the bottom left.

use super::*;

/// The content's left edge and width, in canvas units, and whether the
/// compact sizes are in use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::menu) struct Geom {
    pub l: f32,
    pub w: f32,
    pub compact: bool,
    /// The compact setup, index and hunter lists' row height: [`TOUCH`], or
    /// taller on a screen where that is under a finger's 48 dp.
    pub touch: f32,
}

/// Margin between the window's edge and the content.
const MARGIN: f32 = 16.0;
/// The designed content width (the original 800-unit canvas's).
#[cfg(test)]
pub(in crate::menu) const DESIGN_W: f32 = 768.0;
const GAP: f32 = 12.0;
const TAB_W: f32 = 126.0;
const OPT_TAB_W: f32 = 138.0;
/// A compact row's, tab's or small button's height.
pub(in crate::menu) const TOUCH: f32 = 56.0;
/// A compact main button's height.
pub(in crate::menu) const PRIMARY: f32 = 72.0;
/// The smallest compact text.
pub(in crate::menu) const COMPACT_TEXT: f32 = 18.0;
/// The room the plain setup's "EARNINGS x0.50" needs (a wide figure too).
const EARNINGS_W: f32 = 160.0;
/// The least a compact list row is tall in dp (a finger's target).
const FINGER_DP: f32 = 48.0;
/// The tallest a compact list row grows: the canvas has no room for more.
const MAX_ROW: f32 = 72.0;

/// A compact list row's height in canvas units on a screen drawn at `s`
/// pixels a unit with `dpi` pixels an inch: [`TOUCH`], taller up to
/// [`MAX_ROW`] while that is under [`FINGER_DP`] (about 34 dp on a phone
/// 360 dp tall). An unknown density keeps [`TOUCH`].
pub(in crate::menu) fn touch_rows(s: f32, dpi: Option<u32>) -> f32 {
    match dpi.filter(|&d| d > 0) {
        Some(d) if s > 0.0 => (FINGER_DP * d as f32 / 160.0 / s).clamp(TOUCH, MAX_ROW),
        _ => TOUCH,
    }
}

/// The compact tabs' top, and the content under them.
const TABS_Y: f32 = 38.0;
const BODY_Y: f32 = TABS_Y + TOUCH + 6.0;
/// The top of the compact bottom bar (Back and the hints).
const BAR_Y: f32 = 542.0;

impl Geom {
    /// The geometry for a window `win_w` canvas units wide (never
    /// narrower than the canvas: a narrow window letterboxes instead).
    pub(in crate::menu) fn for_width(win_w: f32) -> Self {
        let win_w = win_w.max(CW);
        Geom {
            l: (CW - win_w) / 2.0 + MARGIN,
            w: win_w - 2.0 * MARGIN,
            compact: false,
            touch: TOUCH,
        }
    }

    /// The lists' compact rows `h` units tall (`touch_rows`).
    pub(in crate::menu) fn with_touch(self, h: f32) -> Self {
        Geom { touch: h, ..self }
    }

    /// The same panels in the compact sizes, or not.
    pub(in crate::menu) fn sized(self, compact: bool) -> Self {
        Geom { compact, ..self }
    }

    /// `normal`, or `compact` in the compact sizes.
    fn pick<T>(self, normal: T, compact: T) -> T {
        if self.compact {
            compact
        } else {
            normal
        }
    }

    /// A list row's height (the setup and the index).
    pub(in crate::menu) fn row(self) -> f32 {
        self.pick(20.0, self.touch)
    }

    /// An options row's height: the tabs show eight, so never taller than
    /// [`TOUCH`].
    pub(in crate::menu) fn opt_row(self) -> f32 {
        self.pick(20.0, TOUCH)
    }

    /// The top of the status bar.
    pub(in crate::menu) fn status_y(self) -> f32 {
        self.pick(568.0, BAR_Y)
    }

    pub(in crate::menu) fn right(self) -> f32 {
        self.l + self.w
    }

    /// The left panel's width on two-panel screens.
    fn left_w(self) -> f32 {
        (self.w - GAP) / 2.0 - 6.0
    }

    /// The right panel's left edge and width on two-panel screens.
    fn right_panel(self) -> (f32, f32) {
        let lw = self.left_w();
        (self.l + lw + GAP, self.w - lw - GAP)
    }

    /// The top bar's rule, and the status bar's.
    pub(in crate::menu) fn rule(self, y: f32) -> Rect {
        (self.l - 4.0, y, self.w + 8.0, 1.0)
    }

    pub(in crate::menu) fn back(self) -> Rect {
        self.pick(
            (self.l - 4.0, 572.0, 120.0, 22.0),
            (self.l - 4.0, BAR_Y + 1.0, 140.0, TOUCH),
        )
    }

    pub(in crate::menu) fn tab(self, i: usize) -> Rect {
        let w = (self.w - 3.0 * 6.0) / 4.0;
        self.pick(
            (self.l + i as f32 * (TAB_W + 6.0), 44.0, TAB_W, 24.0),
            (self.l + i as f32 * (w + 6.0), TABS_Y, w, TOUCH),
        )
    }

    /// The options' tabs, wider than the setup's for their names.
    pub(in crate::menu) fn opt_tab(self, i: usize) -> Rect {
        // Five compact tabs: GAME is split in two.
        let w = (self.w - 4.0 * 4.0) / 5.0;
        self.pick(
            (self.l + i as f32 * (OPT_TAB_W + 6.0), 44.0, OPT_TAB_W, 24.0),
            (self.l + i as f32 * (w + 4.0), TABS_Y, w, TOUCH),
        )
    }

    /// The main menu's left edge for its entries' text, and a row.
    pub(in crate::menu) fn main_x(self) -> f32 {
        self.l + 40.0
    }

    pub(in crate::menu) fn main_row(self, i: usize) -> Rect {
        // Room left of the text for the focus mark.
        let x = self.main_x() - 24.0;
        self.pick(
            (x, 120.0 + i as f32 * 32.0 - 6.0, 336.0, 28.0),
            // Nine entries fit between the title and the bottom bar.
            (self.l, 36.0 + i as f32 * TOUCH, 360.0, TOUCH),
        )
    }

    /// The main menu's file panel, at the right.
    pub(in crate::menu) fn file_panel(self) -> Rect {
        self.pick(
            (self.right() - 364.0, 112.0, 364.0, 240.0),
            (self.right() - 364.0, 40.0, 364.0, 300.0),
        )
    }

    pub(in crate::menu) fn list(self) -> Rect {
        let w = self.left_w();
        self.pick((self.l, 76.0, w, 392.0), (self.l, BODY_Y, w, 436.0))
    }

    /// The setup list's rows that show at once.
    pub(in crate::menu) fn list_rows(self) -> usize {
        let pad = self.pick(16.0, 4.0);
        ((self.list().3 - pad) / self.row()) as usize
    }

    /// The setup's row `row` of those shown.
    pub(in crate::menu) fn list_row(self, row: usize) -> Rect {
        let l = self.list();
        let (x, y) = self.pick((4.0, 8.0), (2.0, 2.0));
        (
            l.0 + x,
            l.1 + y + row as f32 * self.row(),
            l.2 - 2.0 * x,
            self.row(),
        )
    }

    pub(in crate::menu) fn detail(self) -> Rect {
        let (x, w) = self.right_panel();
        self.pick((x, 76.0, w, 392.0), (x, BODY_Y, w, 214.0))
    }

    pub(in crate::menu) fn budget(self) -> Rect {
        (self.l, 476.0, self.w, 88.0)
    }

    pub(in crate::menu) fn meter(self) -> Rect {
        // Short of DEPLOY by the earnings figure that follows it.
        let room = self.earnings_right() - EARNINGS_W - 12.0 - (self.l + 12.0);
        (
            self.l + 12.0,
            506.0,
            (self.w - 208.0).min(560.0).min(room),
            12.0,
        )
    }

    /// Compact: chip `i` of the three under the detail panel; the third
    /// is wider for its longer name.
    fn chip(self, i: usize) -> Rect {
        let (x, w) = self.right_panel();
        let third = 156.0;
        let cw = (w - third - 2.0 * 6.0) / 2.0;
        let width = if i == 2 { third } else { cw };
        (x + i as f32 * (cw + 6.0), 384.0, width, TOUCH)
    }

    pub(in crate::menu) fn time(self) -> Rect {
        self.pick((self.l + 8.0, 524.0, 160.0, 18.0), self.chip(0))
    }

    /// The plain setup's earnings figure, after the budget meter, ends
    /// here at the latest: left of DEPLOY.
    pub(in crate::menu) fn earnings_right(self) -> f32 {
        self.deploy().0 - 8.0
    }

    pub(in crate::menu) fn tranq(self) -> Rect {
        self.pick((self.l + 176.0, 524.0, 148.0, 18.0), self.chip(1))
    }

    pub(in crate::menu) fn observer(self) -> Rect {
        self.pick((self.l + 332.0, 524.0, 190.0, 18.0), self.chip(2))
    }

    pub(in crate::menu) fn deploy(self) -> Rect {
        let (x, w) = self.right_panel();
        self.pick(
            (self.right() - 172.0, 494.0, 160.0, 56.0),
            (x, 456.0, w, PRIMARY),
        )
    }

    /// The specimen index's list (left) and the focused animal (right).
    pub(in crate::menu) fn index_list(self) -> Rect {
        let w = self.left_w();
        self.pick(
            (self.l, 76.0, w, 484.0),
            (self.l, BODY_Y + TOUCH + 6.0, w, 376.0),
        )
    }

    /// The index's rows that show at once.
    pub(in crate::menu) fn index_rows(self) -> usize {
        // The normal list has the search box and chips above its rows.
        let above = self.pick(72.0, 4.0);
        ((self.index_list().3 - above) / self.row()) as usize
    }

    /// The index's row `row` of those shown.
    pub(in crate::menu) fn index_row(self, row: usize) -> Rect {
        let l = self.index_list();
        let (x, y) = self.pick((4.0, 64.0), (2.0, 2.0));
        (
            l.0 + x,
            l.1 + y + row as f32 * self.row(),
            l.2 - 2.0 * x,
            self.row(),
        )
    }

    /// The index's search box (top of its list; compact: its own row
    /// above both panels), the clear button beside it, and its three filter
    /// chips.
    pub(in crate::menu) fn index_search(self) -> Rect {
        let l = self.index_list();
        self.pick(
            (l.0 + 4.0, l.1 + 8.0, l.2 - 8.0 - 28.0 - 4.0, 22.0),
            (self.l, BODY_Y, 220.0, TOUCH),
        )
    }

    pub(in crate::menu) fn index_clear(self) -> Rect {
        let l = self.index_list();
        self.pick(
            (l.0 + l.2 - 4.0 - 28.0, l.1 + 8.0, 28.0, 22.0),
            (self.l + 224.0, BODY_Y, TOUCH, TOUCH),
        )
    }

    pub(in crate::menu) fn index_chip(self, i: usize) -> Rect {
        let l = self.index_list();
        let w = (l.2 - 8.0 - 2.0 * 4.0) / 3.0;
        let cw = (self.w - 286.0 - 2.0 * 4.0) / 3.0;
        self.pick(
            (l.0 + 4.0 + i as f32 * (w + 4.0), l.1 + 36.0, w, 22.0),
            (self.l + 286.0 + i as f32 * (cw + 4.0), BODY_Y, cw, TOUCH),
        )
    }

    pub(in crate::menu) fn index_detail(self) -> Rect {
        let (x, w) = self.right_panel();
        let list = self.index_list();
        (x, list.1, w, list.3)
    }

    /// A file's picture or 3D specimen and its description (left), and
    /// its facts (right).
    pub(in crate::menu) fn file_pic(self) -> Rect {
        let w = self.left_w();
        self.pick((self.l, 76.0, w, 260.0), (self.l, 40.0, w, 262.0))
    }

    pub(in crate::menu) fn file_text(self) -> Rect {
        let w = self.left_w();
        self.pick((self.l, 344.0, w, 216.0), (self.l, 308.0, w, 230.0))
    }

    pub(in crate::menu) fn file_facts(self) -> Rect {
        let (x, w) = self.right_panel();
        self.pick((x, 76.0, w, 484.0), (x, 40.0, w, 498.0))
    }

    /// Hunter records (left) and the ID panel (right).
    pub(in crate::menu) fn records(self) -> Rect {
        let w = self.left_w();
        self.pick((self.l, 76.0, w, 420.0), (self.l, 40.0, w, 498.0))
    }

    /// The hunter records that show at once.
    pub(in crate::menu) fn record_rows(self) -> usize {
        ((self.records().3 - 38.0) / self.row_of_records()) as usize
    }

    /// A hunter list row's height.
    pub(in crate::menu) fn row_of_records(self) -> f32 {
        self.pick(28.0, self.touch)
    }

    /// The hunter list's row `row` of those shown.
    pub(in crate::menu) fn record_row(self, row: usize) -> Rect {
        let r = self.records();
        let h = self.row_of_records();
        (
            r.0 + 6.0,
            r.1 + 34.0 + row as f32 * h,
            r.2 - 12.0,
            h - self.pick(4.0, 0.0),
        )
    }

    pub(in crate::menu) fn id_panel(self) -> Rect {
        let (x, w) = self.right_panel();
        let r = self.records();
        (x, r.1, w, r.3)
    }

    pub(in crate::menu) fn id_field(self) -> Rect {
        let p = self.id_panel();
        self.pick(
            (p.0 + 12.0, 118.0, p.2 - 24.0, 30.0),
            (p.0 + 12.0, 76.0, p.2 - 24.0, 44.0),
        )
    }

    pub(in crate::menu) fn login(self) -> Rect {
        let p = self.id_panel();
        self.pick(
            (p.0 + 12.0, 440.0, 176.0, 44.0),
            (p.0 + 12.0, 378.0, p.2 - 24.0, PRIMARY),
        )
    }

    pub(in crate::menu) fn delete(self) -> Rect {
        let p = self.id_panel();
        self.pick(
            (p.0 + p.2 - 188.0, 440.0, 176.0, 44.0),
            (p.0 + 12.0, 458.0, p.2 - 24.0, PRIMARY),
        )
    }

    /// A prompt's panel, and its Yes and No buttons.
    pub(in crate::menu) fn prompt_panel(self) -> Rect {
        self.pick((100.0, 90.0, 600.0, 410.0), (60.0, 44.0, 680.0, 474.0))
    }

    pub(in crate::menu) fn yes(self) -> Rect {
        self.pick((220.0, 440.0, 170.0, 44.0), (150.0, 432.0, 240.0, PRIMARY))
    }

    pub(in crate::menu) fn no(self) -> Rect {
        self.pick((410.0, 440.0, 170.0, 44.0), (410.0, 432.0, 240.0, PRIMARY))
    }

    /// The options panel under the tabs, its one wide column, and the
    /// CONTROLS tab's two.
    pub(in crate::menu) fn opt_panel(self) -> Rect {
        let compact_y = TABS_Y + TOUCH;
        self.pick(
            (self.l, 76.0, self.w, 484.0),
            (self.l, compact_y, self.w, BAR_Y - compact_y),
        )
    }

    pub(in crate::menu) fn opt_wide(self) -> Rect {
        let p = self.opt_panel();
        self.pick(
            (self.l + 20.0, 88.0, self.w - 40.0, 464.0),
            (self.l + 20.0, p.1, self.w - 40.0, p.3),
        )
    }

    /// The compact options' rows that show at once.
    pub(in crate::menu) fn opt_rows(self) -> usize {
        (self.opt_wide().3 / self.opt_row()) as usize
    }

    pub(in crate::menu) fn opt_cols(self) -> [Rect; 2] {
        let w = (self.w - 40.0 - 48.0) / 2.0;
        [
            (self.l + 20.0, 88.0, w, 464.0),
            (self.l + 20.0 + w + 48.0, 88.0, w, 464.0),
        ]
    }
}

impl Menu {
    /// The compact lists' row height for this screen.
    fn touch_rows(&self) -> f32 {
        #[cfg(target_os = "android")]
        let dpi = crate::app::screen_dpi();
        #[cfg(not(target_os = "android"))]
        let dpi = None;
        touch_rows(self.canvas().0 / self.pc.resolution_scale(), dpi)
    }

    /// The terminal's geometry for the window as last drawn.
    pub(in crate::menu) fn geom(&self) -> Geom {
        let (s, _, _) = self.canvas();
        let win_w = if self.screen_size.0 == 0 {
            CW
        } else {
            self.screen_size.0 as f32 / s
        };
        let g = Geom::for_width(win_w).sized(self.ui.compact);
        g.with_touch(self.touch_rows())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 4:3 canvas gets the original layout exactly.
    #[test]
    fn design_width_is_the_original_layout() {
        let g = Geom::for_width(CW);
        assert_eq!((g.l, g.w), (16.0, DESIGN_W));
        assert_eq!(g.list(), (16.0, 76.0, 372.0, 392.0));
        assert_eq!(g.detail(), (400.0, 76.0, 384.0, 392.0));
        assert_eq!(g.deploy(), (612.0, 494.0, 160.0, 56.0));
        assert_eq!(g.file_panel(), (420.0, 112.0, 364.0, 240.0));
        assert_eq!(g.opt_cols()[1], (424.0, 88.0, 340.0, 464.0));
        assert_eq!(g.delete(), (596.0, 440.0, 176.0, 44.0));
        assert_eq!((g.list_rows(), g.index_rows()), (18, 20));
        assert_eq!(g.list_row(0), (20.0, 84.0, 364.0, 20.0));
        assert_eq!(g.index_row(0), (20.0, 140.0, 364.0, 20.0));
        assert_eq!(g.record_row(1), (22.0, 138.0, 360.0, 24.0));
        // The field manual's panels sit side by side above the status bar.
        let (pic, text, facts) = (g.file_pic(), g.file_text(), g.file_facts());
        assert!(pic.1 + pic.3 < text.1 && text.1 + text.3 <= 568.0);
        assert!(pic.0 + pic.2 < facts.0 && facts.1 + facts.3 <= 568.0);
        assert_eq!(g.index_detail(), facts);
    }

    #[test]
    fn list_rows_grow_towards_a_finger_on_a_narrow_phone() {
        // 1080 px tall in a 600-unit canvas on a 420 dpi phone: 48 dp is
        // 126 px, 70 units.
        let s = 1080.0 / 600.0;
        assert!((touch_rows(s, Some(420)) - 70.0).abs() < 0.5);
        // A smaller phone hits the ceiling; a tablet and an unknown
        // density keep the base height.
        assert_eq!(touch_rows(0.4, Some(420)), MAX_ROW);
        assert_eq!(touch_rows(1.5, Some(240)), TOUCH);
        assert_eq!(touch_rows(s, None), TOUCH);
        // Taller rows still tile the lists and keep the targets apart.
        let g = Geom::for_width(CW).sized(true).with_touch(MAX_ROW);
        assert!(g.list_rows() >= 5 && g.index_rows() >= 4 && g.record_rows() >= 5);
        let last = g.list_row(g.list_rows() - 1);
        assert!(last.1 + last.3 <= g.list().1 + g.list().3);
        let last = g.index_row(g.index_rows() - 1);
        assert!(last.1 + last.3 <= g.index_list().1 + g.index_list().3);
        assert_eq!(g.opt_rows(), 8);
    }

    fn apart(a: Rect, b: Rect) -> bool {
        a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1
    }

    /// Each compact screen's targets are finger sized, apart and on the
    /// canvas.
    #[test]
    fn compact_targets_are_finger_sized_and_apart() {
        for win in [CW, 1330.0] {
            let g = Geom::for_width(win).sized(true);
            let tabs = |n| (0..n).map(move |i| g.tab(i));
            let screens: [(&str, Vec<Rect>); 7] = [
                (
                    "main",
                    (0..9).map(|i| g.main_row(i)).chain([g.back()]).collect(),
                ),
                (
                    "setup",
                    tabs(4)
                        .chain((0..g.list_rows()).map(|i| g.list_row(i)))
                        .chain([g.time(), g.tranq(), g.observer(), g.deploy(), g.back()])
                        .collect(),
                ),
                (
                    "index",
                    tabs(3)
                        .chain((0..g.index_rows()).map(|i| g.index_row(i)))
                        .chain((0..3).map(|i| g.index_chip(i)))
                        .chain([g.index_search(), g.index_clear(), g.back()])
                        .collect(),
                ),
                (
                    "records",
                    (0..g.record_rows())
                        .map(|i| g.record_row(i))
                        .chain([g.login(), g.delete(), g.back()])
                        .collect(),
                ),
                ("prompt", vec![g.yes(), g.no(), g.back()]),
                (
                    "options",
                    (0..5).map(|i| g.opt_tab(i)).chain([g.back()]).collect(),
                ),
                ("file", vec![g.file_pic(), g.file_text(), g.file_facts()]),
            ];
            for (screen, rects) in screens {
                for (i, &a) in rects.iter().enumerate() {
                    assert!(a.3 >= TOUCH && a.2 >= TOUCH, "{screen} {a:?}");
                    assert!(
                        a.0 >= g.l - 4.0 && a.0 + a.2 <= g.right() + 4.0,
                        "{screen} {a:?}"
                    );
                    assert!(a.1 >= 34.0 && a.1 + a.3 <= CH, "{screen} {a:?}");
                    for &b in &rects[i + 1..] {
                        assert!(apart(a, b), "{screen}: {a:?} {b:?}");
                    }
                }
            }
            assert!(g.deploy().3 >= PRIMARY && g.login().3 >= PRIMARY);
            assert_eq!(g.opt_rows(), 8);
        }
    }

    /// A wide window is filled edge to edge, mirrored about the centre.
    #[test]
    fn wide_window_fills_the_width() {
        let g = Geom::for_width(1600.0);
        assert_eq!(g.l, -400.0 + 16.0);
        assert_eq!(g.l + g.w / 2.0, CW / 2.0);
        let (l, d) = (g.list(), g.detail());
        assert!(l.0 + l.2 < d.0 && d.0 + d.2 <= g.right());
        assert!(g.deploy().0 + g.deploy().2 <= g.right() + 4.0);
    }

    /// A window narrower than the canvas keeps the design layout.
    #[test]
    fn narrow_window_keeps_the_design() {
        assert_eq!(Geom::for_width(500.0), Geom::for_width(CW));
    }

    /// The plain setup's budget line and bar at the design size: each
    /// label stays inside its own box, the earnings figure beside the
    /// account line, and nothing runs into DEPLOY.
    #[test]
    fn the_plain_setup_bar_texts_do_not_overlap() {
        use crate::hud::measure;
        use crate::menu::terminal::draw::{PX, SMALL, TIMES};
        for win in [CW, 1330.0] {
            let g = Geom::for_width(win);
            let widest_time = TIMES
                .iter()
                .map(|t| measure(SMALL, &format!("TIME: {t}  [T]")))
                .fold(0.0, f32::max);
            let mut row = vec![("time", g.time(), widest_time)];
            for (name, r, text) in [
                ("tranq", g.tranq(), "TRANQ: OFF  [Q]"),
                ("observer", g.observer(), "OBSERVER: OFF  [O]"),
            ] {
                row.push((name, r, measure(SMALL, text)));
            }
            for (i, &(name, r, w)) in row.iter().enumerate() {
                assert!(4.0 + w <= r.2, "{win}: {name} text is wider than its box");
                assert!(
                    r.0 + r.2 <= g.deploy().0 - 4.0,
                    "{win}: {name} meets DEPLOY"
                );
                for &(other, o, _) in &row[i + 1..] {
                    assert!(r.0 + r.2 + 4.0 <= o.0, "{win}: {name} meets {other}");
                }
            }
            // The earnings figure follows the meter, short of DEPLOY.
            let m = g.meter();
            let earn = measure(SMALL, "EARNINGS x10.00");
            assert!(m.0 + m.2 + 12.0 + earn <= g.earnings_right(), "{win}");
            // The account line, at its widest typical, stays above them.
            let line = measure(PX, "ACCOUNT 12000   PERMITS -3000   BALANCE 9000");
            assert!(g.l + 12.0 + line <= g.right(), "{win}");
        }
    }
}

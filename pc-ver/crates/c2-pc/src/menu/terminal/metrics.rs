//! Which sizes the terminal's screens use (`geom.rs` holds them): the
//! compact ones on a small screen. Android judges the screen by its
//! density, or the "DHC OS large menu text" option forces them; on the PC
//! it is only the option. The original menus keep their sizes; the
//! Advanced DHC OS UI's stages take the large Back button, trail and
//! chevrons and keep the rest.

use super::geom::{COMPACT_TEXT, TOUCH};
use super::*;

/// Android: a screen whose canvas is less than this many density
/// independent pixels tall is a small one (a normal 20-unit row there is
/// under 23 dp; tablets are taller).
const SMALL_SCREEN_DP: f32 = 700.0;

/// Whether a canvas `px` screen pixels tall on a screen of `dpi` is small
/// (an unknown density counts as a phone's).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn small_screen(px: f32, dpi: Option<u32>) -> bool {
    match dpi.filter(|&d| d > 0) {
        Some(d) => px * 160.0 / (d as f32) < SMALL_SCREEN_DP,
        None => true,
    }
}

impl Menu {
    #[cfg(target_os = "android")]
    fn wants_compact(&self) -> bool {
        // The canvas's height in the window's own pixels: the frame may be
        // drawn smaller (the Resolution option).
        let px = CH * self.canvas().0 / self.pc.resolution_scale();
        // The option forces them on a tablet.
        self.pc.dhc_large_menu != 0 || small_screen(px, crate::app::screen_dpi())
    }

    #[cfg(not(target_os = "android"))]
    fn wants_compact(&self) -> bool {
        self.pc.dhc_large_menu != 0
    }

    /// Takes the sizes for the screen and settings as they are now. The
    /// options keep their tab and row.
    pub(in crate::menu) fn refresh_metrics(&mut self) {
        let compact = self.terminal_style() && self.wants_compact();
        if compact != self.ui.compact {
            self.term_opt_tab = super::option_rows::tab_in(self.term_opt_tab, compact);
            self.ui.compact = compact;
        }
    }

    /// The size text asked for at `px` is drawn at.
    pub(in crate::menu) fn text_size(&self, px: f32) -> f32 {
        if self.ui.compact && !self.prep_shown() {
            px.max(COMPACT_TEXT)
        } else {
            px
        }
    }

    /// Where the Back button is (the status bar's left end; compact, a
    /// button, at the top left over the Advanced UI's stages).
    pub(in crate::menu) fn back_rect(&self) -> Rect {
        let g = self.geom();
        if g.compact && self.prep_shown() {
            (g.l - 4.0, 6.0, 136.0, TOUCH)
        } else {
            g.back()
        }
    }

    /// The top of text `px` tall on row `r`: `normal` units down, compact
    /// centred.
    pub(in crate::menu) fn row_text_y(&self, r: Rect, px: f32, normal: f32) -> f32 {
        if self.ui.compact {
            r.1 + (r.3 - self.text_size(px)) / 2.0
        } else {
            r.1 + normal
        }
    }

    /// `normal` canvas units, or `compact` in the compact sizes.
    pub(in crate::menu) fn sized(&self, normal: f32, compact: f32) -> f32 {
        if self.ui.compact {
            compact
        } else {
            normal
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_screens_are_told_by_their_density() {
        // A phone, a 7-inch handheld, a tablet.
        assert!(small_screen(1080.0, Some(420)));
        assert!(small_screen(1080.0, Some(320)));
        assert!(!small_screen(1200.0, Some(240)));
        assert!(!small_screen(720.0, Some(160)));
        assert!(small_screen(1440.0, None));
        assert!(small_screen(1440.0, Some(0)));
    }
}

//! The terminal's phosphor colours (RGBA), shared by the menus and the
//! hunt's exit prompt.
//!
//! The base is the green phosphor; the other themes turn its hues
//! (`c2_core::dhc::theme`). The warning colours ([`AMBER`], [`RED`]) are the same in every theme.
//!
//! The themed colours are functions named like the constants they were
//! (hence the upper case): they read the chosen theme, set once from the
//! settings by [`set_theme`].
#![allow(non_snake_case)]

use std::sync::atomic::{AtomicU8, Ordering};

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Chooses the theme (`PcSettings::dhc_theme`); a value out of range is the
/// default.
pub(crate) fn set_theme(index: i32) {
    CURRENT.store(c2_core::dhc::theme::clamp(index) as u8, Ordering::Relaxed);
}

/// The chosen theme's index in [`THEMES`].
#[cfg(test)]
pub(crate) fn theme() -> usize {
    usize::from(CURRENT.load(Ordering::Relaxed))
}

const BASE_BG: [f32; 4] = [0.004, 0.024, 0.012, 1.0];
const BASE_PANEL: [f32; 4] = [0.02, 0.094, 0.05, 0.85];
const BASE_LINE: [f32; 4] = [0.07, 0.25, 0.12, 1.0];
const BASE_HI: [f32; 4] = [0.58, 1.0, 0.75, 1.0];
const BASE_MD: [f32; 4] = [0.33, 0.85, 0.54, 1.0];
const BASE_LO: [f32; 4] = [0.17, 0.58, 0.34, 1.0];
const BASE_FAINT: [f32; 4] = [0.09, 0.39, 0.23, 1.0];
const BASE_INV: [f32; 4] = [0.008, 0.078, 0.04, 1.0];

pub(crate) const AMBER: [f32; 4] = [1.0, 0.76, 0.28, 1.0];
pub(crate) const RED: [f32; 4] = [1.0, 0.37, 0.37, 1.0];

/// A base colour in the chosen theme.
pub(crate) fn themed(base: [f32; 4]) -> [f32; 4] {
    let [r, g, b] = c2_core::dhc::theme::rotate(
        [base[0], base[1], base[2]],
        i32::from(CURRENT.load(Ordering::Relaxed)),
    );
    [r, g, b, base[3]]
}

/// A base RGB colour in the chosen theme.
pub(crate) fn themed_rgb(c: [f32; 3]) -> [f32; 3] {
    let [r, g, b, _] = themed([c[0], c[1], c[2], 1.0]);
    [r, g, b]
}

/// `c` with its alpha set to `a`.
pub(crate) fn alpha(c: [f32; 4], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], a]
}

pub(crate) fn BG() -> [f32; 4] {
    themed(BASE_BG)
}
pub(crate) fn PANEL() -> [f32; 4] {
    themed(BASE_PANEL)
}
pub(crate) fn LINE() -> [f32; 4] {
    themed(BASE_LINE)
}
pub(crate) fn HI() -> [f32; 4] {
    themed(BASE_HI)
}
pub(crate) fn MD() -> [f32; 4] {
    themed(BASE_MD)
}
pub(crate) fn LO() -> [f32; 4] {
    themed(BASE_LO)
}
pub(crate) fn FAINT() -> [f32; 4] {
    themed(BASE_FAINT)
}
pub(crate) fn INV() -> [f32; 4] {
    themed(BASE_INV)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The theme is a process-wide setting: one test sets and checks all.
    #[test]
    fn themes_keep_contrast_and_default_is_green() {
        set_theme(0);
        assert_eq!(HI(), BASE_HI);
        for i in 0..crate::menu::THEME_NAMES.len() {
            set_theme(i as i32);
            assert_eq!(theme(), i);
            // Text stays readable on the background.
            let lum = |c: [f32; 4]| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
            assert!(lum(HI()) > lum(BG()) + 0.3, "theme {i}");
        }
        set_theme(99);
        assert_eq!(theme(), 0);
    }
}

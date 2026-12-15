//! The DHC OS terminal's colours on the 3DS (the PC terminal's scheme,
//! without its CRT effects), for the menu's terminal pages, the settings
//! screen and the hunt's exit prompt when the terminal is on.

use std::sync::atomic::{AtomicI32, Ordering};

use crate::draw2d::{Canvas, Rgba};

pub const AMBER: Rgba = [255, 194, 71, 255];
pub const RED: Rgba = [255, 95, 95, 255];

static THEME: AtomicI32 = AtomicI32::new(0);

/// Chooses the colour theme (`Settings::dhc_theme`; see
/// `c2_core::dhc::theme`).
pub fn set_theme(index: i32) {
    THEME.store(c2_core::dhc::theme::clamp(index) as i32, Ordering::Relaxed);
}

/// A base (green) colour in the chosen theme.
pub fn themed([r, g, b, a]: Rgba) -> Rgba {
    let [r, g, b] = c2_core::dhc::theme::rotate_u8([r, g, b], THEME.load(Ordering::Relaxed));
    [r, g, b, a]
}

// The themed colours: functions named like the constants they were, hence
// the upper case.
#[allow(non_snake_case)]
pub fn BG() -> Rgba {
    themed([1, 6, 3, 255])
}
#[allow(non_snake_case)]
pub fn PANEL() -> Rgba {
    themed([5, 24, 13, 255])
}
#[allow(non_snake_case)]
pub fn LINE() -> Rgba {
    themed([18, 64, 31, 255])
}
#[allow(non_snake_case)]
pub fn HI() -> Rgba {
    themed([147, 255, 190, 255])
}
#[allow(non_snake_case)]
pub fn MD() -> Rgba {
    themed([84, 217, 138, 255])
}
#[allow(non_snake_case)]
pub fn LO() -> Rgba {
    themed([43, 148, 87, 255])
}
#[allow(non_snake_case)]
pub fn FAINT() -> Rgba {
    themed([23, 100, 58, 255])
}
#[allow(non_snake_case)]
pub fn INV() -> Rgba {
    themed([2, 20, 10, 255])
}

/// A one-pixel frame around `r`, filled.
pub fn frame(c: &mut Canvas, r: [f32; 4], fill: Rgba, line: Rgba) {
    c.rect(r, line);
    c.rect([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], fill);
}

//! The menus' two looks: the original olive one, and the DinoHunt Corp
//! terminal's phosphor green (the 3DS's `dhc_look.rs` and the PC terminal's
//! `palette.rs` values, copied: the platforms share no drawing code).
//! One [`Theme`] per look; the menu reads it every frame, so the switch
//! applies at once on the TV and the GamePad alike.
use crate::ui::Rgba;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub bg: Rgba,
    pub panel: Rgba,
    /// Frames and rules.
    pub edge: Rgba,
    /// Picks and titles.
    pub gold: Rgba,
    /// Body text.
    pub text: Rgba,
    /// Focus outlines and primary labels.
    pub white: Rgba,
    /// Hints and what is unavailable.
    pub dim: Rgba,
    pub red: Rgba,
    /// A focused button's fill.
    pub focus: Rgba,
    /// Behind the info and list panels.
    pub well: Rgba,
    /// The header bar's gradient.
    pub head_a: Rgba,
    pub head_b: Rgba,
    /// Text drop shadow (alpha 0: none).
    pub shadow: Rgba,
}

/// The original look.
pub const LEGACY: Theme = Theme {
    bg: [16, 22, 16, 255],
    panel: [32, 44, 30, 255],
    edge: [90, 110, 68, 255],
    gold: [240, 200, 70, 255],
    text: [160, 210, 130, 255],
    white: [255, 255, 255, 255],
    dim: [120, 128, 112, 255],
    red: [240, 80, 60, 255],
    focus: [52, 70, 44, 255],
    well: [10, 14, 10, 255],
    head_a: [36, 50, 32, 255],
    head_b: [22, 30, 20, 255],
    shadow: [0, 0, 0, 200],
};

/// DHC OS: accents are the phosphor's bright greens, red marks what is
/// unavailable or wrong, and nothing casts a shadow.
pub const TERMINAL: Theme = Theme {
    bg: [1, 6, 3, 255],
    panel: [5, 24, 13, 255],
    edge: [18, 64, 31, 255],
    gold: [84, 217, 138, 255],
    text: [84, 217, 138, 255],
    white: [147, 255, 190, 255],
    dim: [43, 148, 87, 255],
    red: [255, 95, 95, 255],
    focus: [10, 46, 26, 255],
    well: [2, 12, 6, 255],
    head_a: [5, 24, 13, 255],
    head_b: [1, 6, 3, 255],
    shadow: [0, 0, 0, 0],
};

impl Theme {
    pub const fn pick(terminal: bool) -> &'static Theme {
        if terminal {
            &TERMINAL
        } else {
            &LEGACY
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terminal_has_no_shadow_and_the_legacy_look_does() {
        assert_eq!(Theme::pick(true).shadow[3], 0);
        assert!(Theme::pick(false).shadow[3] > 0);
        assert_ne!(Theme::pick(true).bg, Theme::pick(false).bg);
    }
}

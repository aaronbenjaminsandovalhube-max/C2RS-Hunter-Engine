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
use std::sync::RwLock;

use c2_formats::dhc_theme::{self as slots, Theme};

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The recipe's colour overrides (`_DHC.TXT` `theme` lines); a slot with one
/// is drawn in it, in every theme.
static OVERRIDES: RwLock<Theme> = RwLock::new(Theme::new());

/// Sets the recipe's overrides (`Theme::default()`: none).
pub(crate) fn set_overrides(t: Theme) {
    if let Ok(mut o) = OVERRIDES.write() {
        *o = t;
    }
}

/// Slot `key`'s override as a colour with `alpha`.
fn override_of(key: &str, alpha: f32) -> Option<[f32; 4]> {
    let i = slots::find(key)?;
    let [r, g, b] = OVERRIDES.read().ok()?.get(i)?;
    Some([
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        alpha,
    ])
}

/// Slot `key`'s colour: its override, else `base` in the chosen theme. The
/// alpha stays `base`'s.
fn slot(key: &str, base: [f32; 4]) -> [f32; 4] {
    override_of(key, base[3]).unwrap_or_else(|| themed(base))
}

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

/// The terminal's bright text colour (RGB) in theme `index`, whatever theme
/// is chosen for the menus: the colour the touch buttons are drawn in. The
/// recipe's `hi` override applies, as it does to the terminal.
pub(crate) fn accent(index: i32) -> [f32; 3] {
    match override_of("hi", 1.0) {
        Some([r, g, b, _]) => [r, g, b],
        None => c2_core::dhc::theme::rotate([BASE_HI[0], BASE_HI[1], BASE_HI[2]], index),
    }
}

const BASE_BG: [f32; 4] = [0.004, 0.024, 0.012, 1.0];
const BASE_PANEL: [f32; 4] = [0.02, 0.094, 0.05, 0.85];
const BASE_LINE: [f32; 4] = [0.07, 0.25, 0.12, 1.0];
const BASE_HI: [f32; 4] = [0.58, 1.0, 0.75, 1.0];
const BASE_MD: [f32; 4] = [0.33, 0.85, 0.54, 1.0];
const BASE_LO: [f32; 4] = [0.17, 0.58, 0.34, 1.0];
const BASE_FAINT: [f32; 4] = [0.09, 0.39, 0.23, 1.0];
const BASE_INV: [f32; 4] = [0.008, 0.078, 0.04, 1.0];

const BASE_AMBER: [f32; 4] = [1.0, 0.76, 0.28, 1.0];
const BASE_RED: [f32; 4] = [1.0, 0.37, 0.37, 1.0];
const BASE_DINO: [f32; 4] = [0.45, 0.72, 1.0, 1.0];
const BASE_WHITE: [f32; 4] = [0.93, 0.96, 0.94, 1.0];
const BASE_YELLOW: [f32; 4] = [1.0, 0.86, 0.3, 1.0];
const BASE_ORANGE: [f32; 4] = [1.0, 0.62, 0.2, 1.0];
const BASE_OK: [f32; 4] = [0.25, 0.9, 0.4, 1.0];
const BASE_BUTTON: [f32; 4] = [0.62, 0.13, 0.13, 1.0];
const BASE_BUTTON_HI: [f32; 4] = [0.78, 0.2, 0.2, 1.0];
const BASE_PROBE: [f32; 4] = [0.55, 0.42, 0.08, 1.0];
const BASE_PROBE_HI: [f32; 4] = [0.72, 0.55, 0.12, 1.0];

/// A colour the player's theme does not turn (warnings, names): `base`
/// unless the recipe overrides it.
fn fixed(key: &str, base: [f32; 4]) -> [f32; 4] {
    override_of(key, base[3]).unwrap_or(base)
}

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
    slot("bg", BASE_BG)
}
pub(crate) fn PANEL() -> [f32; 4] {
    slot("panel", BASE_PANEL)
}
pub(crate) fn LINE() -> [f32; 4] {
    slot("line", BASE_LINE)
}
pub(crate) fn HI() -> [f32; 4] {
    slot("hi", BASE_HI)
}
pub(crate) fn MD() -> [f32; 4] {
    slot("md", BASE_MD)
}
pub(crate) fn LO() -> [f32; 4] {
    slot("lo", BASE_LO)
}
pub(crate) fn FAINT() -> [f32; 4] {
    slot("faint", BASE_FAINT)
}
pub(crate) fn INV() -> [f32; 4] {
    slot("inv", BASE_INV)
}

pub(crate) fn AMBER() -> [f32; 4] {
    fixed("amber", BASE_AMBER)
}
pub(crate) fn RED() -> [f32; 4] {
    fixed("red", BASE_RED)
}
pub(crate) fn DINO() -> [f32; 4] {
    fixed("blue", BASE_DINO)
}
pub(crate) fn WHITE() -> [f32; 4] {
    fixed("white", BASE_WHITE)
}
pub(crate) fn YELLOW() -> [f32; 4] {
    fixed("yellow", BASE_YELLOW)
}
pub(crate) fn ORANGE() -> [f32; 4] {
    fixed("orange", BASE_ORANGE)
}
pub(crate) fn OK() -> [f32; 4] {
    fixed("ok", BASE_OK)
}
pub(crate) fn BUTTON() -> [f32; 4] {
    fixed("button", BASE_BUTTON)
}
pub(crate) fn BUTTON_HI() -> [f32; 4] {
    fixed("button_hi", BASE_BUTTON_HI)
}
pub(crate) fn PROBE() -> [f32; 4] {
    fixed("probe", BASE_PROBE)
}
pub(crate) fn PROBE_HI() -> [f32; 4] {
    fixed("probe_hi", BASE_PROBE_HI)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The theme and overrides are process-wide: tests take turns.
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The base colours are the slots' defaults (to a byte).
    #[test]
    fn bases_match_the_slot_defaults() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        set_overrides(Theme::default());
        set_overrides(Theme::default());
        set_theme(0);
        let want = |k: &str| {
            let i = slots::find(k).unwrap_or(0);
            slots::SLOTS[i].default.map(|c| f32::from(c) / 255.0)
        };
        for (k, c) in [
            ("bg", BG()),
            ("panel", PANEL()),
            ("line", LINE()),
            ("hi", HI()),
            ("md", MD()),
            ("lo", LO()),
            ("faint", FAINT()),
            ("inv", INV()),
            ("amber", AMBER()),
            ("red", RED()),
            ("blue", DINO()),
            ("white", WHITE()),
            ("yellow", YELLOW()),
            ("orange", ORANGE()),
            ("ok", OK()),
            ("button", BUTTON()),
            ("button_hi", BUTTON_HI()),
            ("probe", PROBE()),
            ("probe_hi", PROBE_HI()),
        ] {
            for (a, b) in c.iter().zip(want(k)) {
                assert!((a - b).abs() < 0.004, "{k}: {c:?} vs {:?}", want(k));
            }
        }
    }

    #[test]
    fn an_override_wins_in_every_theme_and_keeps_alpha() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        set_overrides(Theme::default());
        let mut t = Theme::default();
        t.set(slots::find("panel").unwrap_or(0), Some([255, 0, 0]));
        t.set(slots::find("red").unwrap_or(0), Some([0, 0, 255]));
        set_overrides(t);
        for i in 0..crate::menu::THEME_NAMES.len() {
            set_theme(i as i32);
            assert_eq!(PANEL(), [1.0, 0.0, 0.0, BASE_PANEL[3]]);
            assert_eq!(RED(), [0.0, 0.0, 1.0, 1.0]);
        }
        set_overrides(Theme::default());
        set_theme(0);
    }

    /// The theme is a process-wide setting: one test sets and checks all.
    #[test]
    fn themes_keep_contrast_and_default_is_green() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        set_overrides(Theme::default());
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

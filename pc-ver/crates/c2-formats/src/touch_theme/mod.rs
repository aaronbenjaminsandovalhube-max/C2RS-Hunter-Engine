//! Touch control themes: the sprite sheet spec, its checks, import and the
//! generated template (shared by the game and the launchers), and the drawn
//! buttons the game falls back to. The GPU side is in `c2-pc`'s
//! `touch_theme`.
//!
//! A theme is a folder `touch-themes/<id>/` in the data folder holding
//! `theme.toml` and `sheet.png`; see `docs/TOUCH-THEMES.md`.

pub mod drawn;
pub mod load;
pub mod spec;
pub mod template;

pub use load::{
    decode_sheet, id_from, import_png, installed, installed_ids, valid_id, validate, Pic, Theme,
    ThemeError,
};
pub use spec::Ctl;

/// The folder under the data folder that holds the themes.
pub const FOLDER: &str = "touch-themes";

/// Which theme a game uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The game's own: the APK's art when the game has it, else drawn.
    Default,
    Theme(String),
}

/// The theme to use: the instance's setting, else the launcher's default for
/// all instances, else [`Choice::Default`]. A setting that names a theme that
/// is not installed counts as unset (the next one is tried).
pub fn resolve(instance: &str, global: &str, installed: &[String]) -> Choice {
    for want in [instance, global] {
        if want == "default" {
            return Choice::Default;
        }
        if !want.is_empty() && installed.iter().any(|i| i == want) {
            return Choice::Theme(want.to_string());
        }
    }
    Choice::Default
}

/// The next choice when cycling: Default, then each installed theme in order,
/// then Default again.
pub fn next(current: &Choice, installed: &[String]) -> Choice {
    match current {
        Choice::Default => installed
            .first()
            .map_or(Choice::Default, |t| Choice::Theme(t.clone())),
        Choice::Theme(id) => installed
            .iter()
            .position(|i| i == id)
            .and_then(|p| installed.get(p + 1))
            .map_or(Choice::Default, |t| Choice::Theme(t.clone())),
    }
}

#[cfg(test)]
mod tests;

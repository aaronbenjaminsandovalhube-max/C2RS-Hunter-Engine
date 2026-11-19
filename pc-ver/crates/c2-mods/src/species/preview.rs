//! A species-registry preview of a recipe (docs/SPECIES-VARIANTS.md D54):
//! what `c2-pc recipe preview` writes for the launcher's Variant manager,
//! computed by the same steps as a build but without writing a game.
//!
//! The preview folder holds `HUNTDAT/SPECIES.TOML` and `HUNTDAT/_RES.TXT`
//! (read by [`super::review::read`]) and [`FILE`], which says whether the
//! preview is complete and why not. A preview that is not complete is never
//! shown as a resolved registry.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::review::Review;

/// The status file in a preview folder.
pub const FILE: &str = "PREVIEW.TOML";

/// What a preview found.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    /// Every source was read and the registry maps onto the game: the
    /// preview is what a build makes.
    pub complete: bool,
    /// The registry's level (`active`, `shadow`, `off`).
    pub registry: String,
    /// Why it is not complete: a source that could not be read, a mapping
    /// mismatch, an answer a build refuses.
    pub problems: Vec<String>,
    /// Worth knowing, the preview still complete: animals whose menu
    /// identity the registry could not decide, answers it could not apply.
    pub warnings: Vec<String>,
    /// The built game's maps: `(number, name)`.
    pub maps: Vec<(u32, String)>,
}

impl Status {
    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string(self).map_err(|e| e.to_string())
    }
}

/// Reads a preview folder: its status and, when it has one, its registry
/// (with the preview's maps).
pub fn read(dir: &Path) -> Result<(Status, Option<Review>), String> {
    let text = std::fs::read_to_string(dir.join(FILE)).map_err(|e| format!("{FILE}: {e}"))?;
    let status: Status = toml::from_str(&text).map_err(|e| format!("{FILE}: {e}"))?;
    let review = super::review::read(&dir.join("HUNTDAT"))?.map(|mut r| {
        r.maps = status.maps.clone();
        r
    });
    Ok((status, review))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_round_trips() {
        let s = Status {
            complete: false,
            registry: "active".into(),
            problems: vec!["source 'x' could not be read".into()],
            warnings: vec!["2 animals unresolved".into()],
            maps: vec![(1, "Area 1".into())],
        };
        let back: Status =
            toml::from_str(&s.to_toml().unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back, s);
    }
}

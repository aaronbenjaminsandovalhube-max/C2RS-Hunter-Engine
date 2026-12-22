//! Which APK each imported animal or weapon was made from. The add-ons'
//! own files don't say, and a shared recipe can't: it is kept here, by the
//! add-on's folder.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{data_dir, Config};
use crate::sources::Title;

/// The APK an add-on was imported from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AddonOrigin {
    /// `sha256:<hex>` of the APK.
    pub apk: String,
    /// Its game (`c2_mods::mobile_base::apk_game_id`).
    pub game_id: String,
}

/// What the launcher knows of where an add-on came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Imported {
    /// From this game's APK.
    From(Title),
    /// By the launcher, from an APK it has no record of: imported before
    /// records were kept.
    Unrecorded,
}

impl Config {
    /// Records `origin` for the import at `out`: each add-on in it, and the
    /// whole folder, which a recipe can also pin as one entry.
    pub fn record_origin(&mut self, out: &Path, addons: &[PathBuf], origin: &AddonOrigin) {
        for dir in addons.iter().map(PathBuf::as_path).chain([out]) {
            self.addon_origins.insert(dir.to_path_buf(), origin.clone());
        }
    }

    /// Whether the add-on in `dir` was imported from an APK, by its record,
    /// else by being in the launcher's folder for such imports.
    pub fn imported(&self, dir: &Path) -> Option<Imported> {
        self.addon_origins
            .get(dir)
            .and_then(|o| Title::from_game_id(&o.game_id))
            .map(Imported::From)
            .or_else(|| {
                dir.starts_with(data_dir().join("mobile"))
                    .then_some(Imported::Unrecorded)
            })
    }
}

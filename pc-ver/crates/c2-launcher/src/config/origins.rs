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
    /// Its file name then, which the add-ons' files quote: the same APK
    /// renamed makes other files.
    pub file: String,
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
    /// Records `origin` for the `addons` imported into `out`, and for the
    /// whole folder, which a recipe can also pin as one entry, unless it
    /// holds another APK's add-ons too.
    pub fn record_origin(&mut self, out: &Path, addons: &[PathBuf], origin: &AddonOrigin) {
        for dir in addons {
            self.addon_origins.insert(dir.clone(), origin.clone());
        }
        let mut inside = std::fs::read_dir(out)
            .into_iter()
            .flat_map(|rd| rd.flatten());
        let mixed = inside.any(|e| {
            let of = self.addon_origins.get(&e.path());
            of.is_some_and(|o| o.apk != origin.apk)
        });
        if !mixed {
            self.addon_origins.insert(out.to_path_buf(), origin.clone());
        }
    }

    /// The record of the add-on in `dir`, if it can be made again there: one
    /// of this launcher's imports, from a game it knows.
    pub fn import_origin(&self, dir: &Path) -> Option<&AddonOrigin> {
        self.addon_origins
            .get(dir)
            .filter(|o| Title::from_game_id(&o.game_id).is_some())
            .filter(|_| dir.starts_with(data_dir().join("mobile")))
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

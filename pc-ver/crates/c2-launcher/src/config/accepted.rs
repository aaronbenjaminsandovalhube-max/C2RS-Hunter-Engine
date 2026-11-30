//! What the player chose to use although it differs from the recipe: the
//! base game ("Use this game anyway") and pinned overlays ("Use this folder
//! anyway"). Each is kept per instance for one folder, apart from
//! [`RecipeUse`], and neither covers the other.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{Config, RecipeUse};

impl Config {
    /// Whether the player accepted `game` for the instance at `path`
    /// although it differs from the recipe's base.
    pub fn base_accepted(&self, path: &Path, game: Option<&Path>) -> bool {
        game.is_some_and(|g| self.accepted_bases.get(path).is_some_and(|a| a == g))
    }

    /// `--accept-base` for c2-pc when the instance's game was accepted.
    pub fn accept_base_args(&self, u: &RecipeUse) -> Vec<String> {
        if self.base_accepted(&u.path, u.game.as_deref()) {
            vec!["--accept-base".into()]
        } else {
            Vec::new()
        }
    }

    /// `--accept-overlay ID` (c2-pc and c2-cook) for each pinned overlay
    /// whose folder in `u` is the one the player accepted.
    pub fn accept_overlay_args(&self, u: &RecipeUse) -> Vec<String> {
        self.accepted_overlays
            .get(&u.path)
            .into_iter()
            .flatten()
            .filter(|(id, dir)| u.folders.get(*id) == Some(*dir))
            .flat_map(|(id, _)| ["--accept-overlay".to_string(), id.clone()])
            .collect()
    }

    /// The overlays accepted for the instance at `path` (id, folder), in
    /// place of those kept before: none clears them.
    pub fn keep_accepted_overlays(&mut self, path: &Path, accepted: BTreeMap<String, PathBuf>) {
        if accepted.is_empty() {
            self.accepted_overlays.remove(path);
        } else {
            self.accepted_overlays.insert(path.to_path_buf(), accepted);
        }
    }
}

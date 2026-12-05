//! Launch protection for pinned overlays (`[[overlays]]`): which folder each
//! is copied from, and which differing ones the player may accept.
//! `c2-pc`, `c2-vr`, the console cooker and the launcher all go by
//! [`Located::overlay_check`]. Add-ons and standalone games have no such
//! override.

use std::path::{Path, PathBuf};

use super::{Located, Recipe};
use crate::pack::find_path;

/// What launch protection finds for a pinned overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayCheck<'a> {
    /// Every listed file is as pinned.
    Matches(&'a Path),
    /// The folder given for it holds a game, with listed files missing or
    /// different (another release, an edited copy): the player may accept it.
    Differs(&'a Path),
    /// Such a folder was found by searching, not given for the entry: it is
    /// not accepted until it is.
    NotGiven(&'a Path),
    /// No folder holding some of its files and a game's rules: never
    /// accepted.
    NotFound,
}

impl Located {
    /// The verdict on a pinned overlay found by [`super::locate_games`] or
    /// [`super::check_folder`].
    pub fn overlay_check(&self) -> OverlayCheck<'_> {
        let Some(root) = self.root.as_deref() else {
            return OverlayCheck::NotFound;
        };
        if self.complete() {
            OverlayCheck::Matches(root)
        } else if !find_path(root, "HUNTDAT/_RES.TXT").is_some_and(|f| f.is_file()) {
            OverlayCheck::NotFound
        } else if self.given {
            OverlayCheck::Differs(root)
        } else {
            OverlayCheck::NotGiven(root)
        }
    }

    /// The folder to copy over the game for this pinned overlay, or why
    /// there is none. `accept` (`--accept-overlay ID`) lets the folder given
    /// for it through although it differs, never any other.
    fn overlay_root(&self, accept: bool) -> Result<&Path, String> {
        let id = &self.id;
        let url = if self.url.is_empty() { "?" } else { &self.url };
        match self.overlay_check() {
            OverlayCheck::Matches(root) => Ok(root),
            OverlayCheck::Differs(root) if accept => Ok(root),
            OverlayCheck::Differs(_) => Err(format!(
                "Overlay '{id}' isn't as the recipe pins it ({} missing, {} different). Use the release it names (get it from {url}), or pass --accept-overlay {id} to use this folder anyway.",
                self.missing.len(),
                self.mismatched.len()
            )),
            OverlayCheck::NotGiven(root) => Err(format!(
                "Overlay '{id}' is missing or doesn't match (get it from {url}). {} was found by searching: to use it anyway, pass --mods {id}=FOLDER and --accept-overlay {id}.",
                root.display()
            )),
            OverlayCheck::NotFound => Err(format!(
                "Overlay '{id}' was not found (get it from {url}). Only a folder with some of its files and a game's HUNTDAT/_RES.TXT can be accepted."
            )),
        }
    }
}

/// The folders to copy over the game for a recipe's pinned overlays, in
/// order, or why the first that can't be used can't. `accepted`: the ids of
/// the overlays the player chose to use although they differ.
pub fn overlay_roots(found: &[Located], accepted: &[String]) -> Result<Vec<PathBuf>, String> {
    found
        .iter()
        .map(|l| {
            l.overlay_root(accepted.contains(&l.id))
                .map(Path::to_path_buf)
        })
        .collect()
}

/// The folders a recipe's game is read from, in order (a later one's files
/// win): `bases`, which is the game and then any `--overlay` folders. When
/// the recipe pins overlays, those take the `--overlay` folders' place: the
/// game, then each as `found` ([`super::locate_games`] of `r.overlays`) and
/// `accepted` allow ([`overlay_roots`]).
pub fn recipe_folders(
    r: &Recipe,
    bases: &[PathBuf],
    found: &[Located],
    accepted: &[String],
) -> Result<Vec<PathBuf>, String> {
    if r.overlays.is_empty() {
        return Ok(bases.to_vec());
    }
    let game = bases.first().ok_or("which game?")?;
    let mut folders = vec![game.clone()];
    folders.extend(overlay_roots(found, accepted)?);
    Ok(folders)
}

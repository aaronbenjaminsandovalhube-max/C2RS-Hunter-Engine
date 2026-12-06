//! Launch protection for pinned overlays (`[[overlays]]`): which folder each
//! is copied from, and which differing ones the player may accept.
//! `c2-pc`, `c2-vr`, the console cooker and the launcher all go by
//! [`Located::overlay_check`]. Add-ons and standalone games have no such
//! override.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{Located, Recipe};
use crate::mobile_base::is_ui_overlay;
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
        // A UI-only overlay (`c2-pc mobile-ui`) carries no `_RES.TXT`: its
        // marker stands for the game's rules. Its listed files are checked
        // by hash like any other, and a file it does not list is a
        // difference too, since every file in it is merged into the game.
        let ui_only = is_ui_overlay(root);
        if self.complete() && !(ui_only && !self.unlisted_files(root).is_empty()) {
            OverlayCheck::Matches(root)
        } else if !ui_only && !find_path(root, "HUNTDAT/_RES.TXT").is_some_and(|f| f.is_file()) {
            OverlayCheck::NotFound
        } else if self.given {
            OverlayCheck::Differs(root)
        } else {
            OverlayCheck::NotGiven(root)
        }
    }

    /// The data files in `root` (lower case, from the game folder) that the
    /// entry does not list.
    pub(super) fn unlisted_files(&self, root: &Path) -> Vec<String> {
        fn walk(dir: &Path, rel: &str, listed: &BTreeSet<String>, out: &mut Vec<String>) {
            let Ok(rd) = std::fs::read_dir(dir) else {
                return;
            };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                let rel = if rel.is_empty() {
                    name
                } else {
                    format!("{rel}/{name}")
                };
                if e.path().is_dir() {
                    walk(&e.path(), &rel, listed, out);
                } else if crate::detect::is_data(&rel) && !listed.contains(&rel) {
                    out.push(rel);
                }
            }
        }
        let listed: BTreeSet<String> = self.ok.keys().map(|k| k.to_ascii_lowercase()).collect();
        let mut out = Vec::new();
        walk(root, "", &listed, &mut out);
        out.sort();
        out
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
            OverlayCheck::Differs(root) => {
                let extra = self.unlisted_files(root).len();
                let extra = if extra > 0 && is_ui_overlay(root) {
                    format!(", {extra} not pinned")
                } else {
                    String::new()
                };
                Err(format!(
                    "Overlay '{id}' isn't as the recipe pins it ({} missing, {} different{extra}). Use the release it names (get it from {url}), or pass --accept-overlay {id} to use this folder anyway.",
                    self.missing.len(),
                    self.mismatched.len()
                ))
            }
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

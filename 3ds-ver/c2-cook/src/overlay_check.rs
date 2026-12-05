//! Launch protection for a recipe's pinned overlays (`[[overlays]]`), by the
//! same check as `c2-pc` and the launcher (`c2_mods::recipe::overlay_roots`).

use std::path::PathBuf;

use anyhow::{anyhow, Result};
use c2_mods::recipe::{locate_games, overlay_roots, Recipe};

/// The folders of `recipe`'s pinned overlays, found in `mods_dirs`, to copy
/// over the game. One that differs is refused unless its id is in
/// `accepted` (`--accept-overlay`) and its folder may be accepted. What
/// differs is said either way.
pub fn folders(
    recipe: &Recipe,
    mods_dirs: &[PathBuf],
    accepted: &[String],
) -> Result<Vec<PathBuf>> {
    let found = locate_games(&recipe.overlays, mods_dirs);
    let differing = || found.iter().filter(|l| !l.complete());
    for l in differing() {
        let at = l
            .root
            .as_ref()
            .map_or_else(|| "not found".to_string(), |p| p.display().to_string());
        eprintln!(
            "overlay '{}' ({at}): {} missing, {} different",
            l.id,
            l.missing.len(),
            l.mismatched.len()
        );
        for p in &l.missing {
            eprintln!("  missing {p}");
        }
        for (p, _, _) in &l.mismatched {
            eprintln!("  different {p}");
        }
    }
    let roots = overlay_roots(&found, accepted).map_err(|why| anyhow!(why))?;
    // Everything that differs got through, so it was accepted.
    for l in differing() {
        eprintln!(
            "overlay '{}': used anyway (--accept-overlay {})",
            l.id, l.id
        );
    }
    Ok(roots)
}

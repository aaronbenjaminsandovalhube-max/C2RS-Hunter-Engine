//! What `c2-vr play` was given ([`PlayArgs`]) and the game folders it loads
//! ([`game_folders`]): the same as `c2-pc play`'s, a recipe's pinned
//! overlays found and checked by `c2_mods::recipe`. No base game check, and
//! no add-ons or standalone games, yet.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Result};
use c2_mods::pack::find_root;
use c2_mods::recipe::{locate_games, recipe_folders, Recipe, MODS_REQUIRED};
use c2_mods::ModError;

/// The options with a value: `c2-pc play`'s and our `--seconds`. As to
/// `c2-pc`, every other option stands on its own.
const VALUE_OPTIONS: &[&str] = &[
    "--accept-overlay",
    "--ambients",
    "--balance",
    "--max-picks",
    "--menu-art",
    "--mobile-survival",
    "--mod",
    "--mods",
    "--overlay",
    "--player",
    "--recipe",
    "--save-instance",
    "--screen",
    "--script",
    "--seconds",
    "--shot",
    "--skip",
    "--standalone",
    "--survival",
    "--survival-modes",
    "--survival-waves",
];

/// The arguments of `play` that VR reads. The other options of `c2-pc play`
/// are passed over.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayArgs {
    /// The game folder: the first argument that is no option or option's
    /// value.
    pub game: Option<PathBuf>,
    /// `--overlay DIR`, in order.
    pub overlays: Vec<PathBuf>,
    /// `--mod DIR`: add-ons.
    pub addons: Vec<PathBuf>,
    /// `--standalone DIR`: standalone games.
    pub standalones: Vec<PathBuf>,
    /// `--recipe FILE` (the first).
    pub recipe: Option<PathBuf>,
    /// `--mods DIR` or `ID=FOLDER`: where the recipe's entries are.
    pub mods: Vec<PathBuf>,
    /// `--accept-overlay ID`: the pinned overlays used although they differ.
    pub accept_overlays: Vec<String>,
    /// `--bounded-flee` (ours: scared animals stay on the map).
    pub bounded_flee: bool,
    /// `--left-handed` (ours: the gun in the left hand).
    pub left_handed: bool,
}

impl PlayArgs {
    /// Reads what follows `play`.
    pub fn parse(args: &[String]) -> Self {
        let mut p = Self::default();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if !a.starts_with("--") {
                p.game.get_or_insert_with(|| a.into());
                continue;
            }
            p.bounded_flee |= a == "--bounded-flee";
            p.left_handed |= a == "--left-handed";
            if !VALUE_OPTIONS.contains(&a.as_str()) {
                continue;
            }
            let Some(v) = it.next() else { break };
            match a.as_str() {
                "--overlay" => p.overlays.push(v.into()),
                "--mod" => p.addons.push(v.into()),
                "--standalone" => p.standalones.push(v.into()),
                "--recipe" => {
                    p.recipe.get_or_insert_with(|| v.into());
                }
                "--mods" => p.mods.push(v.into()),
                "--accept-overlay" => p.accept_overlays.push(v.clone()),
                _ => {}
            }
        }
        p
    }
}

fn has_huntdat(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten().any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("HUNTDAT")
            })
        })
        .unwrap_or(false)
}

/// The game folder `play` loads and the overlays over it (a later one's
/// files win), as `c2-pc play` reads them: the `--overlay` folders, or, for a
/// recipe pinning overlays, those in their place, each found by `--mods` and
/// as pinned unless `--accept-overlay` names it. Prints the game and what it
/// finds of each pinned overlay.
pub fn game_folders(args: &PlayArgs) -> Result<(PathBuf, Vec<PathBuf>)> {
    let Some(game) = &args.game else {
        bail!("c2-vr play GAME: no game folder given");
    };
    if !has_huntdat(game) {
        bail!(
            "{}: no HUNTDAT folder, so not a game folder",
            game.display()
        );
    }
    println!("Game: {}", game.display());
    if let Some(o) = args.overlays.iter().find(|o| !has_huntdat(o)) {
        bail!("overlay {}: no HUNTDAT folder", o.display());
    }
    // `c2-pc play` combines `--standalone` games without reading the recipe.
    let recipe = args.recipe.as_ref().filter(|_| args.standalones.is_empty());
    let pinned = match recipe {
        Some(path) => Some(Recipe::load(path)?).filter(|r| !r.overlays.is_empty()),
        None => None,
    };
    let Some(r) = pinned else {
        return Ok((game.clone(), args.overlays.clone()));
    };
    if args.mods.is_empty() {
        bail!(MODS_REQUIRED);
    }
    let found = locate_games(&r.overlays, &args.mods);
    for line in found
        .iter()
        .flat_map(|l| l.report("overlay", &args.accept_overlays))
    {
        println!("{line}");
    }
    let folders = recipe_folders(
        &r,
        std::slice::from_ref(game),
        &found,
        &args.accept_overlays,
    )
    .map_err(|why| anyhow!(why))?;
    // Each overlay's game data where `c2-pc` reads it, or its refusal.
    let overlays = folders
        .into_iter()
        .skip(1)
        .map(|f| find_root(&f).ok_or(ModError::NoHuntdat(f)))
        .collect::<Result<_, _>>()?;
    Ok((game.clone(), overlays))
}

#[cfg(test)]
#[path = "play_tests.rs"]
mod tests;

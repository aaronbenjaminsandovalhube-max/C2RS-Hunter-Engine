//! The instance's locks on what a hunt shows, blood and the death animation
//! ([`Lock::CONTENT`]): the only settings and instance rules VR reads. `play`
//! builds no pack, so they come from the recipe, and from the
//! `HUNTDAT/_RULES.TXT` of a game already built.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use c2_formats::rules::{self, Lock, Rules};
use c2_mods::recipe::Recipe;

use crate::hunt::find_file;

/// The content locks of the game in `huntdat` (the first with a rules file
/// counts) with those of `recipe` over them. An unreadable recipe is an
/// error: playing on could leave out a lock it holds.
pub fn content_locks(huntdat: &[PathBuf], recipe: Option<&Path>) -> Result<Rules> {
    let file = huntdat
        .iter()
        .find_map(|d| find_file(d, rules::PATH.trim_start_matches("HUNTDAT/")));
    let mut locks = match file {
        Some(p) => {
            let bytes = std::fs::read(&p).with_context(|| format!("reading {}", p.display()))?;
            Rules::parse(&bytes).locks
        }
        None => Vec::new(),
    };
    if let Some(path) = recipe {
        let own = Recipe::load(path)?.settings.rules.locks.list();
        locks.retain(|(l, _)| !own.iter().any(|(o, _)| o == l));
        locks.extend(own);
    }
    locks.retain(|&(l, _)| Lock::is_content(l));
    locks.sort();
    Ok(Rules {
        locks,
        ..Rules::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locks_come_from_the_recipe_and_a_built_game() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("c2-vr-rules-{}", std::process::id()));
        let huntdat = dir.join("HUNTDAT");
        std::fs::create_dir_all(&huntdat)?;
        let games = [huntdat.clone()];
        assert!(content_locks(&games, None)?.is_empty());

        let recipe = dir.join("r.toml");
        std::fs::write(
            &recipe,
            "[recipe]\nid = \"r\"\nbase = \"c2-vanilla\"\n\
             [settings.rules.locks]\nblood = false\nteleport = true\n",
        )?;
        let r = content_locks(&games, Some(&recipe))?;
        assert_eq!(r.locks, [(Lock::Blood, 0)], "no other lock is taken");

        // A built game's rules file; the recipe's value goes over it.
        std::fs::write(
            huntdat.join("_RULES.TXT"),
            "lock blood 1\nlock death_animation 0\nlock teleport 1\n",
        )?;
        let r = content_locks(&games, None)?;
        assert_eq!(r.locks, [(Lock::Blood, 1), (Lock::DeathAnimation, 0)]);
        let r = content_locks(&games, Some(&recipe))?;
        assert_eq!(r.locks, [(Lock::Blood, 0), (Lock::DeathAnimation, 0)]);

        assert!(content_locks(&games, Some(&dir.join("missing.toml"))).is_err());
        std::fs::write(&recipe, "not = = toml")?;
        assert!(content_locks(&games, Some(&recipe)).is_err());
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}

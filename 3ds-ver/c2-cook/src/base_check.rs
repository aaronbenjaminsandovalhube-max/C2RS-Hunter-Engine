//! Launch protection for packs cooked from a recipe: `--game` must be the
//! base the recipe names (`recipes/bases/*.toml`), by the same check as
//! `c2-pc` and the launcher (`c2_mods::recipe::check_game`).

use std::path::Path;

use anyhow::{anyhow, bail, Result};
use c2_mods::recipe::{check_game, read_base, unreadable_base, GameCheck, Recipe};

/// Refuses `game` (without its overlays) unless it is the base of `recipe`,
/// read from `recipe_path`, or differs from it and `accept` is set. A recipe
/// without a base takes any game.
pub fn check(recipe_path: &Path, recipe: &Recipe, game: &Path, accept: bool) -> Result<()> {
    let (id, name) = (&recipe.recipe.id, &recipe.recipe.base);
    let base =
        read_base(recipe_path, recipe).map_err(|e| anyhow!("{}", unreadable_base(id, &e)))?;
    let Some(base) = base else {
        return Ok(());
    };
    let found = check_game(&base, game)?;
    if let GameCheck::Differs {
        missing,
        mismatched,
    } = &found
    {
        eprintln!(
            "base '{name}': {} missing, {} different",
            missing.len(),
            mismatched.len()
        );
        for p in missing.iter().chain(mismatched).take(10) {
            eprintln!("  {p}");
        }
    }
    if let Some(why) = found.refusal(id, name, accept) {
        bail!("{why}");
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use std::path::{Path, PathBuf};

    use anyhow::Result;

    /// A game whose one data file holds `data`, and a recipe on a base that
    /// lists that file as `sa`; `with_list`: whether `bases/sa.toml` exists.
    fn fixture(name: &str, data: &[u8], with_list: bool) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("c2-cook-base-{name}-{}", std::process::id()));
        let game = dir.join("game");
        std::fs::create_dir_all(game.join("HUNTDAT")).expect("game");
        std::fs::write(game.join("HUNTDAT/X.CAR"), data).expect("file");
        // Rules with nothing in them: enough to merge.
        let rules = "weapons {\n}\ncharacters {\n}\nprices {\n}\n.\n";
        std::fs::write(game.join("HUNTDAT/_RES.TXT"), rules).expect("rules");
        if with_list {
            std::fs::create_dir_all(dir.join("bases")).expect("bases");
            let list = format!(
                "[base]\nid = \"sa\"\n\n[files]\n\"HUNTDAT/X.CAR\" = \"{}\"\n",
                c2_mods::recipe::sha256(b"sa")
            );
            std::fs::write(dir.join("bases/sa.toml"), list).expect("list");
        }
        let recipe = dir.join("sa.toml");
        std::fs::write(&recipe, "[recipe]\nid = \"sa\"\nbase = \"sa\"\n").expect("recipe");
        (dir, recipe, game)
    }

    fn merge(recipe: &Path, game: &Path) -> Result<()> {
        merge_with(recipe, game, false)
    }

    fn merge_with(recipe: &Path, game: &Path, accept_base: bool) -> Result<()> {
        let args = crate::Args {
            recipe: Some(recipe.into()),
            accept_base,
            ..Default::default()
        };
        crate::merged_game(&args, game).map(|_| ())
    }

    fn refusal(result: Result<()>) -> String {
        result.err().map(|e| e.to_string()).unwrap_or_default()
    }

    #[test]
    fn a_recipe_is_not_cooked_over_a_different_game() {
        let (dir, recipe, game) = fixture("differs", b"zz", true);
        let found = refusal(merge(&recipe, &game));
        std::fs::remove_dir_all(&dir).expect("clean");
        assert!(found.contains("1 different"), "{found:?}");
        assert!(found.contains("--accept-base"), "{found:?}");
    }

    #[test]
    fn a_recipe_is_not_cooked_without_its_hash_list() {
        let (dir, recipe, game) = fixture("no-list", b"sa", false);
        let found = refusal(merge(&recipe, &game));
        std::fs::remove_dir_all(&dir).expect("clean");
        assert!(found.contains("bases/sa.toml"), "{found:?}");
    }

    #[test]
    fn a_recipe_is_cooked_over_its_base() {
        let (dir, recipe, game) = fixture("matches", b"sa", true);
        let result = merge(&recipe, &game);
        std::fs::remove_dir_all(&dir).expect("clean");
        result.expect("the base game");
    }

    #[test]
    fn an_accepted_game_is_cooked() {
        let (dir, recipe, game) = fixture("accepted", b"zz", true);
        let result = merge_with(&recipe, &game, true);
        std::fs::remove_dir_all(&dir).expect("clean");
        result.expect("accepted");
    }

    #[test]
    fn accepting_never_covers_a_missing_list_or_another_apk() {
        let (dir, recipe, game) = fixture("never", b"sa", false);
        let no_list = refusal(merge_with(&recipe, &game, true));
        std::fs::create_dir_all(dir.join("bases")).expect("bases");
        let list = "[base]\nid = \"sa\"\napk = \"sha256:00\"\n";
        std::fs::write(dir.join("bases/sa.toml"), list).expect("list");
        let other_apk = refusal(merge_with(&recipe, &game, true));
        std::fs::remove_dir_all(&dir).expect("clean");
        assert!(no_list.contains("bases/sa.toml"), "{no_list:?}");
        assert!(other_apk.contains("APK base"), "{other_apk:?}");
    }
}

//! A combined game is not a base for the add-on merge (C6-F5).
//!
//! An add-on is written against the base game: its `_RES.TXT` entries are
//! read by name, then position, against the game it goes over, and its menu
//! files go by number. In a game combined from standalones, the positions
//! past the base's belong to other games, and only the combine's record
//! ([`crate::standalone::Built`]) says where the base ends. A written folder
//! does not carry that record, so merging over it would replace another
//! game's weapons, animals, pictures and tables. It is refused instead.
//!
//! Overlays are not refused: they are raw copies over the game, by design.

use std::path::{Path, PathBuf};

use c2_formats::res_txt::{c_atoi, ResTxt};

use crate::pack::{find_path, find_root, ModSource};
use crate::ModError;

/// Whether `res` is a combined game's: an animal's model is under the
/// combine's `MODS/<game>/`. (An add-on's own hunter model goes there too,
/// `crate::pack`; hunters have `ai` 0.)
fn is_combined_game(res: &ResTxt) -> bool {
    res.section("characters").is_some_and(|s| {
        s.blocks
            .iter()
            .any(|b| crate::standalone::is_combined(b) && b.get(&["ai"]).map_or(0, c_atoi) != 0)
    })
}

/// The first of `bases` (the game folder and its overlays) that holds a
/// combined game. Each is read on its own, so an overlay laid over one does
/// not hide it. A folder without a readable `_RES.TXT` is not one: the merge
/// itself reports it.
pub(crate) fn find(bases: &[PathBuf]) -> Result<Option<PathBuf>, ModError> {
    for base in bases {
        let Some(file) = find_root(base)
            .as_deref()
            .and_then(|root| find_path(root, "HUNTDAT/_RES.TXT"))
        else {
            continue;
        };
        if is_combined_game(&read(&file)?) {
            return Ok(Some(base.clone()));
        }
    }
    Ok(None)
}

fn read(file: &Path) -> Result<ResTxt, ModError> {
    let data = std::fs::read(file).map_err(crate::io(file))?;
    crate::detect::read_res(&data)
}

/// The refusal for `mods` over the combined game `base`.
pub(crate) fn refusal(base: PathBuf, mods: &[ModSource]) -> ModError {
    ModError::CombinedBase {
        base,
        addons: mods
            .iter()
            .map(|m| format!("`{}`", m.manifest.info.id))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn combined(characters: &str) -> bool {
        let text = format!("characters {{\n{characters}}}\n.\n");
        ResTxt::parse(&text)
            .map(|r| is_combined_game(&r))
            .unwrap_or(false)
    }

    #[test]
    fn only_an_animal_under_mods_marks_a_combined_game() {
        let plain = "{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n}\n";
        // An add-on's own hunter model (`crate::pack`), over a plain base.
        let hunter = "{\n name = 'Hunter (x)'\n ai = 0\n file = 'MODS/x/hunter.car'\n}\n";
        let animal = "{\n name = 'Hadro'\n file = 'MODS/kings/hadro.car'\n ai = 10\n}\n";
        let backslash = "{\n name = 'Hadro'\n file = 'mods\\kings\\hadro.car'\n ai = 10\n}\n";
        assert!(!combined(plain));
        assert!(!combined(&format!("{hunter}{plain}")));
        assert!(combined(&format!("{plain}{animal}")));
        assert!(combined(backslash));
    }
}

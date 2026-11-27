//! A game with others merged into it is not a base for the add-on merge
//! (C6-F5).
//!
//! An add-on is written against the base game: its `_RES.TXT` entries are
//! read by name, then position, against the game it goes over, and its menu
//! files go by number. In a game combined from standalones, or built with
//! add-ons, the positions past the base's belong to those, and only the
//! build knows where the base ends ([`crate::standalone::Built`] for a
//! combine). A written folder does not carry that record, so merging over it
//! would replace another game's or add-on's weapons, animals, pictures and
//! tables. It is refused instead.
//!
//! Overlays are not refused: they are raw copies over the game, by design.

use std::path::{Path, PathBuf};

use c2_formats::res_txt::{c_atoi, ResTxt};

use crate::pack::{find_path, find_root, ModSource, REPORT_FILE};
use crate::ModError;

/// A game folder with others merged into it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedBase {
    pub path: PathBuf,
    /// The add-ons it was built with (its `MERGE_REPORT.md`); empty for a
    /// game combined from standalones.
    pub addons: Vec<String>,
}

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

/// The add-ons a `MERGE_REPORT.md` lists in its load order: ``N. `id` ``
/// lines. Its base layers are listed by name, without the backticks.
fn reported_addons(report: &str) -> Vec<String> {
    report
        .lines()
        .skip_while(|l| l.trim() != "## Load order")
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .filter_map(|l| {
            let (n, rest) = l.split_once(". `")?;
            n.parse::<usize>().ok()?;
            Some(rest.split_once('`')?.0.to_string())
        })
        .collect()
}

/// The first of `bases` (the game folder and its overlays) that has games or
/// add-ons merged into it. Each is read on its own, so an overlay laid over
/// one does not hide it. A folder without a readable `_RES.TXT` is not one:
/// the merge itself reports it.
pub(crate) fn find(bases: &[PathBuf]) -> Result<Option<MergedBase>, ModError> {
    for base in bases {
        let Some(root) = find_root(base) else {
            continue;
        };
        let merged = |addons| {
            Some(MergedBase {
                path: base.clone(),
                addons,
            })
        };
        if let Some(file) = find_path(&root, "HUNTDAT/_RES.TXT") {
            if is_combined_game(&read(&file)?) {
                return Ok(merged(Vec::new()));
            }
        }
        // `materialize` writes the report beside `HUNTDAT`.
        if let Ok(report) = std::fs::read(root.join(REPORT_FILE)) {
            let addons = reported_addons(&String::from_utf8_lossy(&report));
            if !addons.is_empty() {
                return Ok(merged(addons));
            }
        }
    }
    Ok(None)
}

fn read(file: &Path) -> Result<ResTxt, ModError> {
    let data = std::fs::read(file).map_err(crate::io(file))?;
    crate::detect::read_res(&data)
}

fn quoted<'a>(ids: impl Iterator<Item = &'a str>) -> String {
    ids.map(|id| format!("`{id}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The refusal for `mods` over `base`.
pub(crate) fn refusal(base: MergedBase, mods: &[ModSource]) -> ModError {
    let what = if base.addons.is_empty() {
        "a game combined from standalones".to_string()
    } else {
        format!(
            "a game already built with add-ons ({})",
            quoted(base.addons.iter().map(String::as_str))
        )
    };
    ModError::CombinedBase {
        base: base.path,
        what,
        addons: quoted(mods.iter().map(|m| m.manifest.info.id.as_str())),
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
    fn a_report_lists_its_add_ons_not_its_base_layers() {
        let report = "# Merge report\n\n## Load order\n\n0. vanilla\n1. base overlay /games/me\n\
                      2. `spear` \u{2014} Spear (1 file)\n3. `net` \u{2014} Net (1 file)\n\n## Conflicts\n\n\
                      4. `not-a-layer`\n";
        assert_eq!(reported_addons(report), ["spear", "net"]);
        assert!(reported_addons("## Load order\n\n0. vanilla\n").is_empty());
        assert!(reported_addons("1. `loose text`\n").is_empty());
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

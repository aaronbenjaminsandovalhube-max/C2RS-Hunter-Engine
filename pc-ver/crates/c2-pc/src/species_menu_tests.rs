//! The hunt menu of an active build whose recipe moves or leaves out skins
//! (docs/SPECIES-VARIANTS.md D53). Synthetic data only.

use std::path::{Path, PathBuf};

use c2_formats::res_txt::ResTxt;

use crate::mods_cli::SpeciesMode;
use crate::species_identity_tests::{build, fixture, MENU, RES};

/// [`fixture`] with a second menu animal, Raptor, on slot 1, built with
/// `recipe` after its `[recipe]` table.
fn two_animals(name: &str, recipe: &str) -> (PathBuf, PathBuf) {
    let (dir, path, game) = fixture(name);
    let raptor = "{\r\n name = 'Raptor'\r\n file = 'raptor.car'\r\n ai = 13\r\n callNo = 1\r\n\
 spawninfo {\r\n  spawngroup = 0\r\n  spawnratio = 1\r\n }\r\n}\r\n}\r\nprices {";
    let res = RES.replace("}\r\nprices {", raptor);
    let menu = MENU
        .replace(
            "}\r\n}\r\nprices {",
            "}\r\n{\r\n name = 'Raptor'\r\n ai = 13\r\n}\r\n}\r\nprices {",
        )
        .replace("dino = 0\r\n", "dino = 0\r\n dino = 0\r\n");
    let h = game.join("HUNTDAT");
    std::fs::write(h.join("_RES.TXT"), res).expect("res");
    std::fs::write(h.join("_MENU.TXT"), menu).expect("menu");
    std::fs::write(h.join("raptor.car"), b"model").expect("car");
    std::fs::write(&path, format!("[recipe]\nid = \"genesis-like\"\n{recipe}")).expect("recipe");
    let out = dir.join("out");
    build(&path, &game, &out, SpeciesMode::Active);
    (dir, out.join("HUNTDAT"))
}

/// The hunt-menu names the built game's rules hide.
fn hidden(huntdat: &Path) -> Vec<String> {
    let bytes = std::fs::read(huntdat.join("_RULES.TXT")).unwrap_or_default();
    c2_formats::rules::Rules::parse(&bytes).hidden
}

#[test]
fn a_menu_entry_whose_only_skin_is_moved_away_leaves_the_menu() {
    let (dir, huntdat) = two_animals("stays", "");
    assert!(hidden(&huntdat).is_empty(), "nothing moved, nothing hidden");
    let _ = std::fs::remove_dir_all(&dir);

    let moved = "[[settings.species.skin]]\nid = \"base:raptor.car\"\n\
         entry = \"base:menu:stegosaurus\"\n";
    let (dir, huntdat) = two_animals("emptied", moved);
    let res = ResTxt::parse(&std::fs::read_to_string(huntdat.join("_RES.TXT")).expect("res"))
        .expect("parse");
    let raptor = res
        .section("characters")
        .and_then(|s| {
            s.blocks
                .iter()
                .find(|b| b.get(&["file"]) == Some("'raptor.car'"))
        })
        .expect("raptor");
    assert_eq!(
        raptor.get(&["menuSlot"]),
        Some("0"),
        "picked as Stegosaurus"
    );
    assert_eq!(hidden(&huntdat), ["Raptor"]);
    let _ = std::fs::remove_dir_all(&dir);
}

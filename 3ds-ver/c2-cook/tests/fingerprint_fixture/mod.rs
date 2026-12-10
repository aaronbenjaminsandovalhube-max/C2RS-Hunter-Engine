//! One synthetic recipe built by every platform's builder: the PC's test
//! (`c2-pc`, `fingerprint_tests.rs`) and the cooker's (`tests/fingerprint.rs`)
//! both include this file and must get [`EXPECTED`].
//!
//! The recipe has settings that write files into the game and a species
//! answer that adds a spawn group, so a builder that leaves one out differs.
#![allow(clippy::expect_used, dead_code)]

use std::path::{Path, PathBuf};

use c2_formats::obx::{self, Obx};

use super::weapon_fixtures::{game, gun, model, write};

/// The fixture's content fingerprint. It changes when a build writes the
/// recipe's game differently, or when the fingerprint's rules do (then raise
/// `c2_formats::net::PROTOCOL_VERSION`).
pub const EXPECTED: &str = "46489f24a1bf7a91f1a143363de98c5cda47412667a924918d73a0af50025064";

const RES: &str = "weapons {\r\n{\r\n name = 'Pistol'\r\n file = 'pistol.car'\r\n power = 1\r\n\
 shots = 6\r\n reload = 1\r\n}\r\n}\r\n\
spawntable {\r\n spawngroup {\r\n  spawnmin = 1\r\n  spawnmax = 2\r\n }\r\n}\r\n\
characters {\r\n{\r\n name = 'Hunter'\r\n ai = 0\r\n file = 'hunter.car'\r\n}\r\n\
{\r\n name = 'Stegosaurus (F)'\r\n file = 'stego_f.car'\r\n ai = 10\r\n callNo = 0\r\n\
 spawninfo {\r\n  spawngroup = 0\r\n  spawnratio = 0.75\r\n }\r\n}\r\n\
{\r\n name = 'Stegosaurus (M)'\r\n file = 'stego_m.car'\r\n ai = 10\r\n callNo = 0\r\n\
 spawninfo {\r\n  spawngroup = 0\r\n  spawnratio = 0.25\r\n }\r\n}\r\n}\r\n\
prices {\r\n start = 100\r\n area = 0\r\n dino = 0\r\n weapon = 5\r\n}\r\n.\r\n";

const MENU: &str = "weapons {\r\n{\r\n name = 'Pistol'\r\n}\r\n}\r\n\
characters {\r\n{\r\n name = 'Stegosaurus'\r\n ai = 10\r\n}\r\n}\r\n\
prices {\r\n start = 100\r\n area = 0\r\n dino = 0\r\n weapon = 5\r\n}\r\n.\r\n";

const RECIPE: &str = r#"[recipe]
id = "fingerprint"

[settings.behavior.awareness]
enabled = true

[[settings.weapon_restrictions]]
name = "Pistol"
allow_tranq = false

[settings.species]
registry = "active"

[[settings.species.confirm]]
candidate = "base:models/stego_df.car"
species = "base:menu:stegosaurus"
"#;

pub struct Fixture {
    pub game: PathBuf,
    pub recipe: PathBuf,
    /// A phone UI overlay and menu art, as the Android build of an instance
    /// has over the same recipe.
    pub phone_ui: PathBuf,
    /// A player's balance file.
    pub balance: PathBuf,
}

pub fn fixture(root: &Path) -> Fixture {
    let dir = game(
        root,
        "game",
        1,
        &[gun("Pistol", "pistol.car", &[])],
        1,
        &[("pistol.car", 2, 2)],
    );
    write(&dir, "HUNTDAT/_RES.TXT", RES.as_bytes());
    write(&dir, "HUNTDAT/_MENU.TXT", MENU.as_bytes());
    for (file, skin) in [
        ("stego_f.car", 4),
        ("stego_m.car", 5),
        ("MODELS/stego_df.car", 6),
    ] {
        write(&dir, &format!("HUNTDAT/{file}"), &model(skin, 3));
    }
    // The area's side files (no objects of its own, no more models).
    let cells = c2_formats::map::CELLS;
    let grid = Obx {
        objects: vec![c2_formats::map::NO_OBJECT; cells],
        object_height: vec![0; cells],
    };
    write(&dir, "HUNTDAT/AREAS/AREA1.OBX", &obx::write_obx(&grid));
    write(&dir, "HUNTDAT/AREAS/AREA1.RSX", &obx::write_rsx(&[]));

    let phone_ui = root.join("phone-ui");
    write(
        &phone_ui,
        "HUNTDAT/MOBILE/phone-ui.txt",
        b"c2rs-phone-ui 1\n",
    );
    write(&phone_ui, "HUNTDAT/MOBILE/SPRITES.CFG", b"");
    write(&phone_ui, "HUNTDAT/MENU/MENUM.TGA", b"menu art");

    let recipe = root.join("fingerprint.toml");
    std::fs::write(&recipe, RECIPE).expect("recipe");
    let balance = root.join("balance.toml");
    std::fs::write(
        &balance,
        "start = 900\n[[weapons]]\nname = \"Pistol\"\nprice = 99\n",
    )
    .expect("balance");
    Fixture {
        game: dir,
        recipe,
        phone_ui,
        balance,
    }
}

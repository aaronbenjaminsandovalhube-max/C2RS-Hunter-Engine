//! The weapons of a combined game, for the launcher's weapon hands editor:
//! each menu weapon with its model file, the file's `sha256:` (the key
//! `_HANDS.TXT` names a model by) and the rules the game's own `_HANDS.TXT`
//! gives it.
//!
//! The weapons come in the order of the game's menu and are matched to
//! `_RES.TXT`'s definitions as `c2-pc` does (`MenuData::weapon_defs`), so a
//! gun here is the gun the hunt carries and the id is the one `c2-pc` and
//! the VR guns look the rules up by.

use c2_formats::hands::{Hands, Rule, PATH};
use c2_formats::menu_txt::MenuData;
use c2_formats::res_txt::ResTxt;
use c2_vfs::Vfs;

use crate::recipe::sha256;
use crate::ModError;

const RES: &str = "HUNTDAT/_RES.TXT";
const MENU: &str = "HUNTDAT/_MENU.TXT";

/// One weapon of the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandsWeapon {
    /// As the menu names it.
    pub name: String,
    /// The model's file under `HUNTDAT/WEAPONS/`, as `_RES.TXT` gives it
    /// (empty: none).
    pub file: String,
    /// `sha256:<hex>` of the file (none: the game has no such file).
    pub id: Option<String>,
    /// The file's bytes.
    pub bytes: Vec<u8>,
    /// What the game's own `_HANDS.TXT` says of this model.
    pub rules: Vec<Rule>,
    /// Whether that file names the model at all (an entry with no rules
    /// still replaces what is recognised, by `keep all`, or nothing).
    pub named: bool,
}

/// The game's weapons in menu order.
pub fn read(vfs: &Vfs) -> Result<Vec<HandsWeapon>, ModError> {
    let res_text = String::from_utf8_lossy(&vfs.read(RES)?).into_owned();
    let res = ResTxt::parse(&res_text)?;
    let menu = if vfs.resolve(MENU).is_some() {
        ResTxt::parse(&String::from_utf8_lossy(&vfs.read(MENU)?))?
    } else {
        res.clone()
    };
    let menu = MenuData::from_res(&menu);
    let data = res.to_data();
    let hands = if vfs.resolve(PATH).is_some() {
        Hands::parse(&vfs.read(PATH)?)
    } else {
        Hands::default()
    };
    Ok(menu
        .weapons
        .iter()
        .zip(menu.weapon_defs(&data))
        .map(|(w, def)| {
            let file = def
                .and_then(|d| d.file.as_deref())
                .map(str::trim)
                .unwrap_or_default()
                .to_string();
            let bytes = (!file.is_empty())
                .then(|| vfs.read(&format!("HUNTDAT/WEAPONS/{file}")).ok())
                .flatten()
                .unwrap_or_default();
            let id = (!bytes.is_empty()).then(|| sha256(&bytes));
            let (named, rules) = match &id {
                Some(id) => (hands.names(id), hands.rules_for(id).copied().collect()),
                None => (false, Vec::new()),
            };
            HandsWeapon {
                name: w.name.trim().to_string(),
                file,
                id,
                bytes,
                rules,
                named,
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_formats::hands::Part;
    use c2_vfs::MemBackend;

    fn game(files: &[(&str, &[u8])]) -> Vfs {
        let mut layer = MemBackend::new();
        for (path, data) in files {
            layer.insert(path, data.to_vec());
        }
        let mut vfs = Vfs::new();
        vfs.push("game", Box::new(layer));
        vfs
    }

    const RES_TEXT: &[u8] = b"weapons {\n{\n name = 'Rifle'\n file = 'rifle.car'\n}\n\
        {\n name = 'Pistol'\n file = 'PISTOL.CAR'\n}\n\
        {\n name = 'Rifle'\n file = 'rifle2.car'\n}\n\
        {\n name = 'Ghost'\n file = 'missing.car'\n}\n}\n.\n";

    #[test]
    fn weapons_come_in_menu_order_with_the_hash_c2_pc_uses() {
        let vfs = game(&[
            ("HUNTDAT/_RES.TXT", RES_TEXT),
            ("HUNTDAT/WEAPONS/RIFLE.CAR", b"one"),
            ("HUNTDAT/WEAPONS/PISTOL.CAR", b"two"),
            ("HUNTDAT/WEAPONS/RIFLE2.CAR", b"three"),
        ]);
        let list = read(&vfs).unwrap();
        let names: Vec<&str> = list.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(names, ["Rifle", "Pistol", "Rifle", "Ghost"]);
        assert_eq!(list[0].id.as_deref(), Some(sha256(b"one").as_str()));
        assert_eq!(list[2].id.as_deref(), Some(sha256(b"three").as_str()));
        assert_eq!(list[2].file, "rifle2.car", "same-named guns match in order");
        assert_eq!(list[3].id, None, "a missing model has no id");
    }

    #[test]
    fn the_games_own_hands_rules_are_attached() {
        let id = sha256(b"two");
        let hands = format!("model {id}\ndrop piece 4\nmodel sha256:other\nkeep all\n");
        let vfs = game(&[
            ("HUNTDAT/_RES.TXT", RES_TEXT),
            ("HUNTDAT/_HANDS.TXT", hands.as_bytes()),
            ("HUNTDAT/WEAPONS/RIFLE.CAR", b"one"),
            ("HUNTDAT/WEAPONS/PISTOL.CAR", b"two"),
        ]);
        let list = read(&vfs).unwrap();
        assert!(!list[0].named && list[0].rules.is_empty());
        assert!(list[1].named);
        assert_eq!(list[1].rules, [Rule::Drop(Part::Piece(4))]);
    }

    #[test]
    fn a_menu_file_sets_the_order() {
        let menu = b"weapons {\n{\n name = 'Pistol'\n}\n{\n name = 'Rifle'\n}\n}\n.\n";
        let vfs = game(&[
            ("HUNTDAT/_RES.TXT", RES_TEXT),
            ("HUNTDAT/_MENU.TXT", menu),
            ("HUNTDAT/WEAPONS/RIFLE.CAR", b"one"),
            ("HUNTDAT/WEAPONS/PISTOL.CAR", b"two"),
        ]);
        let list = read(&vfs).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(
            (list[0].name.as_str(), list[0].file.as_str()),
            ("Pistol", "PISTOL.CAR")
        );
        assert_eq!(list[1].file, "rifle.car");
    }
}

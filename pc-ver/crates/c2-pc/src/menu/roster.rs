//! The hunt lists: animals, their descriptions, scores and spawn homes.

use super::*;

/// The animals the hunt menu lists: its own (`..first`), the roaming
/// add-ons with "All dinos huntable" on, and those `offered` (aquatics the
/// instance lists). A name in `blocked` (a Field Guide class of Water
/// ambient) is listed only with "All dinos huntable"; a name in `never`
/// (a class of Ambient or Other) is never listed. Filtering never changes
/// an entry's hunt bit or picture number.
pub(super) fn animal_order(
    names: &[String],
    first: usize,
    all: bool,
    offered: impl Fn(usize) -> bool,
    blocked: &[String],
    never: &[String],
) -> Vec<usize> {
    let mut seen = std::collections::HashSet::new();
    names
        .iter()
        .enumerate()
        .filter_map(|(i, name)| {
            let key = name.trim().to_ascii_lowercase();
            let shown = all || (i < first || offered(i)) && !blocked.contains(&key);
            (shown && !never.contains(&key) && seen.insert(key)).then_some(i)
        })
        .collect()
}

/// The lower-cased names of the animals a recipe's Field Guide classes put
/// in any of `classes` (`_GUIDE.TXT`), with the record's name for each of
/// the hunt menu's own slots (`..first`): an empty list without the file.
pub(super) fn class_names(
    huntdat: &Path,
    names: &[String],
    first: usize,
    classes: &[c2_formats::species_reg::GuideClass],
) -> Vec<String> {
    let Some(p) = crate::species_play::active_registry(huntdat) else {
        return Vec::new();
    };
    let classed: Vec<String> = crate::species_play::guide_classes(huntdat, &p)
        .into_iter()
        .filter(|c| classes.contains(&c.class))
        .map(|c| c.animal.trim().to_ascii_lowercase())
        .collect();
    let mut out = classed.clone();
    for (k, n) in names.iter().enumerate().take(first) {
        let record = crate::species_play::menu_animal(&p, k).map(|r| r.trim().to_ascii_lowercase());
        if record.is_some_and(|r| classed.contains(&r)) {
            out.push(n.trim().to_ascii_lowercase());
        }
    }
    out
}

/// The hunt lists: `_MENU.TXT` if the game has one (Modder's Edition
/// Engine), else `_RES.TXT`; see `c2_formats::menu_txt`.
pub fn menu_data(huntdat: &Path) -> Result<MenuData> {
    let src = find_file(huntdat, "_MENU.TXT")
        .or_else(|| find_file(huntdat, "_RES.TXT"))
        .and_then(|p| std::fs::read(p).ok())
        .map(|d| String::from_utf8_lossy(&d).into_owned())
        .unwrap_or_default();
    Ok(MenuData::from_res(&ResTxt::parse(&src)?))
}

/// A dialect game's `_RES.TXT`.
pub fn dialect_res(huntdat: &Path) -> Option<ResTxt> {
    find_file(huntdat, "_RES.TXT")
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|d| ResTxt::parse(&String::from_utf8_lossy(&d)).ok())
        .filter(c2_formats::mee::is_dialect)
}

/// The roaming add-ons' (character, slot): after the menu's own.
pub fn roamer_slots(huntdat: &Path, res: &ResTxt) -> Vec<(usize, usize)> {
    let first = menu_data(huntdat).map_or(0, |m| m.huntables.len());
    c2_core::mee::roamers(res, first)
}

/// Each huntable's `basescore`: its `_RES.TXT` entry (an active species
/// registry's default variant for its slot, else matched by name), with
/// the game's "when picked" changes applied (`overwrite charN`).
pub(super) fn hunt_scores(huntdat: &Path, menu: &MenuData) -> Vec<Option<f32>> {
    let Some(res) = find_file(huntdat, "_RES.TXT")
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|d| ResTxt::parse(&String::from_utf8_lossy(&d)).ok())
    else {
        return vec![None; menu.huntables.len()];
    };
    let chars = res
        .section("characters")
        .map(|s| s.blocks.as_slice())
        .unwrap_or_default();
    let unquote = |v: &str| v.trim().trim_matches('\'').to_ascii_lowercase();
    let registry = crate::species_play::active_registry(huntdat);
    menu.huntables
        .iter()
        .enumerate()
        .map(|(k, h)| {
            let name = h.name.to_ascii_lowercase();
            let b = registry
                .as_ref()
                .and_then(|p| crate::species_play::default_for_slot(p, k))
                .and_then(|i| chars.get(i))
                .or_else(|| {
                    chars
                        .iter()
                        .find(|b| b.get(&["name"]).map(unquote).as_deref() == Some(&name))
                })?;
            let picked = c2_formats::mee::Hunt {
                area: Some(0),
                time: 1,
                picked: Bits::bit(k),
            };
            let b = c2_formats::mee::resolve(b, &picked);
            b.get(&["basescore"]).map(c2_formats::res_txt::c_atof)
        })
        .collect()
}

/// Dialect games: per huntable (menu slot), the areas (index in `maps`)
/// it spawns on when picked; `None` for an original game (all of them).
/// Read once per area with every slot picked.
pub(super) fn hunt_homes(
    huntdat: &Path,
    menu: &MenuData,
    maps: &[PathBuf],
) -> Option<Vec<Vec<usize>>> {
    let res = find_file(huntdat, "_RES.TXT")
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|d| ResTxt::parse(&String::from_utf8_lossy(&d)).ok())?;
    if !c2_formats::mee::is_dialect(&res) {
        return None;
    }
    Some(spawn_homes(&res, menu.huntables.len(), maps))
}

pub(super) fn spawn_homes(res: &ResTxt, slots: usize, maps: &[PathBuf]) -> Vec<Vec<usize>> {
    let mut homes = vec![Vec::new(); slots];
    for (a, map) in maps.iter().enumerate() {
        let stem = map
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let h = c2_formats::mee::Hunt {
            area: c2_formats::mee::area_of(&stem),
            time: 1,
            picked: Bits::ALL,
        };
        let t = c2_formats::mee::Tables::read(res, &h);
        for c in &t.characters {
            if c.spawn.is_empty() && c.packs.is_empty() {
                continue;
            }
            let slot = c2_formats::mee::menu_slot(None, &c.block);
            if let Some(v) = slot.and_then(|n| homes.get_mut(n)) {
                if !v.contains(&a) {
                    v.push(a);
                }
            }
        }
    }
    homes
}

/// Dialect games: per huntable (menu slot; the roaming add-ons by their
/// slot in `roamers`, (character, slot)), the areas (index in `maps`)
/// where it may turn up unpicked: a huntable whose spawn tables, read with
/// nothing picked, spawn it there (a spawn group or pack that places one).
pub(super) fn roam_homes(
    res: &ResTxt,
    slots: usize,
    maps: &[PathBuf],
    roamers: &[(usize, usize)],
) -> Vec<Vec<usize>> {
    let mut homes = vec![Vec::new(); slots];
    let raw = res.section("characters").map_or(&[][..], |s| &s.blocks);
    for (a, map) in maps.iter().enumerate() {
        let stem = map
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let h = c2_formats::mee::Hunt {
            area: c2_formats::mee::area_of(&stem),
            time: 1,
            picked: Bits::NONE,
        };
        let t = c2_formats::mee::Tables::read(res, &h);
        let group = |g: usize| t.spawn_groups.get(g).is_some_and(|g| g.max > 0);
        for (i, c) in t.characters.iter().enumerate() {
            let huntable = c
                .block
                .get(&["ai"])
                .map(c2_formats::res_txt::c_atoi)
                .is_some_and(|ai| ai >= 10);
            let placed = c.spawn.iter().any(|l| l.ratio > 0.0 && group(l.group))
                || c.packs.iter().any(|l| {
                    l.ratio > 0.0
                        && t.pack_groups
                            .get(l.group)
                            .is_some_and(|p| p.max > 0 && p.spawn.iter().any(|s| group(s.group)))
                });
            if !huntable || !placed {
                continue;
            }
            let slot = c2_formats::mee::menu_slot(raw.get(i), &c.block)
                .or_else(|| roamers.iter().find(|r| r.0 == i).map(|r| r.1));
            if let Some(v) = slot.and_then(|n| homes.get_mut(n)) {
                if !v.contains(&a) {
                    v.push(a);
                }
            }
        }
    }
    homes
}

pub(super) fn read_text(dir: Option<&Path>, name: &str) -> Vec<String> {
    dir.and_then(|d| find_file(d, name))
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| {
            String::from_utf8_lossy(&b)
                .lines()
                .map(|l| l.trim_end().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// The huntables' descriptions by slot (`DINOn.TXM`, or `.TXU` for `us`);
/// a missing or blank one is made from its `_MENU.TXT` entry.
pub(super) fn dino_texts(
    huntables: &[c2_formats::menu_txt::MenuItem],
    txt: Option<&Path>,
    us: bool,
) -> Vec<Vec<String>> {
    let ext = if us { "TXU" } else { "TXM" };
    huntables
        .iter()
        .enumerate()
        .map(|(k, d)| {
            let t = read_text(txt, &format!("DINO{}.{ext}", k + 1));
            if c2_formats::menu_txt::is_blank(&t) {
                d.fallback_text(us)
            } else {
                t
            }
        })
        .collect()
}

/// The game's name for the credits (`MOBILE/GAME.TXT`, which the APK
/// conversion writes).
pub(super) fn game_title(huntdat: &Path) -> String {
    find_file(huntdat, "MOBILE")
        .and_then(|d| find_file(&d, "GAME.TXT"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "the mobile game".into())
}

#[cfg(test)]
mod roster_tests {
    use super::{animal_order, spawn_homes};
    use c2_formats::res_txt::ResTxt;

    #[test]
    #[allow(clippy::expect_used)]
    fn an_active_registry_gives_a_menu_name_no_character_has_its_score() {
        // Genesis-like: the menu says "Stegosaurus", the characters
        // "Stegosaurus (F)"/"(M)" (F4): no score line by name.
        let dir = std::env::temp_dir().join(format!("c2rs-scores-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(
            dir.join("_RES.TXT"),
            "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
             {\n name = 'Stegosaurus (F)'\n ai = 10\n callNo = 0\n basescore = 12\n\
             overwrite char0 {\n basescore = 20\n }\n}\n\
             {\n name = 'Stegosaurus (M)'\n ai = 10\n callNo = 0\n basescore = 12\n}\n}\n.\n",
        )
        .expect("res");
        let menu = c2_formats::menu_txt::MenuData::from_res(
            &ResTxt::parse("characters {\n{\n name = 'Stegosaurus'\n ai = 10\n}\n}\n.\n")
                .expect("menu"),
        );
        assert_eq!(super::hunt_scores(&dir, &menu), [None], "today: by name");
        std::fs::write(
            dir.join("SPECIES.TOML"),
            "version = 2\nactive = true\n\n[[sources]]\nid = \"base\"\ndialect = true\n\n\
             [[sources.species]]\nid = \"base:menu:stegosaurus\"\nslot = 0\nname = \"Stegosaurus\"\n\
             default = \"base:stego_f.car\"\nanimal = \"Stegosaurus\"\nmenu_slot = 0\n\n\
             [[sources.species.morphs]]\nid = \"base:menu:stegosaurus/stego\"\nkey = \"stego\"\n\
             key_from = \"file-pattern\"\n\n[[sources.species.morphs.variants]]\n\
             id = \"base:stego_f.car\"\nindex = 1\nsource_index = 1\nname = \"Stegosaurus (F)\"\n\
             file = \"stego_f.car\"\ntoken = 1\n",
        )
        .expect("species");
        // The default variant's score when its slot is picked.
        assert_eq!(super::hunt_scores(&dir, &menu), [Some(20.0)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn spawn_locations_follow_menu_identity_instead_of_source_calls() {
        let res = ResTxt::parse(
            "characters {\n{\n ai = 13\n callNo = 0\n menuSlot = 2\n spawninfo {\n spawngroup = 0\n }\n}\n{\n ai = 13\n callNo = 1\n menuSlot = -1\n spawninfo {\n spawngroup = 0\n }\n}\n}\n.\n",
        )
        .expect("synthetic roster");
        let homes = spawn_homes(&res, 3, &["AREA1.MAP".into(), "AREA2.MAP".into()]);
        assert_eq!(homes, [vec![], vec![], vec![0, 1]]);
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn unpicked_spawns_count_only_groups_that_place_animals() {
        // Slot 0 roams area 2 only; slot 1 has an empty group; a roaming
        // add-on (no slot) roams everywhere; the ambient never counts.
        let res = ResTxt::parse(
            "spawntable {\n spawngroup {\n spawnmin = 1\n spawnmax = 2\n }\n spawngroup {\n spawnmax = 0\n }\n}\n\
             characters {\n\
             {\n ai = 10\n menuSlot = 0\n overwrite area2 {\n spawninfo {\n spawngroup = 0\n spawnratio = 1\n }\n }\n}\n\
             {\n ai = 11\n menuSlot = 1\n spawninfo {\n spawngroup = 1\n spawnratio = 1\n }\n}\n\
             {\n ai = 12\n menuSlot = -1\n spawninfo {\n spawngroup = 0\n spawnratio = 1\n }\n}\n\
             {\n ai = 1\n spawninfo {\n spawngroup = 0\n spawnratio = 1\n }\n}\n\
             }\n.\n",
        )
        .expect("synthetic roster");
        let maps: Vec<std::path::PathBuf> = vec!["AREA1.MAP".into(), "AREA2.MAP".into()];
        let homes = super::roam_homes(&res, 3, &maps, &[(2, 2)]);
        assert_eq!(homes, [vec![1], vec![], vec![0, 1]]);
    }

    #[test]
    fn filtering_and_duplicate_names_keep_the_original_slot_numbers() {
        let names: Vec<_> = [
            "Parasaurolophus",
            "Mobile animal",
            " parasaurolophus ",
            "Suchomimus",
            "Atrociraptor",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        let none = |_: usize| false;
        assert_eq!(animal_order(&names, 3, false, none, &[], &[]), [0, 1]);
        assert_eq!(animal_order(&names, 3, true, none, &[], &[]), [0, 1, 3, 4]);
    }

    #[test]
    fn offered_aquatics_are_listed_without_all_dinos_huntable() {
        let names: Vec<_> = ["Rex", "Raptor", "Moschops", "Fish"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let offered = |i: usize| i == 2;
        assert_eq!(animal_order(&names, 2, false, offered, &[], &[]), [0, 1, 2]);
    }

    #[test]
    fn a_water_ambient_class_blocks_the_listing_unless_all_are_huntable() {
        let names: Vec<_> = ["Rex", "Raptor", "Moschops"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let blocked = ["moschops".to_string(), "rex".to_string()];
        let offered = |i: usize| i == 2;
        assert_eq!(animal_order(&names, 2, false, offered, &blocked, &[]), [1]);
        assert_eq!(
            animal_order(&names, 2, true, offered, &blocked, &[]),
            [0, 1, 2]
        );
    }

    #[test]
    fn an_ambient_or_other_class_is_never_listed() {
        let names: Vec<_> = ["Rex", "Raptor", "Moschops", "Poacher", "Ichth"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let never = ["raptor".to_string(), "poacher".to_string()];
        let water = ["moschops".to_string()];
        let offered = |i: usize| i == 2;
        for all in [false, true] {
            let got = animal_order(&names, 4, all, offered, &water, &never);
            assert!(!got.contains(&1) && !got.contains(&3), "all={all}: {got:?}");
            assert!(got.contains(&0), "a huntable is listed");
            // Water ambient: hidden without "All dinos huntable", listed with.
            assert_eq!(got.contains(&2), all, "all={all}");
        }
    }
}

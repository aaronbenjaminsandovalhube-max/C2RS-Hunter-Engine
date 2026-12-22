//! A recipe's map groups (`[[settings.dhc.map_groups]]`): named sets of
//! maps, "Worlds" to players, usually one modpack's maps. Animals and
//! weapons can be exclusive to a group's maps: on every other map they are
//! hidden (left out of the lists, not marked restricted). Animals and
//! weapons no group claims stay on every map. Maps no group holds are
//! listed under an automatic last World, "Other maps", by the menus.
//!
//! ```toml
//! [[settings.dhc.map_groups]]
//! name = "Anachronous"          # the World's name in the menus
//! color = "#46d9ff"             # the World's hologram (unset: green)
//! game = "anachronous"          # optional: a combined standalone's id (or
//!                               # "base"); its maps join the group
//! maps = ["Vengar Peninsula"]   # more maps: area names or map names (AREA2)
//! animals = ["Velociraptor"]    # exclusive to this group's maps
//! weapons = ["Crossbow"]        # exclusive to this group's maps
//! game_animals = true           # with game: all its huntables exclusive
//! ```
//!
//! Written into `_DHC.TXT` ([`c2_formats::dhc`]) as `group` lines and, on
//! each map outside a group, `hide` lines for that group's exclusives. A
//! map in two groups stays in the first; an item claimed by two groups is
//! the first's; a group left without maps hides nothing (validation warns
//! about all three).

use serde::{Deserialize, Serialize};

use c2_formats::dhc as fmt;

use crate::variants::Resident;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MapGroup {
    pub name: String,
    /// The World's hologram colour, `#rrggbb` (empty: the terminal's green).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// A combined standalone's recipe ID, or `base`: its maps join.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub game: String,
    /// Area names (as the balance editor lists them) or map names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<String>,
    /// Exclusive to the group's maps.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub animals: Vec<String>,
    /// Exclusive to the group's maps.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub weapons: Vec<String>,
    /// With `game`: that game's huntables are exclusive as well.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub game_animals: bool,
}

/// What the build knows about the game the groups are put over.
pub struct Game<'a> {
    /// Each area's name and map name ([`crate::balance::area_maps`]).
    pub maps: &'a [(String, String)],
    /// The hunt menu's animals: `game_animals` keeps to these (ambients and
    /// variants off the menu are never listed, so need no hiding).
    pub menu_animals: &'a [String],
    /// The base and each combined standalone, with their parts' names in
    /// the built game (empty: no standalones combined).
    pub residents: &'a [Resident],
}

/// [`Game`] kept by itself: what the recipe editors hold of a built game,
/// so they resolve the groups as the build does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuiltGame {
    pub maps: Vec<(String, String)>,
    pub menu_animals: Vec<String>,
    pub residents: Vec<Resident>,
}

impl BuiltGame {
    pub fn as_game(&self) -> Game<'_> {
        Game {
            maps: &self.maps,
            menu_animals: &self.menu_animals,
            residents: &self.residents,
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn push_new(list: &mut Vec<String>, name: &str) {
    let name = name.trim();
    if !name.is_empty() && !list.iter().any(|n| same(n, name)) {
        list.push(name.into());
    }
}

/// One group resolved against the game: its map names and exclusives.
#[derive(Debug, Default, PartialEq, Eq)]
struct Resolved {
    name: String,
    color: Option<[u8; 3]>,
    maps: Vec<String>,
    animals: Vec<String>,
    weapons: Vec<String>,
}

impl Game<'_> {
    /// The map name of the area called `name` (its area or map name).
    fn stem(&self, name: &str) -> Option<&str> {
        self.maps
            .iter()
            .find(|(n, m)| same(n, name) || same(m, name))
            .map(|(_, m)| m.as_str())
    }
}

fn resolve(groups: &[MapGroup], g: &Game) -> Vec<Resolved> {
    let mut out: Vec<Resolved> = Vec::new();
    for group in groups.iter().filter(|x| !x.name.trim().is_empty()) {
        let mut r = Resolved {
            name: group.name.trim().into(),
            color: fmt::parse_color(&group.color),
            ..Resolved::default()
        };
        let game = (!group.game.trim().is_empty())
            .then(|| g.residents.iter().find(|x| same(&x.source, &group.game)))
            .flatten();
        let from_game = game
            .into_iter()
            .flat_map(|x| x.areas.iter().map(|(_, m)| m.clone()));
        let listed = group
            .maps
            .iter()
            .filter_map(|m| g.stem(m).map(String::from));
        let taken =
            |m: &str, out: &[Resolved]| out.iter().any(|o| o.maps.iter().any(|x| same(x, m)));
        for m in from_game.chain(listed) {
            if !taken(&m, &out) {
                push_new(&mut r.maps, &m);
            }
        }
        let claimed_animal =
            |a: &str, out: &[Resolved]| out.iter().any(|o| o.animals.iter().any(|x| same(x, a)));
        let game_animals = game
            .filter(|_| group.game_animals)
            .into_iter()
            .flat_map(|x| x.characters.iter().map(|(_, n)| n.as_str()))
            .filter(|n| g.menu_animals.iter().any(|a| same(a, n)));
        for a in group.animals.iter().map(String::as_str).chain(game_animals) {
            if !claimed_animal(a, &out) {
                push_new(&mut r.animals, a);
            }
        }
        for w in &group.weapons {
            if !out.iter().any(|o| o.weapons.iter().any(|x| same(x, w))) {
                push_new(&mut r.weapons, w);
            }
        }
        out.push(r);
    }
    out
}

/// Adds `groups` to `file`: their `group` lines, and on each map outside a
/// group the `hide` lines for its exclusives (on the map's island, made
/// when the rules have none).
pub fn apply(groups: &[MapGroup], g: &Game, file: &mut fmt::Dhc) {
    for r in resolve(groups, g) {
        // A group without maps hides nothing: its exclusives would be
        // offered nowhere.
        let hides = !r.maps.is_empty() && !(r.animals.is_empty() && r.weapons.is_empty());
        let outside = g
            .maps
            .iter()
            .filter(|(_, m)| !r.maps.iter().any(|x| same(x, m)));
        for (_, m) in outside.filter(|_| hides) {
            let i = match file.islands.iter().position(|i| same(&i.area, m)) {
                Some(i) => i,
                None => {
                    file.islands.push(fmt::Island {
                        area: m.clone(),
                        ..fmt::Island::default()
                    });
                    file.islands.len() - 1
                }
            };
            let island = &mut file.islands[i];
            for a in &r.animals {
                push_new(&mut island.hidden_animals, a);
            }
            for w in &r.weapons {
                push_new(&mut island.hidden_weapons, w);
            }
        }
        file.groups.push(fmt::MapGroup {
            name: r.name,
            maps: r.maps,
            color: r.color,
        });
    }
}

/// The animals of `all` that the groups leave on `area` (an area or map
/// name): every one but those exclusive to a group whose maps do not include
/// it. The editors use this to offer only what can appear on a map, so a
/// zone's or mission's list never contradicts the recipe's World rules. The
/// groups are resolved against `g` as [`apply`] does, `game` and
/// `game_animals` included.
pub fn animals_on(groups: &[MapGroup], g: &Game, area: &str, all: &[String]) -> Vec<String> {
    let stem = g.stem(area);
    let mut here = fmt::Island::default();
    for r in resolve(groups, g) {
        let inside = stem.is_some_and(|m| r.maps.iter().any(|x| same(x, m)));
        if !r.maps.is_empty() && !inside {
            here.hidden_animals.extend(r.animals);
        }
    }
    (0..all.len())
        .filter(|&i| !here.hides_animal_at(all, i))
        .map(|i| all[i].clone())
        .collect()
}

/// Validation of the groups' own shape (names are checked against the
/// game with the rest of the recipe's names): `standalones` are the
/// recipe's combined standalones' IDs.
pub fn check(groups: &[MapGroup], standalones: &[&str], warn: &mut impl FnMut(String, String)) {
    let mut maps: Vec<(&str, usize)> = Vec::new();
    let mut animals: Vec<(&str, usize)> = Vec::new();
    let mut weapons: Vec<(&str, usize)> = Vec::new();
    for (i, g) in groups.iter().enumerate() {
        let at = format!("settings.dhc.map_groups[{i}]");
        if g.name.trim().is_empty() {
            warn(
                format!("{at}.name"),
                "a map group needs a name; it is skipped".into(),
            );
        } else if groups[..i].iter().any(|o| same(&o.name, &g.name)) {
            warn(
                format!("{at}.name"),
                format!("{:?} names another map group too", g.name),
            );
        }
        if !g.color.trim().is_empty() && fmt::parse_color(&g.color).is_none() {
            warn(
                format!("{at}.color"),
                format!("{:?} is not a #rrggbb colour; green is used", g.color),
            );
        }
        let game = g.game.trim();
        if !game.is_empty() {
            if standalones.is_empty() {
                warn(
                    format!("{at}.game"),
                    format!("{game:?}: the recipe combines no standalones; list the maps instead"),
                );
            } else if !same(game, crate::variants::BASE)
                && !standalones.iter().any(|s| same(s, game))
            {
                warn(
                    format!("{at}.game"),
                    format!("{game:?} is not one of the recipe's standalones"),
                );
            }
        } else if g.game_animals {
            warn(format!("{at}.game_animals"), "needs `game`; ignored".into());
        }
        if game.is_empty() && g.maps.iter().all(|m| m.trim().is_empty()) {
            warn(format!("{at}.maps"), "the map group has no maps".into());
        }
        for (key, list, seen, what) in [
            ("maps", &g.maps, &mut maps, "is in map group"),
            (
                "animals",
                &g.animals,
                &mut animals,
                "is exclusive to map group",
            ),
            (
                "weapons",
                &g.weapons,
                &mut weapons,
                "is exclusive to map group",
            ),
        ] {
            for (j, n) in list.iter().enumerate() {
                match seen.iter().find(|(x, _)| same(x, n)) {
                    Some((_, k)) if *k != i => warn(
                        format!("{at}.{key}[{j}]"),
                        format!(
                            "{n:?} {what} {:?} already; the first keeps it",
                            groups[*k].name
                        ),
                    ),
                    Some(_) => {}
                    None => seen.push((n.as_str(), i)),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exclusive_animal_is_offered_only_on_its_groups_maps() {
        let s = |l: &[&str]| -> Vec<String> { l.iter().map(|x| x.to_string()).collect() };
        let groups = vec![
            MapGroup {
                name: "Lost".into(),
                maps: s(&["Ravan"]),
                animals: s(&["Rex"]),
                ..MapGroup::default()
            },
            MapGroup {
                name: "Empty".into(),
                animals: s(&["Deer"]),
                ..MapGroup::default()
            },
        ];
        let all = s(&["Rex", "Deer", "Rapt"]);
        let maps = maps();
        let g = Game {
            maps: &maps,
            menu_animals: &all,
            residents: &[],
        };
        assert_eq!(animals_on(&groups, &g, " ravan", &all), all);
        assert_eq!(animals_on(&groups, &g, "area2", &all), all);
        assert_eq!(animals_on(&groups, &g, "Hunt", &all), s(&["Deer", "Rapt"]));
        assert_eq!(
            animals_on(&groups, &g, "Not in this game", &all),
            s(&["Deer", "Rapt"])
        );
        assert_eq!(animals_on(&[], &g, "Hunt", &all), all);
    }

    #[test]
    fn a_games_maps_and_animals_are_offered_as_the_build_allows_them() {
        let all: Vec<String> = ["Rex (Lost)", "Raptor", "Trike", "Deer"]
            .map(String::from)
            .to_vec();
        let game = BuiltGame {
            maps: maps(),
            menu_animals: all.clone(),
            residents: residents(),
        };
        let g = game.as_game();
        let on = |area: &str| animals_on(&groups(), &g, area, &all);
        // Lost A and Lost B join by `game`; its animals by `game_animals`.
        for area in ["Ravan", "Lost A", "Lost B"] {
            assert_eq!(on(area), all, "{area}");
        }
        for area in ["Hunt", "Isle"] {
            assert_eq!(on(area), ["Trike", "Deer"], "{area}");
        }
        // The editors and the built rules agree on every map.
        let mut f = fmt::Dhc::default();
        apply(&groups(), &g, &mut f);
        for (area, stem) in &game.maps {
            let built: Vec<String> = (0..all.len())
                .filter(|&i| f.island(stem).is_none_or(|x| x.allows_animal_at(&all, i)))
                .map(|i| all[i].clone())
                .collect();
            assert_eq!(on(area), built, "{area}");
        }
    }

    fn groups() -> Vec<MapGroup> {
        toml::from_str::<toml::Table>(
            r##"
            [[g]]
            name = "Lost World"
            color = "#46D9FF"
            game = "lost"
            maps = ["Ravan"]
            animals = ["Raptor"]
            weapons = ["Crossbow"]
            game_animals = true
            [[g]]
            name = "Islands"
            maps = ["area4", "Ravan", "Nowhere"]
            animals = ["Raptor", "Trike"]
            [[g]]
            name = " "
            maps = ["area1"]
            color = "teal"
            "##,
        )
        .ok()
        .and_then(|t| t.get("g").cloned())
        .and_then(|v| v.try_into().ok())
        .unwrap_or_else(|| panic!("parse"))
    }

    fn maps() -> Vec<(String, String)> {
        ["Hunt", "Ravan", "Lost A", "Lost B", "Isle"]
            .iter()
            .enumerate()
            .map(|(i, n)| (n.to_string(), format!("area{}", i + 1)))
            .collect()
    }

    fn residents() -> Vec<Resident> {
        vec![Resident {
            source: "lost".into(),
            characters: vec![
                ("Rex".into(), "Rex (Lost)".into()),
                ("Dodo".into(), "Dodo".into()),
            ],
            areas: vec![
                ("area1".into(), "area3".into()),
                ("area2".into(), "area4".into()),
            ],
        }]
    }

    fn built() -> fmt::Dhc {
        let (maps, res) = (maps(), residents());
        let menu = ["Rex (Lost)".to_string(), "Raptor".into(), "Trike".into()];
        let g = Game {
            maps: &maps,
            menu_animals: &menu,
            residents: &res,
        };
        let mut f = fmt::Dhc::default();
        f.islands.push(fmt::Island {
            area: "area1".into(),
            weapons: vec!["Pistol".into()],
            ..fmt::Island::default()
        });
        apply(&groups(), &g, &mut f);
        f
    }

    #[test]
    fn groups_take_their_games_maps_and_the_first_keeps_a_shared_map() {
        let f = built();
        let names: Vec<_> = f
            .groups
            .iter()
            .map(|g| (g.name.as_str(), g.maps.clone()))
            .collect();
        assert_eq!(
            names,
            [
                (
                    "Lost World",
                    vec!["area3".to_string(), "area4".into(), "area2".into()]
                ),
                ("Islands", Vec::new()),
            ],
            "a nameless group is skipped; maps already taken and unknown maps are not added"
        );
        assert!(f.group_of("AREA1").is_none() && f.group_of("area5").is_none());
        assert_eq!(f.groups[0].color, Some([0x46, 0xd9, 0xff]));
        assert_eq!(f.groups[1].color, None, "unset: the menus use green");
    }

    #[test]
    fn exclusives_are_hidden_on_every_other_map_and_free_items_stay() {
        let f = built();
        for m in ["area1", "area5"] {
            let i = f.island(m).unwrap_or_else(|| panic!("{m}"));
            assert!(
                i.hides_animal("raptor") && i.hides_animal("Rex (Lost)"),
                "{m}: {i:?}"
            );
            assert!(i.hides_weapon("Crossbow"), "{m}");
            assert!(!i.hides_animal("Dodo"), "{m}: off the menu, not listed");
            assert!(
                !i.hides_animal("Trike"),
                "{m}: a group without maps hides nothing"
            );
        }
        let a1 = f.island("area1").unwrap_or_else(|| panic!("area1"));
        assert_eq!(a1.weapons, ["Pistol"], "the island's own rules stay");
        for m in ["area2", "area3", "area4"] {
            assert!(
                f.island(m).is_none(),
                "{m}: the group's own maps get no island"
            );
        }
        assert_eq!(fmt::Dhc::parse(f.to_text().as_bytes()), f);
    }

    #[test]
    fn a_recipe_reads_and_saves_its_map_groups_and_play_vanilla_drops_them() {
        let text = r##"
            [recipe]
            id = "groups"
            name = "Groups"
            base = "c2-vanilla"
            [settings.dhc]
            enabled = true
            other_maps_color = "#ffffff"
            [[settings.dhc.map_groups]]
            name = "Lost World"
            color = "#46d9ff"
            game = "lost"
            maps = ["Ravan"]
            animals = ["Raptor"]
            game_animals = true
            [[settings.dhc.map_groups]]
            name = "Plain"
            maps = ["Hunt"]
        "##;
        let r = crate::recipe::Recipe::parse(text).unwrap_or_else(|e| panic!("{e}"));
        let groups = r.settings.dhc.as_ref().map(|d| d.map_groups.clone());
        let groups = groups.unwrap_or_default();
        assert_eq!(groups.len(), 2);
        assert!(groups[0].game_animals && groups[0].game == "lost");
        assert!(!groups[1].game_animals && groups[1].game.is_empty());
        assert_eq!(
            (groups[0].color.as_str(), groups[1].color.as_str()),
            ("#46d9ff", "")
        );
        let d = r.settings.dhc.clone().unwrap_or_default();
        let file = d.to_format(&[]);
        assert_eq!(file.other_color, Some([255, 255, 255]));
        assert_eq!(
            crate::recipe::Recipe::parse(&r.to_toml()).ok(),
            Some(r.clone())
        );
        let vanilla = crate::classic::classic_recipe(&r);
        assert!(
            vanilla.settings.dhc.is_none(),
            "Play Vanilla leaves the DHC rules out, groups too"
        );
    }

    #[test]
    fn check_names_the_problems() {
        let mut w = Vec::new();
        check(&groups(), &[], &mut |k, m| w.push(format!("{k}: {m}")));
        let has = |s: &str| w.iter().any(|x| x.contains(s));
        assert!(has("map_groups[0].game"), "{w:?}");
        assert!(
            has("map_groups[1].maps[1]") && has("map_groups[1].animals[0]"),
            "{w:?}"
        );
        assert!(
            has("map_groups[2].name") && has("map_groups[2].color"),
            "{w:?}"
        );
        let mut w = Vec::new();
        check(&groups(), &["lost"], &mut |k, m| {
            w.push(format!("{k}: {m}"))
        });
        assert!(!w.iter().any(|x| x.contains(".game")), "{w:?}");
    }
}

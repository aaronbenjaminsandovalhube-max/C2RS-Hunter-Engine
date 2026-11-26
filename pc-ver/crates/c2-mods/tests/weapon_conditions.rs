//! C6-F2: a weapon's `overwrite` / `addition` blocks mean in a combined game
//! what they meant in the weapon's own game, through the real combine,
//! leave-out and add-on merge, with synthetic games.
//!
//! Parity is judged as the engine reads a hunt (`mee::resolve`): for every
//! map, time and pick, the combined weapon resolves to the values and file
//! contents its source resolves to. On another game's maps it resolves as
//! the source does on a map none of its conditions name.
#![allow(clippy::expect_used)]

mod weapon_fixtures;

use std::path::{Path, PathBuf};

use c2_formats::bits::Bits;
use c2_formats::mee::{resolve, Hunt};
use c2_formats::res_txt::Block;
use c2_mods::standalone::{add_on_sources, build, leave_out, Ambients, Built, Options, Skip};
use c2_vfs::Vfs;
use weapon_fixtures::*;

/// A weapon definition with conditions: `(header, body)`.
struct Gun {
    name: &'static str,
    file: &'static str,
    conds: &'static [(&'static str, &'static str)],
}

const fn gun(
    name: &'static str,
    file: &'static str,
    conds: &'static [(&'static str, &'static str)],
) -> Gun {
    Gun { name, file, conds }
}

fn definition(g: &Gun) -> String {
    let conds: String = g
        .conds
        .iter()
        .map(|(h, body)| format!(" {h} {{\n  {body}\n }}\n"))
        .collect();
    let plain = weapon(g.name, g.file, "bullet1.tga", 1);
    let open = plain.trim_end().strip_suffix('}').expect("block");
    format!("{open}{conds}}}\n")
}

/// The model files a definition names, its conditions' too.
fn models(g: &Gun) -> Vec<String> {
    std::iter::once(g.file.to_string())
        .chain(
            g.conds
                .iter()
                .filter_map(|(_, body)| Some(body.split('\'').nth(1)?.to_string())),
        )
        .collect()
}

/// A game folder: `areas` maps, two huntables, and `guns`, the first
/// `listed` of them on its menu. Every file's content names the game and the
/// file, so a wrong file never reads as the right one.
fn game(root: &Path, tag: &str, areas: usize, guns: &[Gun], listed: usize) -> PathBuf {
    let dir = root.join(tag);
    let weapons: String = guns.iter().map(definition).collect();
    let member = |n: usize| {
        format!(
            "{{\n name = '{tag} animal {n}'\n file = 'animal{n}.car'\n ai = {}\n callNo = -5\n{LINK}}}\n",
            10 + n
        )
    };
    let area_prices = vec![7; areas];
    let res = format!(
        "weapons {{\n{weapons}}}\ncharacters {{\n{HUNTER}{}{}}}\n{TABLES}{}.\n",
        member(0),
        member(1),
        prices(40, &area_prices, &[1, 2], &vec![0; guns.len()]),
    );
    let names: Vec<&str> = guns[..listed].iter().map(|g| g.name).collect();
    let costs = vec![5; listed];
    let classes = [format!("{tag} one"), format!("{tag} two")];
    let menu = menu(
        &[(&classes[0], 10), (&classes[1], 11)],
        &names,
        &prices(40, &area_prices, &[1, 2], &costs),
    );
    write(
        &dir,
        &[
            ("HUNTDAT/_RES.TXT", res.as_bytes()),
            ("HUNTDAT/_MENU.TXT", menu.as_bytes()),
            ("HUNTDAT/hunter.car", &model()),
            ("HUNTDAT/animal0.car", format!("{tag} 0").as_bytes()),
            ("HUNTDAT/animal1.car", format!("{tag} 1").as_bytes()),
        ],
    );
    for g in guns {
        for f in models(g) {
            let content = format!("{tag} {f}");
            write(
                &dir,
                &[(&format!("HUNTDAT/WEAPONS/{f}"), content.as_bytes())],
            );
        }
    }
    for f in ["bullet1.tga", "chamb1.tga", "shot.car"] {
        let content = format!("{tag} {f}");
        write(
            &dir,
            &[(&format!("HUNTDAT/WEAPONS/{f}"), content.as_bytes())],
        );
    }
    for a in 1..=areas {
        write(&dir, &[(&format!("HUNTDAT/AREAS/AREA{a}.MAP"), b"map")]);
    }
    dir
}

const BASE: &[Gun] = &[
    gun("Pistol", "pistol.car", &[]),
    // `area5` names no base map: in a combined game it must not name
    // another game's.
    gun(
        "Rifle",
        "rifle.car",
        &[
            ("overwrite area2", "file = 'rifle_b.car'"),
            ("overwrite area5", "file = 'rifle_stray.car'"),
        ],
    ),
];

const KINGS: &[Gun] = &[
    gun(
        "Camo",
        "camo.car",
        &[
            ("overwrite area2", "file = 'camo_b.car'"),
            ("overwrite area1 area3", "file = 'camo_c.car'"),
            ("overwrite time2", "file = 'camo_night.car'"),
            ("overwrite area9", "file = 'camo_stray.car'"),
            ("overwrite area3 char1", "shots = 9"),
        ],
    ),
    gun("Tac", "tac.car", &[("addition area3", "shots = 30")]),
    // Not on the menu: defined only.
    gun(
        "Hidden",
        "hidden.car",
        &[("overwrite area3", "file = 'hidden_c.car'")],
    ),
];

const REDUX: &[Gun] = &[gun(
    "Long",
    "long.car",
    &[
        ("overwrite area1", "file = 'long_a.car'"),
        // The engine's `area0` is the tenth map: Redux has two.
        ("overwrite area0", "file = 'long_ten.car'"),
    ],
)];

struct Setup {
    root: PathBuf,
    base: PathBuf,
}

impl Setup {
    fn new(tag: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("c2-weapon-cond-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let base = game(&root, "base", 2, BASE, 2);
        Setup { root, base }
    }

    fn build(&self, games: &[&PathBuf], skip: Vec<Skip>) -> (Built, PathBuf) {
        let out = self.root.join("out");
        let games: Vec<PathBuf> = games.iter().map(|g| (*g).clone()).collect();
        let o = Options {
            ambients: Ambients::Tied,
            skip,
            unlisted: Vec::new(),
        };
        let built = build(std::slice::from_ref(&self.base), &games, &out, &o).expect("build");
        (built, out)
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn vfs(dir: &Path) -> Vfs {
    c2_mods::vanilla(std::slice::from_ref(&dir.to_path_buf())).expect("vfs")
}

fn weapons(v: &Vfs) -> Vec<Block> {
    let res = parse(&v.read("HUNTDAT/_RES.TXT").expect("res"));
    res.section("weapons").expect("weapons").blocks.clone()
}

/// What a hunt reads of weapon `b`: every value, a file key as the file's
/// content.
fn read_in(v: &Vfs, b: &Block, hunt: &Hunt) -> Vec<(String, String)> {
    resolve(b, hunt)
        .entries
        .iter()
        .map(|e| {
            let k = e.key.to_ascii_lowercase();
            let mut value = e.value.trim().trim_matches('\'').to_string();
            if ["file", "pic", "pic1", "picc", "bmodel"].contains(&k.as_str()) {
                value = v.read(&format!("HUNTDAT/WEAPONS/{value}")).map_or_else(
                    |_| format!("missing {value}"),
                    |d| String::from_utf8_lossy(&d).into(),
                );
            }
            (k, value)
        })
        .collect()
}

/// The combined weapon that is `source` weapon `b`: its name and its
/// top-level model's content.
fn combined_index(out: &Vfs, all: &[Block], source: &Vfs, b: &Block) -> usize {
    let top = |v: &Vfs, b: &Block| {
        let hunt = Hunt {
            area: Some(0),
            time: 1,
            picked: Bits::NONE,
        };
        let r = read_in(v, b, &hunt);
        r.into_iter()
            .filter(|(k, _)| k == "name" || k == "file")
            .collect::<Vec<_>>()
    };
    let want = top(source, b);
    let found: Vec<usize> = (0..all.len())
        .filter(|&i| top(out, &all[i]) == want)
        .collect();
    assert_eq!(found.len(), 1, "{want:?}: {found:?}");
    found[0]
}

/// Checks game `dir` in the combined game `out`: its maps are `maps`
/// (source number, combined number), its huntable slots start at `slot0`.
fn check_parity(out: &Path, dir: &Path, maps: &[(u32, u32)], slot0: usize, total: u32) {
    let (out, source) = (vfs(out), vfs(dir));
    let all = weapons(&out);
    for b in &weapons(&source) {
        let c = &all[combined_index(&out, &all, &source, b)];
        let name = b.get(&["name"]).unwrap_or_default();
        for time in 0..=2u8 {
            for pick in [false, true] {
                let picked = |from: usize| {
                    let mut s = Bits::NONE;
                    if pick {
                        s.set(from);
                        s.set(from + 1);
                    }
                    s
                };
                for area in 1..=total {
                    let own = maps.iter().find(|m| m.1 == area).map(|m| m.0);
                    // Elsewhere: a map none of its conditions name, and
                    // none of its animals picked.
                    let want = read_in(
                        &source,
                        b,
                        &Hunt {
                            area: Some(own.unwrap_or(0)),
                            time,
                            picked: if own.is_some() { picked(0) } else { Bits::NONE },
                        },
                    );
                    let got = read_in(
                        &out,
                        c,
                        &Hunt {
                            area: Some(area),
                            time,
                            picked: if own.is_some() {
                                picked(slot0)
                            } else {
                                Bits::NONE
                            },
                        },
                    );
                    assert_eq!(got, want, "{name} area {area} time {time} pick {pick}");
                }
            }
        }
        // The trophy room applies every block, as in its own game.
        let room = Hunt {
            area: None,
            time: 1,
            picked: Bits::NONE,
        };
        assert_eq!(
            read_in(&out, c, &room),
            read_in(&source, b, &room),
            "{name} trophy room"
        );
    }
}

#[test]
fn a_standalones_weapons_resolve_as_in_their_own_game_on_every_map() {
    // The base has two huntables, each game two more.
    for order in [0, 1] {
        let s = Setup::new(&format!("parity{order}"));
        let kings = game(&s.root, "kings", 3, KINGS, 2);
        let redux = game(&s.root, "redux", 2, REDUX, 1);
        let (games, kings_at, redux_at): (_, (u32, usize), (u32, usize)) = if order == 0 {
            ([&kings, &redux], (2, 2), (5, 4))
        } else {
            ([&redux, &kings], (4, 4), (2, 2))
        };
        let (built, out) = s.build(&games, vec![Default::default(); 2]);
        let maps = |at: u32, n: u32| (1..=n).map(|k| (k, at + k)).collect::<Vec<_>>();
        check_parity(&out, &kings, &maps(kings_at.0, 3), kings_at.1, 7);
        check_parity(&out, &redux, &maps(redux_at.0, 2), redux_at.1, 7);
        // The words with nothing to name are reported.
        for word in ["area9", "area0"] {
            assert!(built.report.contains(word), "{}", built.report);
        }
    }
}

#[test]
fn a_base_weapons_stray_word_names_no_other_games_map() {
    let s = Setup::new("base");
    let kings = game(&s.root, "kings", 3, KINGS, 2);
    let (built, out) = s.build(&[&kings], vec![Default::default()]);
    check_parity(&out, &s.base, &[(1, 1), (2, 2)], 0, 5);
    assert!(built.report.contains("area5"), "{}", built.report);
}

#[test]
fn a_left_out_map_takes_its_weapon_words_with_it() {
    let s = Setup::new("skip");
    let kings = game(&s.root, "kings", 3, KINGS, 2);
    let skip = Skip {
        areas: vec![1],
        ..Default::default()
    };
    let (_, out) = s.build(&[&kings], vec![skip]);
    // Its maps 2 and 3 are the combined 3 and 4.
    check_kept(&out, &kings, &[(2, 3), (3, 4)]);
}

/// [`check_parity`] on the kept maps alone: a left-out map's own overrides
/// are not part of the combined game, nor of its trophy room.
fn check_kept(out: &Path, dir: &Path, maps: &[(u32, u32)]) {
    let (out, source) = (vfs(out), vfs(dir));
    let all = weapons(&out);
    for b in &weapons(&source) {
        let c = &all[combined_index(&out, &all, &source, b)];
        for &(own, area) in maps {
            for time in 0..=2u8 {
                let hunt = |area| Hunt {
                    area: Some(area),
                    time,
                    picked: Bits::NONE,
                };
                assert_eq!(
                    read_in(&out, c, &hunt(area)),
                    read_in(&source, b, &hunt(own)),
                    "{:?} area {area} time {time}",
                    b.get(&["name"])
                );
            }
        }
    }
}

#[test]
fn base_parts_left_out_renumber_the_base_weapons_conditions() {
    let s = Setup::new("leaveout");
    let mut v = vfs(&s.base);
    let before = weapons(&v);
    let skip = Skip {
        areas: vec![1],
        ..Default::default()
    };
    let layer = leave_out::layer(&v, &skip).expect("layer").expect("some");
    v.push("(left out)", Box::new(layer));
    let after = weapons(&v);
    for time in 0..=2u8 {
        let hunt = |area| Hunt {
            area: Some(area),
            time,
            picked: Bits::NONE,
        };
        // Map 2 is map 1 now.
        assert_eq!(
            read_in(&v, &after[1], &hunt(1)),
            read_in(&v, &before[1], &hunt(2))
        );
    }
}

#[test]
fn a_weapon_is_shared_only_where_it_behaves_as_its_own() {
    // The base's Pistol, byte for byte, in another game.
    let twin = |s: &Setup, tag: &str, conds: &'static [(&'static str, &'static str)]| {
        let guns = [gun("Pistol", "pistol.car", conds)];
        let dir = game(&s.root, tag, 1, &guns, 1);
        write(&dir, &[("HUNTDAT/WEAPONS/pistol.car", b"base pistol.car")]);
        dir
    };
    // Without conditions it is the base's.
    let s = Setup::new("shared");
    let plain = twin(&s, "plain", &[]);
    let (_, out) = s.build(&[&plain], vec![Default::default()]);
    assert_eq!(weapons(&vfs(&out)).len(), 2);

    // With a condition of its own it keeps its definition.
    let s = Setup::new("owncond");
    let own = twin(&s, "own", &[("overwrite area1", "file = 'own_a.car'")]);
    let (_, out) = s.build(&[&own], vec![Default::default()]);
    let all = weapons(&vfs(&out));
    assert_eq!(all.len(), 3);
    let (out_v, source) = (vfs(&out), vfs(&own));
    for area in 1..=3 {
        let hunt = |area| Hunt {
            area: Some(area),
            time: 1,
            picked: Bits::NONE,
        };
        // The new weapon on its map (combined 3), the base's elsewhere
        // unchanged.
        let source_area = u32::from(area == 3);
        assert_eq!(
            read_in(&out_v, &all[2], &hunt(area)),
            read_in(&source, &weapons(&source)[0], &hunt(source_area)),
            "area {area}"
        );
    }
    assert!(all[0].subs.is_empty(), "the base's is untouched");
}

#[test]
fn a_weapon_with_a_condition_that_holds_on_every_map_is_not_shared() {
    const NIGHT: &[Gun] = &[gun(
        "Pistol",
        "pistol.car",
        &[("overwrite time2", "file = 'pistol_night.car'")],
    )];
    let mut s = Setup::new("night");
    s.base = game(&s.root, "nightbase", 2, NIGHT, 1);
    let plain = game(&s.root, "plain", 1, &[gun("Pistol", "pistol.car", &[])], 1);
    write(
        &plain,
        &[("HUNTDAT/WEAPONS/pistol.car", b"nightbase pistol.car")],
    );
    let (_, out) = s.build(&[&plain], vec![Default::default()]);
    let all = weapons(&vfs(&out));
    assert_eq!(all.len(), 2, "the game's pistol keeps its night look");
    assert!(all[1].subs.is_empty());
}

#[test]
fn an_add_ons_weapon_words_past_the_base_maps_are_inert_over_standalones() {
    const SPEAR: &[Gun] = &[
        gun("Pistol", "pistol.car", &[]),
        BASE_RIFLE,
        gun(
            "Spear",
            "spear.car",
            &[
                ("overwrite area2", "file = 'spear_b.car'"),
                ("overwrite area4", "file = 'spear_d.car'"),
            ],
        ),
    ];
    const BASE_RIFLE: Gun = gun(
        "Rifle",
        "rifle.car",
        &[
            ("overwrite area2", "file = 'rifle_b.car'"),
            ("overwrite area5", "file = 'rifle_stray.car'"),
        ],
    );
    for combined in [true, false] {
        let s = Setup::new(&format!("addon{combined}"));
        let kings = game(&s.root, "kings", 3, KINGS, 2);
        // A copy of the base's files with the Spear added.
        let add = game(&s.root, "base-addon", 2, SPEAR, 3);
        for f in ["pistol.car", "rifle.car", "rifle_b.car", "rifle_stray.car"] {
            let data = format!("base {f}");
            write(&add, &[(&format!("HUNTDAT/WEAPONS/{f}"), data.as_bytes())]);
        }
        let base_res = std::fs::read_to_string(s.base.join("HUNTDAT/_RES.TXT")).expect("res");
        let spear = definition(&SPEAR[2]);
        let res = base_res.replace("}\ncharacters", &format!("{spear}}}\ncharacters"));
        let menu = std::fs::read_to_string(s.base.join("HUNTDAT/_MENU.TXT")).expect("menu");
        let spear_menu = menu_weapon("Spear");
        let menu = menu.replace("}\ncharacters", &format!("{spear_menu}}}\ncharacters"));
        for a in 1..=2 {
            let _ = std::fs::remove_file(add.join(format!("HUNTDAT/AREAS/AREA{a}.MAP")));
        }
        for f in ["animal0.car", "animal1.car", "hunter.car"] {
            let _ = std::fs::remove_file(add.join("HUNTDAT").join(f));
        }
        write(
            &add,
            &[
                ("HUNTDAT/_RES.TXT", res.as_bytes()),
                ("HUNTDAT/_MENU.TXT", menu.as_bytes()),
            ],
        );
        let games: Vec<&PathBuf> = if combined { vec![&kings] } else { vec![] };
        let o = vec![Default::default(); games.len()];
        let (built, out) = s.build(&games, o.clone());
        let v = c2_mods::vanilla(std::slice::from_ref(&out)).expect("vanilla");
        let m = c2_mods::load_mod(&v, &add).expect("add-on");
        let options = Options {
            ambients: Ambients::Tied,
            skip: o,
            unlisted: Vec::new(),
        };
        let pk =
            add_on_sources(&out, vec![m], &built, &options, &Default::default()).expect("add-ons");
        let res = parse(&pk.vfs.read("HUNTDAT/_RES.TXT").expect("res"));
        let ws = &res.section("weapons").expect("weapons").blocks;
        let spear = ws
            .iter()
            .find(|b| b.get(&["name"]).is_some_and(|n| n.contains("Spear")))
            .expect("spear");
        let model = |area| {
            let hunt = Hunt {
                area: Some(area),
                time: 1,
                picked: Bits::NONE,
            };
            read_in(&pk.vfs, spear, &hunt)
                .into_iter()
                .rfind(|(k, _)| k == "file")
                .expect("file")
                .1
        };
        assert_eq!(model(1), "base-addon spear.car", "{combined}");
        assert_eq!(model(2), "base-addon spear_b.car", "{combined}");
        if combined {
            // Map 4 is the standalone's second: not the add-on's.
            assert_eq!(model(4), "base-addon spear.car");
            assert!(
                pk.notes.iter().any(|n| n.contains("area4")),
                "{:?}",
                pk.notes
            );
        } else {
            // Over the base alone the add-on's words stay as written.
            assert_eq!(model(4), "base-addon spear_d.car");
        }
    }
}

//! C1: an add-on's `_MENU.TXT` over a combined game, through the real
//! combine (`standalone::build`) and add-on merge (`add_on_sources`), with
//! synthetic games. A full copy of the base menu with a few edits must
//! change only what it edits: every standalone's licences (grouped ones
//! included), maps, weapons and prices stay, and each licence still picks
//! the characters, and conditional animals, its own game gave it.
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use c2_formats::bits::Bits;
use c2_formats::mee::{self, Hunt};
use c2_formats::menu_txt::MenuData;
use c2_formats::res_txt::{Block, ResTxt};
use c2_mods::standalone::{add_on_sources, build, Ambients, Built, Options};

fn write(root: &Path, files: &[(&str, &[u8])]) {
    for (p, d) in files {
        let p = root.join(p);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, d).expect("write");
    }
}

fn model() -> Vec<u8> {
    use c2_formats::car::{self, Animation, Car};
    use c2_formats::model::{Mesh, Vertex};
    let mut name_raw = [0u8; 32];
    name_raw[..5].copy_from_slice(b"stand");
    car::write(&Car {
        name_raw: [0; 32],
        mesh: Mesh {
            vertices: vec![Vertex {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                owner: 0,
                hide: 0,
            }],
            faces: vec![],
            texture: vec![],
        },
        animations: vec![Animation {
            name_raw,
            kps: 2,
            frames: 1,
            data: vec![0; 3],
        }],
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    })
}

const LINK: &str = " spawninfo {\n  spawngroup = 0\n }\n";
const TABLES: &str = "spawntable {\n spawngroup {\n  spawnmax = 3\n }\n}\n";
const HUNTER: &str = "{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n";

fn weapon(name: &str, file: &str) -> String {
    format!("{{\n name = '{name}'\n file = '{file}'\n power = 1\n}}\n")
}

fn menu_weapon(name: &str) -> String {
    format!("{{\n name = '{name}'\n power = 1\n prec = 1.0\n}}\n")
}

fn licence(name: &str, ai: u32) -> String {
    format!("{{\n name = '{name}'\n ai = {ai}\n smell = 0.2\n}}\n")
}

fn prices(start: i32, areas: &[i32], dinos: &[i32], weapons: &[i32]) -> String {
    let mut s = format!("prices {{\n start = {start}\n");
    for a in areas {
        s += &format!(" area = {a}\n");
    }
    for d in dinos {
        s += &format!(" dino = {d}\n");
    }
    for w in weapons {
        s += &format!(" weapon = {w}\n");
    }
    s + " acces = 0\n}\n"
}

/// The base: a moth (ambient), Raptor and Rex licences, two weapons, two maps.
fn base_res(extra_weapons: &str, extra_chars: &str) -> String {
    format!(
        "weapons {{\n{}{}{extra_weapons}}}\ncharacters {{\n{HUNTER}\
         {{\n name = 'Moth'\n file = 'moth.car'\n ai = 1\n{LINK}}}\n\
         {{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n callNo = 0\n{LINK}}}\n\
         {{\n name = 'Rex'\n file = 'rex.car'\n ai = 18\n callNo = 1\n{LINK}}}\n{extra_chars}}}\n{TABLES}{}.\n",
        weapon("Pistol", "pistol.car"),
        weapon("Rifle", "rifle.car"),
        prices(100, &[10, 20], &[20, 30], &[5, 6]),
    )
}

/// The base menu, or an add-on's copy of it: `chars` and `weapons` are the
/// entries, `p` the prices.
fn menu(chars: &[(&str, u32)], weapons: &[&str], p: &str) -> String {
    let c: String = chars.iter().map(|(n, a)| licence(n, *a)).collect();
    let w: String = weapons.iter().map(|n| menu_weapon(n)).collect();
    format!("weapons {{\n{w}}}\ncharacters {{\n{c}}}\n{p}.\n")
}

fn base_menu() -> String {
    menu(
        &[("Raptor", 10), ("Rex", 11)],
        &["Pistol", "Rifle"],
        &prices(100, &[10, 20], &[20, 30], &[5, 6]),
    )
}

/// A game with grouped licences ("Small Herbivores", "Large Carnivores"):
/// several animals answer each through `overwrite charN { radar = TRUE }`
/// and `callNo = -5`, and one block is another animal when licence 1 is
/// picked on map 2.
fn kings_res() -> String {
    let member = |name: &str, file: &str, ai: u32, slot: u32, extra: &str| {
        format!(
            "{{\n name = '{name}'\n file = '{file}'\n ai = {ai}\n callNo = -5\n{LINK} overwrite char{slot} {{\n  radar = TRUE\n }}\n{extra}}}\n"
        )
    };
    format!(
        "weapons {{\n{}}}\ncharacters {{\n{HUNTER}{}{}{}{}}}\n{TABLES}{}.\n",
        weapon("Camo Pistol", "camo.car"),
        member("Hadro", "hadro.car", 10, 0, ""),
        member("Campto", "campto.car", 10, 0, ""),
        member("Creo", "creo.car", 17, 1, ""),
        member(
            "Procer",
            "procer.car",
            13,
            1,
            " overwrite char1 area2 {\n  name = 'Lusotitan'\n  ai = 22\n }\n"
        ),
        prices(40, &[7, 9], &[0, 600], &[0]),
    )
}

fn kings_menu(small: &str) -> String {
    menu(
        &[(small, 10), ("Large Carnivores", 11)],
        &["Camo Pistol"],
        &prices(40, &[7, 9], &[0, 600], &[0]),
    )
}

struct World {
    root: PathBuf,
    base: PathBuf,
    kings: PathBuf,
    /// A second grouped-licence game whose first licence has the same name
    /// as Kings' ("Small Herbivores").
    twin: PathBuf,
    out: PathBuf,
}

impl World {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("c2-menu-merge-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let base = root.join("base");
        write(
            &base,
            &[
                ("HUNTDAT/_RES.TXT", base_res("", "").as_bytes()),
                ("HUNTDAT/_MENU.TXT", base_menu().as_bytes()),
                ("HUNTDAT/hunter.car", &model()),
                ("HUNTDAT/velo.car", b"raptor"),
                ("HUNTDAT/rex.car", b"rex"),
                ("HUNTDAT/moth.car", b"moth"),
                ("HUNTDAT/AREAS/AREA1.MAP", b"base map 1"),
                ("HUNTDAT/AREAS/AREA2.MAP", b"base map 2"),
            ],
        );
        let game = |folder: &str, small: &str| {
            let d = root.join(folder);
            write(
                &d,
                &[
                    ("HUNTDAT/_RES.TXT", kings_res().as_bytes()),
                    ("HUNTDAT/_MENU.TXT", kings_menu(small).as_bytes()),
                    ("HUNTDAT/hadro.car", b"hadro"),
                    ("HUNTDAT/campto.car", b"campto"),
                    ("HUNTDAT/creo.car", b"creo"),
                    ("HUNTDAT/procer.car", b"procer"),
                    ("HUNTDAT/WEAPONS/camo.car", folder.as_bytes()),
                    ("HUNTDAT/AREAS/AREA1.MAP", b"kings map 1"),
                    ("HUNTDAT/AREAS/AREA2.MAP", b"kings map 2"),
                ],
            );
            d
        };
        let kings = game("kings", "Small Herbivores");
        let twin = game("twin", "Small Herbivores");
        let out = root.join("out");
        World {
            root,
            base,
            kings,
            twin,
            out,
        }
    }

    fn build(&self, games: &[&PathBuf]) -> Built {
        let games: Vec<PathBuf> = games.iter().map(|g| (*g).clone()).collect();
        build(
            std::slice::from_ref(&self.base),
            &games,
            &self.out,
            &options(games.len()),
        )
        .expect("build")
    }

    /// An add-on folder with these files.
    fn addon(&self, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let d = self.root.join(name);
        write(&d, files);
        d
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn options(games: usize) -> Options {
    Options {
        ambients: Ambients::Tied,
        skip: vec![Default::default(); games],
        unlisted: Vec::new(),
    }
}

fn parse(bytes: &[u8]) -> ResTxt {
    ResTxt::parse(&String::from_utf8_lossy(bytes)).expect("parse")
}

/// The written game: its menu and `_RES.TXT`, and the build's notes.
struct Game {
    menu: ResTxt,
    res: ResTxt,
    notes: Vec<String>,
}

impl Game {
    fn offer(&self) -> MenuData {
        MenuData::from_res(&self.menu)
    }

    fn huntables(&self) -> Vec<(String, i32)> {
        self.offer()
            .huntables
            .into_iter()
            .map(|h| (h.name, h.price))
            .collect()
    }

    fn weapons(&self) -> Vec<(String, i32)> {
        self.offer()
            .weapons
            .into_iter()
            .map(|w| (w.name, w.price))
            .collect()
    }

    fn maps(&self) -> Vec<i32> {
        self.offer().areas.into_iter().map(|a| a.price).collect()
    }

    fn chars(&self) -> &[Block] {
        &self.res.section("characters").expect("characters").blocks
    }

    fn res_weapons(&self) -> Vec<String> {
        self.res
            .section("weapons")
            .map(|s| s.blocks.iter().map(name).collect())
            .unwrap_or_default()
    }

    /// The menu slot of the character at combined index `i`.
    fn slot(&self, i: usize) -> Option<usize> {
        let b = &self.chars()[i];
        mee::menu_slot(Some(b), b)
    }

    fn index(&self, name_: &str) -> usize {
        self.chars()
            .iter()
            .position(|b| name(b) == name_)
            .unwrap_or_else(|| panic!("no character '{name_}'"))
    }

    fn noted(&self, part: &str) -> bool {
        self.notes.iter().any(|n| n.contains(part))
    }
}

fn name(b: &Block) -> String {
    b.get(&["name"])
        .unwrap_or_default()
        .trim_matches('\'')
        .to_string()
}

/// `addons` over the combined game in `w.out`.
fn over(w: &World, built: &Built, games: usize, addons: &[&PathBuf]) -> Game {
    let v = c2_mods::vanilla(std::slice::from_ref(&w.out)).expect("vanilla");
    let sources = addons
        .iter()
        .map(|a| c2_mods::load_mod(&v, a).expect("load add-on"))
        .collect();
    let pk = add_on_sources(&w.out, sources, built, &options(games), &Default::default())
        .expect("add-ons");
    let res_path = pk
        .vfs
        .resolve("huntdat/_res.txt")
        .expect("res")
        .path
        .clone();
    let res = parse(&pk.vfs.read(&res_path).expect("res"));
    let menu = match pk.vfs.resolve("huntdat/_menu.txt") {
        Some(r) => parse(&pk.vfs.read(&r.path.clone()).expect("menu")),
        None => res.clone(),
    };
    Game {
        menu,
        res,
        notes: pk.notes,
    }
}

/// Map Ambient Demo 2's shape: a whole copy of the base's `_MENU.TXT` and
/// `_RES.TXT` with one weapon added.
fn copy_addon(w: &World) -> PathBuf {
    w.addon(
        "copy",
        &[
            (
                "HUNTDAT/_RES.TXT",
                base_res(&weapon("Speargun", "spear.car"), "").as_bytes(),
            ),
            (
                "HUNTDAT/_MENU.TXT",
                menu(
                    &[("Raptor", 10), ("Rex", 11)],
                    &["Pistol", "Rifle", "Speargun"],
                    &prices(100, &[10, 20], &[20, 30], &[5, 6, 80]),
                )
                .as_bytes(),
            ),
            ("HUNTDAT/WEAPONS/spear.car", b"spear"),
        ],
    )
}

/// Each game's licences, by its characters (provenance indices): the
/// combined slot every member answers and the menu name there.
fn licences(g: &Game, built: &Built, game: usize) -> Vec<(usize, usize, String)> {
    let names: Vec<String> = g.offer().huntables.into_iter().map(|h| h.name).collect();
    let mut out: Vec<(usize, usize, String)> = Vec::new();
    for &(src, at) in &built.games[game].indices {
        // Kings' members: source 1, 2 (licence 0) and 3, 4 (licence 1).
        let own = if src <= 2 { 0 } else { 1 };
        let slot = g.slot(at).expect("a member answers a slot");
        let entry = (own, slot, names.get(slot).cloned().unwrap_or_default());
        if !out.contains(&entry) {
            out.push(entry);
        }
    }
    out.sort();
    out
}

/// The animal block `i` resolves to, with `slot` picked on map `area`.
fn resolved(g: &Game, i: usize, slot: usize, area: u32) -> String {
    let mut picked = Bits::NONE;
    picked.set(slot);
    name(&mee::resolve(
        &g.chars()[i],
        &Hunt {
            area: Some(area),
            time: 1,
            picked,
        },
    ))
}

#[test]
fn a_base_only_game_gets_the_copys_one_addition() {
    let w = World::new("base");
    let built = w.build(&[]);
    let a = copy_addon(&w);
    let g = over(&w, &built, 0, &[&a]);
    assert_eq!(
        g.huntables(),
        vec![("Raptor".into(), 20), ("Rex".into(), 30)]
    );
    assert_eq!(g.maps(), vec![10, 20]);
    assert_eq!(
        g.weapons(),
        vec![
            ("Pistol".into(), 5),
            ("Rifle".into(), 6),
            ("Speargun".into(), 80)
        ]
    );
    assert_eq!(g.res_weapons(), vec!["Pistol", "Rifle", "Speargun"]);
    assert_eq!(g.slot(g.index("Raptor")), Some(0));
    assert_eq!(g.slot(g.index("Rex")), Some(1));
}

#[test]
fn a_full_copy_over_a_grouped_licence_game_keeps_every_entry() {
    let w = World::new("kings");
    let built = w.build(&[&w.kings]);
    let without = over(&w, &built, 1, &[]);
    let a = copy_addon(&w);
    let g = over(&w, &built, 1, &[&a]);
    // Licences, with their prices, at their slots.
    let licences_ = vec![
        ("Raptor".to_string(), 20),
        ("Rex".into(), 30),
        ("Small Herbivores".into(), 0),
        ("Large Carnivores".into(), 600),
    ];
    assert_eq!(without.huntables(), licences_);
    assert_eq!(g.huntables(), licences_);
    assert_eq!(g.maps(), vec![10, 20, 7, 9]);
    assert_eq!(g.offer().start, 100);
    // Weapons: none lost, menu weapon n is the game's weapon n. The add-on's
    // Speargun block replaces Kings' weapon by position in `_RES.TXT`
    // (weapon merging, C2): the menu follows the block and says why the
    // copy's own Speargun entry was not appended.
    assert_eq!(g.weapons().len(), without.weapons().len());
    let menu_w: Vec<String> = g.weapons().into_iter().map(|w| w.0).collect();
    assert_eq!(menu_w, g.res_weapons());
    assert!(g.noted("weapon merging, C2"), "{:?}", g.notes);
    // Grouped licences: each class's members answer one combined slot whose
    // entry is that class, with and without the add-on.
    let expect = vec![
        (0, 2, "Small Herbivores".to_string()),
        (1, 3, "Large Carnivores".to_string()),
    ];
    assert_eq!(licences(&without, &built, 0), expect);
    assert_eq!(licences(&g, &built, 0), expect);
    // A class picked on another map, and a different class: the conditional
    // animal follows the class and map, not the class's name.
    let procer = g.index("Procer");
    assert_eq!(
        resolved(&g, procer, 3, 4),
        "Lusotitan",
        "licence 1 on Kings' map 2"
    );
    assert_eq!(
        resolved(&g, procer, 3, 3),
        "Procer",
        "licence 1 on Kings' map 1"
    );
    assert_eq!(
        resolved(&g, procer, 2, 4),
        "Procer",
        "licence 0 on Kings' map 2"
    );
    assert_eq!(
        resolved(&g, procer, 1, 2),
        "Procer",
        "base Rex picked on base map 2"
    );
}

#[test]
fn standalone_order_does_not_change_the_merge() {
    for order in [[0usize, 1], [1, 0]] {
        let w = World::new(&format!("order{}{}", order[0], order[1]));
        let games = [&w.kings, &w.twin];
        let built = w.build(&[games[order[0]], games[order[1]]]);
        let without = over(&w, &built, 2, &[]);
        let a = copy_addon(&w);
        let g = over(&w, &built, 2, &[&a]);
        assert_eq!(g.huntables(), without.huntables(), "{order:?}");
        assert_eq!(g.maps(), without.maps(), "{order:?}");
        // Two entries named "Small Herbivores", one per game: each game's
        // members answer their own, told apart by position.
        let small: Vec<usize> = g
            .huntables()
            .iter()
            .enumerate()
            .filter(|(_, h)| h.0 == "Small Herbivores")
            .map(|(k, _)| k)
            .collect();
        assert_eq!(small, vec![2, 4], "{order:?}");
        for game in 0..2 {
            let l = licences(&g, &built, game);
            assert_eq!(l, licences(&without, &built, game), "{order:?}");
            assert_eq!(l[0].1, 2 + 2 * game, "{order:?} game {game}");
        }
    }
}

#[test]
fn an_intentional_base_menu_change_lands_on_the_base_entry_only() {
    let w = World::new("edit");
    let built = w.build(&[&w.kings]);
    let a = w.addon(
        "edit",
        &[
            ("HUNTDAT/_RES.TXT", base_res("", "").as_bytes()),
            (
                "HUNTDAT/_MENU.TXT",
                // Rex's price and smell, map 2's price, the start points.
                menu(
                    &[("Raptor", 10), ("Rex", 11)],
                    &["Pistol", "Rifle"],
                    &prices(150, &[10, 25], &[20, 99], &[5, 6]),
                )
                .replace(
                    "name = 'Rex'\n ai = 11\n smell = 0.2",
                    "name = 'Rex'\n ai = 11\n smell = 0.9",
                )
                .as_bytes(),
            ),
        ],
    );
    let g = over(&w, &built, 1, &[&a]);
    assert_eq!(
        g.huntables(),
        vec![
            ("Raptor".into(), 20),
            ("Rex".into(), 99),
            ("Small Herbivores".into(), 0),
            ("Large Carnivores".into(), 600),
        ]
    );
    assert_eq!(g.maps(), vec![10, 25, 7, 9]);
    assert_eq!(g.offer().start, 150);
    let rex = &g.menu.section("characters").expect("characters").blocks[1];
    assert_eq!(rex.get(&["smell"]), Some("0.9"));
    // Kings' entries are untouched (prices too).
    let kings = &g.menu.section("characters").expect("characters").blocks[2];
    assert_eq!(kings.get(&["smell"]), Some("0.2"));
}

/// An add-on that adds a licence (slot 3 of its own game) and a character
/// answering it.
fn licence_addon(w: &World) -> PathBuf {
    w.addon(
        "dilo",
        &[
            (
                "HUNTDAT/_RES.TXT",
                base_res(
                    "",
                    &format!(
                        "{{\n name = 'Dilo'\n file = 'dilo.car'\n ai = 15\n callNo = 2\n{LINK}}}\n"
                    ),
                )
                .as_bytes(),
            ),
            (
                "HUNTDAT/_MENU.TXT",
                menu(
                    &[("Raptor", 10), ("Rex", 11), ("Dilo", 12)],
                    &["Pistol", "Rifle"],
                    &prices(100, &[10, 20], &[20, 30, 70], &[5, 6]),
                )
                .as_bytes(),
            ),
            ("HUNTDAT/dilo.car", b"dilo"),
        ],
    )
}

#[test]
fn an_added_licence_lands_on_its_own_slot_or_is_reported() {
    // Base only: slot 3 is free, the licence and its animal are added there.
    let w = World::new("dilo-base");
    let built = w.build(&[]);
    let a = licence_addon(&w);
    let g = over(&w, &built, 0, &[&a]);
    assert_eq!(
        g.huntables(),
        vec![
            ("Raptor".into(), 20),
            ("Rex".into(), 30),
            ("Dilo".into(), 70)
        ]
    );
    assert_eq!(g.slot(g.index("Dilo")), Some(2));

    // Beside Kings: slot 3 is Kings' "Small Herbivores". The licence is not
    // added (its character and files would need renumbering), it is
    // reported, and its animal does not answer Kings' licence.
    let w = World::new("dilo-kings");
    let built = w.build(&[&w.kings]);
    let a = licence_addon(&w);
    let without = over(&w, &built, 1, &[]);
    let g = over(&w, &built, 1, &[&a]);
    assert_eq!(g.huntables(), without.huntables());
    assert!(
        g.noted("'Dilo' (its huntable slot 3) not added"),
        "{:?}",
        g.notes
    );
    let dilo = g.index("Dilo");
    assert_eq!(g.chars()[dilo].get(&["menuSlot"]), Some("-1"));
    assert_eq!(g.slot(dilo), None);
    assert!(g.noted("another source's licence here"), "{:?}", g.notes);
    assert_eq!(licences(&g, &built, 0), licences(&without, &built, 0));
}

#[test]
fn missing_and_reordered_entries_are_reported_not_applied() {
    let w = World::new("odd");
    let built = w.build(&[&w.kings]);
    let without = over(&w, &built, 1, &[]);
    // Rex left out of the copy: kept.
    let short = w.addon(
        "short",
        &[(
            "HUNTDAT/_MENU.TXT",
            menu(
                &[("Raptor", 10)],
                &["Pistol", "Rifle"],
                &prices(100, &[10, 20], &[20], &[5, 6]),
            )
            .as_bytes(),
        )],
    );
    let g = over(&w, &built, 1, &[&short]);
    assert_eq!(g.huntables(), without.huntables());
    assert!(
        g.noted("1 base huntable(s) missing from it are kept"),
        "{:?}",
        g.notes
    );
    // Raptor and Rex swapped: positions cannot follow a move.
    let swapped = w.addon(
        "swapped",
        &[(
            "HUNTDAT/_MENU.TXT",
            menu(
                &[("Rex", 11), ("Raptor", 10)],
                &["Pistol", "Rifle"],
                &prices(100, &[10, 20], &[20, 30], &[5, 6]),
            )
            .as_bytes(),
        )],
    );
    let g = over(&w, &built, 1, &[&swapped]);
    assert_eq!(g.huntables(), without.huntables());
    assert!(g.noted("reordered"), "{:?}", g.notes);
}

#[test]
fn a_menu_file_never_moves_a_character() {
    // Trophies are saved by character index: the add-on's `_MENU.TXT`
    // must not change the written characters, with or without it.
    let w = World::new("saves");
    let built = w.build(&[&w.kings]);
    let with = copy_addon(&w);
    let plain = w.addon(
        "plain",
        &[
            (
                "HUNTDAT/_RES.TXT",
                base_res(&weapon("Speargun", "spear.car"), "").as_bytes(),
            ),
            ("HUNTDAT/WEAPONS/spear.car", b"spear"),
        ],
    );
    let a = over(&w, &built, 1, &[&with]);
    let b = over(&w, &built, 1, &[&plain]);
    assert_eq!(a.chars(), b.chars());
    assert_eq!(a.huntables(), b.huntables());
}

//! C2: add-on weapons over a combined game, through the real combine
//! (`standalone::build`) and add-on merge (`add_on_sources`), with synthetic
//! games. An add-on made for the base game must never replace a standalone's
//! weapon by position or name; its new weapons are appended with their own
//! menu entry, price and `WEAPONn` menu files, and their ammunition files
//! (named by the block) stay theirs.
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use c2_formats::menu_txt::MenuData;
use c2_formats::res_txt::{Block, ResTxt};
use c2_mods::standalone::{add_on_sources, build, Ambients, Built, Options};
use c2_mods::weapon_rules::{push, WeaponRule};
use c2_mods::Pack;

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

/// A weapon block: model, ammunition icon, chamber icon, projectile, ammo.
fn weapon(name: &str, file: &str, bullet: &str, power: u32) -> String {
    format!(
        "{{\n name = '{name}'\n file = '{file}'\n pic1 = '{bullet}'\n picc = 'chamb1.tga'\n bModel = 'shot.car'\n shots = 6\n reload = 1\n power = {power}\n}}\n"
    )
}

fn menu_weapon(name: &str) -> String {
    format!("{{\n name = '{name}'\n power = 1\n prec = 1.0\n}}\n")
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

fn menu(chars: &[(&str, u32)], weapons: &[&str], p: &str) -> String {
    let c: String = chars
        .iter()
        .map(|(n, a)| format!("{{\n name = '{n}'\n ai = {a}\n smell = 0.2\n}}\n"))
        .collect();
    let w: String = weapons.iter().map(|n| menu_weapon(n)).collect();
    format!("weapons {{\n{w}}}\ncharacters {{\n{c}}}\n{p}.\n")
}

fn base_weapons() -> Vec<String> {
    vec![
        weapon("Pistol", "pistol.car", "bullet1.tga", 1),
        weapon("Rifle", "rifle.car", "bullet3.tga", 4),
    ]
}

/// The base's `_RES.TXT` with these weapons (a copy: an add-on's).
fn base_res(weapons: &[String]) -> String {
    format!(
        "weapons {{\n{}}}\ncharacters {{\n{HUNTER}\
         {{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n callNo = 0\n{LINK}}}\n}}\n{TABLES}{}.\n",
        weapons.concat(),
        prices(100, &[10], &[20], &[5, 6]),
    )
}

/// The base's menu with these weapons and weapon prices (a copy: an
/// add-on's).
fn base_menu(weapons: &[&str], wprices: &[i32]) -> String {
    menu(
        &[("Raptor", 10)],
        weapons,
        &prices(100, &[10], &[20], wprices),
    )
}

/// A standalone with grouped licences (Fallen Kings' shape: several animals
/// answer one licence through `overwrite charN`) and its own weapons.
fn kings_res(weapons: &[String]) -> String {
    let member = |name: &str, file: &str, ai: u32, slot: u32| {
        format!(
            "{{\n name = '{name}'\n file = '{file}'\n ai = {ai}\n callNo = -5\n{LINK} overwrite char{slot} {{\n  radar = TRUE\n }}\n}}\n"
        )
    };
    format!(
        "weapons {{\n{}}}\ncharacters {{\n{HUNTER}{}{}{}}}\n{TABLES}{}.\n",
        weapons.concat(),
        member("Hadro", "hadro.car", 10, 0),
        member("Campto", "campto.car", 10, 0),
        member("Creo", "creo.car", 17, 1),
        prices(40, &[7], &[0, 600], &vec![0; weapons.len()]),
    )
}

struct World {
    root: PathBuf,
    base: PathBuf,
    kings: PathBuf,
    redux: PathBuf,
    out: PathBuf,
}

impl World {
    fn new(tag: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("c2-weapon-merge-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let base = root.join("base");
        write(
            &base,
            &[
                ("HUNTDAT/_RES.TXT", base_res(&base_weapons()).as_bytes()),
                (
                    "HUNTDAT/_MENU.TXT",
                    base_menu(&["Pistol", "Rifle"], &[5, 6]).as_bytes(),
                ),
                ("HUNTDAT/hunter.car", &model()),
                ("HUNTDAT/velo.car", b"raptor"),
                ("HUNTDAT/WEAPONS/pistol.car", b"base pistol"),
                ("HUNTDAT/WEAPONS/rifle.car", b"base rifle"),
                ("HUNTDAT/WEAPONS/BULLET1.TGA", b"base bullet 1"),
                ("HUNTDAT/WEAPONS/BULLET3.TGA", b"base bullet 3"),
                ("HUNTDAT/WEAPONS/chamb1.tga", b"base chamber"),
                ("HUNTDAT/WEAPONS/shot.car", b"base shot"),
                ("HUNTDAT/MENU/PICS/WEAPON1.TGA", b"base pistol pic"),
                ("HUNTDAT/MENU/PICS/WEAPON2.TGA", b"base rifle pic"),
                ("HUNTDAT/MENU/TXT/WEAPON1.TXT", b"base pistol text"),
                ("HUNTDAT/MENU/TXT/WEAPON2.TXT", b"base rifle text"),
                ("HUNTDAT/AREAS/AREA1.MAP", b"base map 1"),
            ],
        );
        let kings = root.join("kings");
        write(
            &kings,
            &[
                (
                    "HUNTDAT/_RES.TXT",
                    kings_res(&[weapon("Camo Pistol", "camo.car", "bullet6.tga", 2)]).as_bytes(),
                ),
                (
                    "HUNTDAT/_MENU.TXT",
                    menu(
                        &[("Small Herbivores", 10), ("Large Carnivores", 11)],
                        &["Camo Pistol"],
                        &prices(40, &[7], &[0, 600], &[45]),
                    )
                    .as_bytes(),
                ),
                ("HUNTDAT/hadro.car", b"hadro"),
                ("HUNTDAT/campto.car", b"campto"),
                ("HUNTDAT/creo.car", b"creo"),
                ("HUNTDAT/WEAPONS/camo.car", b"kings camo"),
                ("HUNTDAT/WEAPONS/BULLET6.TGA", b"kings bullet 6"),
                ("HUNTDAT/WEAPONS/chamb1.tga", b"kings chamber"),
                ("HUNTDAT/WEAPONS/shot.car", b"kings shot"),
                ("HUNTDAT/MENU/PICS/WEAPON1.TGA", b"kings camo pic"),
                ("HUNTDAT/MENU/TXT/WEAPON1.TXT", b"kings camo text"),
                ("HUNTDAT/AREAS/AREA1.MAP", b"kings map 1"),
            ],
        );
        // Genesis Redux's shape: a Rifle of its own (same name as the base's,
        // other model) and a Laser Rifle.
        let redux = root.join("redux");
        write(
            &redux,
            &[
                (
                    "HUNTDAT/_RES.TXT",
                    kings_res(&[
                        weapon("Rifle", "c2allo.car", "bullet3.tga", 5),
                        weapon("Laser Rifle", "laser.car", "bullet6.tga", 7),
                    ])
                    .replace("Hadro", "Iguanodon")
                    .replace("Campto", "Dryo")
                    .replace("Creo", "Allo")
                    .as_bytes(),
                ),
                (
                    "HUNTDAT/_MENU.TXT",
                    menu(
                        &[("Plant Eaters", 10), ("Meat Eaters", 11)],
                        &["Rifle", "Laser Rifle"],
                        &prices(40, &[8], &[0, 500], &[60, 300]),
                    )
                    .as_bytes(),
                ),
                ("HUNTDAT/hadro.car", b"iguanodon"),
                ("HUNTDAT/campto.car", b"dryo"),
                ("HUNTDAT/creo.car", b"allo"),
                ("HUNTDAT/WEAPONS/c2allo.car", b"redux rifle"),
                ("HUNTDAT/WEAPONS/laser.car", b"redux laser"),
                ("HUNTDAT/WEAPONS/BULLET3.TGA", b"redux bullet 3"),
                ("HUNTDAT/WEAPONS/BULLET6.TGA", b"redux bullet 6"),
                ("HUNTDAT/WEAPONS/chamb1.tga", b"redux chamber"),
                ("HUNTDAT/WEAPONS/shot.car", b"redux shot"),
                ("HUNTDAT/MENU/PICS/WEAPON1.TGA", b"redux rifle pic"),
                ("HUNTDAT/MENU/PICS/WEAPON2.TGA", b"redux laser pic"),
                ("HUNTDAT/MENU/TXT/WEAPON1.TXT", b"redux rifle text"),
                ("HUNTDAT/MENU/TXT/WEAPON2.TXT", b"redux laser text"),
                ("HUNTDAT/AREAS/AREA1.MAP", b"redux map 1"),
            ],
        );
        let out = root.join("out");
        World {
            root,
            base,
            kings,
            redux,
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

fn name(b: &Block) -> String {
    b.get(&["name"])
        .unwrap_or_default()
        .trim_matches('\'')
        .to_string()
}

fn get(b: &Block, k: &str) -> String {
    b.get(&[k])
        .unwrap_or_default()
        .trim_matches('\'')
        .to_string()
}

/// The written game.
struct Game {
    pk: Pack,
    menu: ResTxt,
    res: ResTxt,
}

impl Game {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.pk.vfs.read(path).ok()
    }

    fn weapons(&self) -> &[Block] {
        &self.res.section("weapons").expect("weapons").blocks
    }

    fn weapon(&self, n: &str) -> &Block {
        self.weapons()
            .iter()
            .find(|b| name(b) == n)
            .unwrap_or_else(|| panic!("no weapon '{n}'"))
    }

    /// The menu's weapons: name and price.
    fn offer(&self) -> Vec<(String, i32)> {
        MenuData::from_res(&self.menu)
            .weapons
            .into_iter()
            .map(|w| (w.name, w.price))
            .collect()
    }

    fn huntables(&self) -> Vec<(String, i32)> {
        MenuData::from_res(&self.menu)
            .huntables
            .into_iter()
            .map(|h| (h.name, h.price))
            .collect()
    }

    fn chars(&self) -> &[Block] {
        &self.res.section("characters").expect("characters").blocks
    }

    /// Menu weapon `n`'s picture and text (from 1).
    fn menu_files(&self, n: usize) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
        (
            self.read(&format!("HUNTDAT/MENU/PICS/WEAPON{n}.TGA")),
            self.read(&format!("HUNTDAT/MENU/TXT/WEAPON{n}.TXT")),
        )
    }

    /// A weapon's ammunition icon (`pic1`), as the game loads it.
    fn bullet(&self, weapon: &str) -> Option<Vec<u8>> {
        self.read(&format!(
            "HUNTDAT/WEAPONS/{}",
            get(self.weapon(weapon), "pic1")
        ))
    }

    fn noted(&self, part: &str) -> bool {
        self.pk.notes.iter().any(|n| n.contains(part))
    }

    /// Menu weapon n is the game's weapon n.
    fn in_step(&self) {
        let res: Vec<String> = self.weapons().iter().map(name).collect();
        let menu: Vec<String> = self.offer().into_iter().map(|w| w.0).collect();
        assert_eq!(menu, res, "menu against _RES.TXT");
    }
}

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
    let menu_path = pk
        .vfs
        .resolve("huntdat/_menu.txt")
        .expect("menu")
        .path
        .clone();
    let menu = parse(&pk.vfs.read(&menu_path).expect("menu"));
    Game { pk, menu, res }
}

/// Map Ambient Demo 2's shape: whole copies of the base's `_RES.TXT` and
/// `_MENU.TXT` with a Speargun added (its weapon 3), its own ammunition icon
/// `BULLET6.TGA` (the number is a name, not its weapon number) and its menu
/// picture and text drawn for weapon 3.
fn spear_files(name_: &str, file: &str, price: i32, tag: &str) -> Vec<(String, Vec<u8>)> {
    let mut w = base_weapons();
    w.push(weapon(name_, file, "bullet6.tga", 9));
    vec![
        ("HUNTDAT/_RES.TXT".into(), base_res(&w).into_bytes()),
        (
            "HUNTDAT/_MENU.TXT".into(),
            base_menu(&["Pistol", "Rifle", name_], &[5, 6, price]).into_bytes(),
        ),
        (
            format!("HUNTDAT/WEAPONS/{file}"),
            format!("{tag} model").into_bytes(),
        ),
        (
            "HUNTDAT/WEAPONS/BULLET6.tga".into(),
            format!("{tag} bullet").into_bytes(),
        ),
        (
            "HUNTDAT/MENU/PICS/WEAPON3.tga".into(),
            format!("{tag} pic").into_bytes(),
        ),
        (
            "HUNTDAT/MENU/TXT/WEAPON3.TXT".into(),
            format!("{tag} text").into_bytes(),
        ),
    ]
}

fn addon_of(w: &World, dir: &str, files: Vec<(String, Vec<u8>)>) -> PathBuf {
    let f: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(p, d)| (p.as_str(), d.as_slice()))
        .collect();
    w.addon(dir, &f)
}

fn spear(w: &World) -> PathBuf {
    addon_of(
        w,
        "spear",
        spear_files("Speargun", "speargun.car", 80, "spear"),
    )
}

/// What must hold for the Speargun over any combined game: appended as the
/// last weapon with its price, its block's files its own, its menu files at
/// its number, and every weapon before it as it was without the add-on.
fn speargun_appended(g: &Game, without: &Game) {
    let n = without.weapons().len();
    assert_eq!(
        &g.weapons()[..n],
        without.weapons(),
        "earlier weapons byte-identical"
    );
    assert_eq!(g.weapons().len(), n + 1);
    let s = &g.weapons()[n];
    assert_eq!(name(s), "Speargun");
    assert_eq!(get(s, "file"), "speargun.car");
    assert_eq!(
        (get(s, "shots"), get(s, "reload")),
        ("6".into(), "1".into())
    );
    assert_eq!(
        g.read("HUNTDAT/WEAPONS/speargun.car").as_deref(),
        Some(&b"spear model"[..])
    );
    assert_eq!(g.bullet("Speargun").as_deref(), Some(&b"spear bullet"[..]));
    let mut offer = without.offer();
    offer.push(("Speargun".into(), 80));
    assert_eq!(g.offer(), offer);
    g.in_step();
    assert_eq!(
        g.menu_files(n + 1),
        (Some(b"spear pic".to_vec()), Some(b"spear text".to_vec()))
    );
    for k in 1..=n {
        assert_eq!(
            g.menu_files(k),
            without.menu_files(k),
            "weapon {k}'s menu files"
        );
    }
    // Licences and characters (grouped ones too) are untouched.
    assert_eq!(g.huntables(), without.huntables());
    assert_eq!(g.chars(), without.chars());
}

#[test]
fn a_full_copy_with_no_weapon_changes_changes_no_weapon() {
    let w = World::new("copy");
    let copy = w.addon(
        "copy",
        &[
            ("HUNTDAT/_RES.TXT", base_res(&base_weapons()).as_bytes()),
            (
                "HUNTDAT/_MENU.TXT",
                base_menu(&["Pistol", "Rifle"], &[5, 6]).as_bytes(),
            ),
        ],
    );
    for games in [vec![], vec![&w.kings]] {
        let built = w.build(&games);
        let without = over(&w, &built, games.len(), &[]);
        let g = over(&w, &built, games.len(), &[&copy]);
        assert_eq!(g.weapons(), without.weapons());
        assert_eq!(g.offer(), without.offer());
        assert!(!g.noted("weapon"), "{:?}", g.pk.notes);
    }
}

#[test]
fn a_base_only_game_gets_the_addition_at_its_own_number() {
    let w = World::new("base");
    let built = w.build(&[]);
    let without = over(&w, &built, 0, &[]);
    let g = over(&w, &built, 0, &[&spear(&w)]);
    speargun_appended(&g, &without);
    assert_eq!(g.weapons().len(), 3);
}

#[test]
fn over_fallen_kings_shape_the_camo_pistol_stays_and_the_speargun_is_appended() {
    let w = World::new("kings");
    let built = w.build(&[&w.kings]);
    assert_eq!(built.base_weapons, 2);
    let without = over(&w, &built, 1, &[]);
    let g = over(&w, &built, 1, &[&spear(&w)]);
    speargun_appended(&g, &without);
    let camo = g.weapon("Camo Pistol");
    assert_eq!(camo, without.weapon("Camo Pistol"));
    // Kings' ammunition icon shares the Speargun's file name in its own
    // game: in the combined game each weapon reads its own.
    assert_eq!(
        g.bullet("Camo Pistol").as_deref(),
        Some(&b"kings bullet 6"[..])
    );
    assert_eq!(g.offer()[2], ("Camo Pistol".into(), 45));
    assert_eq!(g.menu_files(3).0.as_deref(), Some(&b"kings camo pic"[..]));
    assert_eq!(g.menu_files(4).0.as_deref(), Some(&b"spear pic"[..]));
    assert!(g.noted(
        "'Speargun' (its weapon 3) is added as a new weapon, not over weapon 3 here ('Camo Pistol'"
    ));
    assert!(g.noted("`HUNTDAT/MENU/PICS/WEAPON3.tga` is `HUNTDAT/MENU/PICS/WEAPON4.tga`"));
}

#[test]
fn over_genesis_redux_shape_its_rifle_stays() {
    let w = World::new("redux");
    let built = w.build(&[&w.redux]);
    let without = over(&w, &built, 1, &[]);
    let g = over(&w, &built, 1, &[&spear(&w)]);
    speargun_appended(&g, &without);
    // Its Rifle (weapon 3, the same name as the base's weapon 2) is intact,
    // and the base's Rifle is not changed either.
    let rifles: Vec<&Block> = g.weapons().iter().filter(|b| name(b) == "Rifle").collect();
    assert_eq!(rifles.len(), 2);
    assert_eq!(g.weapons()[2], without.weapons()[2]);
    assert_eq!(get(&g.weapons()[1], "file"), "rifle.car");
    assert_eq!(
        g.bullet("Laser Rifle").as_deref(),
        Some(&b"redux bullet 6"[..])
    );
    assert_eq!(g.menu_files(5).0.as_deref(), Some(&b"spear pic"[..]));
}

#[test]
fn over_two_standalones_in_either_order() {
    for order in [[0usize, 1], [1, 0]] {
        let w = World::new(&format!("two{}{}", order[0], order[1]));
        let games = [&w.kings, &w.redux];
        let built = w.build(&[games[order[0]], games[order[1]]]);
        let without = over(&w, &built, 2, &[]);
        let g = over(&w, &built, 2, &[&spear(&w)]);
        speargun_appended(&g, &without);
        assert_eq!(g.weapons().len(), 6, "{order:?}");
        assert_eq!(g.menu_files(6).0.as_deref(), Some(&b"spear pic"[..]));
    }
}

#[test]
fn a_base_weapon_replacement_stays_on_the_base_slot() {
    let w = World::new("replace");
    let built = w.build(&[&w.kings]);
    let without = over(&w, &built, 1, &[]);
    // Rifle (base weapon 2) becomes an Elephant Gun with its own picture.
    let mut weapons = base_weapons();
    weapons[1] = weapon("Elephant Gun", "elephant.car", "bullet3.tga", 8);
    let a = w.addon(
        "elephant",
        &[
            ("HUNTDAT/_RES.TXT", base_res(&weapons).as_bytes()),
            ("HUNTDAT/WEAPONS/elephant.car", b"elephant"),
            ("HUNTDAT/MENU/PICS/WEAPON2.TGA", b"elephant pic"),
        ],
    );
    let g = over(&w, &built, 1, &[&a]);
    assert_eq!(name(&g.weapons()[1]), "Elephant Gun");
    assert_eq!(g.weapons().len(), without.weapons().len());
    assert_eq!(g.weapons()[2], without.weapons()[2], "Camo Pistol");
    assert_eq!(g.offer()[1].0, "Elephant Gun");
    assert_eq!(g.offer()[1].1, 6, "the base slot's price");
    assert_eq!(g.menu_files(2).0.as_deref(), Some(&b"elephant pic"[..]));
    assert_eq!(g.menu_files(3), without.menu_files(3));
    g.in_step();
}

#[test]
fn two_addons_replacing_one_base_weapon_conflict_and_the_later_wins() {
    let w = World::new("two-replace");
    let built = w.build(&[&w.kings]);
    let one = |dir: &str, n: &str| {
        let mut weapons = base_weapons();
        weapons[1] = weapon(n, "rifle.car", "bullet3.tga", 8);
        w.addon(dir, &[("HUNTDAT/_RES.TXT", base_res(&weapons).as_bytes())])
    };
    let (a, b) = (one("a", "Harpoon Gun"), one("b", "Elephant Gun"));
    let g = over(&w, &built, 1, &[&a, &b]);
    assert_eq!(name(&g.weapons()[1]), "Elephant Gun");
    assert_eq!(name(&g.weapons()[2]), "Camo Pistol");
    let c = &g.pk.merged.conflicts;
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(
        (c[0].section.as_str(), c[0].what.as_str()),
        ("weapons", "#1")
    );
    assert_eq!(c[0].mods, vec!["a".to_string(), "b".into()]);
    g.in_step();
}

#[test]
fn two_addons_appending_different_weapons_get_one_number_each() {
    let w = World::new("two-add");
    let built = w.build(&[&w.kings]);
    let a = spear(&w);
    let b = addon_of(&w, "net", spear_files("Net Gun", "net.car", 90, "net"));
    let g = over(&w, &built, 1, &[&a, &b]);
    let names: Vec<String> = g.weapons().iter().map(name).collect();
    assert_eq!(
        names,
        ["Pistol", "Rifle", "Camo Pistol", "Speargun", "Net Gun"]
    );
    assert_eq!(g.offer()[3], ("Speargun".into(), 80));
    assert_eq!(g.offer()[4], ("Net Gun".into(), 90));
    g.in_step();
    assert_eq!(g.menu_files(4).0.as_deref(), Some(&b"spear pic"[..]));
    assert_eq!(g.menu_files(5).0.as_deref(), Some(&b"net pic"[..]));
    assert_eq!(g.menu_files(5).1.as_deref(), Some(&b"net text"[..]));
    assert_eq!(g.menu_files(3).0.as_deref(), Some(&b"kings camo pic"[..]));
    // Both ship `BULLET6.tga`: one file in the game, reported as a conflict.
    assert!(g
        .pk
        .file_conflicts()
        .iter()
        .any(|(p, _)| p.eq_ignore_ascii_case("HUNTDAT/WEAPONS/BULLET6.tga")));
    // Base only, the same holds: the second is weapon 4, its files too.
    let w2 = World::new("two-add-base");
    let built = w2.build(&[]);
    let a = spear(&w2);
    let b = addon_of(&w2, "net", spear_files("Net Gun", "net.car", 90, "net"));
    let g = over(&w2, &built, 0, &[&a, &b]);
    g.in_step();
    assert_eq!(g.menu_files(3).0.as_deref(), Some(&b"spear pic"[..]));
    assert_eq!(g.menu_files(4).0.as_deref(), Some(&b"net pic"[..]));
}

#[test]
fn a_name_a_standalone_uses_is_another_weapon() {
    let w = World::new("namesake");
    let built = w.build(&[&w.kings]);
    let without = over(&w, &built, 1, &[]);
    let a = addon_of(
        &w,
        "namesake",
        spear_files("Camo Pistol", "addon_camo.car", 70, "namesake"),
    );
    let g = over(&w, &built, 1, &[&a]);
    assert_eq!(g.weapons()[2], without.weapons()[2], "Kings' Camo Pistol");
    assert_eq!(name(&g.weapons()[3]), "Camo Pistol");
    assert_eq!(get(&g.weapons()[3], "file"), "addon_camo.car");
    assert_eq!(g.offer()[2], ("Camo Pistol".into(), 45));
    assert_eq!(g.offer()[3], ("Camo Pistol".into(), 70));
    assert_eq!(g.menu_files(3).0.as_deref(), Some(&b"kings camo pic"[..]));
    assert_eq!(g.menu_files(4).0.as_deref(), Some(&b"namesake pic"[..]));
    // Recipe restrictions by name keep meaning Kings' weapon; `#2` is the
    // add-on's.
    let mut pk = g.pk;
    push(
        &mut pk.vfs,
        &[
            WeaponRule {
                name: "Camo Pistol".into(),
                allow_tranq: Some(false),
                allow_trophy: None,
            },
            WeaponRule {
                name: "Camo Pistol #2".into(),
                allow_tranq: None,
                allow_trophy: Some(false),
            },
        ],
    )
    .expect("rules");
    let res = parse(&pk.vfs.read("HUNTDAT/_RES.TXT").expect("res"));
    let ws = &res.section("weapons").expect("weapons").blocks;
    assert_eq!(get(&ws[2], "c2rs_allow_tranq"), "0");
    assert_eq!(get(&ws[2], "c2rs_allow_trophy"), "");
    assert_eq!(get(&ws[3], "c2rs_allow_trophy"), "0");
    assert_eq!(get(&ws[3], "c2rs_allow_tranq"), "");
}

#[test]
fn a_shared_model_with_other_data_is_its_own_weapon() {
    // The base Pistol's model with other stats, under a new name.
    let w = World::new("model");
    let built = w.build(&[&w.kings]);
    let without = over(&w, &built, 1, &[]);
    let mut files = spear_files("Heavy Pistol", "pistol.car", 30, "heavy");
    files.retain(|(p, _)| !p.ends_with("pistol.car"));
    let a = addon_of(&w, "heavy", files);
    let g = over(&w, &built, 1, &[&a]);
    assert_eq!(&g.weapons()[..3], without.weapons());
    assert_eq!(name(&g.weapons()[3]), "Heavy Pistol");
    assert_eq!(get(&g.weapons()[3], "power"), "9");
    assert_eq!(get(&g.weapons()[0], "power"), "1");
    g.in_step();
}

#[test]
fn a_weapon_without_its_files_is_reported() {
    let w = World::new("missing");
    let built = w.build(&[&w.kings]);
    let mut files = spear_files("Speargun", "speargun.car", 80, "spear");
    files.retain(|(p, _)| !p.contains("BULLET6"));
    let a = addon_of(&w, "missing", files);
    let g = over(&w, &built, 1, &[&a]);
    assert!(
        g.noted("weapon 4 'Speargun' (`missing`): its `pic1` file `bullet6.tga` is in neither"),
        "{:?}",
        g.pk.notes
    );
    // Not Kings' own `BULLET6.TGA`, which is under its slug.
    assert_eq!(g.bullet("Speargun"), None);
}

#[test]
fn a_weapon_its_menu_does_not_list_is_not_offered() {
    // `_RES.TXT` adds the weapon, its `_MENU.TXT` does not list it: not
    // selectable. Its menu files are still placed at its number, not over
    // Kings' weapon 3.
    let w = World::new("unlisted");
    let built = w.build(&[&w.kings]);
    let without = over(&w, &built, 1, &[]);
    let mut files = spear_files("Speargun", "speargun.car", 80, "spear");
    files.retain(|(p, _)| !p.ends_with("_MENU.TXT"));
    let a = addon_of(&w, "unlisted", files);
    let g = over(&w, &built, 1, &[&a]);
    assert_eq!(g.weapons().len(), 4);
    assert_eq!(g.offer(), without.offer());
    assert_eq!(g.menu_files(3), without.menu_files(3));
    assert_eq!(g.menu_files(4).0.as_deref(), Some(&b"spear pic"[..]));
}

#[test]
fn stray_menu_files_past_the_base_are_left_out() {
    // A picture for weapon 3 without a weapon 3 of its own would show over
    // Kings' Camo Pistol.
    let w = World::new("stray");
    let built = w.build(&[&w.kings]);
    let without = over(&w, &built, 1, &[]);
    let a = w.addon(
        "stray",
        &[
            ("HUNTDAT/_RES.TXT", base_res(&base_weapons()).as_bytes()),
            ("HUNTDAT/MENU/PICS/WEAPON3.TGA", b"stray pic"),
        ],
    );
    let g = over(&w, &built, 1, &[&a]);
    assert_eq!(g.menu_files(3), without.menu_files(3));
    assert!(
        g.noted("`HUNTDAT/MENU/PICS/WEAPON3.TGA` left out"),
        "{:?}",
        g.pk.notes
    );
}

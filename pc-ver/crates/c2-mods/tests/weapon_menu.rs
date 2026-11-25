//! D4: weapon menu fidelity through the real combine (`standalone::build`)
//! and add-on merge, with synthetic games. A game's menu lists the weapons
//! it offers as it wrote them (name, price, order); a weapon its `_RES.TXT`
//! defines past the menu's list is kept with its files and not offered. The
//! menu's k-th weapon stays `_RES.TXT`'s k-th, so the unlisted ones come
//! after everything listed, including an add-on's additions.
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

fn base_res() -> String {
    format!(
        "weapons {{\n{}{}}}\ncharacters {{\n{HUNTER}\
         {{\n name = 'Raptor'\n file = 'velo.car'\n ai = 15\n callNo = 0\n{LINK}}}\n}}\n{TABLES}{}.\n",
        weapon("Pistol", "pistol.car", "bullet1.tga", 1),
        weapon("Rifle", "rifle.car", "bullet3.tga", 4),
        prices(100, &[10], &[20], &[5, 6]),
    )
}

fn base_menu() -> String {
    menu(
        &[("Raptor", 10)],
        &["Pistol", "Rifle"],
        &prices(100, &[10], &[20], &[5, 6]),
    )
}

/// A standalone whose `_RES.TXT` weapons are `res` and whose menu lists
/// `listed` (name, price) of them, in order: the rest are defined only.
fn game_res(weapons: &[String], herd: [&str; 2]) -> String {
    let member = |name: &str, file: &str, ai: u32| {
        format!("{{\n name = '{name}'\n file = '{file}'\n ai = {ai}\n callNo = -5\n{LINK}}}\n")
    };
    format!(
        "weapons {{\n{}}}\ncharacters {{\n{HUNTER}{}{}}}\n{TABLES}{}.\n",
        weapons.concat(),
        member(herd[0], "a.car", 10),
        member(herd[1], "b.car", 11),
        prices(40, &[7], &[0, 600], &vec![0; weapons.len()]),
    )
}

/// Fallen Kings' shape: the menu calls 'Tac Rifle' 'Tactical Rifle', and a
/// third weapon has no menu entry.
fn kings(root: &Path) -> PathBuf {
    let d = root.join("kings");
    write(
        &d,
        &[
            (
                "HUNTDAT/_RES.TXT",
                game_res(
                    &[
                        weapon("Camo Pistol", "camo.car", "bullet6.tga", 2),
                        weapon("Tac Rifle", "tac.car", "bullet7.tga", 3),
                        weapon("DP12 Pitbull", "dp12.car", "bullet8.tga", 4),
                    ],
                    ["Hadro", "Creo"],
                )
                .as_bytes(),
            ),
            (
                "HUNTDAT/_MENU.TXT",
                menu(
                    &[("Small Herbivores", 10), ("Large Carnivores", 11)],
                    &["Camo Pistol", "Tactical Rifle"],
                    &prices(40, &[7], &[0, 600], &[45, 450]),
                )
                .as_bytes(),
            ),
            ("HUNTDAT/a.car", b"hadro"),
            ("HUNTDAT/b.car", b"creo"),
            ("HUNTDAT/WEAPONS/camo.car", b"kings camo"),
            ("HUNTDAT/WEAPONS/tac.car", b"kings tac"),
            ("HUNTDAT/WEAPONS/dp12.car", b"kings dp12"),
            ("HUNTDAT/WEAPONS/BULLET6.TGA", b"kings bullet 6"),
            ("HUNTDAT/WEAPONS/BULLET7.TGA", b"kings bullet 7"),
            ("HUNTDAT/WEAPONS/BULLET8.TGA", b"kings bullet 8"),
            ("HUNTDAT/WEAPONS/chamb1.tga", b"kings chamber"),
            ("HUNTDAT/WEAPONS/shot.car", b"kings shot"),
            ("HUNTDAT/MENU/PICS/WEAPON1.TGA", b"kings camo pic"),
            ("HUNTDAT/MENU/PICS/WEAPON2.TGA", b"kings tac pic"),
            ("HUNTDAT/MENU/PICS/WEAPON3.TGA", b"kings dp12 pic"),
            ("HUNTDAT/MENU/TXT/WEAPON1.TXT", b"kings camo text"),
            ("HUNTDAT/MENU/TXT/WEAPON2.TXT", b"kings tac text"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"kings map"),
        ],
    );
    d
}

/// Genesis Redux's shape: its own Rifle (the base's name, another model),
/// 'Shotgun' in `_RES.TXT` and 'OU Shotgun' on the menu.
fn redux(root: &Path) -> PathBuf {
    let d = root.join("redux");
    write(
        &d,
        &[
            (
                "HUNTDAT/_RES.TXT",
                game_res(
                    &[
                        weapon("Rifle", "c2allo.car", "bullet3.tga", 5),
                        weapon("Shotgun", "shotgun.car", "bullet9.tga", 7),
                    ],
                    ["Iguanodon", "Allo"],
                )
                .as_bytes(),
            ),
            (
                "HUNTDAT/_MENU.TXT",
                menu(
                    &[("Plant Eaters", 10), ("Meat Eaters", 11)],
                    &["Rifle", "OU Shotgun"],
                    &prices(40, &[8], &[0, 500], &[60, 300]),
                )
                .as_bytes(),
            ),
            ("HUNTDAT/a.car", b"iguanodon"),
            ("HUNTDAT/b.car", b"allo"),
            ("HUNTDAT/WEAPONS/c2allo.car", b"redux rifle"),
            ("HUNTDAT/WEAPONS/shotgun.car", b"redux shotgun"),
            ("HUNTDAT/WEAPONS/BULLET3.TGA", b"redux bullet 3"),
            ("HUNTDAT/WEAPONS/BULLET9.TGA", b"redux bullet 9"),
            ("HUNTDAT/WEAPONS/chamb1.tga", b"redux chamber"),
            ("HUNTDAT/WEAPONS/shot.car", b"redux shot"),
            ("HUNTDAT/MENU/PICS/WEAPON1.TGA", b"redux rifle pic"),
            ("HUNTDAT/MENU/PICS/WEAPON2.TGA", b"redux shotgun pic"),
            ("HUNTDAT/MENU/TXT/WEAPON1.TXT", b"redux rifle text"),
            ("HUNTDAT/MENU/TXT/WEAPON2.TXT", b"redux shotgun text"),
            ("HUNTDAT/AREAS/AREA1.MAP", b"redux map"),
        ],
    );
    d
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
            std::env::temp_dir().join(format!("c2-weapon-menu-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let base = root.join("base");
        write(
            &base,
            &[
                ("HUNTDAT/_RES.TXT", base_res().as_bytes()),
                ("HUNTDAT/_MENU.TXT", base_menu().as_bytes()),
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
                ("HUNTDAT/AREAS/AREA1.MAP", b"base map"),
            ],
        );
        World {
            base,
            kings: kings(&root),
            redux: redux(&root),
            out: root.join("out"),
            root,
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

fn get(b: &Block, k: &str) -> String {
    b.get(&[k])
        .unwrap_or_default()
        .trim_matches('\'')
        .to_string()
}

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

    /// The `_RES.TXT` weapons' (name, model file).
    fn defined(&self) -> Vec<(String, String)> {
        self.weapons()
            .iter()
            .map(|b| (get(b, "name"), get(b, "file")))
            .collect()
    }

    /// The menu's weapons: name and price.
    fn offer(&self) -> Vec<(String, i32)> {
        MenuData::from_res(&self.menu)
            .weapons
            .into_iter()
            .map(|w| (w.name, w.price))
            .collect()
    }

    /// What menu weapon `k` (from 0) picks: its model file and what the
    /// menu shows for it (name, price, picture, text).
    fn pick(&self, k: usize) -> (String, (String, i32, String, String)) {
        let (name, price) = self.offer()[k].clone();
        let text = |p: String| String::from_utf8_lossy(&self.read(&p).unwrap_or_default()).into();
        (
            get(&self.weapons()[k], "file"),
            (
                name,
                price,
                text(format!("HUNTDAT/MENU/PICS/WEAPON{}.TGA", k + 1)),
                text(format!("HUNTDAT/MENU/TXT/WEAPON{}.TXT", k + 1)),
            ),
        )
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
    let read = |p: &str| {
        let path = pk.vfs.resolve(p).expect(p).path.clone();
        parse(&pk.vfs.read(&path).expect(p))
    };
    let (res, menu) = (read("huntdat/_res.txt"), read("huntdat/_menu.txt"));
    Game { pk, menu, res }
}

/// Map Ambient Demo 2's shape: whole copies of the base's `_RES.TXT` and
/// `_MENU.TXT` with a Speargun added as the base's third weapon.
fn spear(w: &World) -> PathBuf {
    let res = base_res().replace(
        "}\ncharacters",
        &format!(
            "{}}}\ncharacters",
            weapon("Speargun", "speargun.car", "bullet6.tga", 9)
        ),
    );
    let menu = menu(
        &[("Raptor", 10)],
        &["Pistol", "Rifle", "Speargun"],
        &prices(100, &[10], &[20], &[5, 6, 80]),
    );
    let d = w.root.join("spear");
    write(
        &d,
        &[
            ("HUNTDAT/_RES.TXT", res.as_bytes()),
            ("HUNTDAT/_MENU.TXT", menu.as_bytes()),
            ("HUNTDAT/WEAPONS/speargun.car", b"spear model"),
            ("HUNTDAT/WEAPONS/BULLET6.tga", b"spear bullet"),
            ("HUNTDAT/MENU/PICS/WEAPON3.tga", b"spear pic"),
            ("HUNTDAT/MENU/TXT/WEAPON3.TXT", b"spear text"),
        ],
    );
    d
}

fn pick_of(
    model: &str,
    name: &str,
    price: i32,
    pic: &str,
    text: &str,
) -> (String, (String, i32, String, String)) {
    (model.into(), (name.into(), price, pic.into(), text.into()))
}

#[test]
fn a_menu_weapon_keeps_the_name_its_menu_gave_it() {
    let w = World::new("names");
    let built = w.build(&[&w.redux, &w.kings]);
    let g = over(&w, &built, 2, &[]);
    let names: Vec<String> = g.offer().into_iter().map(|o| o.0).collect();
    assert!(names.contains(&"OU Shotgun".to_string()), "{names:?}");
    assert!(names.contains(&"Tactical Rifle".to_string()), "{names:?}");
    assert!(!names.contains(&"Shotgun".to_string()));
    assert!(!names.contains(&"Tac Rifle".to_string()));
    // The definitions keep their own names.
    let defined: Vec<String> = g.defined().into_iter().map(|d| d.0).collect();
    assert!(defined.contains(&"Shotgun".to_string()));
    assert!(defined.contains(&"Tac Rifle".to_string()));
}

#[test]
fn an_unlisted_weapon_is_defined_with_its_files_and_not_offered() {
    let w = World::new("hidden");
    let built = w.build(&[&w.kings]);
    assert!(built
        .report
        .contains("'DP12 Pitbull' is defined but not on its menu"));
    let g = over(&w, &built, 1, &[]);
    // Offered: the base's two and the game's two, at their authored prices.
    assert_eq!(
        g.offer(),
        [
            ("Pistol".to_string(), 5),
            ("Rifle".to_string(), 6),
            ("Camo Pistol".to_string(), 45),
            ("Tactical Rifle".to_string(), 450),
        ]
    );
    // Defined: those four, then the unlisted one, whole.
    let defined = g.defined();
    assert_eq!(defined.len(), 5);
    assert_eq!(defined[4].0, "DP12 Pitbull");
    assert_eq!(
        g.read(&format!("HUNTDAT/WEAPONS/{}", defined[4].1))
            .as_deref(),
        Some(&b"kings dp12"[..])
    );
    let dp = &g.weapons()[4];
    assert_eq!(
        g.read(&format!("HUNTDAT/WEAPONS/{}", get(dp, "pic1")))
            .as_deref(),
        Some(&b"kings bullet 8"[..])
    );
    assert_eq!(get(dp, "shots"), "6");
    // Its menu picture is not shown over any listed weapon.
    for k in 1..=4 {
        let pic = g.read(&format!("HUNTDAT/MENU/PICS/WEAPON{k}.TGA"));
        assert_ne!(pic.as_deref(), Some(&b"kings dp12 pic"[..]), "weapon {k}");
    }
}

#[test]
fn both_standalone_orders_keep_each_menu_weapon_with_its_own_definition() {
    for order in [0, 1] {
        let w = World::new(&format!("order{order}"));
        let games = if order == 0 {
            vec![&w.kings, &w.redux]
        } else {
            vec![&w.redux, &w.kings]
        };
        let built = w.build(&games);
        let g = over(&w, &built, 2, &[]);
        let defined = g.defined();
        // Every offered weapon k is `_RES.TXT`'s weapon k, with its own
        // price, picture and text; the unlisted one is last.
        let kings_picks = [
            pick_of(
                "camo.car",
                "Camo Pistol",
                45,
                "kings camo pic",
                "kings camo text",
            ),
            pick_of(
                "tac.car",
                "Tactical Rifle",
                450,
                "kings tac pic",
                "kings tac text",
            ),
        ];
        let redux_picks = [
            pick_of(
                "c2allo.car",
                "Rifle",
                60,
                "redux rifle pic",
                "redux rifle text",
            ),
            pick_of(
                "shotgun.car",
                "OU Shotgun",
                300,
                "redux shotgun pic",
                "redux shotgun text",
            ),
        ];
        assert_eq!(g.offer().len(), 6, "order {order}");
        assert_eq!(defined.len(), 7, "order {order}");
        assert_eq!(defined[6].0, "DP12 Pitbull");
        // Models are under the standalone's own prefix in the combined game.
        let own = |p: (String, (String, i32, String, String)),
                   pick: (String, (String, i32, String, String))| {
            assert!(p.0.ends_with(&pick.0), "{} for {}", p.0, pick.0);
            assert_eq!(p.1, pick.1);
        };
        let (first, second) = if order == 0 {
            (&kings_picks, &redux_picks)
        } else {
            (&redux_picks, &kings_picks)
        };
        own(g.pick(2), first[0].clone());
        own(g.pick(3), first[1].clone());
        own(g.pick(4), second[0].clone());
        own(g.pick(5), second[1].clone());
        // The base's two and the same-named Rifles stay apart.
        assert_eq!(g.pick(0).1 .0, "Pistol");
        assert_eq!(g.pick(1).1 .0, "Rifle");
        assert_eq!(
            g.read("HUNTDAT/WEAPONS/rifle.car").as_deref(),
            Some(&b"base rifle"[..])
        );
        assert_eq!(g.pick(1).1 .1, 6);
    }
}

#[test]
fn an_add_on_weapon_goes_before_the_unlisted_ones_at_its_menu_position() {
    let w = World::new("spear");
    let built = w.build(&[&w.kings]);
    let without = over(&w, &built, 1, &[]);
    let sp = spear(&w);
    let g = over(&w, &built, 1, &[&sp]);
    // Offered: everything before, then the Speargun at its price.
    let mut offer = without.offer();
    offer.push(("Speargun".into(), 80));
    assert_eq!(g.offer(), offer);
    // Defined: the same, the Speargun at the menu's next number, the
    // unlisted weapon still last and untouched.
    let before = without.weapons();
    let now = g.weapons();
    assert_eq!(now.len(), before.len() + 1);
    assert_eq!(&now[..4], &before[..4]);
    assert_eq!(get(&now[4], "name"), "Speargun");
    assert_eq!(now[5], before[4]);
    assert_eq!(get(&now[5], "name"), "DP12 Pitbull");
    // Its menu files at its number; Camo Pistol keeps its own.
    assert_eq!(g.pick(4).1 .2, "spear pic");
    assert_eq!(g.pick(4).1 .3, "spear text");
    assert_eq!(g.pick(2).1 .2, "kings camo pic");
    assert_eq!(g.pick(2).1 .0, "Camo Pistol");
    assert_ne!(get(&now[2], "file"), get(&now[4], "file"));
    assert_eq!(
        g.read(&format!("HUNTDAT/WEAPONS/{}", get(&now[4], "pic1")))
            .as_deref(),
        Some(&b"spear bullet"[..])
    );
    assert_eq!(
        g.read(&format!("HUNTDAT/WEAPONS/{}", get(&now[2], "pic1")))
            .as_deref(),
        Some(&b"kings bullet 6"[..])
    );
}

#[test]
fn a_game_without_menu_pictures_or_texts_still_lists_its_weapons() {
    let w = World::new("nopics");
    for p in ["PICS", "TXT"] {
        let _ = std::fs::remove_dir_all(w.kings.join(format!("HUNTDAT/MENU/{p}")));
    }
    let built = w.build(&[&w.kings]);
    let g = over(&w, &built, 1, &[]);
    assert_eq!(g.offer().len(), 4);
    assert_eq!(g.offer()[3], ("Tactical Rifle".to_string(), 450));
    // The base's own are as they were.
    assert_eq!(g.pick(0).1 .2, "base pistol pic");
}

#[test]
fn an_unlisted_weapon_with_no_model_is_still_defined() {
    let w = World::new("nomodel");
    std::fs::remove_file(w.kings.join("HUNTDAT/WEAPONS/dp12.car")).expect("rm");
    let built = w.build(&[&w.kings]);
    let g = over(&w, &built, 1, &[]);
    let dp = g.weapons().last().expect("weapon");
    assert_eq!(get(dp, "name"), "DP12 Pitbull");
    assert_eq!(g.offer().len(), 4);
    // The missing model is a finding, not a silent loss.
    let file = get(dp, "file");
    assert!(g.read(&format!("HUNTDAT/WEAPONS/{file}")).is_none());
}

#[test]
fn a_recipe_weapon_restriction_still_reaches_an_unlisted_weapon_by_name() {
    let w = World::new("rules");
    let built = w.build(&[&w.kings]);
    let mut g = over(&w, &built, 1, &[]);
    push(
        &mut g.pk.vfs,
        &[WeaponRule {
            name: "DP12 Pitbull".into(),
            allow_tranq: Some(false),
            allow_trophy: None,
        }],
    )
    .expect("rules");
    let res = parse(&g.pk.vfs.read("HUNTDAT/_RES.TXT").expect("res"));
    let ws = &res.section("weapons").expect("weapons").blocks;
    assert_eq!(get(ws.last().expect("w"), "c2rs_allow_tranq"), "0");
    assert_eq!(get(&ws[2], "c2rs_allow_tranq"), "");
}

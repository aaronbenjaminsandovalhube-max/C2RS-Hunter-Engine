//! Shared fixtures of the table-merge tests: synthetic base, standalones
//! and add-ons, and the combined game read back.
#![allow(clippy::expect_used, dead_code)]

pub mod hunter;

use std::path::{Path, PathBuf};

use c2_formats::res_txt::{Block, ResTxt};
use c2_mods::standalone::{add_on_sources, build, Ambients, Built, Options};
use c2_mods::table_merge::Class;
use c2_mods::Pack;

pub fn write(root: &Path, files: &[(&str, &[u8])]) {
    for (p, d) in files {
        let p = root.join(p);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, d).expect("write");
    }
}

pub fn model() -> Vec<u8> {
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

pub const HUNTER: &str = "{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n";

/// A character block with `body` (links, conditions) after its keys.
pub fn ch(name: &str, file: &str, ai: u32, body: &str) -> String {
    format!("{{\n name = '{name}'\n file = '{file}'\n ai = {ai}\n callNo = 0\n{body}}}\n")
}

pub fn spawn_link(g: usize) -> String {
    format!(" spawninfo {{\n  spawngroup = {g}\n  spawnratio = 1\n }}\n")
}

pub fn pack_link(g: usize) -> String {
    format!(" packinfo {{\n  group = {g}\n  ratio = 1\n }}\n")
}

/// The table sections. A spawn group is marked by its `spawnmax`, a pack
/// group by `packMax` (and the spawn group it holds), a trophy group by the
/// `tropPos` of its one spot.
pub fn tables(spawn: &[i32], packs: &[(i32, usize)], trophy: Option<&[i32]>) -> String {
    let mut s = String::from("spawntable {\n");
    for m in spawn {
        s += &format!(" spawngroup {{\n  spawnmax = {m}\n }}\n");
    }
    s += "}\npacktable {\n";
    for (m, g) in packs {
        s += &format!(" packgroup {{\n  packMax = {m}\n{}\n }}\n", spawn_link(*g));
    }
    s += "}\n";
    if let Some(t) = trophy {
        s += "trophytable {\n";
        for p in t {
            s += &format!(" trophygroup {{\n  tropinfo {{\n   tropPos = {p}\n  }}\n }}\n");
        }
        s += "}\n";
    }
    s
}

pub fn res(chars: &str, tables: &str) -> String {
    // As in the games: the trophy table is read before the characters.
    let (tables, trophy) = tables.split_at(tables.find("trophytable {").unwrap_or(tables.len()));
    format!(
        "weapons {{\n{{\n name = 'Pistol'\n file = 'pistol.car'\n pic1 = 'b.tga'\n}}\n}}\n{trophy}characters {{\n{HUNTER}{chars}}}\n{tables}prices {{\n start = 100\n area = 10\n dino = 20\n weapon = 5\n}}\n.\n"
    )
}

pub fn menu() -> String {
    "weapons {\n{\n name = 'Pistol'\n}\n}\ncharacters {\n{\n name = 'Raptor'\n ai = 10\n}\n}\nprices {\n start = 100\n area = 10\n dino = 20\n weapon = 5\n}\n.\n".to_string()
}

/// The base: spawn groups 3 and 4, pack group 3 (holding spawn group 1),
/// trophy group 5 when it has a trophy table.
pub fn base_tables(trophy: bool) -> String {
    tables(&[3, 4], &[(3, 1)], trophy.then_some(&[5][..]))
}

pub fn base_chars() -> String {
    ch(
        "Raptor",
        "velo.car",
        15,
        &format!("{}{} tropgroup = 0\n", spawn_link(0), pack_link(0)),
    )
}

pub struct World {
    pub root: PathBuf,
    pub base: PathBuf,
    pub kings: PathBuf,
    pub redux: PathBuf,
    pub out: PathBuf,
}

impl World {
    pub fn new(tag: &str, trophy: bool) -> Self {
        let root =
            std::env::temp_dir().join(format!("c2-table-merge-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let base = root.join("base");
        write(
            &base,
            &[
                (
                    "HUNTDAT/_RES.TXT",
                    res(&base_chars(), &base_tables(trophy)).as_bytes(),
                ),
                ("HUNTDAT/_MENU.TXT", menu().as_bytes()),
                ("HUNTDAT/hunter.car", &model()),
                ("HUNTDAT/velo.car", b"raptor"),
                ("HUNTDAT/AREAS/AREA1.MAP", b"base map 1"),
            ],
        );
        // Standalones: their own tables, their animals' links in them.
        let standalone = |name: &str, file: &str, spawn: &[i32], pack: (i32, usize), t: i32| {
            let body = format!("{}{} tropgroup = 0\n", spawn_link(1), pack_link(0));
            vec![
                (
                    "HUNTDAT/_RES.TXT".to_string(),
                    res(
                        &ch(name, file, 10, &body),
                        &tables(spawn, &[pack], Some(&[t])),
                    )
                    .into_bytes(),
                ),
                (
                    "HUNTDAT/_MENU.TXT".to_string(),
                    menu().replace("Raptor", name).into_bytes(),
                ),
                (format!("HUNTDAT/{file}"), name.as_bytes().to_vec()),
                ("HUNTDAT/hunter.car".to_string(), model()),
                (
                    "HUNTDAT/AREAS/AREA1.MAP".to_string(),
                    name.as_bytes().to_vec(),
                ),
            ]
        };
        let put = |dir: &Path, files: Vec<(String, Vec<u8>)>| {
            let files: Vec<(&str, &[u8])> = files
                .iter()
                .map(|(p, d)| (p.as_str(), d.as_slice()))
                .collect();
            write(dir, &files);
        };
        let kings = root.join("kings");
        put(
            &kings,
            standalone("Hadro", "hadro.car", &[31, 32], (41, 0), 51),
        );
        let redux = root.join("redux");
        put(
            &redux,
            standalone("Iguana", "igua.car", &[61, 62], (71, 1), 81),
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

    pub fn combine(&self, games: &[&PathBuf]) -> Built {
        let games: Vec<PathBuf> = games.iter().map(|g| (*g).clone()).collect();
        build(
            std::slice::from_ref(&self.base),
            &games,
            &self.out,
            &Options {
                ambients: Ambients::Tied,
                skip: vec![Default::default(); games.len()],
                unlisted: Vec::new(),
            },
        )
        .expect("build")
    }

    /// An add-on: a whole copy of the base's `_RES.TXT` with these
    /// characters after the base's and these tables.
    pub fn addon(&self, name: &str, chars: &str, tables: &str) -> PathBuf {
        let d = self.root.join(name);
        write(
            &d,
            &[
                (
                    "HUNTDAT/_RES.TXT",
                    res(&format!("{}{chars}", base_chars()), tables).as_bytes(),
                ),
                ("HUNTDAT/newbie.car", b"newbie"),
                ("HUNTDAT/other.car", b"other"),
            ],
        );
        d
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub fn parse(bytes: &[u8]) -> ResTxt {
    ResTxt::parse(&String::from_utf8_lossy(bytes)).expect("parse")
}

/// The built game's `_RES.TXT`.
pub struct Game {
    pub pk: Pack,
    pub res: ResTxt,
}

pub fn finish(pk: Pack) -> Game {
    let path = pk
        .vfs
        .resolve("huntdat/_res.txt")
        .expect("res")
        .path
        .clone();
    let res = parse(&pk.vfs.read(&path).expect("read res"));
    Game { pk, res }
}

/// Add-ons over the base alone.
pub fn over_base(w: &World, addons: &[&PathBuf]) -> Game {
    let v = c2_mods::vanilla(std::slice::from_ref(&w.base)).expect("vanilla");
    let sources = addons
        .iter()
        .map(|a| c2_mods::load_mod(&v, a).expect("load"))
        .collect();
    finish(c2_mods::build(std::slice::from_ref(&w.base), sources).expect("build"))
}

/// Add-ons over the combined game.
pub fn over(w: &World, built: &Built, addons: &[&PathBuf]) -> Game {
    let v = c2_mods::vanilla(std::slice::from_ref(&w.out)).expect("vanilla");
    let sources = addons
        .iter()
        .map(|a| c2_mods::load_mod(&v, a).expect("load"))
        .collect();
    let o = Options {
        ambients: Ambients::Tied,
        skip: Vec::new(),
        unlisted: Vec::new(),
    };
    finish(add_on_sources(&w.out, sources, built, &o, &Default::default()).expect("add-ons"))
}

pub fn name(b: &Block) -> String {
    b.get(&["name"])
        .unwrap_or_default()
        .trim_matches('\'')
        .to_string()
}

impl Game {
    pub fn character(&self, n: &str) -> &Block {
        self.res
            .section("characters")
            .expect("characters")
            .blocks
            .iter()
            .find(|b| name(b) == n)
            .unwrap_or_else(|| panic!("no character '{n}'"))
    }

    /// The groups of one table, by position.
    pub fn groups(&self, table: &str, sub: &str) -> Vec<&Block> {
        self.res
            .sections
            .iter()
            .filter(|s| s.name.eq_ignore_ascii_case(table))
            .flat_map(|s| s.subs.iter())
            .filter(|s| s.name.eq_ignore_ascii_case(sub))
            .map(|s| &s.block)
            .collect()
    }

    /// Group `g` of a table, marked by the value of `key`.
    pub fn mark(&self, table: &str, sub: &str, g: usize, key: &str) -> String {
        self.groups(table, sub)
            .get(g)
            .unwrap_or_else(|| panic!("no {sub} {g}"))
            .get(&[key])
            .unwrap_or_default()
            .to_string()
    }

    /// The spawn groups' marks (`spawnmax`), in order.
    pub fn spawn_marks(&self) -> Vec<String> {
        (0..self.groups("spawntable", "spawngroup").len())
            .map(|g| self.mark("spawntable", "spawngroup", g, "spawnmax"))
            .collect()
    }

    /// What `spawninfo` links of `b` (anywhere in it) resolve to: the
    /// groups' `spawnmax`.
    pub fn spawns(&self, b: &Block) -> Vec<String> {
        let mut out = Vec::new();
        collect(b, "spawninfo", "spawngroup", &mut out);
        out.iter()
            .map(|g| self.mark("spawntable", "spawngroup", *g, "spawnmax"))
            .collect()
    }

    /// What `packinfo` links of `b` resolve to: each pack group's `packMax`
    /// and the `spawnmax` of the spawn group it holds.
    pub fn packs(&self, b: &Block) -> Vec<(String, Vec<String>)> {
        let mut out = Vec::new();
        collect(b, "packinfo", "group", &mut out);
        out.iter()
            .map(|g| {
                let pg = self.groups("packtable", "packgroup")[*g];
                (
                    self.mark("packtable", "packgroup", *g, "packMax"),
                    self.spawns(pg),
                )
            })
            .collect()
    }

    /// What `tropgroup` of `b` resolves to: the `tropPos` of the group's
    /// spot, or `None` for a number with no group.
    pub fn trophies(&self, b: &Block) -> Vec<Option<String>> {
        let groups: Vec<&c2_formats::res_txt::Sub> = self
            .res
            .sections
            .iter()
            .filter(|s| s.name.eq_ignore_ascii_case("trophytable"))
            .flat_map(|s| s.subs.iter())
            .collect();
        b.all("tropgroup")
            .map(|v| {
                let g: usize = v.trim().parse().ok()?;
                let spot = groups.get(g)?.block.subs.first()?;
                Some(spot.block.get(&["tropPos"])?.to_string())
            })
            .collect()
    }

    /// What the engine's own parser makes of the file, in the trophy room.
    pub fn engine(&self) -> c2_formats::mee::Tables {
        let hunt = c2_formats::mee::Hunt {
            area: None,
            time: 1,
            picked: c2_formats::bits::Bits::NONE,
        };
        c2_formats::mee::Tables::read(&self.res, &hunt)
    }

    /// The `tropPos` of every spot the engine gives character `n`, in the
    /// engine's order: `tropgroup` links only bind to groups read before
    /// the character.
    pub fn engine_spots(&self, n: &str) -> Vec<usize> {
        let at = self
            .res
            .section("characters")
            .expect("characters")
            .blocks
            .iter()
            .position(|b| name(b) == n)
            .unwrap_or_else(|| panic!("no character '{n}'"));
        self.engine()
            .trophies
            .iter()
            .filter(|t| t.chars.contains(&at))
            .map(|t| t.pos)
            .collect()
    }

    /// Where a section is in the file.
    pub fn section_at(&self, n: &str) -> Option<usize> {
        self.res
            .sections
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(n))
    }

    pub fn findings(&self, source: &str, class: Class) -> usize {
        self.pk
            .tables
            .findings
            .iter()
            .filter(|f| f.source == source && f.class == class)
            .count()
    }
}

/// The numbers `key` is given in every `sub { .. }` under `b`.
pub fn collect(b: &Block, sub: &str, key: &str, out: &mut Vec<usize>) {
    for s in &b.subs {
        if s.name.trim().eq_ignore_ascii_case(sub) {
            if let Some(v) = s.block.get(&[key]) {
                out.push(v.trim().parse().expect("number"));
            }
        } else {
            collect(&s.block, sub, key, out);
        }
    }
}

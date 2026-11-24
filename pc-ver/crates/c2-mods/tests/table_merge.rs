//! C5-A: an add-on's spawn, pack and trophy groups over a combined game,
//! through the real combine (`standalone::build`) and add-on merge
//! (`add_on_sources`, `pack::build`), with synthetic games. Every check
//! reads the *contents* of the group a link resolves to: a link in range is
//! not a correct link.
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use c2_formats::res_txt::{Block, ResTxt};
use c2_mods::standalone::{add_on_sources, build, Ambients, Built, Options};
use c2_mods::table_merge::{Class, Link};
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

const HUNTER: &str = "{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n";

/// A character block with `body` (links, conditions) after its keys.
fn ch(name: &str, file: &str, ai: u32, body: &str) -> String {
    format!("{{\n name = '{name}'\n file = '{file}'\n ai = {ai}\n callNo = 0\n{body}}}\n")
}

fn spawn_link(g: usize) -> String {
    format!(" spawninfo {{\n  spawngroup = {g}\n  spawnratio = 1\n }}\n")
}

fn pack_link(g: usize) -> String {
    format!(" packinfo {{\n  group = {g}\n  ratio = 1\n }}\n")
}

/// The table sections. A spawn group is marked by its `spawnmax`, a pack
/// group by `packMax` (and the spawn group it holds), a trophy group by the
/// `tropPos` of its one spot.
fn tables(spawn: &[i32], packs: &[(i32, usize)], trophy: Option<&[i32]>) -> String {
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

fn res(chars: &str, tables: &str) -> String {
    // As in the games: the trophy table is read before the characters.
    let (tables, trophy) = tables.split_at(tables.find("trophytable {").unwrap_or(tables.len()));
    format!(
        "weapons {{\n{{\n name = 'Pistol'\n file = 'pistol.car'\n pic1 = 'b.tga'\n}}\n}}\n{trophy}characters {{\n{HUNTER}{chars}}}\n{tables}prices {{\n start = 100\n area = 10\n dino = 20\n weapon = 5\n}}\n.\n"
    )
}

fn menu() -> String {
    "weapons {\n{\n name = 'Pistol'\n}\n}\ncharacters {\n{\n name = 'Raptor'\n ai = 10\n}\n}\nprices {\n start = 100\n area = 10\n dino = 20\n weapon = 5\n}\n.\n".to_string()
}

/// The base: spawn groups 3 and 4, pack group 3 (holding spawn group 1),
/// trophy group 5 when it has a trophy table.
fn base_tables(trophy: bool) -> String {
    tables(&[3, 4], &[(3, 1)], trophy.then_some(&[5][..]))
}

fn base_chars() -> String {
    ch(
        "Raptor",
        "velo.car",
        15,
        &format!("{}{} tropgroup = 0\n", spawn_link(0), pack_link(0)),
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
    fn new(tag: &str, trophy: bool) -> Self {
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

    fn combine(&self, games: &[&PathBuf]) -> Built {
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
    fn addon(&self, name: &str, chars: &str, tables: &str) -> PathBuf {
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

fn parse(bytes: &[u8]) -> ResTxt {
    ResTxt::parse(&String::from_utf8_lossy(bytes)).expect("parse")
}

/// The built game's `_RES.TXT`.
struct Game {
    pk: Pack,
    res: ResTxt,
}

fn finish(pk: Pack) -> Game {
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
fn over_base(w: &World, addons: &[&PathBuf]) -> Game {
    let v = c2_mods::vanilla(std::slice::from_ref(&w.base)).expect("vanilla");
    let sources = addons
        .iter()
        .map(|a| c2_mods::load_mod(&v, a).expect("load"))
        .collect();
    finish(c2_mods::build(std::slice::from_ref(&w.base), sources).expect("build"))
}

/// Add-ons over the combined game.
fn over(w: &World, built: &Built, addons: &[&PathBuf]) -> Game {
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

fn name(b: &Block) -> String {
    b.get(&["name"])
        .unwrap_or_default()
        .trim_matches('\'')
        .to_string()
}

impl Game {
    fn character(&self, n: &str) -> &Block {
        self.res
            .section("characters")
            .expect("characters")
            .blocks
            .iter()
            .find(|b| name(b) == n)
            .unwrap_or_else(|| panic!("no character '{n}'"))
    }

    /// The groups of one table, by position.
    fn groups(&self, table: &str, sub: &str) -> Vec<&Block> {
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
    fn mark(&self, table: &str, sub: &str, g: usize, key: &str) -> String {
        self.groups(table, sub)
            .get(g)
            .unwrap_or_else(|| panic!("no {sub} {g}"))
            .get(&[key])
            .unwrap_or_default()
            .to_string()
    }

    /// The spawn groups' marks (`spawnmax`), in order.
    fn spawn_marks(&self) -> Vec<String> {
        (0..self.groups("spawntable", "spawngroup").len())
            .map(|g| self.mark("spawntable", "spawngroup", g, "spawnmax"))
            .collect()
    }

    /// What `spawninfo` links of `b` (anywhere in it) resolve to: the
    /// groups' `spawnmax`.
    fn spawns(&self, b: &Block) -> Vec<String> {
        let mut out = Vec::new();
        collect(b, "spawninfo", "spawngroup", &mut out);
        out.iter()
            .map(|g| self.mark("spawntable", "spawngroup", *g, "spawnmax"))
            .collect()
    }

    /// What `packinfo` links of `b` resolve to: each pack group's `packMax`
    /// and the `spawnmax` of the spawn group it holds.
    fn packs(&self, b: &Block) -> Vec<(String, Vec<String>)> {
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
    fn trophies(&self, b: &Block) -> Vec<Option<String>> {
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
    fn engine(&self) -> c2_formats::mee::Tables {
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
    fn engine_spots(&self, n: &str) -> Vec<usize> {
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
    fn section_at(&self, n: &str) -> Option<usize> {
        self.res
            .sections
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(n))
    }

    fn findings(&self, source: &str, class: Class) -> usize {
        self.pk
            .tables
            .findings
            .iter()
            .filter(|f| f.source == source && f.class == class)
            .count()
    }
}

/// The numbers `key` is given in every `sub { .. }` under `b`.
fn collect(b: &Block, sub: &str, key: &str, out: &mut Vec<usize>) {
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

/// An add-on with a new spawn group (77), a new pack group (9, holding the
/// new spawn group) and an animal using them, the base's group 0, a
/// conditional link to the new spawn group, and a link to a group its game
/// does not have.
fn newbie_tables() -> String {
    tables(&[3, 4, 77], &[(3, 1), (9, 2)], Some(&[5][..]))
}

fn newbie() -> String {
    ch(
        "Newbie",
        "newbie.car",
        15,
        &format!(
            "{}{}{} tropgroup = 0\n overwrite area2 {{\n{}}}\n",
            spawn_link(0),
            pack_link(1),
            "",
            spawn_link(2)
        ),
    )
}

#[test]
fn base_only_addon_with_a_new_pack_group_keeps_it() {
    let w = World::new("base-only", true);
    let a = w.addon("a", &newbie(), &newbie_tables());
    let g = over_base(&w, &[&a]);
    let n = g.character("Newbie");
    // Its pack group is appended (the base had one) with its own spawn group.
    assert_eq!(g.groups("packtable", "packgroup").len(), 2);
    assert_eq!(g.packs(n), vec![("9".into(), vec!["77".into()])]);
    // The base group it also uses is the base's, unchanged.
    assert_eq!(g.spawn_marks(), ["3", "4", "77"]);
    assert_eq!(g.spawns(n), ["3", "77"], "base group 0, then the new one");
    assert_eq!(g.trophies(n), [Some("5".into())]);
    // The base's own animal is untouched.
    let r = g.character("Raptor");
    assert_eq!(g.packs(r), vec![("3".into(), vec!["4".into()])]);
    assert_eq!(g.pk.tables.count(Class::Dangling), 0);
    assert_eq!(g.pk.tables.count(Class::CrossSource), 0);
}

#[test]
fn a_full_copy_with_unchanged_groups_changes_nothing() {
    let w = World::new("copy", true);
    let built = w.combine(&[&w.kings, &w.redux]);
    let a = w.addon("a", "", &base_tables(true));
    let g = over(&w, &built, &[&a]);
    // Base, Kings, Redux: six spawn groups, three pack groups, as combined.
    assert_eq!(
        g.spawn_marks(),
        ["3", "4", "31", "32", "61", "62"],
        "no group added, none replaced"
    );
    assert_eq!(g.groups("packtable", "packgroup").len(), 3);
    assert_eq!(g.groups("trophytable", "trophygroup").len(), 1);
    assert!(g.pk.merged.conflicts.is_empty());
    let r = g.character("Raptor");
    assert_eq!(g.packs(r), vec![("3".into(), vec!["4".into()])]);
}

#[test]
fn an_appended_character_never_lands_on_a_standalones_group() {
    let w = World::new("appended", true);
    // Both orders of the two standalones: the combined numbers differ, the
    // groups Newbie reaches do not.
    for games in [[&w.kings, &w.redux], [&w.redux, &w.kings]] {
        let built = w.combine(&games);
        let a = w.addon("a", &newbie(), &newbie_tables());
        let g = over(&w, &built, &[&a]);
        let n = g.character("Newbie");
        // New spawn group after the six, new pack group after the three.
        assert_eq!(g.spawn_marks().len(), 7);
        assert_eq!(g.spawn_marks()[6], "77");
        assert_eq!(g.groups("packtable", "packgroup").len(), 4);
        // Unchanged base group 0, then (conditional) the appended group.
        assert_eq!(g.spawns(n), ["3", "77"]);
        // Its pack group: the appended one, holding the appended spawn group
        // (the nested link is translated too).
        assert_eq!(g.packs(n), vec![("9".into(), vec!["77".into()])]);
        // The conditional header is untouched.
        let cond = n
            .subs
            .iter()
            .find(|s| s.name.starts_with("overwrite"))
            .expect("condition");
        assert_eq!(cond.name, "overwrite area2");
        assert_eq!(g.findings("a", Class::CrossSource), 0);
        assert_eq!(g.findings("a", Class::Dangling), 0);
        assert!(g.pk.tables.count(Class::Valid) >= 6);
    }
}

#[test]
fn standalones_keep_their_own_groups_after_an_addon_appends() {
    let w = World::new("standalones", true);
    let built = w.combine(&[&w.kings, &w.redux]);
    let a = w.addon("a", &newbie(), &newbie_tables());
    let g = over(&w, &built, &[&a]);
    // Each standalone's animal still reaches its own groups.
    let h = g.character("Hadro");
    assert_eq!(g.spawns(h), ["32"]);
    assert_eq!(g.packs(h), vec![("41".into(), vec!["31".into()])]);
    let i = g.character("Iguana");
    assert_eq!(g.spawns(i), ["62"]);
    assert_eq!(g.packs(i), vec![("71".into(), vec!["62".into()])]);
    // Their `tropgroup 0` meant their own table, which is not carried (C5-B):
    // it must not land on the add-on's trophy group, so the add-on's groups
    // come after a reserved empty one.
    assert_eq!(
        g.trophies(h),
        [Some("5".into())],
        "the base's group 0, as before"
    );
    assert!(g.trophies(g.character("Newbie"))[0].is_some());
}

#[test]
fn an_addon_changing_a_base_spawn_group_replaces_it_for_everyone() {
    let w = World::new("modify", true);
    let built = w.combine(&[&w.kings]);
    // The base's spawn group 1 becomes 44 in this add-on.
    let a = w.addon(
        "a",
        &ch("Newbie", "newbie.car", 15, &spawn_link(1)),
        &tables(&[3, 44], &[(3, 1)], Some(&[5][..])),
    );
    let g = over(&w, &built, &[&a]);
    assert_eq!(
        g.spawn_marks(),
        ["3", "44", "31", "32"],
        "replaced in place"
    );
    assert_eq!(g.spawns(g.character("Newbie")), ["44"]);
    // The base's Raptor and its pack group (group 1) follow the change.
    assert_eq!(
        g.packs(g.character("Raptor")),
        vec![("3".into(), vec!["44".into()])]
    );
    // The standalone's own groups did not move.
    assert_eq!(g.spawns(g.character("Hadro")), ["32"]);
    assert!(g.pk.merged.conflicts.is_empty());
}

#[test]
fn two_addons_changing_one_group_conflict_and_the_later_wins() {
    let w = World::new("conflict", true);
    let built = w.combine(&[&w.kings]);
    let mk = |n: &str, v: i32| {
        w.addon(
            n,
            &ch("Newbie", "newbie.car", 15, &spawn_link(0)),
            &tables(&[v, 4], &[(3, 1)], Some(&[5][..])),
        )
    };
    let (a, b) = (mk("a", 11), mk("b", 22));
    let g = over(&w, &built, &[&a, &b]);
    assert_eq!(g.spawn_marks()[0], "22");
    let c =
        g.pk.merged
            .conflicts
            .iter()
            .find(|c| c.section == "spawntable")
            .expect("conflict");
    assert_eq!((c.what.as_str(), c.mods.len()), ("#0", 2));
    // The other order: the other wins.
    let g = over(&w, &built, &[&b, &a]);
    assert_eq!(g.spawn_marks()[0], "11");
    // Two add-ons making the same change do not conflict.
    let (a2, a3) = (mk("a2", 11), mk("a3", 11));
    let g = over(&w, &built, &[&a2, &a3]);
    assert!(g
        .pk
        .merged
        .conflicts
        .iter()
        .all(|c| c.section != "spawntable"));
}

#[test]
fn two_addons_introducing_different_group_zero_stay_apart() {
    // A base with no trophy table: each add-on's trophy group 0 is its own.
    let w = World::new("group-zero", false);
    let built = w.combine(&[&w.kings]);
    let mk = |n: &str, ch_name: &str, spot: i32| {
        w.addon(
            n,
            &ch(ch_name, "newbie.car", 15, " tropgroup = 0\n"),
            &tables(&[3, 4], &[(3, 1)], Some(&[spot][..])),
        )
    };
    let (a, b) = (mk("a", "Alpha", 71), mk("b", "Beta", 72));
    let g = over(&w, &built, &[&a, &b]);
    assert_eq!(g.trophies(g.character("Alpha")), [Some("71".into())]);
    assert_eq!(g.trophies(g.character("Beta")), [Some("72".into())]);
    // Neither is group 0, which the standalone's links still read as absent.
    let alpha = g
        .character("Alpha")
        .get(&["tropgroup"])
        .expect("link")
        .trim()
        .to_string();
    assert_ne!(alpha, "0");
    assert_eq!(g.trophies(g.character("Hadro")), [None]);
    assert_eq!(g.findings("a", Class::CrossSource), 0);
    assert_eq!(g.findings("b", Class::CrossSource), 0);
    // The same add-ons the other way round.
    let g = over(&w, &built, &[&b, &a]);
    assert_eq!(g.trophies(g.character("Alpha")), [Some("71".into())]);
    assert_eq!(g.trophies(g.character("Beta")), [Some("72".into())]);
}

#[test]
fn a_context_only_character_and_its_conditions_follow_the_new_groups() {
    let w = World::new("context", true);
    let built = w.combine(&[&w.kings]);
    // AI 0 at the top, an animal only under a condition (VM-BASILO-78).
    let body = format!(
        "overwrite area3 {{\n ai = 15\n{}{}}}\n",
        spawn_link(2),
        pack_link(1)
    );
    let a = w.addon("a", &ch("Ghost", "other.car", 0, &body), &newbie_tables());
    let g = over(&w, &built, &[&a]);
    let gh = g.character("Ghost");
    assert_eq!(gh.get(&["ai"]), Some("0"));
    assert_eq!(g.spawns(gh), ["77"]);
    assert_eq!(g.packs(gh), vec![("9".into(), vec!["77".into()])]);
    assert_eq!(g.findings("a", Class::CrossSource), 0);
}

#[test]
fn a_link_to_a_group_its_game_lacks_is_omitted_not_aliased() {
    let w = World::new("dangling", true);
    let built = w.combine(&[&w.kings, &w.redux]);
    // Its game has two spawn groups; combined number 4 is Redux's.
    let a = w.addon(
        "a",
        &ch(
            "Newbie",
            "newbie.car",
            15,
            &format!("{}{}", spawn_link(0), spawn_link(4)),
        ),
        &base_tables(true),
    );
    let g = over(&w, &built, &[&a]);
    let n = g.character("Newbie");
    assert_eq!(
        g.spawns(n),
        ["3"],
        "the missing link is gone, not Redux's group"
    );
    assert_eq!(g.findings("a", Class::Dangling), 1);
    assert!(g
        .pk
        .notes
        .iter()
        .any(|n| n.contains("`a`") && n.contains("point at no group")));
    // And never a cross-source finding for it.
    assert_eq!(g.findings("a", Class::CrossSource), 0);
}

#[test]
fn an_addon_without_tables_reads_its_numbers_as_the_bases() {
    let w = World::new("ambiguous", true);
    let built = w.combine(&[&w.kings]);
    // An add-on whose `_RES.TXT` has no tables: its numbers are the base's.
    let d = w.root.join("loose");
    write(
        &d,
        &[(
            "HUNTDAT/_RES.TXT",
            res(&ch("Odd", "other.car", 15, &spawn_link(0)), "").as_bytes(),
        )],
    );
    let g = over(&w, &built, &[&d]);
    // Its own game has no spawn table, so number 0 is the base's: valid.
    assert_eq!(g.spawns(g.character("Odd")), ["3"]);
    assert_eq!(g.findings("loose", Class::CrossSource), 0);
}

#[test]
fn the_link_kinds_are_the_three_group_links() {
    assert_eq!(Link::Spawn.word(), "spawninfo spawngroup");
    assert_eq!(Link::Pack.word(), "packinfo group");
    assert_eq!(Link::Trophy.word(), "tropgroup");
}

#[test]
fn a_new_trophy_table_is_written_before_the_characters_that_name_it() {
    // The base has no trophy table: the add-on's makes one. The engine binds
    // `tropgroup` to the groups read so far, so it must precede the
    // characters (C5-D).
    let w = World::new("trophy-order", false);
    let a = w.addon(
        "a",
        &ch("Alpha", "newbie.car", 15, " tropgroup = 0\n"),
        &tables(&[3, 4], &[(3, 1)], Some(&[71][..])),
    );
    let g = over_base(&w, &[&a]);
    let t = g.section_at("trophytable").expect("trophy table");
    assert!(t < g.section_at("characters").expect("characters"));
    assert_eq!(
        g.res
            .sections
            .iter()
            .filter(|s| s.name == "trophytable")
            .count(),
        1
    );
    assert_eq!(g.engine_spots("Alpha"), [71]);
}

#[test]
fn a_base_with_a_trophy_table_keeps_it_in_place_and_appends() {
    let w = World::new("trophy-existing", true);
    let order = |g: &Game| {
        g.res
            .sections
            .iter()
            .map(|s| s.name.to_ascii_lowercase())
            .collect::<Vec<_>>()
    };
    let a = w.addon(
        "a",
        &ch("Alpha", "newbie.car", 15, " tropgroup = 1\n"),
        &tables(&[3, 4], &[(3, 1)], Some(&[5, 72][..])),
    );
    let g = over_base(&w, &[&a]);
    let base_order = order(&finish(
        c2_mods::build(std::slice::from_ref(&w.base), Vec::new()).expect("base"),
    ));
    assert_eq!(order(&g), base_order, "no section is added or moved");
    assert_eq!(g.engine_spots("Alpha"), [72]);
    assert_eq!(g.engine_spots("Raptor"), [5]);
}

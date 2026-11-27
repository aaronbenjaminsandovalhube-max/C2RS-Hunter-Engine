//! Per-hunt weapon models, end to end: synthetic games cooked by the real
//! cooker, then read as the 3DS reads them (`weapon_harness`). For every
//! area, time of day and pick, the model, texture and sounds the 3DS would
//! load must be those of the file the hunt's rules name.
//!
//! `C2_COOK_BIN` runs another cooker binary, to show a test fails without
//! the change it covers.
#![allow(clippy::expect_used)]

#[path = "../../c2-3ds/src/pack_info.rs"]
#[allow(dead_code)]
mod pack_info;
#[path = "../../c2-3ds/src/rules.rs"]
#[allow(dead_code)]
mod rules;
mod weapon_fixtures;
mod weapon_harness;

use std::path::Path;

use c2_core::area::TimeOfDay;
use c2_core::game::WeaponAnims;
use c2_formats::bits::Bits;
use c2_formats::cooked::write_pack;
use pack_info::WeaponModel;
use weapon_fixtures::*;
use weapon_harness::*;

/// Cooks `game` and compares every context with the sources in `dirs`:
/// the pack, its contexts and the cooker's output.
fn parity(
    s: &Scratch,
    game: &Path,
    extra: &[&std::ffi::OsStr],
    dirs: &[&Path],
) -> (Pack, Vec<Context>, String) {
    let out = s.0.join("pack.c2pk");
    let log = cook(game, extra, &out);
    let pack = open(&out);
    let all = contexts(&pack);
    let files = all.iter().map(|c| c.file.clone()).collect();
    let want = reference("o3ds", &s.0, dirs, &files);
    let mut wrong = Vec::new();
    for c in &all {
        let expected = want.get(&pack_info::weapon_key(&c.file));
        if let Some(how) = difference(c, &want) {
            wrong.push(format!(
                "{} {:?} picked {}: '{}' {} ({how})",
                c.area,
                c.time,
                c.picked.iter().count(),
                c.weapon,
                c.file,
            ));
        }
        // The animation timings and sound table the game plays by.
        if let (Some(m), Some(e)) = (&c.model, expected) {
            let car = c2_formats::car::parse(&e.car).expect("reference car");
            let hunt = pack.rules.hunt_with(&c.area, c.time, c.picked, &[]);
            let def = hunt
                .res
                .weapons
                .iter()
                .find(|d| d.name.as_deref() == Some(c.weapon.as_str()))
                .expect("definition");
            let info = c2_core::game::WeaponInfo::from_def(def);
            let anims = WeaponAnims::from_car(&info, &car);
            assert_eq!(format!("{:?}", c.anims), format!("{anims:?}"), "{}", c.file);
            assert!(m.sounds.iter().all(Option::is_some), "{}: sounds", c.file);
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} contexts differ:\n{}",
        wrong.len(),
        all.len(),
        wrong.join("\n")
    );
    (pack, all, log)
}

/// The file weapon `name` takes on `area` at `time` with nothing picked.
fn file_at<'a>(all: &'a [Context], weapon: &str, area: &str, time: TimeOfDay) -> &'a str {
    &all.iter()
        .find(|c| c.weapon == weapon && c.area == area && c.time == time && c.picked == Bits::NONE)
        .expect("context")
        .file
}

fn alt_entries(p: &Pack) -> Vec<&str> {
    p.entries
        .keys()
        .map(String::as_str)
        .filter(|n| n.contains("WALT"))
        .collect()
}

#[test]
fn weapons_with_one_model_cook_as_before() {
    let s = Scratch::new("one");
    let guns = [
        gun("Pistol", "pistol.car", &[]),
        // Conditions that change values, not the model.
        gun("Rifle", "rifle.car", &[("overwrite area2", "shots = 9")]),
    ];
    let dir = game(
        &s.0,
        "g",
        2,
        &guns,
        2,
        &[("pistol.car", 2, 2), ("rifle.car", 3, 3)],
    );
    let (p, all, _) = parity(&s, &dir, &[], &[&dir]);
    assert_eq!(all.len(), 2 * 3 * 3 * 2);
    assert!(p.info.weapon_alts.is_empty() && p.info.weapon_bases.is_empty());
    assert_eq!(alt_entries(&p), Vec::<&str>::new());
    let info = String::from_utf8_lossy(&p.entries["C2RS/INFO.TXT"].1).into_owned();
    assert!(!info.contains("weapon_"), "{info}");
}

const TWO_MAPS: &[Gun] = &[gun(
    "Camo",
    "camo.car",
    &[("overwrite area2", "file = 'camo_b.car'")],
)];

#[test]
fn each_map_gets_its_own_model() {
    let s = Scratch::new("two");
    let dir = game(
        &s.0,
        "g",
        2,
        TWO_MAPS,
        1,
        &[("camo.car", 2, 2), ("camo_b.car", 9, 2)],
    );
    let (p, all, _) = parity(&s, &dir, &[], &[&dir]);
    assert_eq!(file_at(&all, "Camo", "AREA1", TimeOfDay::Day), "camo.car");
    assert_eq!(file_at(&all, "Camo", "AREA2", TimeOfDay::Day), "camo_b.car");
    let on = |area: &str| {
        let c = all.iter().find(|c| c.area == area).expect("area");
        c.model.as_ref().expect("model")
    };
    assert_ne!(on("AREA1").texture, on("AREA2").texture);
    assert_eq!(p.info.weapon_alts.len(), 1);
    // The other model is out of a build that reads weapons by number alone,
    // which would draw it with the first model's skin.
    assert!(!p.entries.contains_key("HUNTDAT/WEAPONS/camo_b.car"));
    // A skin: the model and sounds are stored once, the texture apart.
    let at = |n: &str| p.entries[n].0;
    assert_eq!(at("C2RS/WALT0.CAR"), at("HUNTDAT/WEAPONS/camo.car"));
    assert_eq!(at("C2RS/SND/WALT0/0.PCM"), at("C2RS/SND/W0_0.PCM"));
    assert_ne!(at("C2RS/WALT0.TX"), at("C2RS/WPN0.TX"));
    // A hunt is charged the model it loads, picture included.
    assert_eq!(p.info.weapon_scope(0, "camo.car"), "wpn0");
    assert_eq!(p.info.weapon_scope(0, "CAMO_B.CAR"), "walt0");
    assert!(p.info.cost("walt0") > 0 && p.info.heap("walt0") > 0);
}

/// Conditions by area, time, pick, nested and `addition`; models that differ
/// in mesh, animations, animation table, sounds and skin; one model several
/// weapons use.
const MANY: &[Gun] = &[
    gun(
        "Camo",
        "camo.car",
        &[
            ("overwrite area2", "file = 'shared.car'"),
            (
                "overwrite area3",
                "file = 'camo_c.car'\n  overwrite time0 {\n   file = 'camo_dawn.car'\n  }",
            ),
            ("overwrite time2", "file = 'sub\\camo_night.car'"),
        ],
    ),
    gun(
        "Tac",
        "shared.car",
        &[
            ("overwrite area3 area4", "file = 'tac_c.car'"),
            ("addition area1 char0", "file = 'tac_pick.car'"),
        ],
    ),
    gun(
        "Bow",
        "bow.car",
        &[
            // Camo's own model, and (spelt otherwise) one of Camo's others.
            ("overwrite area2", "file = 'camo.car'"),
            ("overwrite area4", "file = 'CAMO_C.car'"),
        ],
    ),
];

const MANY_MODELS: &[(&str, u8, u8)] = &[
    ("camo.car", 2, 2),
    ("shared.car", 3, 3),
    ("camo_c.car", 4, 4),
    ("camo_dawn.car", 5, 5),
    ("sub/camo_night.car", 6, 6),
    ("tac_c.car", 7, 7),
    ("tac_pick.car", 8, 8),
    ("bow.car", 9, 9),
];

#[test]
fn conditions_times_picks_and_shared_models() {
    let s = Scratch::new("many");
    let dir = game(&s.0, "g", 4, MANY, 3, MANY_MODELS);
    let (p, all, _) = parity(&s, &dir, &[], &[&dir]);
    use TimeOfDay::{Day, Dusk, Night};
    assert_eq!(file_at(&all, "Camo", "AREA2", Day), "shared.car");
    assert_eq!(file_at(&all, "Camo", "AREA3", Dusk), "camo_dawn.car");
    assert_eq!(file_at(&all, "Camo", "AREA3", Day), "camo_c.car");
    assert_eq!(file_at(&all, "Camo", "AREA4", Night), "sub\\camo_night.car");
    assert_eq!(file_at(&all, "Bow", "AREA4", Day), "CAMO_C.car");
    assert!(all.iter().any(|c| c.file == "tac_pick.car"));
    // A weapon's own entries hold what the neutral hunt (area 1, day, every
    // slot picked) names: for Tac the pick's model, so its definition's
    // `shared.car` is one of its others, as it is Camo's.
    assert_eq!(p.info.weapon_bases[&1], "TAC_PICK.CAR");
    // Once each, whoever names it and however it is written.
    let mut keys: Vec<&str> = p.info.weapon_alts.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "CAMO.CAR",
            "CAMO_C.CAR",
            "CAMO_DAWN.CAR",
            "SHARED.CAR",
            "SUB/CAMO_NIGHT.CAR",
            "TAC_C.CAR"
        ]
    );
    // `camo.car` is Camo's own and Bow's other one: one copy of the bytes.
    let n = p.info.weapon_alts["CAMO.CAR"];
    for (other, own) in [
        (format!("C2RS/WALT{n}.CAR"), "HUNTDAT/WEAPONS/camo.car"),
        (format!("C2RS/WALT{n}.TX"), "C2RS/WPN0.TX"),
        (format!("C2RS/SND/WALT{n}/0.PCM"), "C2RS/SND/W0_0.PCM"),
    ] {
        assert_eq!(p.entries[&other].0, p.entries[own].0, "{other}");
    }
}

#[test]
fn a_missing_or_unmapped_model_is_not_replaced() {
    let s = Scratch::new("missing");
    let guns = [
        gun(
            "Camo",
            "camo.car",
            &[
                ("overwrite area2", "file = 'gone.car'"),
                ("overwrite area3", "file = 'camo_c.car'"),
                // A combined game's word for a map it doesn't have.
                ("overwrite area_unmapped1", "file = 'never.car'"),
                // A map this game doesn't have.
                ("overwrite area7", "file = 'later.car'"),
            ],
        ),
        // Its first model is absent; the other is not.
        gun(
            "Tac",
            "lost.car",
            &[("overwrite area2", "file = 'tac_b.car'")],
        ),
    ];
    let dir = game(
        &s.0,
        "g",
        3,
        &guns,
        2,
        &[
            ("camo.car", 2, 2),
            ("camo_c.car", 3, 3),
            ("never.car", 4, 4),
            ("later.car", 5, 5),
            ("tac_b.car", 6, 6),
        ],
    );
    let (p, all, log) = parity(&s, &dir, &[], &[&dir]);
    for c in &all {
        let absent = c.file == "gone.car" || c.file == "lost.car";
        assert_eq!(c.model.is_none(), absent, "{} {}", c.area, c.file);
    }
    assert!(
        log.contains("gone.car") && log.contains("lost.car"),
        "{log}"
    );
    let mut keys: Vec<&str> = p.info.weapon_alts.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["CAMO_C.CAR", "TAC_B.CAR"]);
    assert!(p.entries.contains_key("C2RS/WPNPIC1.TX") == p.entries.contains_key("C2RS/WPNPIC0.TX"));
    // Leaving maps out of the pack leaves their models out.
    let out = s.0.join("some.c2pk");
    cook(&dir, &["--areas".as_ref(), "1,2".as_ref()], &out);
    let some = open(&out);
    let keys: Vec<&str> = some.info.weapon_alts.keys().map(String::as_str).collect();
    assert_eq!(keys, ["TAC_B.CAR"]);
}

const BASE: &[Gun] = &[
    gun("Pistol", "pistol.car", &[]),
    gun(
        "Rifle",
        "rifle.car",
        &[("overwrite area2", "file = 'rifle_b.car'")],
    ),
];
const KINGS: &[Gun] = &[
    gun(
        "Camo",
        "camo.car",
        &[("overwrite area2", "file = 'skin.car'")],
    ),
    gun(
        "Hidden",
        "hidden.car",
        &[("overwrite area1", "file = 'hidden_a.car'")],
    ),
];
const REDUX: &[Gun] = &[gun(
    "Longbow",
    "camo.car",
    &[("overwrite area1", "file = 'skin.car'")],
)];

#[test]
fn standalones_in_both_orders_keep_their_own_models() {
    let s = Scratch::new("combined");
    let base = game(
        &s.0,
        "base",
        2,
        BASE,
        2,
        &[
            ("pistol.car", 2, 2),
            ("rifle.car", 3, 3),
            ("rifle_b.car", 4, 3),
        ],
    );
    // The two standalones use the same file names for different models.
    let kings = game(
        &s.0,
        "kings",
        2,
        KINGS,
        1,
        &[
            ("camo.car", 5, 5),
            ("skin.car", 6, 5),
            ("hidden.car", 7, 7),
            ("hidden_a.car", 8, 8),
        ],
    );
    let redux = game(
        &s.0,
        "redux",
        1,
        REDUX,
        1,
        &[("camo.car", 9, 9), ("skin.car", 10, 9)],
    );
    for (order, kings_map, redux_map) in [([&kings, &redux], 3, 5), ([&redux, &kings], 4, 3)] {
        let combined = s.0.join(format!("combined-{kings_map}"));
        let options = c2_mods::standalone::Options {
            ambients: c2_mods::standalone::Ambients::Tied,
            skip: vec![Default::default(); 2],
            unlisted: Vec::new(),
        };
        c2_mods::standalone::build(
            std::slice::from_ref(&base),
            &order.map(Clone::clone),
            &combined,
            &options,
        )
        .expect("combine");
        let work = Scratch::new(&format!("combined-{kings_map}"));
        let (_, all, _) = parity(&work, &combined, &[], &[&combined]);
        let content = |weapon: &str, area: usize| {
            let file = file_at(&all, weapon, &format!("AREA{area}"), TimeOfDay::Day);
            let p = c2_mods::pack::find_path(&combined, &format!("HUNTDAT/WEAPONS/{file}"));
            std::fs::read(p.expect(file)).expect("model")
        };
        assert_eq!(content("Rifle", 2), model(4, 3), "the base's second map");
        assert_eq!(content("Rifle", kings_map + 1), model(3, 3));
        assert_eq!(content("Camo", 2), model(5, 5), "not the base's maps");
        assert_eq!(content("Camo", kings_map + 1), model(6, 5));
        assert_eq!(content("Hidden", kings_map), model(8, 8));
        assert_eq!(content("Longbow", redux_map), model(10, 9));
        assert_eq!(content("Longbow", kings_map), model(9, 9));
    }
}

#[test]
fn an_add_on_weapon_ahead_of_a_hidden_one_keeps_both_models() {
    let s = Scratch::new("addon");
    const HIDDEN: Gun = gun(
        "Hidden",
        "hidden.car",
        &[("overwrite area2", "file = 'hidden_b.car'")],
    );
    const SPEAR: Gun = gun(
        "Speargun",
        "spear.car",
        &[("overwrite area2", "file = 'spear_b.car'")],
    );
    let with = |last: Gun| {
        [
            gun("Pistol", "pistol.car", &[]),
            gun(
                "Rifle",
                "rifle.car",
                &[("overwrite area2", "file = 'rifle_b.car'")],
            ),
            last,
        ]
    };
    let base = game(
        &s.0,
        "base",
        2,
        &with(HIDDEN),
        2,
        &[
            ("pistol.car", 2, 2),
            ("rifle.car", 3, 3),
            ("rifle_b.car", 4, 3),
            ("hidden.car", 5, 5),
            ("hidden_b.car", 6, 6),
        ],
    );
    let add = game(
        &s.0,
        "spear",
        0,
        &with(SPEAR),
        3,
        &[("spear.car", 7, 7), ("spear_b.car", 8, 8)],
    );
    // An add-on carries no hunter of its own.
    std::fs::remove_file(add.join("HUNTDAT/hunter.car")).expect("remove");
    let (_, all, _) = parity(
        &s,
        &base,
        &["--mod".as_ref(), add.as_os_str()],
        &[&base, &add],
    );
    let order: Vec<&str> = all.iter().take(4).map(|c| c.weapon.as_str()).collect();
    assert_eq!(order, ["Pistol", "Rifle", "Speargun", "Hidden"]);
    assert_eq!(
        file_at(&all, "Speargun", "AREA2", TimeOfDay::Day),
        "spear_b.car"
    );
    assert_eq!(
        file_at(&all, "Hidden", "AREA2", TimeOfDay::Day),
        "hidden_b.car"
    );
}

/// `pack` rewritten without the entries `drop` accepts and without the INFO
/// lines `line` accepts.
fn rewrite(p: &Pack, out: &Path, drop: &dyn Fn(&str) -> bool, line: &dyn Fn(&str) -> bool) {
    let entries: Vec<(String, Vec<u8>)> = p
        .entries
        .iter()
        .filter(|(n, _)| !drop(n))
        .map(|(n, (_, d))| {
            let d = if n == "C2RS/INFO.TXT" {
                String::from_utf8_lossy(d)
                    .lines()
                    .filter(|l| !line(l))
                    .map(|l| format!("{l}\n"))
                    .collect::<String>()
                    .into_bytes()
            } else {
                d.clone()
            };
            (n.clone(), d)
        })
        .collect();
    std::fs::write(out, write_pack(&entries)).expect("write");
}

fn check(pack: &Path) -> (bool, String) {
    run(&["--check".as_ref(), pack.as_os_str()])
}

#[test]
fn packs_of_either_age_read_as_their_builder_meant() {
    let s = Scratch::new("compat");
    let models = [("camo.car", 2, 2), ("camo_b.car", 9, 2)];
    let dir = game(&s.0, "g", 2, TWO_MAPS, 1, &models);
    let (new, _, _) = parity(&s, &dir, &[], &[&dir]);
    // A build from before reads a weapon's own entries alone: they are what
    // a pack without the condition has.
    let plain = game(
        &s.0,
        "plain",
        2,
        &[gun("Camo", "camo.car", &[])],
        1,
        &models,
    );
    let plain_out = s.0.join("plain.c2pk");
    cook(&plain, &[], &plain_out);
    let plain = open(&plain_out);
    for n in plain.entries.keys().filter(|n| n.contains("/W")) {
        assert_eq!(new.entries[n].1, plain.entries[n].1, "{n}");
    }
    assert_eq!(new.info.cost("wpn0"), plain.info.cost("wpn0"));
    assert_eq!(new.info.heap("wpn0"), plain.info.heap("wpn0"));
    assert_eq!(new.info.pack, pack_info::PACK_VERSION);
    // An older pack (no other models, no lines): read as it always was, the
    // second map without a view model and charged as before.
    let old_out = s.0.join("old.c2pk");
    rewrite(&new, &old_out, &|n| n.contains("WALT"), &|l| {
        l.starts_with("weapon_") || l.contains(".walt")
    });
    let old = open(&old_out);
    for c in contexts(&old) {
        let own = old.info.weapon_model(0, &c.file);
        assert_eq!(own, Some(WeaponModel::own(0, &c.file)));
        assert_eq!(old.info.weapon_scope(0, &c.file), "wpn0");
        assert_eq!(c.model.is_some(), c.area == "AREA1", "{}", c.area);
    }
    // `--check`: the new pack is sound, the old one is told what it lacks,
    // and a pack that lists a model it can't give fails.
    let (ok, text) = check(&s.0.join("pack.c2pk"));
    assert!(ok && !text.contains("no view model"), "{text}");
    let (ok, text) = check(&old_out);
    assert!(
        ok && text.contains("no view model for camo_b.car on AREA2"),
        "{text}"
    );
    let broken = s.0.join("broken.c2pk");
    rewrite(&new, &broken, &|n| n == "C2RS/WALT0.TX", &|_| false);
    let (ok, text) = check(&broken);
    assert!(
        !ok && text.contains("MISSING: weapon 0: camo_b.car"),
        "{text}"
    );
}

#[test]
fn a_damaged_or_unexpected_pack_loads_with_no_model_in_its_place() {
    let s = Scratch::new("damaged");
    let models = [("camo.car", 2, 2), ("camo_b.car", 9, 2)];
    let dir = game(&s.0, "g", 2, TWO_MAPS, 1, &models);
    let (new, sound, _) = parity(&s, &dir, &[], &[&dir]);
    // The other model listed, but gone or not a model: that map has none,
    // the first keeps its own, and `--check` fails.
    for (tag, bytes) in [("gone", None), ("garbage", Some(b"not a model".to_vec()))] {
        let mut entries: Vec<(String, Vec<u8>)> = new
            .entries
            .iter()
            .filter(|(n, _)| *n != "C2RS/WALT0.CAR")
            .map(|(n, (_, d))| (n.clone(), d.clone()))
            .collect();
        entries.extend(bytes.map(|b| ("C2RS/WALT0.CAR".to_string(), b)));
        let out = s.0.join(format!("{tag}.c2pk"));
        std::fs::write(&out, write_pack(&entries)).expect("write");
        for c in contexts(&open(&out)) {
            assert_eq!(c.model.is_some(), c.area == "AREA1", "{tag} {}", c.area);
        }
        let (ok, text) = check(&out);
        assert!(
            !ok && text.contains("MISSING: weapon 0: camo_b.car"),
            "{tag}: {text}"
        );
    }
    // Lines no cooker writes (bad or huge numbers, unknown keys, no value):
    // read past, whatever they number.
    let junk = "weapon_base.x = CAMO.CAR\nweapon_base.-1 = CAMO.CAR\n\
        weapon_base.99999999999999999999999 = CAMO.CAR\nweapon_base.4000000000 = CAMO.CAR\n\
        weapon_alt.abc = GHOST.CAR\nweapon_alt.-1 = GHOST.CAR\n\
        weapon_alt.99999999999999999999999 = GHOST.CAR\nweapon_alt.4294967295 = GHOST.CAR\n\
        weapon_alt = GHOST.CAR\nweapon_alt.7\nweapon_future.0 = 1\ncost.walt = x\n";
    let mut entries: Vec<(String, Vec<u8>)> = new
        .entries
        .iter()
        .map(|(n, (_, d))| (n.clone(), d.clone()))
        .collect();
    for (_, d) in entries.iter_mut().filter(|(n, _)| n == "C2RS/INFO.TXT") {
        d.extend_from_slice(junk.as_bytes());
    }
    let out = s.0.join("junk.c2pk");
    std::fs::write(&out, write_pack(&entries)).expect("write");
    let junked = open(&out);
    let read = contexts(&junked);
    assert_eq!(read.len(), sound.len());
    for (a, b) in read.iter().zip(&sound) {
        assert_eq!(a.model, b.model, "{} {:?}", a.area, a.time);
    }
    // A listed model whose entries do not exist gives nothing.
    let ghost = junked
        .info
        .weapon_model(0, "ghost.car")
        .expect("listed in the text");
    assert!(junked.vfs.read(&ghost.car).is_err());
    assert!(check(&out).0);
}

//! Which hunter models a hunt loads (C6-R2): the first AI 0 character
//! always, and each other hunter only when a loaded animal's kills play on
//! it (`hunterFile`, resolved as `c2_core::game::death` does).

use super::*;
use c2_formats::mee::{Character, Tables};
use c2_formats::res_txt::{Block, CharacterDef, Entry, ResData};

const H1: usize = 0;
const H2: usize = 1;
const H3: usize = 2;
const A: usize = 3;
const B: usize = 4;
const C: usize = 5;
const AMB: usize = 6;
const H2_COPY: usize = 7;
/// An animal sharing the first hunter's model key (a BLANK-style variant).
const SHARES_H1: usize = 8;
/// An animal sharing H2's key, and naming H2 as its own hunter.
const SHARES_H2: usize = 9;

const HUNTER_KB: usize = 1000;

/// (key and file stem, role, AI, `hunterFile`).
fn cast() -> Vec<(&'static str, Role, i32, Option<&'static str>)> {
    vec![
        ("H1", Role::Hunter, 0, None),
        ("H2", Role::Hunter, 0, None),
        ("H3", Role::Hunter, 0, None),
        ("ANIMALA", Role::Slot(0), 10, Some("'H2.CAR'")),
        ("ANIMALB", Role::Slot(1), 11, None),
        ("ANIMALC", Role::Slot(2), 12, Some("h3.car")),
        ("SMALL", Role::Ambient, 1, Some("nothere.car")),
        // A second character with H2's file, from another source.
        ("H2", Role::Hunter, 0, None),
        ("H1", Role::Slot(3), 13, None),
        ("H2", Role::Slot(4), 14, Some("h2.car")),
    ]
}

/// A hunt's rules; `named` overrides what each animal's `hunterFile` is
/// there (an `overwrite` for the map or the time of day).
fn rules(named: &[(usize, &'static str)]) -> HuntRules {
    let cast = cast();
    let tables = Tables {
        characters: cast
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let file = named.iter().find(|n| n.0 == i).map(|n| n.1).or(c.3);
                Character {
                    block: Block {
                        entries: file
                            .map(|f| Entry {
                                key: "hunterFile".into(),
                                value: f.into(),
                            })
                            .into_iter()
                            .collect(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .collect(),
        ..Default::default()
    };
    HuntRules {
        res: ResData {
            characters: cast
                .iter()
                .map(|c| CharacterDef {
                    file: Some(format!("{}.CAR", c.0.to_ascii_lowercase())),
                    ai: Some(c.2),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        },
        tables: Some(tables),
        roles: cast.iter().map(|c| c.1).collect(),
        keys: cast.iter().map(|c| c.0.to_string()).collect(),
    }
}

fn pack(linear: usize) -> PackInfo {
    pack_heap(linear, 60000)
}

fn pack_heap(linear: usize, heap: usize) -> PackInfo {
    let mut t = format!(
        "pack = 5\nlinear_kb = {linear}\nheap_kb = {heap}\ncost.hunt = 100\ncost.AREA1 = 200\n\
         heap.AREA1 = 1000\nheapbase.AREA1 = 900\nambients.AREA1 = SMALL\n"
    );
    let mut seen = Vec::new();
    for (key, role, ..) in cast() {
        // A key shared by characters has one cost: its first character's.
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let kb = if role == Role::Hunter { HUNTER_KB } else { 500 };
        t += &format!("cost.m:{key} = {kb}\nheap.m:{key} = 100\ninst.m:{key} = 10\n");
    }
    PackInfo::parse(&t)
}

fn picking(slots: &[usize]) -> Request {
    Request {
        area: "AREA1".into(),
        hunting: true,
        targets: slots
            .iter()
            .fold(Bits::default(), |b, &s| b | Bits::bit(10 + s)),
        huntable_want: 2,
        ..Default::default()
    }
}

fn hunters(p: &Plan) -> Vec<usize> {
    [H1, H2, H3, H2_COPY]
        .into_iter()
        .filter(|&h| p.loads(h))
        .collect()
}

#[test]
fn a_hunt_of_animals_naming_no_hunter_loads_the_first_alone() {
    let p = plan(&pack(60000), &rules(&[]), &picking(&[1]));
    assert!(p.fits);
    assert_eq!(hunters(&p), vec![H1]);
    assert!(p.loads(B) && !p.loads(A));
}

#[test]
fn a_named_hunter_comes_with_its_animal_and_only_then() {
    let r = rules(&[]);
    let a = plan(&pack(60000), &r, &picking(&[0]));
    assert_eq!(hunters(&a), vec![H1, H2]);
    let c = plan(&pack(60000), &r, &picking(&[2]));
    assert_eq!(hunters(&c), vec![H1, H3]);
    let both = plan(&pack(60000), &r, &picking(&[0, 2]));
    assert_eq!(hunters(&both), vec![H1, H2, H3]);
}

/// The hunt, the area and the first hunter.
const BASE: usize = 100 + 200 + HUNTER_KB;
/// One animal of a pick: its model and itself.
const ANIMAL: usize = 500 + 10;

fn fits_exactly(r: &HuntRules, slots: &[usize], kb: usize) {
    assert!(plan(&pack(kb), r, &picking(slots)).fits, "{kb} KiB");
    assert!(
        !plan(&pack(kb - 1), r, &picking(slots)).fits,
        "{} KiB",
        kb - 1
    );
}

#[test]
fn a_hunter_is_counted_in_linear_memory_when_loaded_and_once() {
    let r = rules(&[]);
    fits_exactly(&r, &[1], BASE + ANIMAL);
    fits_exactly(&r, &[0], BASE + ANIMAL + HUNTER_KB);
    // Two animals naming one hunter pay for it once.
    let r2 = rules(&[(C, "h2.car")]);
    fits_exactly(&r2, &[0, 2], BASE + 2 * ANIMAL + HUNTER_KB);
    // Naming two hunters, twice.
    fits_exactly(&r, &[0, 2], BASE + 2 * ANIMAL + 2 * HUNTER_KB);
}

#[test]
fn a_name_that_resolves_to_no_hunter_falls_back_on_the_first() {
    // Ambient animals name a file no hunter has.
    let req = Request {
        ambient_max: 3,
        ..picking(&[1])
    };
    let p = plan(&pack(60000), &rules(&[]), &req);
    assert!(p.loads(AMB));
    assert_eq!(hunters(&p), vec![H1]);
    // An animal naming a hunter's file in other case and quotes finds it.
    let p = plan(
        &pack(60000),
        &rules(&[(B, "'Hunter-None.Car'")]),
        &picking(&[1]),
    );
    assert_eq!(hunters(&p), vec![H1]);
}

#[test]
fn of_two_hunters_with_one_file_the_first_is_the_one_loaded() {
    let r = rules(&[(B, "h2.car")]);
    assert_eq!(r.hunter_of(B), Some(H2));
    let p = plan(&pack(60000), &r, &picking(&[1]));
    assert_eq!(hunters(&p), vec![H1, H2]);
    assert!(!p.loads(H2_COPY));
}

#[test]
fn the_map_or_time_a_hunt_is_on_picks_the_hunter() {
    // The same animal names another hunter on another map (D2): the plan
    // follows the hunt's resolved rules.
    let one = plan(&pack(60000), &rules(&[(A, "h2.car")]), &picking(&[0]));
    let two = plan(&pack(60000), &rules(&[(A, "h3.car")]), &picking(&[0]));
    let none = plan(&pack(60000), &rules(&[(A, "h1.car")]), &picking(&[0]));
    assert_eq!(hunters(&one), vec![H1, H2]);
    assert_eq!(hunters(&two), vec![H1, H3]);
    assert_eq!(hunters(&none), vec![H1]);
}

#[test]
fn every_loaded_animals_hunter_is_loaded_as_the_game_resolves_it() {
    // `kill_hunter`: the first AI 0 species whose file is the killer's
    // `hunterFile`, else the first AI 0 species, loaded or not.
    let r = rules(&[]);
    let hunter_files: Vec<(usize, String)> = (0..r.roles.len())
        .filter(|&c| r.roles[c] == Role::Hunter)
        .map(|c| (c, r.res.characters[c].file.clone().unwrap_or_default()))
        .collect();
    for pick in [vec![0], vec![1], vec![2], vec![0, 1], vec![0, 1, 2]] {
        let req = Request {
            ambient_max: 3,
            ..picking(&pick)
        };
        let p = plan(&pack(60000), &r, &req);
        for c in (0..r.roles.len()).filter(|&c| r.roles[c] != Role::Hunter && p.loads(c)) {
            let named = r
                .tables
                .as_ref()
                .and_then(|t| t.characters[c].block.get(&["hunterFile"]));
            let name = named.map(|f| f.trim().trim_matches('\''));
            let want = name
                .and_then(|n| hunter_files.iter().find(|h| h.1.eq_ignore_ascii_case(n)))
                .map_or(H1, |h| h.0);
            assert!(p.loads(want), "pick {pick:?}: character {c} needs {want}");
        }
    }
}

#[test]
fn a_refused_hunt_loads_the_cheapest_picks_and_their_hunters_only() {
    let r = rules(&[]);
    let p = plan(&pack(1000), &r, &picking(&[0, 2]));
    assert!(!p.fits);
    assert_eq!(hunters(&p), vec![H1, H2, H3]);
    let p = plan(&pack(1000), &r, &picking(&[1]));
    assert_eq!(hunters(&p), vec![H1]);
}

#[test]
fn without_the_plan_every_hunter_loads_as_before() {
    // A hunt the plan doesn't cover (the trophy room's, a survival).
    let req = Request {
        hunting: false,
        ..picking(&[1])
    };
    let p = plan(&pack(60000), &rules(&[]), &req);
    assert!(!p.planned);
    assert_eq!(hunters(&p), vec![H1, H2, H3, H2_COPY]);
}

#[test]
fn a_pack_without_tables_loads_only_the_first_hunter() {
    // No `hunterFile`s to read: the original's single hunter, or a game
    // whose rules the plan cannot resolve, falls back on the first alone,
    // as the game does.
    let mut r = rules(&[]);
    r.tables = None;
    assert_eq!(r.hunter_of(A), Some(H1));
    let p = plan(&pack(60000), &r, &picking(&[0]));
    assert_eq!(hunters(&p), vec![H1]);
}

// ---- C6-R3A: a model key shared by a hunter and an animal ----

/// The area's `heapbase.AREA1`.
const HEAP_BASE: usize = 900;
/// One model's main memory, and one placed animal's.
const MODEL_HEAP: usize = 100;
const INST_HEAP: usize = INST_HEAP_KB;

fn fits_heap_exactly(r: &HuntRules, slots: &[usize], kb: usize) {
    let fits = |heap| plan(&pack_heap(60000, heap), r, &picking(slots)).fits;
    assert!(fits(kb), "{kb} KiB of main memory");
    assert!(!fits(kb - 1), "{} KiB of main memory", kb - 1);
}

#[test]
fn an_animal_on_the_first_hunters_key_pays_its_models_main_memory() {
    // The key is loaded for the hunter, never for the animal alone: the
    // animal's model still costs what any animal's does (linear memory is
    // paid once, main memory by the animal).
    let r = rules(&[]);
    fits_heap_exactly(&r, &[3], HEAP_BASE + MODEL_HEAP + INST_HEAP);
    fits_exactly(&r, &[3], BASE + 10);
}

#[test]
fn a_shared_key_costs_the_same_whichever_loaded_it_first() {
    let r = rules(&[]);
    // Animal A brings hunter H2 (linear memory, no main memory); the
    // animal on H2's key then pays main memory exactly as it does alone.
    let alone = HEAP_BASE + MODEL_HEAP + INST_HEAP;
    fits_heap_exactly(&r, &[4], alone);
    fits_heap_exactly(&r, &[0, 4], alone + MODEL_HEAP + INST_HEAP);
    // The hunter H2 itself is never charged main memory.
    fits_heap_exactly(&r, &[0], alone);
    // Linear: H2's model once, for the hunter and the animal.
    let h2_once = BASE + ANIMAL + HUNTER_KB + 10;
    fits_exactly(&r, &[0, 4], h2_once);
}

#[test]
fn an_animal_naming_its_own_model_as_hunter_pays_that_model_once() {
    let r = rules(&[]);
    assert_eq!(r.hunter_of(SHARES_H2), Some(H2));
    fits_exactly(&r, &[4], BASE + HUNTER_KB + 10);
}

#[test]
fn a_heap_constrained_hunt_places_what_the_shared_key_leaves() {
    let r = rules(&[]);
    for k in [3usize, 5, 8] {
        let heap = HEAP_BASE + MODEL_HEAP + INST_HEAP * k;
        let mut req = picking(&[3]);
        req.huntable_want = 50;
        let p = plan(&pack_heap(60000, heap), &r, &req);
        assert!(p.fits);
        assert_eq!(p.huntables_max(), k, "heap {heap}");
        assert!(p.used.heap <= heap);
    }
}

#[test]
fn a_planned_hunt_is_deterministic() {
    let r = rules(&[]);
    for slots in [&[3usize][..], &[0, 4], &[0, 2, 3, 4]] {
        let a = plan(&pack_heap(9000, 1500), &r, &picking(slots));
        let b = plan(&pack_heap(9000, 1500), &r, &picking(slots));
        assert_eq!(a, b);
    }
}

#[test]
fn a_candidate_that_does_not_fit_changes_nothing() {
    let r = rules(&[]);
    let info = pack(BASE + 2000);
    let budget = Kb {
        linear: info.linear_kb,
        heap: info.heap_kb,
    };
    let mut s = Spend {
        info: &info,
        rules: &r,
        budget,
        used: Kb::default(),
        models: vec!["H1"],
        animal_keys: Vec::new(),
    };
    s.used = Kb {
        linear: budget.linear - 600,
        heap: 0,
    };
    let (used, models, keys) = (s.used, s.models.clone(), s.animal_keys.clone());
    // A needs its model (500) and H2 (1000): over the 600 left.
    assert!(!s.add(A));
    assert_eq!((s.used, &s.models, &s.animal_keys), (used, &models, &keys));
    // B alone fits afterwards, with no trace of the rejected hunter.
    assert!(s.add(B));
    assert!(!s.models.contains(&"H2"));
}

#[test]
fn a_refused_hunt_counts_a_key_a_hunter_shares_once_in_linear_memory() {
    // Slot 4's model is H2's: H2 is loaded as hunter and as the pick.
    let p = plan(&pack(10), &rules(&[]), &picking(&[4]));
    assert!(!p.fits);
    assert_eq!(p.used.linear, 100 + 200 + 2 * HUNTER_KB);
    assert_eq!(p.used.heap, HEAP_BASE + MODEL_HEAP);
}

//! A pick's skins against the rest of the hunt, and the seed's choice of
//! the starting skin. `REX` and `ALLO` are two skins of one menu slot.

use std::collections::BTreeSet;

use super::tests::{count, pack, rules, three_picks};
use super::*;
use c2_formats::mee::SpawnLink;

const AMBIENT: usize = 1;
const REX: usize = 7;
const ALLO: usize = 8;
const VELO: usize = 9;
const SHARK: usize = 11;

/// What the area, hunter, weapon and calls take.
const FIXED: usize = 1000 + 3000 + 150 + 300 + 50;

/// The dialect's rules with `REX` and `ALLO` as one slot's skins, both
/// placed by the map.
fn skins() -> HuntRules {
    let mut r = rules(true);
    r.roles[ALLO] = Role::Slot(0);
    if let Some(t) = &mut r.tables {
        for c in [REX, ALLO, VELO] {
            t.characters[c].spawn = vec![SpawnLink {
                group: 0,
                ratio: 1.0,
            }];
        }
    }
    r
}

fn request(seed: Option<u32>) -> Request {
    Request {
        targets: Bits::bit(10),
        rule_secrets: vec![(SHARK, 1)],
        water: false,
        seed,
        ..three_picks()
    }
}

/// The skins of the slot that load.
fn loaded(p: &Plan) -> Vec<usize> {
    [REX, ALLO].into_iter().filter(|&c| p.loads(c)).collect()
}

/// Twelve of the first skin and the second one's model and animal.
const BOTH_SKINS: usize = FIXED + 12 * 60 + 1500 + 1200 + 50;

#[test]
fn a_second_skin_comes_before_secrets_and_ambient_animals() {
    let p = plan(&pack(BOTH_SKINS, 30000, true), &skins(), &request(None));
    assert!(p.fits);
    assert_eq!(p.huntables, vec![(REX, 12), (ALLO, 1)]);
    assert_eq!(p.secrets(), 0);
    assert_eq!(p.ambients_max, 0);
    assert!(!p.loads(AMBIENT) && !p.loads(SHARK));
    assert_eq!(p.pools, vec![vec![REX, ALLO]]);
    // Its herd limit is the pick's, shared by the skins.
    let caps = p.caps().unwrap_or_default();
    assert_eq!((caps[REX], caps[ALLO]), (Some(12), Some(1)));
}

#[test]
fn the_picks_population_is_what_it_was() {
    // The pick's animals over its skins, against the figures of the plan
    // that loaded skins last: twelve aimed for, one more per added skin.
    let of = |linear| {
        let p = plan(&pack(linear, 30000, true), &skins(), &request(None));
        count(&p, REX) + count(&p, ALLO)
    };
    assert_eq!(of(BOTH_SKINS), 13); // Before: 12, REX alone.
    assert_eq!(of(FIXED + 1500 + 12 * 60), 12);
    assert_eq!(of(FIXED + 1500 + 12 * 60 + 500), 12); // Before: 7, the secret first.
    assert_eq!(of(60000), HUNTABLE_LIMIT);
}

#[test]
fn a_seed_gives_the_same_skins_every_time() {
    let at = |seed| plan(&pack(BOTH_SKINS, 30000, true), &skins(), &request(seed));
    for seed in 0..32 {
        assert_eq!(at(Some(seed)), at(Some(seed)));
    }
}

#[test]
fn seeds_vary_the_starting_skin() {
    // Room for one skin.
    let one = pack(FIXED + 1500 + 12 * 60, 30000, true);
    let started: BTreeSet<Vec<usize>> = (0..16)
        .map(|seed| loaded(&plan(&one, &skins(), &request(Some(seed)))))
        .collect();
    assert_eq!(started, BTreeSet::from([vec![REX], vec![ALLO]]));
}

#[test]
fn the_menu_and_every_seed_agree_on_what_fits() {
    let rules = skins();
    for linear in (FIXED..FIXED + 3000).step_by(10) {
        let info = pack(linear, 30000, true);
        let menu = plan(&info, &rules, &request(None));
        for seed in 0..8 {
            let hunt = plan(&info, &rules, &request(Some(seed)));
            assert_eq!(
                (hunt.fits, hunt.drop),
                (menu.fits, menu.drop),
                "{linear} {seed}"
            );
            assert!(!hunt.fits || count(&hunt, REX) + count(&hunt, ALLO) >= 1);
        }
    }
}

#[test]
fn without_spawn_tables_the_first_character_stays_first() {
    let mut r = rules(false);
    r.roles[ALLO] = Role::Slot(0);
    for seed in 0..8 {
        let groups = vec![vec![REX, ALLO]];
        assert_eq!(skin_order::starting(&r, &groups, Some(seed)), groups);
    }
}

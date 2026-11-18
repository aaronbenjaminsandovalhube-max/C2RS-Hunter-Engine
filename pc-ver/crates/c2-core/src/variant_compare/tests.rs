//! R27-R29 and the consumed-stat check (docs/SPECIES-VARIANTS.md §3.8).

use super::*;
use c2_formats::res_txt::ResTxt;

fn block(text: &str) -> Block {
    ResTxt::parse(&format!("characters {{\n{{\n{text}\n}}\n}}\n"))
        .ok()
        .and_then(|r| {
            r.section("characters")
                .and_then(|s| s.blocks.first().cloned())
        })
        .unwrap_or_else(|| panic!("bad fixture"))
}

/// A dialect huntable with the dialect's animation layout (so `tune` runs
/// it as the ported AI).
fn mee(ai: i32, extra: &str) -> Block {
    block(&format!(
        " name = 'X'\n file = 'x.car'\n ai = {ai}\n runAnim = 0\n walkAnim = 1\n{extra}"
    ))
}

/// Anachronous Aerosteon, normal and albino (R10's stats).
fn aerosteon(albino: bool) -> Block {
    let (health, run, score, smell) = if albino {
        (25, "1.9", 50, "0.8")
    } else {
        (26, "2.1", 20, "0.8")
    };
    mee(
        10,
        &format!(
            " health = {health}\n runspd = {run}\n wlkspd = 0.57\n aggress = 170\n killdist = 300\n\
             smellK = {smell}\n hearK = 0.7\n lookK = 0.8\n basescore = {score}\n"
        ),
    )
}

#[test]
fn r27_albino_lists_its_verified_differences() {
    let (d, o) = (
        facts(&aerosteon(false), true),
        facts(&aerosteon(true), true),
    );
    assert_eq!(d.family, Family::Ported);
    let rarity = Rarity::Original {
        own_group: true,
        randomised: Some(true),
        unpicked: true,
        estimate: None,
    };
    let c = compare(&d, &o, Context::Picked, Some(rarity));
    // The detailed list has every verified difference, the small one too.
    let stats: Vec<Stat> = c.details.iter().map(|d| d.stat).collect();
    assert_eq!(stats, [Stat::Health, Stat::RunSpeed]);
    assert_eq!(
        c.detail_lines(),
        [
            "health 25 vs 26: 4% less health",
            "run speed 1.9 vs 2.1: 10% slower when running"
        ]
    );
    // Only the meaningful one (10%, not 4%) makes the warning.
    let warned: Vec<Stat> = c.difficulty.iter().map(|d| d.stat).collect();
    assert_eq!(warned, [Stat::RunSpeed]);
    assert_eq!(c.overall, Overall::Easier);
    assert_eq!(c.reward, [(Context::Picked, 20.0, 50.0)]);
    assert_eq!(
        c.summary("Albino"),
        "Albino: 10% slower when running; scores 2.5×: 50 vs 20 when picked; \
         its own spawn group, randomised, may appear unpicked"
    );
}

#[test]
fn small_differences_alone_are_minor() {
    let d = facts(&aerosteon(false), true);
    let o = facts(
        &mee(
            10,
            " health = 25\n runspd = 2.1\n wlkspd = 0.57\n aggress = 170\n killdist = 300\n\
             smellK = 0.8\n hearK = 0.7\n lookK = 0.8\n basescore = 20\n",
        ),
        true,
    );
    let c = compare(&d, &o, Context::Picked, None);
    assert_eq!((c.details.len(), c.difficulty.len()), (1, 0));
    assert_eq!(c.overall, Overall::Minor);
    assert_eq!(c.summary("S"), "S: minor stat differences only");
    // A small integer: one point of 5 health is meaningful.
    let small = |h: i32| facts(&mee(10, &format!(" health = {h}\n")), true);
    let c = compare(&small(5), &small(4), Context::Picked, None);
    assert_eq!(c.difficulty.len(), 1);
}

#[test]
fn no_overall_word_unless_every_difference_agrees() {
    let d = facts(&aerosteon(false), true);
    let o = facts(
        &mee(
            10,
            " health = 40\n runspd = 1.5\n wlkspd = 0.57\n aggress = 170\n killdist = 300\n\
             hearK = 0.7\n lookK = 0.8\n basescore = 20\n",
        ),
        true,
    );
    let c = compare(&d, &o, Context::Picked, None);
    assert_eq!(c.overall, Overall::Mixed);
    assert!(c.summary("Big").contains("mixed differences"));
    // Rarity and reward never make a skin "harder".
    let rare_rich = facts(&aerosteon(false), true);
    let c = compare(
        &d,
        &rare_rich,
        Context::Picked,
        Some(Rarity::Original {
            own_group: true,
            randomised: None,
            unpicked: false,
            estimate: Some(Estimate {
                hunts: 200,
                present: 9,
                default_present: 120,
            }),
        }),
    );
    assert_eq!(c.overall, Overall::AppearanceOnly);
    let s = c.summary("Rare");
    assert!(
        s.contains("estimate: rarer than the default, present in 9 of 200 simulated hunts"),
        "{s}"
    );
    assert!(!s.contains('%'), "{s}");
}

#[test]
fn r28_identical_morphs_are_appearance_only() {
    let stego = |file: &str| {
        mee(
            10,
            &format!(" file = '{file}'\n health = 30\n runspd = 0.6\n radR = 165\n radG = 0\n radB = 200\n basescore = 12\n"),
        )
    };
    let (d, o) = (
        facts(&stego("stego_f.car"), true),
        facts(&stego("stego_mojf.car"), true),
    );
    let c = compare(&d, &o, Context::Unpicked, None);
    assert_eq!(c.overall, Overall::AppearanceOnly);
    assert!(c.other.is_empty() && c.reward.is_empty());
    assert_eq!(
        c.summary("moj"),
        "moj: appearance only: same stats as the default"
    );
}

#[test]
fn r29_keys_the_engine_does_not_read_are_never_difficulty() {
    // `dogSmell` reaches no listed stat, and a herbivore family has no swim
    // speed.
    // `nativeAI`: a dialect game's original-engine entry, run as its family
    // with the dialect's tuning.
    let herb = |extra: &str| mee(10, &format!(" nativeAI = TRUE\n health = 10\n{extra}"));
    let d = facts(&herb(" dogSmell = FALSE\n swmspd = 0.3\n"), true);
    let o = facts(&herb(" dogSmell = TRUE\n swmspd = 0.9\n"), true);
    assert_eq!(d.family, Family::Herbivore);
    let c = compare(&d, &o, Context::Unpicked, None);
    assert!(c.difficulty.is_empty(), "{c:?}");
    assert_eq!(c.other, ["dogsmell", "swmspd"]);
    assert!(c
        .summary("S")
        .ends_with("other source differences (effect not verified)"));
    // Original-engine games never read the dialect's speed keys.
    let orig = |v: &str| {
        block(&format!(
            " name = 'R'\n file = 'r.car'\n ai = 13\n health = 5\n runspd = {v}\n"
        ))
    };
    let c = compare(
        &facts(&orig("1.0"), false),
        &facts(&orig("3.0"), false),
        Context::Unpicked,
        None,
    );
    assert!(c.difficulty.is_empty());
    assert_eq!(c.other, ["runspd"]);
}

/// Every listed stat must reach the engine for some AI family: changing its
/// key changes what that family reads. A stat no family consumes would make
/// this fail.
#[test]
fn every_listed_stat_is_consumed_by_the_engine() {
    // (AI, dialect, extra keys a family needs to run as itself)
    let scenarios: [(i32, bool, &str); 6] = [
        (10, true, ""),
        (10, true, " nativeAI = TRUE\n"),
        (28, true, ""),
        (1, true, " nativeAI = TRUE\n"),
        (13, false, ""),
        (12, false, ""),
    ];
    for stat in Stat::ALL {
        let key = stat.keys()[0];
        let consumed = scenarios.iter().any(|&(ai, dialect, extra)| {
            let make = |v: &str| {
                let b = if dialect {
                    mee(ai, &format!("{extra} {key} = {v}\n"))
                } else {
                    block(&format!(
                        " name = 'X'\n file = 'x.car'\n ai = {ai}\n {key} = {v}\n"
                    ))
                };
                facts(&b, dialect)
            };
            let (a, b) = (make("2"), make("7"));
            stat.keys_read(&a) && stat.of(&a) != stat.of(&b)
        });
        assert!(consumed, "{stat:?} ({key}) is not read for any family");
    }
}

#[test]
fn speeds_follow_the_family_the_engine_runs() {
    // Titan (28) runs as the Ceratosaurus family.
    let carn = facts(&mee(28, " swmspd = 0.9\n jmpspd = 1.4\n"), true);
    assert_eq!(carn.family, Family::Carnivore);
    assert_eq!((carn.swim_speed, carn.jump_speed), (Some(0.9), Some(1.4)));
    let small = facts(&mee(1, " nativeAI = TRUE\n swmspd = 0.9\n"), true);
    assert_eq!((small.family, small.swim_speed), (Family::Small, None));
    // Aggression and kill distance are read by the ported AIs only.
    assert_eq!(carn.aggression, None);
    assert!(facts(&aerosteon(false), true).aggression == Some(170));
}

#[test]
fn score_line_shows_both_contexts_only_when_they_differ() {
    let both = score_line(Some(20.0), 14.0, Context::Picked);
    assert_eq!(
        both.iter()
            .map(|s| (s.context, s.value, s.current))
            .collect::<Vec<_>>(),
        [
            (Context::Picked, 20.0, true),
            (Context::Unpicked, 14.0, false)
        ]
    );
    let roaming = score_line(Some(20.0), 14.0, Context::Unpicked);
    assert_eq!(roaming[0].context, Context::Unpicked);
    assert!(roaming[0].current);
    assert_eq!(score_line(Some(9.0), 9.0, Context::Picked).len(), 1);
    assert_eq!(score_line(None, 9.0, Context::Picked).len(), 1);
    assert_eq!(
        rewards(Some((20.0, 50.0)), (14.0, 50.0)),
        [
            (Context::Picked, 20.0, 50.0),
            (Context::Unpicked, 14.0, 50.0)
        ]
    );
    assert_eq!(
        reward_text(Context::Unpicked, 0.0, 5.0),
        "scores 5 vs 0 when not picked"
    );
}

/// The dialect's `smellK` is the engine's smell (`CharacterDef` reads both
/// spellings, as both engines do).
#[test]
fn smellk_is_the_smell_stat() {
    let d = facts(&aerosteon(false), true);
    assert_eq!(d.smell, 0.8);
    let keen = facts(&mee(10, " smellK = 1.6\n"), true);
    let dull = facts(&mee(10, " smellK = 0.8\n"), true);
    let c = compare(&dull, &keen, Context::Unpicked, None);
    assert_eq!(
        c.difficulty.iter().map(|d| d.stat).collect::<Vec<_>>(),
        [Stat::Smell]
    );
    assert!(c.other.is_empty());
}

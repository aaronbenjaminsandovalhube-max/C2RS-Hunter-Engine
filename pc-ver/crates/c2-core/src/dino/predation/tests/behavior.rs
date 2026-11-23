//! Creature behavior's friend and foe lists and capabilities folded into
//! the relation table (`docs/BEHAVIOR.md`, phase 1).

use alloc::{boxed::Box, vec};

use c2_formats::behavior::Behavior;
use c2_formats::predation::{Animal, Predation};

use super::{herd, roster, run, ALLO, RAPTOR, REX, STEGO};
use crate::area::Area;
use crate::dino::behave;
use crate::dino::predation::run::{Goal, Predators};
use crate::dino::predation::{Rel, Rules};

fn behave(text: &str) -> Box<behave::Rules> {
    let f = Behavior::parse(text.as_bytes());
    behave::Rules::from_file(&f, &roster()).unwrap_or_default()
}

fn rules(p: Option<&Predation>, text: &str) -> Rules {
    Rules::with_behavior(p, Some(&behave(text)), &roster())
}

#[test]
fn without_behavior_the_rules_are_predations() {
    for p in [Predation::default(), super::fights()] {
        let a = Rules::new(&p, &roster());
        let b = Rules::with_behavior(Some(&p), None, &roster());
        let off = Behavior::parse(b"awareness 1\n");
        assert!(behave::Rules::from_file(&off, &roster()).is_none());
        for x in 0..5 {
            for y in 0..5 {
                assert_eq!(a.rel(x, y), b.rel(x, y), "{x} -> {y}");
            }
        }
    }
}

#[test]
fn a_friend_is_never_hunted_by_the_side_that_lists_it() {
    let p = Predation::default();
    let r = rules(Some(&p), "behavior 1\nanimal Raptor\nfriend Stego\n");
    assert_eq!(r.rel(RAPTOR, STEGO), Rel::Ignore);
    assert_eq!(r.rel(ALLO, STEGO), Rel::Hunts, "others keep the food chain");
    // One-sided: the stego's side is unchanged.
    let r = rules(Some(&p), "behavior 1\nanimal Stego\nfriend Raptor\n");
    assert_eq!(r.rel(RAPTOR, STEGO), Rel::Hunts);
}

#[test]
fn a_foe_is_hunted_fled_or_charged_by_role() {
    let r = rules(
        None,
        "behavior 1\nanimal Raptor\nfoe Rex\nanimal Stego\nfoe Allo\nanimal Rex\n\
         archetype defender\nfoe Raptor\n",
    );
    // No predation settings: no food chain, only the lists.
    assert_eq!(r.rel(RAPTOR, REX), Rel::Hunts, "a carnivore hunts its foe");
    assert_eq!(r.rel(ALLO, STEGO), Rel::Ignore, "no food chain");
    assert_eq!(
        r.rel(STEGO, ALLO),
        Rel::Flees,
        "a herbivore runs from its foe"
    );
    // A defender's `defend` makes only a herbivore charge.
    assert_eq!(r.rel(REX, RAPTOR), Rel::Hunts);
    let tric = Predation {
        animals: vec![Animal {
            name: "Stego".into(),
            defensive: true,
            ..Animal::default()
        }],
        ..Predation::default()
    };
    let r = rules(Some(&tric), "behavior 1\nanimal Stego\nfoe Raptor\n");
    assert_eq!(r.rel(STEGO, RAPTOR), Rel::Charges);
    let r = rules(
        Some(&Predation::default()),
        "behavior 1\nanimal Stego\narchetype defender\nfoe Raptor\n",
    );
    assert!(r.kind(STEGO).defensive, "the defender archetype defends");
    assert_eq!(r.rel(STEGO, RAPTOR), Rel::Charges);
    assert_eq!(r.rel(STEGO, STEGO), Rel::Ignore);
}

#[test]
fn lists_alone_turn_predation_on_and_change_nothing_else() {
    let none = Rules::with_behavior(None, Some(&behave("behavior 1\n")), &roster());
    assert!(!none.any(), "no lists, no archetypes: nothing to steer");
    let r = rules(None, "behavior 1\nanimal Allo\nfoe Stego\n");
    assert!(r.any());
    assert_eq!(r.rel(RAPTOR, STEGO), Rel::Ignore);
    assert_eq!(r.rel(ALLO, STEGO), Rel::Hunts);
}

#[test]
fn archetype_capabilities_resolve_with_predation_tags() {
    let tagged = Predation {
        animals: vec![Animal {
            name: "Raptor".into(),
            scavenger: true,
            ..Animal::default()
        }],
        ..Predation::default()
    };
    // The archetype: an apex scavenges.
    let r = rules(
        Some(&Predation::default()),
        "behavior 1\nanimal Rex\narchetype apex\n",
    );
    assert!(r.kind(REX).scavenger);
    // A predation tag beats an archetype without the capability.
    let r = rules(
        Some(&tagged),
        "behavior 1\nanimal Raptor\narchetype ambush_predator\n",
    );
    assert!(r.kind(RAPTOR).scavenger);
    // An explicit switch beats the tag.
    let r = rules(Some(&tagged), "behavior 1\nanimal Raptor\ncan scavenge 0\n");
    assert!(!r.kind(RAPTOR).scavenger);
}

#[test]
fn a_herbivore_runs_from_a_foe_that_does_not_hunt_it() {
    let area = Area::flat(10);
    let mut h = herd(
        &Predation::default(),
        &area,
        &[(ALLO, 0.0), (STEGO, 2500.0)],
    );
    let r = rules(
        None,
        "behavior 1\nanimal Stego\nfoe Allo\nanimal Allo\nfriend Stego\n",
    );
    h.predation = Some(Box::new(Predators::new(r)));
    run(&mut h, &area, 1_000, |_| false);
    assert_eq!(h.chars[1].predation.goal, Goal::Flee(0));
    assert_eq!(
        h.chars[0].predation.goal,
        Goal::None,
        "a friend: not hunted"
    );
}

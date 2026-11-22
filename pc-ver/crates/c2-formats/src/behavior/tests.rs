use super::*;

#[cfg(not(feature = "std"))]
use alloc::vec;

#[test]
fn round_trips_through_text() {
    let f = Behavior {
        awareness: true,
        enabled: false,
        global: Awareness {
            suspicion: Some(200),
            ..Awareness::default()
        },
        animals: vec![Animal {
            awareness: Awareness {
                search: Some(40),
                ..Awareness::default()
            },
            ..Animal::named("Velociraptor")
        }],
    };
    assert_eq!(Behavior::parse(f.to_text().as_bytes()), f);
    assert_eq!(Behavior::parse(b""), Behavior::default());
}

#[test]
fn every_creature_key_round_trips() {
    let mut raptor = Animal {
        archetype: Some(Archetype::PackHunter),
        senses: Senses {
            sight: Some(120),
            hearing: Some(150),
            smell_range: Some(30),
            ..Senses::default()
        },
        friends: vec!["Velociraptor".into()],
        foes: vec!["Gallimimus Rex".into()],
        ..Animal::named("Velociraptor")
    };
    raptor.set_cap(Capability::Scavenge, Some(false));
    raptor.set_cap(Capability::Stalk, Some(true));
    let f = Behavior {
        enabled: true,
        animals: vec![raptor],
        ..Behavior::default()
    };
    let text = f.to_text();
    assert!(text.contains("behavior 1\n"), "{text}");
    assert!(
        text.contains("foe Gallimimus Rex\n"),
        "names keep their spaces"
    );
    assert_eq!(Behavior::parse(text.as_bytes()), f);
}

#[test]
fn animals_inherit_global_then_defaults() {
    let f = Behavior::parse(b"awareness 1\nsearch 30\nanimal Rex\nsuspicion 250\n");
    assert!(f.awareness);
    assert_eq!(f.for_animal("rex"), [250, DEFAULT_INVESTIGATE, 30]);
    assert_eq!(
        f.for_animal("other"),
        [DEFAULT_SUSPICION, DEFAULT_INVESTIGATE, 30]
    );
}

#[test]
fn junk_is_skipped_and_values_clamped() {
    let f = Behavior::parse(b"bogus 1\nsearch x\nsearch 100000 ; long\nsuspicion 5\n");
    assert!(!f.awareness);
    assert_eq!(f.global.search, Some(SEARCH_RANGE.1));
    assert_eq!(f.global.suspicion, Some(SUSPICION_RANGE.0));
    let f = Behavior::parse(b"behavior 1\nanimal A\nsight 1\nhearing 9000\nsight_range 0\n");
    let s = f.senses("a");
    assert_eq!(s.sight, Some(SENSE_RANGE.0));
    assert_eq!(s.hearing, Some(SENSE_RANGE.1));
    assert_eq!(s.sight_range, Some(DETECT_RANGE.0));
}

#[test]
fn unknown_keys_and_names_are_reported() {
    let (f, skipped) = Behavior::parse_report(
        b"behavior 1\nmood happy\nfriend Rex\nanimal Raptor\narchetype lurker\n\
          can fly 1\ncan stalk\nwings 2\nfoe Rex\n",
    );
    assert_eq!(skipped.len(), 6, "{skipped:?}");
    assert!(skipped[0].starts_with("line 2:"), "{skipped:?}");
    let a = f.animal("raptor").cloned().unwrap_or_default();
    assert_eq!(a.archetype, None);
    assert!(a.caps.is_empty());
    assert_eq!(a.foes, ["Rex"], "the good line in the section is kept");
}

/// Resolution order (`docs/BEHAVIOR.md`, ground rules): the animal's own
/// value, then its archetype, then auto mode's guess, then the original.
#[test]
fn explicit_beats_archetype_beats_auto_beats_original() {
    let f = Behavior::parse(
        b"behavior 1\nanimal Typed\narchetype apex\nanimal Switched\narchetype apex\n\
          can scavenge 0\nanimal Plain\nsight 150\n",
    );
    let guess = Some(Archetype::Grazer);
    let cap = |name, auto| f.capability(name, Capability::Scavenge, auto);
    assert_eq!(cap("Switched", guess), Some(false), "explicit");
    assert_eq!(cap("Typed", guess), Some(true), "archetype over the guess");
    assert_eq!(f.archetype("Typed", guess), Some(Archetype::Apex));
    assert_eq!(cap("Plain", Some(Archetype::Apex)), Some(true), "the guess");
    assert_eq!(cap("Plain", None), None, "the original");
    assert_eq!(cap("Unlisted", None), None);
    let off = Behavior {
        enabled: false,
        ..f.clone()
    };
    assert_eq!(
        off.capability("Switched", Capability::Scavenge, guess),
        None
    );
    assert_eq!(off.archetype("Typed", guess), None);
    assert!(
        off.senses("Plain").is_empty(),
        "the part off keeps the senses"
    );
}

#[test]
fn sections_with_one_name_merge_and_relations_are_found() {
    let f = Behavior::parse(b"behavior 1\nanimal A\nfriend B\nanimal a\nfoe C\nfoe c\n");
    assert_eq!(f.animals.len(), 1);
    let a = &f.animals[0];
    assert_eq!(a.foes.len(), 1, "a repeated name is kept once");
    assert_eq!(a.relation("b"), Some(true));
    assert_eq!(a.relation(" C "), Some(false));
    assert_eq!(a.relation("D"), None);
}

#[test]
fn juvenile_keys_round_trip_and_clamp() {
    let para = Animal {
        juveniles: vec!["Para Juvenile".into()],
        juvenile_scale: Some(85),
        ..Animal::named("Parasaurolophus")
    };
    let f = Behavior {
        enabled: true,
        animals: vec![para],
        ..Behavior::default()
    };
    let text = f.to_text();
    assert!(text.contains("juvenile Para Juvenile\n"), "{text}");
    assert_eq!(Behavior::parse(text.as_bytes()), f);
    let a = f.animal("parasaurolophus").cloned().unwrap_or_default();
    assert!(a.lists_juvenile(" para juvenile "));
    assert!(!a.lists_juvenile("Parasaurolophus"));
    let f =
        Behavior::parse(b"behavior 1\nanimal A\njuvenile_scale 5\nanimal B\njuvenile_scale 100\n");
    assert_eq!(
        f.animal("a").and_then(|a| a.juvenile_scale),
        Some(JUVENILE_SCALE_RANGE.0)
    );
    assert_eq!(
        f.animal("b").and_then(|a| a.juvenile_scale),
        Some(JUVENILE_SCALE_RANGE.1)
    );
}

#[test]
fn the_herd_an_animal_keeps() {
    let f = Behavior::parse(
        b"behavior 1\nanimal Stego\narchetype herd_grazer\njuvenile Calf\nfriend Para\n\
          friend Galli\nanimal Para\ncan herd 1\nfriend Stego\nanimal Galli\nfriend Stego\n\
          animal Raptor\narchetype pursuit_predator\n",
    );
    let all: Vec<String> = ["Stego", "Calf", "Para", "Galli", "Raptor"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let h = f.herd_of("stego", &all).unwrap_or_default();
    assert_eq!(
        h.mates,
        ["Stego", "Para"],
        "its kind and the mutual friend that herds"
    );
    assert_eq!(h.young, ["Calf"]);
    let calf = f.herd_of("Calf", &all).unwrap_or_default();
    assert_eq!(calf.mates, ["Stego"], "the young herd with the adults");
    assert_eq!(f.herd_of("Galli", &all), None, "no herd capability");
    assert_eq!(f.herd_of("Raptor", &all), None);
    let off = Behavior {
        enabled: false,
        ..f
    };
    assert_eq!(off.herd_of("Stego", &all), None, "the part off");
}

#[test]
fn the_hunter_relationship_round_trips() {
    let (f, skipped) = Behavior::parse_report(
        b"behavior 1\nanimal Para\nhunter_start trusted\nhunter_eligible 1\nhunter_time 5\n\
          hunter_reset decay\nanimal Rex\nhunter_eligible 1\nhunter_predator_ok 1\n\
          hunter_time 9999\nanimal Bad\nhunter_start fond\nhunter_reset forget\n",
    );
    assert_eq!(skipped.len(), 2, "{skipped:?}");
    let para = f.hunter("para");
    assert_eq!(para.start, Some(Level::Trusted));
    assert_eq!(para.eligible, Some(true));
    assert_eq!(para.time, Some(HUNTER_TIME_RANGE.0), "clamped up");
    assert_eq!(para.reset, Some(Reset::Decay));
    assert_eq!(
        f.hunter("Rex").time,
        Some(HUNTER_TIME_RANGE.1),
        "clamped down"
    );
    assert!(f.animal("Bad").is_none(), "nothing valid: dropped");
    let text = f.to_text();
    assert!(text.contains("hunter_start trusted\n"), "{text}");
    assert!(text.contains("hunter_reset decay\n"), "{text}");
    assert!(text.contains("hunter_predator_ok 1\n"), "{text}");
    assert_eq!(Behavior::parse(text.as_bytes()), f);
    let off = Behavior {
        enabled: false,
        ..f
    };
    assert_eq!(off.hunter("Para"), Hunter::default(), "the part off");
}

#[test]
fn who_accepts_the_hunter() {
    let h = |start, eligible, predator_ok| Hunter {
        start,
        eligible,
        predator_ok,
        ..Hunter::default()
    };
    assert_eq!(Hunter::default().accepts(false), None, "wary, not eligible");
    assert_eq!(h(None, Some(true), None).accepts(false), Some(Level::Wary));
    assert_eq!(
        h(Some(Level::Friendly), None, None).accepts(false),
        Some(Level::Friendly)
    );
    assert_eq!(h(None, Some(true), None).accepts(true), None, "a carnivore");
    assert_eq!(
        h(None, Some(true), Some(true)).accepts(true),
        Some(Level::Wary),
        "a carnivore with the opt-in"
    );
    assert_eq!(h(None, Some(false), Some(true)).accepts(true), None);
    assert_eq!(Hunter::default().time_s(), DEFAULT_HUNTER_TIME);
}

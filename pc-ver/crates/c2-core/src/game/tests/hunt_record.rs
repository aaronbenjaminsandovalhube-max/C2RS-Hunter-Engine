//! A finished hunt into the hunter's record (`Hunt::take_record`), and the
//! animals the binoculars identify for it.

use super::support::{info, setup};
use crate::dino::{variants::Variant, Species};
use crate::game::{Hunt, HuntEnd, HuntKill};
#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
use crate::record::{Mode, Record};
#[cfg(not(feature = "std"))]
use alloc::{string::String, string::ToString, vec, vec::Vec};

fn weapon(i: usize) -> String {
    ["Rifle", "Pistol"].get(i).copied().unwrap_or("").into()
}

fn end(completed: bool) -> HuntEnd<'static> {
    HuntEnd {
        completed,
        map: "AREA2",
        area: "Vengar",
        weapon: &weapon,
        best_score: 0,
    }
}

/// The target in the binoculars' cross-hairs, 1500 ahead.
fn in_sight(hunt: &mut Hunt) {
    let (eye, alpha, _) = hunt.camera();
    let scale = hunt.herd.chars[0].scale;
    hunt.herd.chars[0].pos = [
        eye[0] + alpha.sin() * 1500.0,
        eye[1] - 220.0 * scale,
        eye[2] - alpha.cos() * 1500.0,
    ];
    hunt.bin_mode = true;
}

/// Species 1 as the striped member of a skin group owned by species 2.
fn striped(hunt: &mut Hunt) {
    let car = super::support::target_car(false);
    let mut owner = Species::new(info(crate::dino::ai::STEGO), &car);
    owner.info.name = "Stego".into();
    owner.variant = Some(Variant {
        owner: 2,
        token: 7,
        skin: "classic".into(),
        choices: vec![(2, 0.5), (1, 0.5)],
        registry: false,
        own_spawns: false,
    });
    hunt.herd.species.push(owner);
    let sp = &mut hunt.herd.species[1];
    sp.info.name = "Striped Stego".into();
    sp.variant = Some(Variant {
        owner: 2,
        token: 8,
        skin: "striped".into(),
        choices: vec![],
        registry: false,
        own_spawns: false,
    });
}

#[test]
fn a_hunt_left_alive_records_its_kills_deploy_rounds_and_scans() {
    let (area, mut hunt, _) = setup(false);
    striped(&mut hunt);
    hunt.clock = (2026, 11, 18, 9, 0);
    in_sight(&mut hunt);
    hunt.note_scan(&area);
    hunt.note_scan(&area);
    let shot = hunt.tally.fire(0);
    hunt.tally.hit(0, shot);
    hunt.tally.fire(0);
    hunt.kills.push(HuntKill {
        ctype: 1,
        score: 12,
        range: 40.0,
        weapon: 0,
        scale: 1.1,
        tranq: true,
        off_target: false,
        trophy: Default::default(),
    });
    let lines = hunt.take_record(&end(true)).expect("something to record");
    assert!(
        hunt.kills.is_empty() && hunt.tally.scanned().is_empty(),
        "taken"
    );
    let mut r = Record::default();
    lines.apply(&mut r);
    let r = Record::parse(&r.write());
    let date = (2026 << 20) + (11 << 10) + 18;
    assert_eq!(r.hunts_on("area2"), 1);
    assert_eq!((r.deploys_on("AREA2"), r.deaths_on("AREA2")), (1, 0));
    assert_eq!(r.brought("Rifle"), 1);
    assert_eq!(r.shots_with("rifle"), (2, 1));
    // A skin variant counts under its menu owner, with its own skin.
    let k = &r.kills[0];
    assert_eq!((k.animal.as_str(), k.skin.as_str()), ("Stego", "striped"));
    assert_eq!((k.mode, k.tranq, k.date), (Mode::Hunt, true, date));
    assert_eq!((k.map.as_str(), k.area.as_str()), ("AREA2", "Vengar"));
    assert_eq!(r.scans.len(), 1, "one line per species and skin");
    assert_eq!(r.scans_of("stego", Some("STRIPED")), 1);
    assert_eq!(r.figures("Stego", Some("classic")).kills, 0);
}

#[test]
fn a_death_names_the_killer_and_its_skin_and_counts_no_hunt() {
    let (area, mut hunt, _) = setup(false);
    striped(&mut hunt);
    let mut out = Vec::new();
    hunt.kill_hunter(&area, Some(0), 0, false, &mut out);
    let lines = hunt.take_record(&end(false)).expect("a deploy");
    assert!(lines.hunt.is_none());
    let d = lines.deploy.expect("deployed");
    assert!(d.died);
    assert_eq!(
        (d.killer.as_str(), d.killer_skin.as_str()),
        ("Stego", "striped")
    );
}

#[test]
fn giving_up_is_no_death_and_observers_and_the_room_record_nothing() {
    let (area, mut hunt, _) = setup(false);
    let lines = hunt.take_record(&end(false)).expect("a deploy");
    let d = lines.deploy.expect("deployed");
    assert!(!d.died && d.killer.is_empty());
    for observer in [true, false] {
        let (_, mut hunt, _) = setup(false);
        hunt.opts.observer = observer;
        hunt.opts.trophy = !observer;
        in_sight(&mut hunt);
        hunt.note_scan(&area);
        hunt.tally.fire(0);
        assert!(hunt.tally.scanned().is_empty(), "no scans");
        assert!(hunt.take_record(&end(true)).is_none());
    }
    // Binoculars down: nothing identified.
    let (_, mut hunt, _) = setup(false);
    in_sight(&mut hunt);
    hunt.bin_mode = false;
    hunt.note_scan(&area);
    assert!(hunt.tally.scanned().is_empty());
}

#[test]
fn a_registry_variant_is_kept_under_its_species_with_its_variant_id() {
    let (area, mut hunt, _) = setup(false);
    hunt.herd.species[1].info.name = "Stegosaurus (F)".into();
    hunt.herd.species[1].record_as = Some(crate::dino::variants::RecordAs {
        animal: "Stegosaurus".into(),
        skin: "genesis:models/main_hunt/stego_mojf.car".into(),
    });
    let mut out = Vec::new();
    hunt.kill_hunter(&area, Some(0), 0, false, &mut out);
    let d = hunt
        .take_record(&end(false))
        .and_then(|l| l.deploy)
        .expect("deployed");
    assert_eq!(
        (d.killer.as_str(), d.killer_skin.as_str()),
        ("Stegosaurus", "genesis:models/main_hunt/stego_mojf.car")
    );
    // A legacy variant group still wins over the registry's name.
    let (_, mut hunt, _) = setup(false);
    striped(&mut hunt);
    hunt.herd.species[1].record_as = Some(crate::dino::variants::RecordAs {
        animal: "Other".into(),
        skin: "other".into(),
    });
    assert_eq!(
        hunt.record_name(1),
        ("Stego".to_string(), "striped".to_string())
    );
}

#[test]
fn a_guarded_context_animal_is_recorded_under_its_own_name_not_the_bases() {
    use crate::dino::variants::TrophyId;
    let (area, mut hunt, _) = setup(false);
    // Species 1 is the base animal "Raptor" by the registry, but this
    // hunt's context made it "Juvi Raptor" (the guard withheld `record_as`).
    let sp = &mut hunt.herd.species[1];
    sp.info.name = "Juvi Raptor".into();
    sp.record_guarded = true;
    sp.trophy_id = Some(TrophyId {
        token: 11,
        aliases: Vec::new(),
    });
    assert_eq!(
        hunt.record_name(1),
        ("Juvi Raptor".to_string(), String::new())
    );
    in_sight(&mut hunt);
    hunt.tally.scan(1);
    let mut out = Vec::new();
    hunt.kill_hunter(&area, Some(0), 0, false, &mut out);
    let lines = hunt.take_record(&end(false)).expect("a record");
    assert_eq!(
        lines.scans.first().map(|s| s.animal.as_str()),
        Some("Juvi Raptor")
    );
    assert_eq!(
        lines.deploy.as_ref().map(|d| d.killer.as_str()),
        Some("Juvi Raptor")
    );
    // The host's trophy token is untouched.
    assert_eq!(
        hunt.herd.species[1].trophy_id.as_ref().map(|t| t.token),
        Some(11)
    );
    // The Field Guide: the base species is not found; the context one is.
    let mut rec = Record::default();
    lines.apply(&mut rec);
    assert!(!rec.found("Raptor"));
    assert!(rec.found("Juvi Raptor"));
}

#[test]
fn an_unguarded_registry_animal_is_still_recorded_under_the_registry_name() {
    let (area, mut hunt, _) = setup(false);
    hunt.herd.species[1].info.name = "Raptor (M)".into();
    hunt.herd.species[1].record_as = Some(crate::dino::variants::RecordAs {
        animal: "Raptor".into(),
        skin: String::new(),
    });
    in_sight(&mut hunt);
    hunt.tally.scan(1);
    let mut out = Vec::new();
    hunt.kill_hunter(&area, Some(0), 0, false, &mut out);
    let lines = hunt.take_record(&end(false)).expect("a record");
    let mut rec = Record::default();
    lines.apply(&mut rec);
    assert!(rec.found("Raptor") && !rec.found("Raptor (M)"));
}

#[test]
fn an_ambient_seen_or_killed_is_met_but_never_a_kill() {
    // P12: the Field Guide finds ambients and aquatics by sightings and
    // kills; an ambient killed adds no kill or score.
    let (area, mut hunt, _) = setup(false);
    hunt.herd.species[1].info.name = "Moschops".into();
    hunt.herd.species[1].info.ai = crate::dino::ai::MOSH;
    hunt.herd.chars[0].ai = crate::dino::ai::MOSH;
    in_sight(&mut hunt);
    hunt.note_scan(&area);
    assert_eq!(hunt.tally.scanned().len(), 1, "seen through the binoculars");
    let (area, mut hunt, _) = setup(false);
    hunt.herd.species[1].info.name = "Moschops".into();
    hunt.herd.chars[0].ai = crate::dino::ai::MOSH;
    let mut out = Vec::new();
    hunt.debug_bag(&area, 0, &mut out);
    assert!(hunt.kills.is_empty() && hunt.room.score == 0);
    let lines = hunt.take_record(&end(true)).expect("something to record");
    let mut r = Record::default();
    lines.apply(&mut r);
    assert!(r.found("Moschops"));
    assert_eq!(r.figures("Moschops", None).kills, 0);
}

/// A hunt's lines are taken once: a second take (a platform finishing the
/// hunt again) must not add a second deploy and hunt line.
#[test]
fn a_finished_hunt_is_taken_only_once() {
    let (_, mut hunt, _) = setup(false);
    let lines = hunt.take_record(&end(true)).expect("a hunt left alive");
    assert!(lines.hunt.is_some() && lines.deploy.is_some());
    assert_eq!(hunt.take_record(&end(true)), None, "taken already");
}

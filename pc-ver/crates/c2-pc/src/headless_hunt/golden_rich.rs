//! A second guard on the simulation, with the optional systems on (creature
//! behavior, predation, herding, trust, awareness, bounded fleeing, the spawn
//! ecosystem, aquatic roaming, the hardcore knife, the consoles' staggering)
//! and scripted input (walking, calls, shots, stabs).
//!
//! Three runs of one scenario:
//! - `Without`: no puppets. Its pins are the consoles' behaviour with
//!   those systems on; they were taken before the puppet fixes.
//! - `Apart`: puppets placed to be reached by the hunter's call and by
//!   aquatic roaming, never struck. A puppet is another machine's, so the
//!   real animals and the random sequence must end as in `Without`.
//! - `Struck`: also a puppet in the line of fire, shot and stabbed: the
//!   hits are events, nothing of the puppets changes.
//!
//! A change in the pins means the simulation changed: if that is intended,
//! re-pin with a note in `docs/DECISIONS.md`.

use std::path::Path;

use c2_core::dino::{ai, Character, PUPPET_UID};
use c2_core::game::{GameEvent, HuntInput};
use c2_core::player::Controls;
use c2_core::rng::MsRand;
use c2_core::scenario::{state_hash, TICK_MS};
use c2_formats::car::{Animation, Car};
use c2_formats::model::{face_flags, Face, Mesh, Vertex};

use super::HeadlessHunt;

/// Ticks of each run (40 s of game time).
const TICKS: u32 = 4000;
/// Where the hash is taken, in ticks.
const CHECKPOINTS: [u32; 2] = [1500, TICKS];
/// Shots are fired before this tick, stabs after it.
const KNIFE_FROM: u32 = 1000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Puppets {
    Without,
    Apart,
    Struck,
}

/// One big upright triangle for every species, so a round or a stab hits.
fn target_car() -> Car {
    let tri = [-3200i16, 0, 0, 3200, 0, 0, 0, 6400, 0];
    let data: Vec<i16> = tri.iter().chain(tri.iter()).copied().collect();
    Car {
        name_raw: [0; 32],
        mesh: Mesh {
            vertices: vec![
                Vertex {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    owner: 0,
                    hide: 0
                };
                3
            ],
            faces: vec![Face {
                v: [0, 1, 2],
                tu: [0; 3],
                tv: [0; 3],
                flags: face_flags::MORTAL,
                dmask: 0,
                distant: 0,
                next: 0,
                group: 0,
                reserved: [0; 12],
            }],
            texture: vec![],
        },
        animations: (0..24)
            .map(|_| Animation {
                name_raw: [0; 32],
                kps: 2,
                frames: 2,
                data: data.clone(),
            })
            .collect(),
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    }
}

const BEHAVIOR: &str = "behavior 1\nawareness 1\nsearch 30\n\
    animal Synthosaurus\ncan herd 1\nhunter_start trusted\n\
    animal Synthraptor\ncan herd 1\n";
const WORLD: &str = "area area1\nzone all polygon 0 0 1024 0 1024 1024 0 1024\neco cap 14\n";

/// The synthetic hunt with three species (the plant eater, a raptor made
/// from it and a third no real animal has), every optional system on and
/// two raptors near the hunter.
#[allow(clippy::field_reassign_with_default)]
fn build(game: &Path, seed: u32) -> HeadlessHunt {
    use c2_core::dino::{aware, behave, herding, predation, trust};
    let mut h = HeadlessHunt::load(game, seed).unwrap();
    let hunt = &mut h.hunt;
    let mut raptor = hunt.herd.species[0].clone();
    raptor.info.name = "Synthraptor".into();
    raptor.info.ai = ai::ALLO;
    let mut third = hunt.herd.species[0].clone();
    third.info.name = "Synthfish".into();
    hunt.herd.species[0].info.name = "Synthosaurus".into();
    hunt.herd.species.extend([raptor, third]);
    let f = c2_formats::behavior::Behavior::parse(BEHAVIOR.as_bytes());
    let species = &hunt.herd.species;
    hunt.herd.behavior = behave::Rules::from_file(&f, species);
    hunt.herd.awareness = aware::Rules::from_file(&f, species);
    hunt.herd.predation = predation::load_with(None, hunt.herd.behavior.as_deref(), species);
    let roles = hunt.herd.predation.as_deref().map(|p| &p.rules);
    hunt.herd.herding = hunt
        .herd
        .behavior
        .as_deref()
        .and_then(|b| herding::Herding::new(b, species, roles));
    hunt.herd.trust = hunt
        .herd
        .behavior
        .as_deref()
        .and_then(|b| trust::Trust::new(b, species, roles));
    hunt.herd.flee = Some(Default::default());
    hunt.herd.eco = c2_core::dino::eco::State::load(
        &c2_formats::world::World::parse(WORLD.as_bytes()),
        &h.area_name.to_lowercase(),
        &hunt.herd.species,
        c2_core::area::TimeOfDay::Day,
    );
    hunt.opts.distant_every = 2;
    hunt.opts.afraid_every = 2;
    // Its other fields are the game's own (private), so it is not built whole.
    let mut roam = c2_core::game::AquaticRoam::default();
    roam.kinds = vec![(2, 1)];
    hunt.aquatic = Some(roam);
    let rules = c2_formats::hardcore::Hunt {
        knife: true,
        ..Default::default()
    };
    hunt.start_hardcore(&h.game.area, &rules);
    let (px, pz) = (hunt.player.x, hunt.player.z);
    for dx in [14_000.0, 17_000.0] {
        hunt.add_character(&h.game.area, 1, px + dx, pz + 3_000.0, 0.0);
    }
    h
}

/// A puppet of species `ctype` at (`x`, `z`), numbered `peer`.
fn puppet(h: &mut HeadlessHunt, ctype: usize, x: f32, z: f32, peer: u32) {
    let y = h.game.area.land_height(x, z);
    let mut c = Character {
        ctype,
        pos: [x, y, z],
        tgx: x,
        tgz: z,
        ..Default::default()
    };
    c.reset(&h.hunt.herd.species[ctype], &mut MsRand::new(1), 128);
    c.alpha = std::f32::consts::FRAC_PI_2;
    h.hunt.herd.chars.push(c);
    let i = h.hunt.herd.chars.len() - 1;
    h.hunt.herd.set_puppet_uid(i, peer).unwrap();
}

fn add_puppets(h: &mut HeadlessHunt, which: Puppets) {
    let (px, pz) = (h.hunt.player.x, h.hunt.player.z);
    if which != Puppets::Without {
        // Within the hunter's call, and far enough for the aquatic roaming.
        puppet(h, 0, px + 8_000.0, pz, 1);
        puppet(h, 2, px + 40_000.0, pz, 2);
    }
    if which == Puppets::Struck {
        // In front of the hunter (heading 0 looks along -z).
        puppet(h, 0, px, pz - 1_200.0, 3);
    }
}

/// The scripted input of `tick`: draw the weapon, fire the pistol dry,
/// call now and then, walk and turn later.
fn input(tick: u32) -> HuntInput {
    let fire = ((100..700).contains(&tick) && tick % 40 < 2)
        || ((KNIFE_FROM..KNIFE_FROM + 400).contains(&tick) && tick % 60 < 2);
    HuntInput {
        toggle_weapon: tick == 5,
        fire,
        call: tick % 400 == 250,
        change_call: tick == 2000,
        controls: Controls {
            forward: tick >= 1500 && tick % 900 < 700,
            turn_left: tick >= 1600 && tick % 300 < 60,
            ..Default::default()
        },
        ..Default::default()
    }
}

struct Outcome {
    hashes: Vec<u64>,
    /// The hunt's next random number and the real animals' state.
    rng: i32,
    real: Vec<String>,
    /// (tick, hit) of each `PuppetHit`.
    hits: Vec<(u32, GameEvent)>,
    calls: usize,
    /// The puppets as they were placed, and at the end.
    puppets: (Vec<Character>, Vec<Character>),
}

fn run(game: &Path, seed: u32, which: Puppets) -> Outcome {
    let mut h = build(game, seed);
    add_puppets(&mut h, which);
    let before: Vec<Character> = h
        .hunt
        .herd
        .chars
        .iter()
        .filter(|c| c.puppet)
        .cloned()
        .collect();
    let cars: Vec<Car> = vec![target_car(); 3];
    let cars: Vec<Option<&Car>> = cars.iter().map(Some).collect();
    let mut events: Vec<GameEvent> = Vec::new();
    let (mut hashes, mut hits, mut calls) = (Vec::new(), Vec::new(), 0);
    for tick in 1..=TICKS {
        h.hunt
            .tick(&h.game.area, &cars, &input(tick), TICK_MS, &mut events);
        for e in events.drain(..) {
            match e {
                GameEvent::PuppetHit { .. } => hits.push((tick, e)),
                GameEvent::Call { .. } => calls += 1,
                _ => {}
            }
        }
        if which == Puppets::Struck && tick == KNIFE_FROM {
            // Its owner walks it up to the hunter.
            let (px, pz) = (h.hunt.player.x, h.hunt.player.z);
            let c = h
                .hunt
                .herd
                .chars
                .iter_mut()
                .find(|c| c.uid() == PUPPET_UID | 3);
            c.unwrap().pos = [px, 640.0, pz - 200.0];
        }
        if CHECKPOINTS.contains(&tick) {
            hashes.push(state_hash(&h.hunt));
        }
    }
    let real = h
        .hunt
        .herd
        .chars
        .iter()
        .filter(|c| !c.puppet)
        .map(|c| {
            format!(
                "{} {:?} {:?} {} {} {} {} {}",
                c.ctype, c.pos, c.alpha, c.state, c.health, c.afraid_time, c.tgx, c.tgz
            )
        })
        .collect();
    let rng = h.hunt.rng.clone().r_rand(30_000);
    let after = h
        .hunt
        .herd
        .chars
        .iter()
        .filter(|c| c.puppet)
        .cloned()
        .collect();
    Outcome {
        hashes,
        rng,
        real,
        hits,
        calls,
        puppets: (before, after),
    }
}

/// The hashes at [`CHECKPOINTS`] of `Without` and `Struck` for seeds 1
/// and 7.
const PINNED: [(u32, [u64; 2], [u64; 2]); 2] = [
    (
        1,
        [0x6e1649a18185d91a, 0x73e4b215cbdae756],
        [0x0d7edb0bebe25a1c, 0xda0ad3dac3b36470],
    ),
    (
        7,
        [0xdc5cde25d4eb29e1, 0xf4bbbb67f3b053e6],
        [0xfc2094cb7cd0e021, 0xdbb7fe05b107dab9],
    ),
];

#[test]
fn the_rich_synthetic_hunt_ends_in_the_pinned_state() {
    let scratch = crate::test_support::Scratch::new("golden-rich");
    let game = scratch.path().join("game");
    crate::synthetic::write(&game).unwrap();
    for (seed, without, struck) in PINNED {
        let plain = run(&game, seed, Puppets::Without);
        assert!(plain.calls > 0, "the hunter called");
        let apart = run(&game, seed, Puppets::Apart);
        let hit = run(&game, seed, Puppets::Struck);
        // A puppet takes no draw from the hunt and changes no real animal.
        assert_eq!(apart.rng, plain.rng, "seed {seed}: the random sequence");
        assert_eq!(apart.real, plain.real, "seed {seed}: the real animals");
        assert!(apart.hits.is_empty(), "nobody shot the far puppets");
        // The shots and the stabs on a puppet.
        let shots = hit.hits.iter().filter(|h| h.0 < KNIFE_FROM).count();
        let stabs = hit.hits.iter().filter(|h| h.0 >= KNIFE_FROM).count();
        assert!(
            shots > 0 && stabs > 0,
            "seed {seed}: {shots} shots, {stabs} stabs"
        );
        for (tick, e) in &hit.hits {
            let GameEvent::PuppetHit { uid, weapon, .. } = e else {
                unreachable!()
            };
            assert_eq!(*uid, PUPPET_UID | 3, "the struck puppet's number");
            // A stab names the knife, a shot a firearm.
            assert_eq!(
                *weapon == c2_core::game::KNIFE_WEAPON,
                *tick >= KNIFE_FROM,
                "seed {seed}: tick {tick} weapon {weapon}"
            );
        }
        // Neither the calls, the roaming, the shots nor the stabs touched
        // a puppet (its owner moved the struck one at `KNIFE_FROM`).
        for (run, moved) in [(&apart, false), (&hit, true)] {
            let (was, now) = &run.puppets;
            assert_eq!(was.len(), now.len());
            for (a, b) in was.iter().zip(now) {
                let same = (a.pos, a.state, a.health, a.afraid_time, a.tgx, a.tgz);
                let kept = (b.pos, b.state, b.health, b.afraid_time, b.tgx, b.tgz);
                let owner_moved = moved && a.uid() == PUPPET_UID | 3;
                assert!(
                    owner_moved || same == kept,
                    "seed {seed}: {same:?} {kept:?}"
                );
                assert!(a.told.is_none() && b.told.is_none() && !b.damaged);
            }
        }
        let now = |o: &Outcome| -> Vec<String> {
            o.hashes.iter().map(|h| format!("{h:#018x}")).collect()
        };
        assert_eq!(plain.hashes, without, "seed {seed}: now {:?}", now(&plain));
        assert_eq!(hit.hashes, struck, "seed {seed}: now {:?}", now(&hit));
        assert_eq!(hit.hashes, run_again(&game, seed), "seed {seed} repeats");
    }
}

fn run_again(game: &Path, seed: u32) -> Vec<u64> {
    run(game, seed, Puppets::Struck).hashes
}

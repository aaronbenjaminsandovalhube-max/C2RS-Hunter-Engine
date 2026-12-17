//! The dialect's AI 28 flyer (`Characters.cpp: AnimateTitan`), on a
//! synthetic species. No game folder we have uses it.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use c2_formats::car::{Animation, Car};
use c2_formats::res_txt::ResTxt;

use super::mee::{is_ported, mee_ai};
use super::{Character, Ctx, DinoEvent, DinoInfo, Herd, HunterView, Species, PI};
use crate::area::Area;
use crate::rng::MsRand;

// Logical phases, numbered by the order of the `xxxAnim` lines below.
const RUN: usize = 0;
const WALK: usize = 1;
const FLY: usize = 2;
const GLIDE: usize = 3;
const TAKEOFF: usize = 4;
const LAND: usize = 5;
const DIVE: usize = 6;
const EAT: usize = 7;
const DIE: usize = 8;
const FALL: usize = 9;
const SLEEP: usize = 10;

const DT: i32 = 16;

/// The test animal's `_RES.TXT` entry. `flydist` is in units per view cell:
/// with 74 cells of view, 40 means it takes to the air beyond about 4460.
fn res(dive_speed: f32, aggress: i32) -> ResTxt {
    let text = alloc::format!(
        "characters {{\n{{\nname = 'Flyer'\nai = 28\n\
         runAnim = 0\nwalkAnim = 1\nflyAnim = 2\nglideAnim = 3\ntakeoffAnim = 4\n\
         landAnim = 5\ndiveAnim = 6\n\
         runspd = 1.2\nwlkspd = 0.3\nflyspd = 0.8\ngldspd = 0.7\ntkfspd = 0.5\nlndspd = 0.2\n\
         divspd = {dive_speed}\nflydist = 40\ndontWeave = TRUE\naggress = {aggress}\nkilldist = 300\n\
         killtype {{\nhunterAnim = 2\neatAnim = 7\n}}\n\
         deathtype {{\ndieAnim = 8\nfallAnim = 9\nsleepAnim = 10\n}}\n}}\n}}\n"
    );
    ResTxt::parse(&text).unwrap_or_else(|e| panic!("{e}"))
}

fn species(dive_speed: f32, aggress: i32) -> Species {
    let raw = res(dive_speed, aggress);
    let m = crate::mee::info(&raw.sections[0].blocks[0], mee_ai::TITAN);
    let car = Car {
        name_raw: [0; 32],
        mesh: Default::default(),
        // One second each.
        animations: (0..11)
            .map(|_| Animation {
                name_raw: [0; 32],
                kps: 2,
                frames: 2,
                data: vec![0; 6],
            })
            .collect(),
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    };
    let info = DinoInfo {
        name: "test".into(),
        file: Default::default(),
        ai: mee_ai::TITAN,
        health0: 5,
        mass: 1.0,
        length: 1.0,
        radius: 256.0,
        base_score: 1.0,
        smell_k: 1.0,
        hear_k: 1.0,
        look_k: 1.0,
        sh_delta: 0.0,
        scale0: 1000,
        scale_a: 0,
        danger_call: false,
        runs_as: None,
    };
    let mut s = Species::new(info, &car);
    s.mee = Some(Box::new(m));
    s
}

struct World {
    area: Area,
    herd: Herd,
    hunter: HunterView,
    rng: MsRand,
    time: i32,
}

impl World {
    fn new(area: Area, dive_speed: f32, aggress: i32) -> Self {
        let (x, z) = (512.0 * 256.0, 512.0 * 256.0);
        let hunter = HunterView {
            x,
            z,
            y: area.land_height(x, z),
            head_y: 220.0,
            alive: true,
            ..Default::default()
        };
        Self {
            area,
            herd: Herd {
                species: vec![species(dive_speed, aggress)],
                ..Default::default()
            },
            hunter,
            rng: MsRand::new(5),
            time: 0,
        }
    }

    fn land() -> Self {
        Self::new(Area::flat(10), 1.5, 200)
    }

    /// An animal `away` east of the hunter, facing him, on the ground.
    fn add(&mut self, away: f32) -> usize {
        let (x, z) = (self.hunter.x + away, self.hunter.z);
        let mut c = Character {
            ctype: 0,
            pos: [x, self.area.land_height(x, z), z],
            tgx: self.hunter.x,
            tgz: z,
            ..Default::default()
        };
        c.reset(&self.herd.species[0], &mut MsRand::new(1), 128);
        c.alpha = PI;
        c.tgalpha = PI;
        c.lookx = -1.0;
        c.lookz = 0.0;
        c.phase = WALK;
        self.herd.chars.push(c);
        self.herd.chars.len() - 1
    }

    /// In the air `height` above the hunter, in `phase`.
    fn airborne(&mut self, away: f32, height: f32, phase: usize) -> usize {
        let i = self.add(away);
        let c = &mut self.herd.chars[i];
        c.pos[1] = self.hunter.y + height;
        c.gliding = true;
        c.phase = phase;
        i
    }

    /// As if it had just seen the hunter.
    fn alarm(&mut self, i: usize) {
        let c = &mut self.herd.chars[i];
        (c.state, c.afraid_time, c.aware_hunter) = (2, 600_000, true);
    }

    /// Already attacking (or fleeing), with its animation about to end.
    fn decide(&mut self, i: usize) {
        let time = self.herd.species[0].time(self.herd.chars[i].phase);
        let c = &mut self.herd.chars[i];
        (c.state, c.afraid_time, c.aware_hunter) = (1, 600_000, true);
        c.ftime = time - 1;
    }

    fn step(&mut self) -> Vec<DinoEvent> {
        let mut events = Vec::new();
        let mut ctx = Ctx {
            area: &self.area,
            rng: &mut self.rng,
            dt: DT,
            real_time: self.time,
            hunter: self.hunter,
            others: &[],
            target: Default::default(),
            struck: None,
            opt_agres: 128,
            tranq: false,
            view_r: 74,
            render_r: 74,
            run_k: 1.0,
            flee: None,
            eco: None,
            events: &mut events,
        };
        self.herd.step(&mut ctx);
        self.time += DT;
        events
    }

    fn run(&mut self, ms: i32) -> Vec<DinoEvent> {
        (0..ms / DT).flat_map(|_| self.step()).collect()
    }

    /// Height of animal `i` above the ground under it.
    fn height(&self, i: usize) -> f32 {
        let p = self.herd.chars[i].pos;
        p[1] - self.area.land_height(p[0], p[2])
    }

    fn away(&self, i: usize) -> f32 {
        let p = self.herd.chars[i].pos;
        ((p[0] - self.hunter.x).powi(2) + (p[2] - self.hunter.z).powi(2)).sqrt()
    }
}

#[test]
fn the_dive_and_flying_distance_keys_are_read() {
    let raw = res(1.75, 200);
    let m = crate::mee::info(&raw.sections[0].blocks[0], mee_ai::TITAN);
    assert_eq!((m.dive, m.dive_speed, m.fly_dist), (DIVE, 1.75, 40));
    assert_eq!((m.takeoff, m.glide, m.land), (TAKEOFF, GLIDE, LAND));
    let d = m.death(0);
    assert_eq!((d.die, d.fall, d.sleep), (DIE, FALL, SLEEP));
}

#[test]
fn ai_28_runs_its_own_behaviour_not_a_ground_hunters() {
    assert!(is_ported(mee_ai::TITAN));
    let raw = res(1.5, 200);
    let hunt = c2_formats::mee::Hunt {
        area: None,
        time: 1,
        picked: c2_formats::bits::Bits::NONE,
    };
    let m = crate::mee::read(&raw, &hunt);
    let mut sp = vec![species(0.0, 0)];
    sp[0].mee = None;
    crate::mee::tune(&mut sp, &m.tables);
    assert_eq!(sp[0].info.ai, mee_ai::TITAN);
    let info = sp[0].mee.as_deref().expect("dialect data");
    assert_eq!((info.dive_speed, info.fly_dist), (1.5, 40));
}

#[test]
fn it_is_placed_on_the_ground() {
    let mut w = World::land();
    let (x, z) = (w.hunter.x + 9000.0, w.hunter.z);
    let ground = w.area.land_height(x, z);
    assert!(w.herd.spawn(0, [x, ground, z], &mut w.rng, 128));
    assert_eq!(w.herd.chars[0].pos[1], ground);
    assert!(!w.herd.chars[0].gliding);
}

#[test]
fn it_takes_off_after_a_hunter_beyond_its_flying_distance() {
    let mut w = World::land();
    let i = w.add(9000.0);
    w.alarm(i);
    let mut took_off = false;
    for _ in 0..600 {
        w.step();
        took_off |= w.herd.chars[i].phase == TAKEOFF;
        if w.height(i) > 400.0 {
            break;
        }
    }
    assert!(took_off);
    assert!(w.height(i) > 400.0, "height {}", w.height(i));
    assert!(w.herd.chars[i].gliding);
}

#[test]
fn from_the_ground_it_takes_off_flies_in_dives_and_kills() {
    let mut w = World::land();
    let i = w.add(9000.0);
    w.alarm(i);
    let mut seen = vec![];
    let killed = (0..120_000 / DT).any(|_| {
        let ev = w.step();
        seen.push(w.herd.chars[i].phase);
        ev.iter().any(|e| matches!(e, DinoEvent::KillHunter { .. }))
    });
    seen.dedup();
    assert!(killed, "{seen:?}");
    let first = |p: usize| seen.iter().position(|&s| s == p);
    assert!(
        first(TAKEOFF).is_some() && first(TAKEOFF) < first(DIVE),
        "{seen:?}"
    );
    assert_eq!(seen.last(), Some(&EAT), "{seen:?}");
}

#[test]
fn it_runs_after_a_hunter_within_its_flying_distance() {
    let mut w = World::land();
    let i = w.add(2500.0);
    w.alarm(i);
    w.run(800);
    let c = &w.herd.chars[i];
    assert_eq!((c.gliding, c.phase), (false, RUN));
    assert_eq!(w.height(i), 0.0);
    assert!(w.away(i) < 2300.0, "closing in: {}", w.away(i));
}

#[test]
fn a_calm_one_takes_off_climbs_glides_and_lands_again() {
    let mut w = World::land();
    let i = w.add(15_000.0);
    // Now and then, of its own accord.
    let took_off = (0..300_000 / DT).any(|_| {
        w.step();
        w.herd.chars[i].phase == TAKEOFF
    });
    assert!(took_off);
    assert!(w.herd.chars[i].gliding);
    let mut seen = vec![TAKEOFF];
    let mut top: f32 = 0.0;
    let mut landed = false;
    for _ in 0..400_000 / DT {
        w.step();
        let c = &w.herd.chars[i];
        if seen.last() != Some(&c.phase) {
            seen.push(c.phase);
        }
        top = top.max(w.height(i));
        if seen.contains(&LAND) && !c.gliding {
            landed = true;
            break;
        }
    }
    assert!(landed, "{seen:?}");
    assert_eq!(&seen[..3], &[TAKEOFF, FLY, GLIDE], "{seen:?}");
    // It flaps up to 5800, glides, and flaps again below 3800.
    assert!((5800.0..6100.0).contains(&top), "top {top}");
    assert_eq!(w.herd.chars[i].state, 0);
    assert_eq!(w.herd.chars[i].phase, WALK, "{seen:?}");
    w.run(200);
    assert_eq!(w.height(i), 0.0);
}

#[test]
fn over_water_it_flaps_instead_of_landing() {
    let mut sea = Area::flat(10);
    sea.map.flags.fill(crate::area::cell_flags::WATER);
    sea.map.water.fill(0);
    sea.rsc.waters = vec![c2_formats::rsc::Water {
        texture_index: 0,
        level: 100,
        transp: 0.5,
        fog_rgb: 0,
    }];
    let mut w = World::new(sea, 1.5, 200);
    let (x, z) = (w.hunter.x + 15_000.0, w.hunter.z);
    let up = w.area.land_up_h(x, z);
    let i = w.add(15_000.0);
    let c = &mut w.herd.chars[i];
    (c.gliding, c.phase, c.pos[1]) = (true, GLIDE, up + 1000.0);
    c.ftime = w.herd.species[0].time(GLIDE) - 1;
    w.step();
    assert_eq!(w.herd.chars[i].phase, FLY);
}

#[test]
fn an_attacking_flyer_picks_dive_glide_flap_or_climb() {
    // (facing the hunter, height above him, dive speed) -> phase, 3000 off.
    let cases = [
        // Steeper than 1 in 1.4 * 1.5: dive.
        (true, 2000.0, 1.5, DIVE),
        // The same height is too shallow for a slower diver.
        (true, 2000.0, 0.5, GLIDE),
        (true, 1000.0, 1.5, GLIDE),
        (true, 400.0, 1.5, FLY),
        // Low and far: climb.
        (true, 100.0, 1.5, TAKEOFF),
        // Heading well off its target: no dive, however high.
        (false, 2000.0, 1.5, GLIDE),
        (false, 700.0, 1.5, TAKEOFF),
    ];
    for (facing, height, dive_speed, want) in cases {
        let mut w = World::new(Area::flat(10), dive_speed, 200);
        let i = w.airborne(3000.0, height, FLY);
        w.decide(i);
        if !facing {
            // Its last target lies behind it.
            let c = &mut w.herd.chars[i];
            c.alpha = 4.5;
            c.tgx = c.pos[0] + 3000.0;
        }
        w.step();
        assert_eq!(
            w.herd.chars[i].phase, want,
            "facing {facing}, height {height}, divspd {dive_speed}"
        );
    }
}

#[test]
fn a_dive_loses_height_fast_at_dive_speed() {
    let mut w = World::new(Area::flat(10), 2.5, 200);
    let i = w.airborne(9000.0, 8000.0, DIVE);
    w.decide(i);
    w.herd.chars[i].ftime = 0;
    w.herd.chars[i].vspeed = 2.4;
    let y = w.herd.chars[i].pos[1];
    w.run(800);
    let c = &w.herd.chars[i];
    assert_eq!(c.phase, DIVE);
    assert!((y - c.pos[1] - 800.0).abs() < 1.0, "fell {}", y - c.pos[1]);
    // Up to `divspd`, past the glide and flight speeds.
    assert!((c.vspeed - 2.5).abs() < 0.01, "{}", c.vspeed);
}

#[test]
fn a_diving_one_kills_the_hunter_and_eats() {
    let mut w = World::land();
    let i = w.airborne(1200.0, 800.0, DIVE);
    w.decide(i);
    w.herd.chars[i].ftime = 0;
    w.herd.chars[i].vspeed = 1.5;
    let mut killed_from = None;
    for _ in 0..120 {
        let before = w.herd.chars[i].phase;
        if w.step()
            .iter()
            .any(|e| matches!(e, DinoEvent::KillHunter { index, kind: 2, .. } if *index == i))
        {
            killed_from = Some(before);
            break;
        }
    }
    assert_eq!(killed_from, Some(DIVE));
    assert_eq!(w.herd.chars[i].phase, EAT);
    w.hunter.alive = false;
    let at = w.herd.chars[i].pos;
    w.run(4000);
    assert_eq!(w.herd.chars[i].phase, EAT, "keeps eating");
    assert!((w.herd.chars[i].pos[0] - at[0]).abs() < 400.0);
}

#[test]
fn it_only_kills_when_about_level_with_the_hunter() {
    let mut w = World::land();
    let i = w.airborne(150.0, 1000.0, GLIDE);
    w.decide(i);
    w.herd.chars[i].ftime = 0;
    let ev = w.step();
    assert!(!ev.iter().any(|e| matches!(e, DinoEvent::KillHunter { .. })));

    let mut w = World::land();
    let i = w.add(150.0);
    w.alarm(i);
    let ev = w.step();
    assert!(ev.iter().any(|e| matches!(e, DinoEvent::KillHunter { .. })));
}

#[test]
fn an_unaggressive_one_flies_away() {
    let mut w = World::new(Area::flat(10), 1.5, 0);
    let i = w.add(6000.0);
    w.alarm(i);
    let mut flew = false;
    for _ in 0..1200 {
        let ev = w.step();
        assert!(!ev.iter().any(|e| matches!(e, DinoEvent::KillHunter { .. })));
        assert_ne!(w.herd.chars[i].phase, DIVE);
        flew |= w.height(i) > 1000.0;
    }
    assert!(flew);
    assert!(w.away(i) > 9000.0, "{}", w.away(i));
}

#[test]
fn shot_in_the_air_it_falls_and_stays_down_even_when_darted() {
    for darted in [false, true] {
        let mut w = World::land();
        let i = w.airborne(9000.0, 3000.0, GLIDE);
        w.herd.chars[i].health = 0;
        w.herd.chars[i].darted = darted;
        w.step();
        assert_eq!(w.herd.chars[i].phase, FALL);
        w.run(300);
        assert!(w.height(i) < 3000.0 && w.height(i) > 0.0, "{}", w.height(i));
        w.run(6000);
        assert_eq!(w.herd.chars[i].phase, DIE, "no sleeping it off");
        assert!(w.height(i).abs() < 1.0);
        assert_eq!(w.herd.chars[i].ftime, w.herd.species[0].time(DIE) - 1);
    }
}

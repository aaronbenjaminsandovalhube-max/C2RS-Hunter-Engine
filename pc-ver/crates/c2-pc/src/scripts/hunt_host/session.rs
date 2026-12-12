//! The script session's rules, species edits and fights: what scripts
//! change that lasts until they unload, and how it reaches each hunt.

use std::collections::HashMap;

use c2_core::dino::predation::run::Predators;
use c2_core::dino::{ai, CarnivoreParams, HerbivoreParams, Species};
use c2_core::game::{Hunt, HuntTuning};
use c2_formats::predation::Predation;
use c2_script::{Rules, SpeciesChange, SpeciesInfo};

use super::*;

/// Its speeds (walk, run, jump, swim, fly, glide; units per ms): its own,
/// else its AI's. The T-Rex's AI has speeds of its own that are not
/// among them.
pub(super) fn gaits(s: &Species) -> [Option<f32>; 6] {
    let t = &s.tuning;
    let a = s.runs_as();
    let mut g = if let Some(m) = &s.mee {
        [
            m.walk_speed,
            m.run_speed,
            m.jump_speed,
            m.swim_speed,
            m.fly_speed,
            m.glide_speed,
        ]
        .map(|v| (v > 0.0).then_some(v))
    } else if let Some(p) = CarnivoreParams::for_ai(a).map(|p| t.carnivore(p)) {
        let s = [p.walk_speed, p.run_speed, p.jump_speed, p.swim_speed];
        [Some(s[0]), Some(s[1]), Some(s[2]), Some(s[3]), None, None]
    } else if let Some(p) = HerbivoreParams::for_ai(a).map(|p| t.herbivore(p)) {
        [
            Some(p.walk_speed),
            Some(p.run_speed),
            None,
            None,
            None,
            None,
        ]
    } else if matches!(a, ai::DIMOR | ai::PTERA) {
        [None, None, None, None, Some(1.5), Some(1.3)]
    } else {
        [None; 6]
    };
    let own = [
        t.walk_speed,
        t.run_speed,
        t.jump_speed,
        t.swim_speed,
        t.fly_speed,
        t.glide_speed,
    ];
    for (g, own) in g.iter_mut().zip(own) {
        if own.is_some() {
            *g = own;
        }
    }
    g
}

/// Changes a script made that only scripts read back: C2RS has no place
/// for them (its blood is red, its trophy room and kill scenes are its
/// own, its plant eaters never charge, its radar has one mark).
pub(super) fn stored_only(c: &SpeciesChange) -> bool {
    matches!(
        c,
        SpeciesChange::BloodColor(_)
            | SpeciesChange::RadarMark(Some(_))
            | SpeciesChange::TrophyPose(_)
            | SpeciesChange::AnimSets(_)
            | SpeciesChange::Charge(_)
            | SpeciesChange::ChargeWhen(_)
            | SpeciesChange::HunterModel(_)
            | SpeciesChange::KillCamera(Some(_))
    )
}

/// A script's change to species `i` of `all`'s definition (`ns`: the base
/// game's namespace, for species ids).
pub(in crate::scripts) fn edit_species(
    all: &mut [Species],
    i: usize,
    ns: &str,
    change: &SpeciesChange,
) {
    let indices = |ids: &Option<Vec<String>>| {
        ids.as_ref().map(|l| {
            l.iter()
                .filter_map(|id| all.iter().position(|s| species_id(ns, &s.info.name) == *id))
                .collect::<Vec<usize>>()
        })
    };
    let calls = match change {
        SpeciesChange::AnswersCalls(l) | SpeciesChange::FearsCalls(l) => indices(l),
        _ => None,
    };
    let Some(sp) = all.get_mut(i) else {
        return;
    };
    let d = &mut sp.info;
    let t = &mut sp.tuning;
    let speed = |v: &Option<f64>| v.map(|v| v as f32);
    match change {
        SpeciesChange::Health(v) => d.health0 = v.round() as i32,
        SpeciesChange::Mass(v) => d.mass = *v as f32,
        SpeciesChange::Size(v) => d.length = *v as f32,
        SpeciesChange::Radius(v) => d.radius = *v as f32,
        SpeciesChange::Score(v) => d.base_score = *v as f32,
        SpeciesChange::Smell(v) => d.smell_k = *v as f32,
        SpeciesChange::Sight(v) => d.look_k = *v as f32,
        SpeciesChange::Hearing(v) => d.hear_k = *v as f32,
        SpeciesChange::ScaleMin(v) => d.scale0 = (v * 1000.0).round() as i32,
        SpeciesChange::ScaleRange(v) => d.scale_a = (v * 1000.0).round() as i32,
        SpeciesChange::Dangerous(b) => d.danger_call = *b,
        SpeciesChange::Radar(r) => t.radar = *r,
        SpeciesChange::Scannable(b) => t.hide_binoc = !b,
        SpeciesChange::CarryHeight(v) => d.sh_delta = *v as f32,
        SpeciesChange::CallVariants(n) => t.call_variants = Some((*n).clamp(1, 3) as u8),
        SpeciesChange::RadarColor(c) => {
            t.radar_dot_rgb = c.map(|c| c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
        }
        SpeciesChange::RadarMark(m) => t.mystery = m.is_some(),
        SpeciesChange::WalkSpeed(v) => t.walk_speed = speed(v),
        SpeciesChange::RunSpeed(v) => t.run_speed = speed(v),
        SpeciesChange::JumpSpeed(v) => t.jump_speed = speed(v),
        SpeciesChange::SwimSpeed(v) => t.swim_speed = speed(v),
        SpeciesChange::FlySpeed(v) => t.fly_speed = speed(v),
        SpeciesChange::GlideSpeed(v) => t.glide_speed = speed(v),
        SpeciesChange::FleeTurnSpeed(v) => t.flee_turn = (*v != 1.0).then_some(*v as f32),
        SpeciesChange::KillRadius(v) => t.kill_radius = speed(v),
        SpeciesChange::AnswersCalls(_) => t.answers_calls = calls,
        SpeciesChange::FearsCalls(_) => t.fears_calls = calls,
        SpeciesChange::KillCamera(k) => {
            t.kill_camera = k.map(|k| c2_core::dino::KillCamera {
                distance: k.distance as f32,
                height: k.height as f32,
                water_distance: k.water_distance as f32,
                water_height: k.water_height as f32,
            });
        }
        SpeciesChange::AnimFps(n, fps) => {
            if let (Some(k), Some(&f)) = (sp.kps.get_mut(*n), sp.frames.get(*n)) {
                *k = (fps.round() as i32).clamp(1, 1000);
                if let Some(t) = sp.ani_time.get_mut(*n) {
                    *t = ((f as i64 * 1000 / i64::from(*k)) as i32).max(1);
                }
            }
        }
        SpeciesChange::AnimSound(n, fx) => {
            if let Some(a) = sp.anifx.get_mut(*n) {
                *a = (*fx).clamp(-1, i64::from(i32::MAX)) as i32;
            }
        }
        // A dialect species' AI keeps its speeds in its own table.
        _ => {}
    }
    if let Some(m) = sp.mee.as_mut() {
        let set = |slot: &mut f32, v: &Option<f64>| {
            if let Some(v) = v {
                *slot = *v as f32;
            }
        };
        match change {
            SpeciesChange::WalkSpeed(v) => set(&mut m.walk_speed, v),
            SpeciesChange::RunSpeed(v) => set(&mut m.run_speed, v),
            SpeciesChange::JumpSpeed(v) => set(&mut m.jump_speed, v),
            SpeciesChange::SwimSpeed(v) => set(&mut m.swim_speed, v),
            SpeciesChange::FlySpeed(v) => set(&mut m.fly_speed, v),
            SpeciesChange::GlideSpeed(v) => set(&mut m.glide_speed, v),
            _ => {}
        }
    }
}

/// The same change on what the scripts see of a species (the menus).
pub(in crate::scripts) fn edit_info(sp: &mut SpeciesInfo, change: &SpeciesChange) {
    sp.edit(change);
}

/// Creatures of species `i` playing an animation that got shorter stay
/// inside it.
pub(super) fn keep_in_anims(hunt: &mut Hunt, i: usize) {
    let Some(sp) = hunt.herd.species.get(i) else {
        return;
    };
    for c in hunt.herd.chars.iter_mut().filter(|c| c.ctype == i) {
        c.ftime %= sp.time(c.phase).max(1);
    }
}

/// The game's rules in the API's units. `extra`: what the game itself has
/// no rule for (no supply ship in this edition).
pub(in crate::scripts) fn api_rules(r: &HuntTuning, score_factor: f32, extra: &Extra) -> Rules {
    let pct = |k: f32| (f64::from(k) - 1.0) * 100.0;
    Rules {
        relocate_delay: f64::from(r.teleport_cooldown_ms) / 1000.0,
        evacuate_delay: f64::from(r.evacuate_ms) / 1000.0,
        resupply_threshold: extra.resupply_threshold,
        resupply_in_water: extra.resupply_in_water,
        score_multiplier: f64::from(score_factor),
        unlicensed_score: f64::from(r.off_target_k),
        combo_bonus: 1.0 / f64::from(r.combo_div),
        flyer_credits: i64::from(r.flyer_credits),
        bonus_camouflage: pct(r.camo_k),
        bonus_scent: pct(r.scent_k),
        bonus_tranquilizer: pct(r.tranq_k),
        // The game takes a share away with the radar: without it, a kill
        // is worth that much more.
        bonus_no_radar: pct(1.0 / r.radar_k),
    }
}

/// `new` over the game's rules `r`: only what changed from `old` is
/// converted, so the rest keeps the game's exact numbers.
pub(in crate::scripts) fn core_rules(r: &mut HuntTuning, old: &Rules, new: &Rules) {
    let ms = |s: f64| (s * 1000.0).round().clamp(0.0, f64::from(i32::MAX)) as i32;
    let k = |pct: f64| (1.0 + pct / 100.0).max(0.0) as f32;
    if new.relocate_delay != old.relocate_delay {
        r.teleport_cooldown_ms = ms(new.relocate_delay);
    }
    if new.evacuate_delay != old.evacuate_delay {
        r.evacuate_ms = ms(new.evacuate_delay).max(1);
    }
    if new.unlicensed_score != old.unlicensed_score {
        r.off_target_k = new.unlicensed_score as f32;
    }
    if new.combo_bonus != old.combo_bonus {
        r.combo_div = (1.0 / new.combo_bonus) as f32;
    }
    if new.flyer_credits != old.flyer_credits {
        r.flyer_credits = new.flyer_credits.clamp(0, i64::from(i32::MAX)) as i32;
    }
    if new.bonus_camouflage != old.bonus_camouflage {
        r.camo_k = k(new.bonus_camouflage);
    }
    if new.bonus_scent != old.bonus_scent {
        r.scent_k = k(new.bonus_scent);
    }
    if new.bonus_tranquilizer != old.bonus_tranquilizer {
        r.tranq_k = k(new.bonus_tranquilizer);
    }
    if new.bonus_no_radar != old.bonus_no_radar {
        // At -99 % at least: the radar's factor stays at 100 at most.
        r.radar_k = 1.0 / k(new.bonus_no_radar.max(-99.0));
    }
}

/// Rules the game has no place for, kept for the scripts.
#[derive(Debug, Clone, Copy)]
pub(in crate::scripts) struct Extra {
    pub(in crate::scripts) resupply_threshold: f64,
    pub(in crate::scripts) resupply_in_water: bool,
}

impl Default for Extra {
    fn default() -> Self {
        Self {
            resupply_threshold: 0.67,
            resupply_in_water: false,
        }
    }
}

/// What scripts changed that lasts the session (until they unload): later
/// hunts start with it.
#[derive(Default)]
pub(in crate::scripts) struct Session {
    /// `hunt.rules`, once a script changed them.
    pub(in crate::scripts) rules: Option<HuntTuning>,
    pub(in crate::scripts) score_factor: Option<f32>,
    pub(in crate::scripts) extra: Extra,
    /// Species edits by species id, in order (one of each kind).
    pub(in crate::scripts) species: HashMap<String, Vec<SpeciesChange>>,
    pub(in crate::scripts) fights: Option<bool>,
    pub(in crate::scripts) god: bool,
    /// `world.invisible`, `world.frozen`, `world.nextTime`.
    pub(in crate::scripts) invisible: bool,
    pub(in crate::scripts) frozen: bool,
    pub(in crate::scripts) next_time: Option<&'static str>,
}

impl Session {
    pub(in crate::scripts) fn edit(&mut self, id: &str, change: SpeciesChange) {
        let list = self.species.entry(id.to_string()).or_default();
        list.retain(|c| !same_part(c, &change));
        list.push(change);
    }

    /// A new hunt starts with the session's rules, score factor, species
    /// edits (its creatures made with them) and fights.
    pub(in crate::scripts) fn apply(&self, hunt: &mut Hunt, census: &mut Census, ns: &str) {
        if let Some(r) = self.rules {
            hunt.rules = r;
            hunt.health = r.max_health;
        }
        if let Some(k) = self.score_factor {
            hunt.opts.score_factor = k;
        }
        for i in 0..hunt.herd.species.len() {
            let id = species_id(ns, &hunt.herd.species[i].info.name);
            let Some(edits) = self.species.get(&id) else {
                continue;
            };
            for e in edits {
                edit_species(&mut hunt.herd.species, i, ns, e);
            }
            keep_in_anims(hunt, i);
            apply_to_living(hunt, &mut census.living, i);
        }
        if let Some(on) = self.fights {
            fights(hunt, &mut census.stash, on);
        }
        hunt.invisible |= self.invisible;
        hunt.frozen |= self.frozen;
    }
}

/// Whether two species changes change the same part (one animation's
/// speed or sound is a part of its own).
fn same_part(a: &SpeciesChange, b: &SpeciesChange) -> bool {
    match (a, b) {
        (SpeciesChange::AnimFps(x, _), SpeciesChange::AnimFps(y, _))
        | (SpeciesChange::AnimSound(x, _), SpeciesChange::AnimSound(y, _)) => x == y,
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

/// A creature's share in creature fights.
#[derive(Debug, Clone, Copy, Default)]
pub(in crate::scripts) struct Fights {
    pub(super) kills: i64,
    pub(super) dealt: f64,
    pub(super) taken: f64,
}

/// The living creatures of species `i` take its health and average size:
/// each keeps its share of full health and its size relative to the
/// average (`living`: what they were made with). How many.
pub(in crate::scripts) fn apply_to_living(
    hunt: &mut Hunt,
    living: &mut [(i32, f32)],
    i: usize,
) -> i64 {
    let (Some(sp), Some(was)) = (hunt.herd.species.get(i), living.get_mut(i)) else {
        return 0;
    };
    let now = (sp.info.health0, avg_scale(sp));
    let mut n = 0;
    for c in hunt.herd.chars.iter_mut() {
        if c.ctype != i || c.health <= 0 {
            continue;
        }
        if was.0 > 0 {
            let share = f64::from(c.health) / f64::from(was.0);
            c.health = ((share * f64::from(now.0)).round() as i32).max(1);
        }
        if was.1 > 0.0 {
            c.scale *= now.1 / was.1;
        }
        n += 1;
    }
    *was = now;
    n
}

/// Creature fights on or off: the game's own predation, kept aside while
/// off, else carnivores hunting prey and cheaper carnivores (and teams,
/// even where no species hunts another).
pub(in crate::scripts) fn fights(hunt: &mut Hunt, stash: &mut Option<Box<Predators>>, on: bool) {
    let herd = &mut hunt.herd;
    if !on {
        if let Some(p) = herd.predation.take() {
            *stash = Some(p);
        }
    } else if herd.predation.is_none() {
        let p = stash.take().unwrap_or_else(|| {
            let fights = Predation::parse(b"fights 1\n");
            Box::new(Predators::new(predation::Rules::new(
                &fights,
                &herd.species,
            )))
        });
        herd.predation = Some(p);
    }
}

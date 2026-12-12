//! A running hunt as the scripts' [`Host`], in the shared world frame
//! (`Herbivores/specs/ASSETS.md` section 5): the PC map transposed, shared
//! `x` = C2RS `z` and shared `z` = -C2RS `x`; the hunter's heading turned
//! by 90 degrees (his 0 looks along C2RS -z, a creature's along C2RS +x).

use std::collections::{HashMap, HashSet};

use c2_core::area::{Area, TimeOfDay};
use c2_core::dino::predation::{self, run::Predators, Goal};
use c2_core::dino::{ai, mee, Species};
use c2_core::game::{GameEvent, Harm, Hook, Hunt, HuntTuning, WeaponState, MAX_CALL};
use c2_formats::predation::Predation;
use c2_script::{
    CreatureChange, CreatureInfo, GameInfo, Host, HuntChange, HuntInfo, HuntStats, Kill,
    PlayerChange, PlayerInfo, Rules, Runtime, ShipInfo, SpeciesChange, SpeciesInfo, Stage,
    TickEvent, TrophyInfo,
};

/// C2RS world position to the shared frame.
pub(super) fn shared(p: [f32; 3]) -> [f64; 3] {
    [f64::from(p[2]), f64::from(p[1]), -f64::from(p[0])]
}

/// Shared `x`, `z` to C2RS `x`, `z`.
pub(super) fn local(x: f64, z: f64) -> (f32, f32) {
    (-z as f32, x as f32)
}

/// The hunter's heading (radians, C2RS) in shared degrees, and back.
fn hunter_yaw(alpha: f32) -> f64 {
    (f64::from(alpha).to_degrees() - 90.0).rem_euclid(360.0)
}

fn hunter_alpha(yaw: f64) -> f32 {
    (yaw + 90.0).to_radians() as f32
}

/// A species as the scripts see it; `ns` is the base game's namespace.
pub(super) fn species_info(ns: &str, index: usize, s: &Species) -> SpeciesInfo {
    let a = s.info.ai;
    let predator = match s.mee.as_ref() {
        Some(_) => mee::ai_info(a).carnivore,
        None => matches!(a, ai::ALLO | ai::VELO | ai::SPINO | ai::CERAT | ai::TREX),
    };
    let mut info = species_basics(ns, index, &s.info, predator);
    info.loaded = !s.ani_time.is_empty();
    info.anim_count = s.ani_time.len() as i64;
    info.radar = s.tuning.radar;
    info.scannable = !s.tuning.hide_binoc;
    info
}

/// What a species' definition alone says.
pub(super) fn species_basics(
    ns: &str,
    index: usize,
    d: &c2_core::dino::DinoInfo,
    predator: bool,
) -> SpeciesInfo {
    SpeciesInfo {
        id: species_id(ns, &d.name),
        kind: index as i64,
        name: d.name.clone(),
        predator,
        huntable: d.ai >= 10,
        dangerous: d.danger_call,
        flyer: mee::is_flyer(d.ai),
        loaded: false,
        health: f64::from(d.health0),
        anim_count: 0,
        sound_count: 0,
        mass: f64::from(d.mass),
        size: f64::from(d.length),
        radius: f64::from(d.radius),
        score: f64::from(d.base_score),
        smell: f64::from(d.smell_k),
        sight: f64::from(d.look_k),
        hearing: f64::from(d.hear_k),
        scale_min: f64::from(d.scale0) / 1000.0,
        scale_range: f64::from(d.scale_a.max(0)) / 1000.0,
        radar: None,
        scannable: true,
    }
}

/// `<ns>:<name>`, the name in lower case with spaces as `_`
/// (`Herbivores/data/README.md`: `c2:t-rex`).
pub(super) fn species_id(ns: &str, name: &str) -> String {
    format!("{ns}:{}", name.trim().to_lowercase().replace(' ', "_"))
}

/// A script's change to a species' definition.
pub(super) fn edit_species(sp: &mut Species, change: SpeciesChange) {
    let d = &mut sp.info;
    match change {
        SpeciesChange::Health(v) => d.health0 = v.round() as i32,
        SpeciesChange::Mass(v) => d.mass = v as f32,
        SpeciesChange::Size(v) => d.length = v as f32,
        SpeciesChange::Radius(v) => d.radius = v as f32,
        SpeciesChange::Score(v) => d.base_score = v as f32,
        SpeciesChange::Smell(v) => d.smell_k = v as f32,
        SpeciesChange::Sight(v) => d.look_k = v as f32,
        SpeciesChange::Hearing(v) => d.hear_k = v as f32,
        SpeciesChange::ScaleMin(v) => d.scale0 = (v * 1000.0).round() as i32,
        SpeciesChange::ScaleRange(v) => d.scale_a = (v * 1000.0).round() as i32,
        SpeciesChange::Dangerous(b) => d.danger_call = b,
        SpeciesChange::Radar(r) => sp.tuning.radar = r,
        SpeciesChange::Scannable(b) => sp.tuning.hide_binoc = !b,
    }
}

/// The same change on what the scripts see of a species (the menus).
pub(super) fn edit_info(sp: &mut SpeciesInfo, change: SpeciesChange) {
    match change {
        SpeciesChange::Health(v) => sp.health = v.round(),
        SpeciesChange::Mass(v) => sp.mass = v,
        SpeciesChange::Size(v) => sp.size = v,
        SpeciesChange::Radius(v) => sp.radius = v,
        SpeciesChange::Score(v) => sp.score = v,
        SpeciesChange::Smell(v) => sp.smell = v,
        SpeciesChange::Sight(v) => sp.sight = v,
        SpeciesChange::Hearing(v) => sp.hearing = v,
        SpeciesChange::ScaleMin(v) => sp.scale_min = v,
        SpeciesChange::ScaleRange(v) => sp.scale_range = v,
        SpeciesChange::Dangerous(b) => sp.dangerous = b,
        SpeciesChange::Radar(r) => sp.radar = r,
        SpeciesChange::Scannable(b) => sp.scannable = b,
    }
}

/// The game's rules in the API's units. `extra`: what the game itself has
/// no rule for (no supply ship in this edition).
pub(super) fn api_rules(r: &HuntTuning, score_factor: f32, extra: &Extra) -> Rules {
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
pub(super) fn core_rules(r: &mut HuntTuning, old: &Rules, new: &Rules) {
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
pub(super) struct Extra {
    pub(super) resupply_threshold: f64,
    pub(super) resupply_in_water: bool,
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
pub(super) struct Session {
    /// `hunt.rules`, once a script changed them.
    pub(super) rules: Option<HuntTuning>,
    pub(super) score_factor: Option<f32>,
    pub(super) extra: Extra,
    /// Species edits by species id, in order (one of each kind).
    pub(super) species: HashMap<String, Vec<SpeciesChange>>,
    pub(super) fights: Option<bool>,
    pub(super) god: bool,
}

impl Session {
    pub(super) fn edit(&mut self, id: &str, change: SpeciesChange) {
        let list = self.species.entry(id.to_string()).or_default();
        list.retain(|c| std::mem::discriminant(c) != std::mem::discriminant(&change));
        list.push(change);
    }

    /// A new hunt starts with the session's rules, score factor, species
    /// edits (its creatures made with them) and fights.
    pub(super) fn apply(&self, hunt: &mut Hunt, census: &mut Census, ns: &str) {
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
            for &e in edits {
                edit_species(&mut hunt.herd.species[i], e);
            }
            apply_to_living(hunt, &mut census.living, i);
        }
        if let Some(on) = self.fights {
            fights(hunt, &mut census.stash, on);
        }
    }
}

/// A creature's share in creature fights.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Fights {
    kills: i64,
    dealt: f64,
    taken: f64,
}

/// Per hunt: which creatures the scripts know and whether they lived at
/// the last look, and what scripts keep about the hunt.
#[derive(Default)]
pub(super) struct Census {
    alive: HashMap<u32, bool>,
    /// Credits the player had before this hunt's ones.
    credits_base: i32,
    resupplies: i64,
    /// The species the call imitates, as a script chose it.
    call: Option<usize>,
    /// `c.armor` other than 1, and creatures with `c.canKillHunter` false.
    armor: HashMap<u32, f64>,
    harmless: HashSet<u32>,
    fights: HashMap<u32, Fights>,
    /// Victims of this tick's creature fights, and their killers.
    killers: HashMap<u32, u32>,
    /// Creatures removed during the tick, gone after it.
    removals: Vec<u32>,
    /// The game's own predation while a script turned fights off.
    stash: Option<Box<Predators>>,
    /// Whether the hunt had predation of its own, and its score factor.
    own_fights: bool,
    score_factor: f32,
    /// The species as the game loaded them, and the health and average
    /// size the living ones were made with.
    original: Vec<(c2_core::dino::DinoInfo, Option<bool>, bool)>,
    living: Vec<(i32, f32)>,
}

impl Census {
    /// A new hunt's: the player's credits so far and its species as loaded.
    pub(super) fn new(hunt: &Hunt) -> Self {
        let sp = &hunt.herd.species;
        Self {
            credits_base: hunt.room.score,
            own_fights: hunt.herd.predation.is_some(),
            score_factor: hunt.opts.score_factor,
            original: sp
                .iter()
                .map(|s| (s.info.clone(), s.tuning.radar, s.tuning.hide_binoc))
                .collect(),
            living: sp.iter().map(|s| (s.info.health0, avg_scale(s))).collect(),
            ..Self::default()
        }
    }
}

impl Census {
    /// Creature `by` dealt `damage` to `id`; `kill`: `id` died of it.
    fn fought(&mut self, by: u32, id: u32, damage: f64, kill: bool) {
        let f = self.fights.entry(by).or_default();
        f.dealt += damage;
        if kill {
            f.kills += 1;
            self.killers.insert(id, by);
        }
        self.fights.entry(id).or_default().taken += damage;
    }
}

fn avg_scale(s: &Species) -> f32 {
    (s.info.scale0 as f32 + s.info.scale_a.max(0) as f32 / 2.0) / 1000.0
}

/// Creatures added and deaths since the last look, as the scripts number
/// them (characters without a number get the next ones).
pub(super) fn census(
    hunt: &mut Hunt,
    census: &mut Census,
    next_id: &mut u32,
    events: &[GameEvent],
) -> (Vec<u32>, Vec<Kill>) {
    let shot: Vec<usize> = events
        .iter()
        .filter_map(|e| match e {
            GameEvent::Killed { index, .. } => Some(*index),
            _ => None,
        })
        .collect();
    let mut seen = HashSet::new();
    let mut new = Vec::new();
    let mut died = Vec::new();
    for (i, c) in hunt.herd.chars.iter_mut().enumerate() {
        if c.uid == 0 || !seen.insert(c.uid) {
            *next_id += 1;
            c.uid = *next_id;
            seen.insert(c.uid);
        }
        let alive = c.health > 0;
        // One a hook numbered during the tick is new too.
        let was = census.alive.insert(c.uid, alive);
        if was.is_none() {
            new.push(c.uid);
        }
        if was == Some(true) && !alive {
            let by_hunter = shot.contains(&i);
            died.push(Kill {
                id: c.uid,
                killer: census.killers.get(&c.uid).copied(),
                by_hunter,
                tranquilized: by_hunter && c.darted,
            });
        }
    }
    census.alive.retain(|id, _| seen.contains(id));
    census.killers.clear();
    (new, died)
}

/// Removes the creatures scripts removed during the tick.
pub(super) fn removals(hunt: &mut Hunt, census: &mut Census) {
    for id in std::mem::take(&mut census.removals) {
        if let Some(i) = hunt.herd.chars.iter().position(|c| c.uid == id) {
            hunt.remove_character(i);
            census.alive.remove(&id);
        }
    }
}

pub(super) struct HuntHost<'a> {
    pub(super) hunt: &'a mut Hunt,
    pub(super) area: &'a Area,
    pub(super) game: &'a GameInfo,
    pub(super) ns: &'a str,
    pub(super) next_id: &'a mut u32,
    pub(super) census: &'a mut Census,
    pub(super) session: &'a mut Session,
    pub(super) message: &'a mut Option<(String, f32)>,
    pub(super) dt: f64,
    /// Inside the hunt's tick (a hook): removals wait for its end.
    pub(super) in_tick: bool,
}

impl HuntHost<'_> {
    fn index_of(&self, id: u32) -> Option<usize> {
        self.hunt.herd.chars.iter().position(|c| c.uid == id)
    }

    /// Character `index`'s number, given now if it has none.
    fn uid(&mut self, index: usize) -> u32 {
        let c = &mut self.hunt.herd.chars[index];
        if c.uid == 0 {
            *self.next_id += 1;
            c.uid = *self.next_id;
        }
        c.uid
    }

    fn creature_at(&self, index: usize) -> Option<CreatureInfo> {
        let chars = &self.hunt.herd.chars;
        let c = chars.get(index)?;
        let sp = self.hunt.herd.species.get(c.ctype);
        let [tx, _, tz] = shared([c.tgx, 0.0, c.tgz]);
        let goal = c.predation.goal;
        let deg = |r: f32| f64::from(r).to_degrees();
        let ms = |t: i32| f64::from(t) / 1000.0;
        let fights = self.census.fights.get(&c.uid).copied().unwrap_or_default();
        let predator = sp.is_some_and(|s| species_info(self.ns, c.ctype, s).predator);
        Some(CreatureInfo {
            id: c.uid,
            index,
            species: c.ctype,
            alive: c.health > 0,
            pos: shared(c.pos),
            yaw: deg(c.alpha).rem_euclid(360.0),
            health: f64::from(c.health),
            max_health: sp.map_or(0, |s| s.info.health0).max(c.health).into(),
            scale: f64::from(c.scale),
            state: i64::from(c.state),
            afraid: ms(c.afraid_time),
            target: (tx, tz),
            anim: c.phase as i64,
            anim_count: sp.map_or(0, |s| s.ani_time.len()) as i64,
            anim_time: ms(c.ftime),
            swimming: c.state & c2_core::dino::CS_ON_WATER != 0,
            bleeding: ms(c.blood_time),
            pitch: deg(c.beta),
            roll: deg(c.gamma),
            target_yaw: deg(c.tgalpha).rem_euclid(360.0),
            velocity: f64::from(c.vspeed) * 1000.0,
            turn_rate: deg(c.rspeed) * 1000.0,
            stuck: i64::from(c.no_way_cnt),
            target_time: ms(c.tgtime),
            anim_length: ms(sp.map_or(0, |s| s.time(c.phase))),
            blend: (c.prev_phase as i64, ms(c.prev_pf_time), ms(c.pp_morph_time)),
            skid: (ms(c.slide), f64::from(c.slidez), -f64::from(c.slidex)),
            alerted: c.aware_hunter || c.afraid_time > 0,
            hunting_player: predator && c.aware_hunter && c.state != 0,
            team: i64::from(c.team),
            chasing: match goal {
                Goal::Hunt(j) | Goal::Charge(j) => chars.get(j).map(|t| t.uid).filter(|&u| u != 0),
                _ => None,
            },
            attacking: matches!(goal, Goal::Hunt(_) | Goal::Charge(_)),
            fleeing: matches!(goal, Goal::Flee(_) | Goal::Run(_)),
            kills: fights.kills,
            damage_dealt: fights.dealt,
            damage_taken: fights.taken,
            armor: self.census.armor.get(&c.uid).copied().unwrap_or(1.0),
            can_kill_hunter: !self.census.harmless.contains(&c.uid),
        })
    }

    /// The species a hunting call for AI `call` imitates.
    fn call_species(&self, call: i32) -> Option<usize> {
        let sp = &self.hunt.herd.species;
        self.census
            .call
            .filter(|&i| sp.get(i).is_some_and(|s| s.info.ai == call))
            .or_else(|| sp.iter().position(|s| s.mee.is_none() && s.info.ai == call))
            .or_else(|| sp.iter().position(|s| s.info.ai == call))
    }
}

/// Whether the scripts handle tick hook `name`. Creature fights' kills are
/// always heard (their kills, damage and killers are kept); their bites
/// and the hunter's hits wait for the scripts only while one listens or a
/// creature has armor, harm and deaths while god mode or a harmless
/// creature spares the hunter.
pub(super) fn wants(rt: &Runtime, census: &Census, session: &Session, name: &str) -> bool {
    match name {
        "creature_kill" => true,
        "creature_damage" | "hit" => rt.listens(name) || !census.armor.is_empty(),
        "player_damage" => rt.listens(name) || session.god,
        "player_death" => rt.listens(name) || session.god || !census.harmless.is_empty(),
        _ => rt.listens(name),
    }
}

/// Runs a [`Hook`] of the hunt's tick through the scripts; whether they
/// cancelled it.
pub(super) fn run_hook(rt: &mut Runtime, host: &mut HuntHost<'_>, hook: &mut Hook) -> bool {
    match *hook {
        Hook::Shot { weapon } => {
            let weapon = weapon as i64;
            rt.hook(host, &mut TickEvent::Shot { weapon });
            false
        }
        Hook::Hit {
            index,
            weapon,
            damage,
            mortal,
        } => {
            let id = host.uid(index);
            let armor = host.census.armor.get(&id).copied().unwrap_or(1.0);
            let mut ev = TickEvent::Hit {
                creature: id,
                weapon: weapon as i64,
                damage: f64::from(damage) * armor,
                mortal,
            };
            let cancelled = rt.hook(host, &mut ev);
            if let (Hook::Hit { damage, .. }, TickEvent::Hit { damage: d, .. }) = (hook, ev) {
                *damage = d as f32;
            }
            cancelled
        }
        Hook::CreatureDamage {
            index,
            attacker,
            damage,
        } => {
            let (id, by) = (host.uid(index), host.uid(attacker));
            let health = host.hunt.herd.chars[index].health;
            let armor = host.census.armor.get(&id).copied().unwrap_or(1.0);
            let mut ev = TickEvent::CreatureDamage {
                creature: id,
                attacker: by,
                damage: f64::from(damage) * armor,
            };
            let cancelled = rt.hook(host, &mut ev);
            let TickEvent::CreatureDamage { damage: d, .. } = ev else {
                return cancelled;
            };
            if let Hook::CreatureDamage { damage, .. } = hook {
                *damage = d as f32;
            }
            if !cancelled {
                host.census
                    .fought(by, id, d, health > 0 && d >= f64::from(health));
            }
            cancelled
        }
        Hook::CreatureKill {
            index,
            attacker,
            health,
        } => {
            let (id, by) = (host.uid(index), host.uid(attacker));
            host.census.fought(by, id, f64::from(health), true);
            false
        }
        Hook::PlayerDamage { amount, cause } => {
            if host.session.god {
                return true;
            }
            let mut ev = TickEvent::PlayerDamage {
                amount: f64::from(amount) / 1000.0,
                cause: match cause {
                    Harm::Drowning => "drowning",
                    Harm::Fog => "fog",
                },
            };
            let cancelled = rt.hook(host, &mut ev);
            if let (Hook::PlayerDamage { amount, .. }, TickEvent::PlayerDamage { amount: a, .. }) =
                (hook, ev)
            {
                *amount = (a * 1000.0).round() as i32;
            }
            cancelled
        }
        Hook::PlayerDeath { killer } => {
            let killer = killer.map(|i| host.uid(i));
            if host.session.god || killer.is_some_and(|k| host.census.harmless.contains(&k)) {
                return true;
            }
            rt.hook(host, &mut TickEvent::PlayerDeath { killer })
        }
        Hook::WeaponChange { from, to } => rt.hook(
            host,
            &mut TickEvent::WeaponChange {
                from: from.map_or(-1, |w| w as i64),
                to: to as i64,
            },
        ),
        Hook::Trophy { index, points } => {
            let mut ev = TickEvent::Trophy {
                creature: host.uid(index),
                points: i64::from(points),
            };
            rt.hook(host, &mut ev);
            if let (Hook::Trophy { points, .. }, TickEvent::Trophy { points: p, .. }) = (hook, ev) {
                *points = p.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            }
            false
        }
        Hook::Call { call } => {
            let Some(i) = host.call_species(call) else {
                return false;
            };
            let species = species_id(host.ns, &host.hunt.herd.species[i].info.name);
            rt.hook(host, &mut TickEvent::Call { species })
        }
        Hook::Noise { pos, radius } => {
            let mut ev = TickEvent::Noise {
                pos: shared(pos),
                radius: f64::from(radius),
            };
            let cancelled = rt.hook(host, &mut ev);
            if let (Hook::Noise { radius, .. }, TickEvent::Noise { radius: r, .. }) = (hook, ev) {
                *radius = r as f32;
            }
            cancelled
        }
    }
}

impl Host for HuntHost<'_> {
    fn game(&self) -> GameInfo {
        self.game.clone()
    }

    fn stage(&self) -> Stage {
        Stage::Hunt
    }

    fn paused(&self) -> bool {
        self.hunt.paused
    }

    fn area(&self) -> Option<i64> {
        (self.hunt.area_no >= 1).then(|| i64::from(self.hunt.area_no) - 1)
    }

    fn dt(&self) -> f64 {
        if self.hunt.paused {
            0.0
        } else {
            self.dt
        }
    }

    fn message(&mut self, text: &str, seconds: f64) {
        *self.message = Some((text.to_string(), seconds as f32));
    }

    fn species(&self) -> Vec<SpeciesInfo> {
        let ns = self.ns;
        self.hunt
            .herd
            .species
            .iter()
            .enumerate()
            .map(|(i, s)| species_info(ns, i, s))
            .collect()
    }

    fn species_at(&self, i: usize) -> Option<SpeciesInfo> {
        self.hunt
            .herd
            .species
            .get(i)
            .map(|s| species_info(self.ns, i, s))
    }

    fn credits(&self) -> i64 {
        i64::from(self.hunt.room.score)
    }

    fn shots(&self) -> (i64, i64) {
        let hits: u32 = self.hunt.tally.shots().map(|(_, _, hits)| hits).sum();
        (i64::from(self.hunt.shots_made), i64::from(hits))
    }

    fn player(&self) -> Option<PlayerInfo> {
        let h = &*self.hunt;
        let p = &h.player;
        let w = &h.weapons;
        let ammo = (0..w.info.len())
            .map(|i| {
                w.carried(i).then(|| {
                    (
                        i64::from(w.rounds(i)),
                        i64::from(w.shots_left.get(i).copied().unwrap_or(0)),
                    )
                })
            })
            .collect();
        Some(PlayerInfo {
            pos: shared([p.x, p.y, p.z]),
            eye: shared(p.eye()),
            yaw: hunter_yaw(p.alpha),
            pitch: -f64::from(p.beta).to_degrees(),
            health: f64::from(h.health) / 1000.0,
            max_health: f64::from(h.rules.max_health) / 1000.0,
            alive: h.health > 0 && h.death.is_none(),
            weapon: if w.state == WeaponState::Hidden {
                -1
            } else {
                w.current as i64
            },
            ammo,
            swimming: p.swim,
            underwater: p.underwater,
            in_water: p.on_water || p.swim || p.underwater,
        })
    }

    fn set_player(&mut self, change: PlayerChange) -> bool {
        let p = &mut self.hunt.player;
        match change {
            PlayerChange::Pos { x, y, z } => {
                let (px, pz) = local(x, z);
                p.x = px;
                p.z = pz;
                p.y = y.map_or_else(|| self.area.land_height(px, pz), |y| y as f32);
            }
            PlayerChange::Yaw(yaw) => p.alpha = hunter_alpha(yaw),
            PlayerChange::Pitch(pitch) => p.beta = -(pitch.to_radians() as f32),
            PlayerChange::Health(health) => {
                let full = self.hunt.rules.max_health.max(1);
                self.hunt.health = ((health * 1000.0) as i32).clamp(1, full);
            }
        }
        true
    }

    fn ground(&self, x: f64, z: f64) -> Option<f64> {
        let (px, pz) = local(x, z);
        Some(f64::from(self.area.land_height(px, pz)))
    }

    fn water(&self, x: f64, z: f64) -> Option<f64> {
        let (px, pz) = local(x, z);
        if px < 0.0 || pz < 0.0 {
            return None;
        }
        let (cx, cz) = ((px / 256.0) as usize, (pz / 256.0) as usize);
        self.area.water_level(cx, cz).map(f64::from)
    }

    fn time_of_day(&self) -> Option<&'static str> {
        Some(match self.area.time {
            TimeOfDay::Dusk => "dawn",
            TimeOfDay::Day => "day",
            TimeOfDay::Night => "night",
        })
    }

    fn creatures(&self) -> Vec<CreatureInfo> {
        (0..self.hunt.herd.chars.len())
            .filter_map(|i| self.creature_at(i))
            .filter(|c| c.id != 0 && !self.census.removals.contains(&c.id))
            .collect()
    }

    fn creature(&self, id: u32) -> Option<CreatureInfo> {
        if self.census.removals.contains(&id) {
            return None;
        }
        self.index_of(id).and_then(|i| self.creature_at(i))
    }

    fn spawn(&mut self, species: usize, x: f64, z: f64, yaw: f64) -> Option<u32> {
        let (px, pz) = local(x, z);
        let index = self
            .hunt
            .add_character(self.area, species, px, pz, yaw.to_radians() as f32)?;
        *self.next_id += 1;
        let id = *self.next_id;
        self.hunt.herd.chars[index].uid = id;
        self.census.alive.insert(id, true);
        Some(id)
    }

    fn change_creature(&mut self, id: u32, change: CreatureChange) -> bool {
        let Some(index) = self.index_of(id) else {
            return false;
        };
        if self.census.removals.contains(&id) {
            return false;
        }
        match change {
            CreatureChange::Kill => {
                let done = self.hunt.kill_character(index);
                if done {
                    self.census.alive.insert(id, false);
                }
                return done;
            }
            CreatureChange::Remove if self.in_tick => {
                // The tick goes on with its indices: gone after it.
                self.census.removals.push(id);
                return true;
            }
            CreatureChange::Remove => {
                self.hunt.remove_character(index);
                self.census.alive.remove(&id);
                return true;
            }
            CreatureChange::Hurt {
                damage,
                calm,
                bleed,
                by_hunter,
            } => {
                let damage = damage.round().min(f64::from(i32::MAX)) as i32;
                self.hurt(index, id, damage, calm, bleed, by_hunter);
                return true;
            }
            CreatureChange::DieByHunter => {
                return self.hurt(index, id, i32::MAX, true, false, true);
            }
            CreatureChange::Alert(s) => {
                self.hunt.alarm_character(index, (s * 1000.0) as i32);
                return true;
            }
            CreatureChange::Armor(a) => {
                if a == 1.0 {
                    self.census.armor.remove(&id);
                } else {
                    self.census.armor.insert(id, a);
                }
                return true;
            }
            CreatureChange::CanKillHunter(b) => {
                if b {
                    self.census.harmless.remove(&id);
                } else {
                    self.census.harmless.insert(id);
                }
                return true;
            }
            CreatureChange::Chase(target) => {
                let j = target.and_then(|t| self.index_of(t));
                let unfit = j.is_none() || j == Some(index) || self.hunt.herd.predation.is_none();
                if target.is_some() && unfit {
                    return false;
                }
                self.hunt.herd.chars[index].predation.goal = j.map_or(Goal::None, Goal::Hunt);
                return true;
            }
            _ => {}
        }
        let area = self.area;
        let ctype = self.hunt.herd.chars[index].ctype;
        let anims = self
            .hunt
            .herd
            .species
            .get(ctype)
            .map(|s| s.ani_time.clone())
            .unwrap_or_default();
        let c = &mut self.hunt.herd.chars[index];
        match change {
            CreatureChange::Pos { x, y, z } => {
                let (px, pz) = local(x, z);
                c.tgx += px - c.pos[0];
                c.tgz += pz - c.pos[2];
                c.pos = [
                    px,
                    y.map_or_else(|| area.land_height(px, pz), |y| y as f32),
                    pz,
                ];
            }
            CreatureChange::Yaw(yaw) => {
                c.alpha = yaw.to_radians() as f32;
                c.tgalpha = c.alpha;
                c.lookx = c.alpha.cos();
                c.lookz = c.alpha.sin();
            }
            CreatureChange::Health(h) => c.health = (h as i32).max(1),
            CreatureChange::Scale(s) => c.scale = s as f32,
            CreatureChange::Target { x, z } => (c.tgx, c.tgz) = local(x, z),
            CreatureChange::Afraid(s) => c.afraid_time = (s * 1000.0) as i32,
            CreatureChange::State(n) => c.state = n as i32,
            CreatureChange::Anim(n) => {
                let Some(n) = usize::try_from(n).ok().filter(|&n| n < anims.len()) else {
                    return false;
                };
                // Blends from the one playing, as the AIs switch.
                c.prev_phase = c.phase;
                c.prev_pf_time = c.ftime;
                c.pp_morph_time = 0;
                c.phase = n;
                c.ftime = 0;
            }
            CreatureChange::AnimTime(s) => {
                let len = anims.get(c.phase).copied().unwrap_or(0).max(1);
                c.ftime = ((s * 1000.0) as i32).rem_euclid(len);
            }
            CreatureChange::TargetTime(s) => c.tgtime = (s * 1000.0) as i32,
            CreatureChange::Team(n) => c.team = n.clamp(0, 255) as u8,
            CreatureChange::Calm => {
                c.afraid_time = 0;
                c.aware_hunter = false;
                c.state = 0;
            }
            _ => {}
        }
        true
    }

    fn hunt(&self) -> Option<HuntInfo> {
        let h = &*self.hunt;
        let survival = h.survival.is_some();
        let trophies = h
            .kills
            .iter()
            .filter(|_| !survival)
            .map(|k| TrophyInfo {
                species: k.ctype,
                weapon: k.weapon as i64,
                pose: k
                    .trophy
                    .stand()
                    .and_then(|t| h.room.bodies.get(usize::from(t)))
                    .map_or(0, |b| i64::from(b.phase)),
                points: i64::from(k.score),
                scale: f64::from(k.scale),
                // The record's range is the original's: units / 64.
                distance: f64::from(k.range) * 64.0,
            })
            .collect();
        let mut by_species: Vec<(usize, i64)> = Vec::new();
        for k in &h.kills {
            match by_species.iter_mut().find(|(s, _)| *s == k.ctype) {
                Some((_, n)) => *n += 1,
                None => by_species.push((k.ctype, 1)),
            }
        }
        let mut weapons = vec![(0, 0); h.weapons.info.len()];
        for (w, shots, hits) in h.tally.shots() {
            if let Some(slot) = weapons.get_mut(w) {
                *slot = (i64::from(shots), i64::from(hits));
            }
        }
        let (shots, hits) = self.shots();
        let ship = &h.ship;
        Some(HuntInfo {
            credits: i64::from(h.room.score) - i64::from(self.census.credits_base),
            relocate_cooldown: f64::from(h.teleport.cooldown) / 1000.0,
            resupplies: self.census.resupplies,
            relocations: None,
            call: (h.target_call >= 10)
                .then(|| self.call_species(h.target_call))
                .flatten(),
            call_cooldown: f64::from(h.call_cooldown()) / 1000.0,
            trophies,
            stats: HuntStats {
                shots,
                hits,
                hunted: i64::from(h.successes),
                time_alive: f64::from(h.time_s),
                distance_walked: f64::from(h.path) * 128.0,
                weapons,
                by_species,
                ..HuntStats::default()
            },
            licensed: h
                .herd
                .species
                .iter()
                .enumerate()
                .filter(|(_, s)| (10..MAX_CALL).contains(&s.info.ai))
                .filter(|(_, s)| h.opts.targets.has(s.info.ai as usize))
                .map(|(i, _)| i)
                .collect(),
            ship: ShipInfo {
                state: match ship.state {
                    0 => "approaching",
                    3 => "lowering",
                    2 => "lifting",
                    1 => "leaving",
                    _ => "idle",
                },
                carrying: ship
                    .cindex
                    .and_then(|i| h.herd.chars.get(i))
                    .map(|c| c.uid)
                    .filter(|&u| u != 0),
                queue: ship.tasks.len() as i64,
                pos: shared(ship.pos),
            },
            survive: None,
        })
    }

    fn set_hunt(&mut self, change: HuntChange) -> bool {
        let h = &mut *self.hunt;
        let clamp = |n: i64| n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
        let ms = |s: f64| (s * 1000.0).round().min(f64::from(i32::MAX)) as i32;
        match change {
            HuntChange::Credits(n) => {
                h.room.score = clamp(i64::from(self.census.credits_base).saturating_add(n));
            }
            HuntChange::RelocateCooldown(s) => h.teleport.cooldown = ms(s),
            HuntChange::Resupplies(n) => self.census.resupplies = n,
            // Teleports are not counted in this edition.
            HuntChange::Relocations(_) => return false,
            HuntChange::Call(i) => {
                let Some(ai) = h.herd.species.get(i).map(|s| s.info.ai) else {
                    return false;
                };
                if !(10..MAX_CALL).contains(&ai) {
                    return false;
                }
                h.target_call = ai;
                self.census.call = Some(i);
            }
            HuntChange::CallCooldown(s) => h.set_call_cooldown(ms(s)),
        }
        true
    }

    fn rules(&self) -> Rules {
        api_rules(
            &self.hunt.rules,
            self.hunt.opts.score_factor,
            &self.session.extra,
        )
    }

    fn game_rules(&self) -> Rules {
        api_rules(&HuntTuning::default(), 1.0, &Extra::default())
    }

    fn set_rules(&mut self, rules: Rules) {
        let old = self.rules();
        core_rules(&mut self.hunt.rules, &old, &rules);
        if rules.score_multiplier != old.score_multiplier {
            self.hunt.opts.score_factor = rules.score_multiplier as f32;
            self.session.score_factor = Some(self.hunt.opts.score_factor);
        }
        self.session.extra = Extra {
            resupply_threshold: rules.resupply_threshold,
            resupply_in_water: rules.resupply_in_water,
        };
        self.session.rules = Some(self.hunt.rules);
    }

    fn add_credits(&mut self, n: i64) -> Option<i64> {
        let room = &mut self.hunt.room;
        let score = i64::from(room.score)
            .saturating_add(n)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        // Not this hunt's credits: the base moves along.
        let moved = (score as i32).saturating_sub(room.score);
        self.census.credits_base = self.census.credits_base.saturating_add(moved);
        room.score = score as i32;
        Some(score)
    }

    fn set_max_health(&mut self, health: f64) -> bool {
        let full = (health * 1000.0).round().clamp(1.0, f64::from(i32::MAX)) as i32;
        self.hunt.rules.max_health = full;
        self.hunt.health = self.hunt.health.min(full);
        let mut r = self.session.rules.unwrap_or(self.hunt.rules);
        r.max_health = full;
        self.session.rules = Some(r);
        true
    }

    fn set_species(&mut self, i: usize, change: SpeciesChange) -> bool {
        let Some(sp) = self.hunt.herd.species.get_mut(i) else {
            return false;
        };
        edit_species(sp, change);
        let id = species_id(self.ns, &sp.info.name);
        self.session.edit(&id, change);
        true
    }

    fn reset_species(&mut self, i: usize) {
        let (Some(sp), Some((info, radar, hide))) = (
            self.hunt.herd.species.get_mut(i),
            self.census.original.get(i),
        ) else {
            return;
        };
        sp.info = info.clone();
        sp.tuning.radar = *radar;
        sp.tuning.hide_binoc = *hide;
        let id = species_id(self.ns, &sp.info.name);
        self.session.species.remove(&id);
    }

    fn apply_species(&mut self, i: usize) -> i64 {
        apply_to_living(self.hunt, &mut self.census.living, i)
    }

    fn fights(&mut self, on: Option<bool>) -> bool {
        if let Some(on) = on {
            fights(self.hunt, &mut self.census.stash, on);
            self.session.fights = Some(on);
        }
        self.hunt.herd.predation.is_some()
    }

    fn god(&mut self, on: Option<bool>) -> bool {
        if let Some(on) = on {
            self.session.god = on;
        }
        self.session.god
    }
}

impl HuntHost<'_> {
    /// Creature `id` (at `index`) takes `damage`; whether it died.
    fn hurt(
        &mut self,
        index: usize,
        id: u32,
        damage: i32,
        calm: bool,
        bleed: bool,
        by_hunter: bool,
    ) -> bool {
        // Scoring a kill must not reach back into the scripts.
        let hooks = self.hunt.hooks.take();
        let died = self
            .hunt
            .hurt_character(self.area, index, damage, calm, bleed, by_hunter);
        self.hunt.hooks = hooks;
        if died {
            self.census.alive.insert(id, false);
        }
        died
    }
}

/// The living creatures of species `i` take its health and average size:
/// each keeps its share of full health and its size relative to the
/// average (`living`: what they were made with). How many.
pub(super) fn apply_to_living(hunt: &mut Hunt, living: &mut [(i32, f32)], i: usize) -> i64 {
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

/// Unloading the scripts undoes what they changed of the running hunt: its
/// rules and score factor are the game's again, its species as loaded (the
/// living ones made over to them), its fights its own; armor, harmless
/// creatures, teams and the species the call imitates are dropped.
pub(super) fn undo(hunt: &mut Hunt, census: &mut Census) {
    hunt.rules = HuntTuning::default();
    hunt.health = hunt.health.min(hunt.rules.max_health);
    hunt.opts.score_factor = census.score_factor;
    for i in 0..hunt.herd.species.len() {
        let Some((info, radar, hide)) = census.original.get(i).cloned() else {
            continue;
        };
        let sp = &mut hunt.herd.species[i];
        sp.info = info;
        sp.tuning.radar = radar;
        sp.tuning.hide_binoc = hide;
        apply_to_living(hunt, &mut census.living, i);
    }
    fights(hunt, &mut census.stash, census.own_fights);
    census.stash = None;
    census.armor.clear();
    census.harmless.clear();
    census.call = None;
    for c in &mut hunt.herd.chars {
        c.team = 0;
    }
}

/// Creature fights on or off: the game's own predation, kept aside while
/// off, else carnivores hunting prey and cheaper carnivores (and teams,
/// even where no species hunts another).
pub(super) fn fights(hunt: &mut Hunt, stash: &mut Option<Box<Predators>>, on: bool) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_frame_is_the_pc_map_transposed() {
        // A point near the PC map's x edge is near the shared frame's -z edge.
        assert_eq!(
            shared([262_000.0, 5.0, 1_000.0]),
            [1_000.0, 5.0, -262_000.0]
        );
        assert_eq!(local(1_000.0, -262_000.0), (262_000.0, 1_000.0));
        // The hunter looking along C2RS -z (alpha 0) looks along shared -x.
        assert!((hunter_yaw(0.0) - 270.0).abs() < 1e-6);
        assert!((f64::from(hunter_alpha(270.0)) - std::f64::consts::TAU).abs() < 1e-5);
        assert_eq!(species_id("c2", "T-Rex"), "c2:t-rex");
        assert_eq!(species_id("c2", "DB Shotgun"), "c2:db_shotgun");
    }

    #[test]
    fn the_rules_keep_the_games_numbers_until_a_script_changes_one() {
        let game = HuntTuning::default();
        let extra = Extra::default();
        let api = api_rules(&game, 1.0, &extra);
        assert!((api.bonus_camouflage + 15.0).abs() < 1e-4);
        assert!((api.combo_bonus - 0.1).abs() < 1e-6);
        assert!((api.relocate_delay - 60.0).abs() < 1e-9);
        // One rule changed: the others stay the game's exact numbers.
        let mut r = game;
        let mut new = api;
        new.relocate_delay = 30.0;
        core_rules(&mut r, &api, &new);
        assert_eq!(r.teleport_cooldown_ms, 30_000);
        let back = HuntTuning {
            teleport_cooldown_ms: game.teleport_cooldown_ms,
            ..r
        };
        assert_eq!(back, game);
        // A bonus round trip.
        let before = api_rules(&r, 1.0, &extra);
        let mut more = before;
        more.bonus_no_radar += 5.0;
        core_rules(&mut r, &before, &more);
        let after = api_rules(&r, 1.0, &extra);
        assert!((after.bonus_no_radar - more.bonus_no_radar).abs() < 1e-3);
        // A kill without the radar worth nothing: held at -99 %.
        let mut none = after;
        none.bonus_no_radar = -100.0;
        core_rules(&mut r, &after, &none);
        assert!((r.radar_k - 100.0).abs() < 1e-3, "{}", r.radar_k);
    }
}

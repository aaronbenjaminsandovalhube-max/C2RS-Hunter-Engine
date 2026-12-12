//! A running hunt as the scripts' [`Host`], in the shared world frame
//! (`Herbivores/specs/ASSETS.md` section 5): the PC map transposed, shared
//! `x` = C2RS `z` and shared `z` = -C2RS `x`; the hunter's heading turned
//! by 90 degrees (his 0 looks along C2RS -z, a creature's along C2RS +x).

use std::collections::{HashMap, HashSet};

use c2_core::area::{Area, TimeOfDay};
use c2_core::dino::predation::{self, run::Predators, Goal};
use c2_core::dino::{ai, anim, mee, Species};
use c2_core::game::{GameEvent, Harm, Hunt, HuntTuning, WeaponState, MAX_CALL};
use c2_formats::car::Car;
use c2_script::host::{AnimInfo, KillCamera, PointQuery, TraceHit};
use c2_script::{
    CreatureChange, CreatureInfo, GameInfo, Host, HudLook, HudPart, HuntChange, HuntInfo,
    HuntStats, Kill, MapWeather, PlayerChange, PlayerInfo, Rules, ShipInfo, SoundPlay,
    SpeciesChange, SpeciesInfo, Stage, Strike, TrophyInfo, WeatherDraw, WindChange, WindInfo,
};

use super::look_host;

mod hooks;
mod session;

pub(super) use hooks::{run_hook, wants};
pub(super) use session::{
    api_rules, apply_to_living, core_rules, edit_info, edit_species, fights, Extra, Fights, Session,
};
use session::{gaits, keep_in_anims, stored_only};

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
    info.sound_count = s.sounds as i64;
    let t = &s.tuning;
    info.call_variants = i64::from(t.call_variants.unwrap_or(3));
    info.radar_color = t
        .radar_dot_rgb
        .or(t.radar_rgb)
        .map(|c| c.map(|v| f64::from(v) / 255.0));
    info.radar_mark = t.mystery.then(|| "?".to_string());
    let [walk, run, jump, swim, fly, glide] = gaits(s).map(|g| g.map(f64::from));
    (info.walk_speed, info.run_speed, info.jump_speed) = (walk, run, jump);
    (info.swim_speed, info.fly_speed, info.glide_speed) = (swim, fly, glide);
    info.flee_turn_speed = f64::from(t.flee_turn.unwrap_or(1.0));
    info.kill_radius = t.kill_radius.map(f64::from);
    info.kill_camera = t.kill_camera.map(|k| KillCamera {
        height: f64::from(k.height),
        distance: f64::from(k.distance),
        water_height: f64::from(k.water_height),
        water_distance: f64::from(k.water_distance),
        water_depth: 0.0,
    });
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
        carry_height: f64::from(d.sh_delta),
        call_variants: 3,
        flee_turn_speed: 1.0,
        charge_when: "always".into(),
        ..Default::default()
    }
}

/// `<ns>:<name>`, the name in lower case with spaces as `_`
/// (`Herbivores/data/README.md`: `c2:t-rex`).
pub(super) fn species_id(ns: &str, name: &str) -> String {
    format!("{ns}:{}", name.trim().to_lowercase().replace(' ', "_"))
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
    original: Vec<Species>,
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
            original: sp.clone(),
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
    /// The species' models, for the shot tracer (`world.trace`); empty
    /// inside the tick's hooks, where it sees no creatures.
    pub(super) cars: &'a [Option<&'a Car>],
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
        let k = c.control.as_deref().cloned().unwrap_or_default();
        let (tint, seen) = crate::look::with(|l| {
            (
                l.tints.get(&c.uid).map(|t| t.map(f64::from)),
                l.seen.get(&c.uid).copied().unwrap_or((false, 0.0)),
            )
        });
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
            bleeding: ms(c.blood_ttime),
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
            height: sp.map_or(0.0, |s| f64::from(s.height * c.scale)),
            anim_name: sp
                .and_then(|s| s.names.get(anim(s.anims(), c.phase)))
                .cloned()
                .unwrap_or_default(),
            tint,
            ai: k.ai,
            speed: f64::from(k.speed),
            sight: f64::from(k.sight),
            smell: f64::from(k.smell),
            hearing: f64::from(k.hearing),
            tame: k.tame,
            move_speed: f64::from(k.moving),
            turn_speed: f64::from(k.turning),
            anim_speed: f64::from(k.anim),
            visible: seen.0,
            camera_distance: f64::from(seen.1),
            locked: false,
            fight_mode: match goal {
                Goal::Hunt(_) => Some("attack"),
                Goal::Charge(_) => Some("charge"),
                Goal::Flee(_) | Goal::Run(_) => Some("flee"),
                _ => None,
            },
            jumping: k.leap.is_some()
                || sp.is_some_and(|s| {
                    c2_core::dino::control::clip(c, s, c2_core::dino::control::Clip::Jump)
                        == Some(c.phase)
                }),
            aware: c.told.map(|t| t.name()),
        })
    }

    /// Species `i` as the scripts see it: the game's, its call rules by
    /// species id, and what scripts keep of it alone.
    fn species_full(&self, i: usize) -> Option<SpeciesInfo> {
        let all = &self.hunt.herd.species;
        let s = all.get(i)?;
        let mut info = species_info(self.ns, i, s);
        let ids = |l: &Option<Vec<usize>>| {
            l.as_ref().map(|l| {
                l.iter()
                    .filter_map(|&k| all.get(k))
                    .map(|s| species_id(self.ns, &s.info.name))
                    .collect()
            })
        };
        info.answers_calls = ids(&s.tuning.answers_calls);
        info.fears_calls = ids(&s.tuning.fears_calls);
        for e in self.session.species.get(&info.id).into_iter().flatten() {
            if stored_only(e) {
                info.edit(e);
            }
        }
        Some(info)
    }

    /// Water over the ground at shared (`x`, `z`).
    fn wet(&self, x: f64, z: f64) -> bool {
        let (px, pz) = local(x, z);
        self.water(x, z)
            .is_some_and(|w| w > f64::from(self.area.land_height(px, pz)))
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
        (0..self.hunt.herd.species.len())
            .filter_map(|i| self.species_full(i))
            .collect()
    }

    fn species_at(&self, i: usize) -> Option<SpeciesInfo> {
        self.species_full(i)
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
            CreatureChange::Bleeding(s) => c.blood_ttime = (s * 1000.0) as i32,
            CreatureChange::Skid { time, x, z } => {
                c.slide = (time * 1000.0) as i32;
                (c.slidex, c.slidez) = (-z as f32, x as f32);
            }
            CreatureChange::Tint(t) => crate::look::with(|l| match t {
                Some(t) => {
                    l.tints.insert(id, t.map(|v| v as f32));
                }
                None => {
                    l.tints.remove(&id);
                }
            }),
            CreatureChange::Tame(true) if c.aware_hunter => {
                // It forgets the hunter at once.
                c.afraid_time = 0;
                c.aware_hunter = false;
                c.state = 0;
                c.control_mut().tame = true;
            }
            CreatureChange::Ai(on) => {
                let k = c.control_mut();
                k.ai = on;
                k.leap = None;
            }
            change => {
                let k = c.control_mut();
                let f = |v: f64| v as f32;
                match change {
                    CreatureChange::Speed(v) => k.speed = f(v),
                    CreatureChange::Sight(v) => k.sight = f(v),
                    CreatureChange::Smell(v) => k.smell = f(v),
                    CreatureChange::Hearing(v) => k.hearing = f(v),
                    CreatureChange::Tame(b) => k.tame = b,
                    CreatureChange::MoveSpeed(v) => k.moving = f(v),
                    CreatureChange::TurnSpeed(v) => k.turning = f(v),
                    CreatureChange::AnimSpeed(v) => k.anim = f(v),
                    _ => {}
                }
            }
        }
        c.tidy_control();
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
        let Some(id) = self
            .hunt
            .herd
            .species
            .get(i)
            .map(|s| species_id(self.ns, &s.info.name))
        else {
            return false;
        };
        edit_species(&mut self.hunt.herd.species, i, self.ns, &change);
        // A dialect AI's speed set back to nil: its definition's again.
        if let (Some(m), Some(o)) = (
            self.hunt.herd.species[i].mee.as_mut(),
            self.census.original.get(i).and_then(|o| o.mee.as_ref()),
        ) {
            match change {
                SpeciesChange::WalkSpeed(None) => m.walk_speed = o.walk_speed,
                SpeciesChange::RunSpeed(None) => m.run_speed = o.run_speed,
                SpeciesChange::JumpSpeed(None) => m.jump_speed = o.jump_speed,
                SpeciesChange::SwimSpeed(None) => m.swim_speed = o.swim_speed,
                SpeciesChange::FlySpeed(None) => m.fly_speed = o.fly_speed,
                SpeciesChange::GlideSpeed(None) => m.glide_speed = o.glide_speed,
                _ => {}
            }
        }
        if matches!(change, SpeciesChange::AnimFps(..)) {
            keep_in_anims(self.hunt, i);
        }
        self.session.edit(&id, change);
        true
    }

    fn reset_species(&mut self, i: usize) {
        let (Some(sp), Some(o)) = (
            self.hunt.herd.species.get_mut(i),
            self.census.original.get(i),
        ) else {
            return;
        };
        restore_species(sp, o);
        let id = species_id(self.ns, &sp.info.name);
        self.session.species.remove(&id);
    }

    fn apply_species(&mut self, i: usize) -> i64 {
        apply_to_living(self.hunt, &mut self.census.living, i)
    }

    fn species_anims(&self, i: usize) -> Vec<AnimInfo> {
        let Some(s) = self.hunt.herd.species.get(i) else {
            return Vec::new();
        };
        s.names
            .iter()
            .enumerate()
            .map(|(n, name)| AnimInfo {
                name: name.clone(),
                fps: f64::from(s.kps.get(n).copied().unwrap_or(0)),
                frames: s.frames.get(n).copied().unwrap_or(0) as i64,
                length: f64::from(s.ani_time.get(n).copied().unwrap_or(0)) / 1000.0,
                sound: i64::from(s.anifx.get(n).copied().unwrap_or(-1)),
            })
            .collect()
    }

    fn animate(&mut self, id: u32, dt: f64) -> bool {
        let Some(i) = self.index_of(id) else {
            return false;
        };
        self.hunt.animate_character(i, (dt * 1000.0).round() as i32)
    }

    /// The game's sounds have no volume of their own: `volume` 0 is
    /// silence, any other the sound as the game plays it.
    fn creature_sound(&mut self, id: u32, n: usize, volume: f64) -> bool {
        match self.index_of(id) {
            Some(i) if volume > 0.0 => self.hunt.character_sound(i, n),
            _ => false,
        }
    }

    fn follow(&mut self, id: Option<u32>, distance: f64) {
        crate::look::with(|l| l.follow = id.map(|id| (id, distance as f32)));
    }

    fn attack_hunter(&mut self, id: u32, force: bool) -> bool {
        self.index_of(id)
            .is_some_and(|i| self.hunt.creature_attack(i, force))
    }

    fn kill_hunter(&mut self, id: u32) -> bool {
        let Some(i) = self.index_of(id) else {
            return false;
        };
        if self.session.god || self.census.harmless.contains(&id) || self.hunt.health <= 0 {
            return false;
        }
        self.hunt.creature_kills_hunter(self.area, i);
        self.hunt.health <= 0
    }

    fn bite(&mut self, id: u32, victim: u32) -> bool {
        match (self.index_of(id), self.index_of(victim)) {
            (Some(i), Some(v)) => self.hunt.creature_bite(i, v),
            _ => false,
        }
    }

    fn wander(&mut self, id: u32, radius: f64) -> Option<(f64, f64)> {
        let i = self.index_of(id)?;
        let (x, z) = self.hunt.wander(self.area, i, radius as f32)?;
        let [sx, _, sz] = shared([x, 0.0, z]);
        Some((sx, sz))
    }

    fn jump(&mut self, id: u32) -> bool {
        self.index_of(id)
            .is_some_and(|i| self.hunt.creature_jump(i))
    }

    fn roar(&mut self, id: u32, face: Option<(f64, f64)>) -> bool {
        let face = face.map(|(x, z)| {
            let (px, pz) = local(x, z);
            [px, pz]
        });
        self.index_of(id)
            .is_some_and(|i| self.hunt.creature_roar(i, face))
    }

    fn invisible(&mut self, on: Option<bool>) -> bool {
        if let Some(on) = on {
            self.session.invisible = on;
            self.hunt.invisible = on;
        }
        self.hunt.invisible
    }

    fn frozen(&mut self, on: Option<bool>) -> bool {
        if let Some(on) = on {
            self.session.frozen = on;
            self.hunt.frozen = on;
        }
        self.hunt.frozen
    }

    fn trace(&self, from: [f64; 3], to: [f64; 3]) -> Option<TraceHit> {
        let point = |p: [f64; 3]| {
            let (x, z) = local(p[0], p[2]);
            [x, p[1] as f32, z]
        };
        let herd = &self.hunt.herd;
        let (hit, at) = c2_core::trace::trace_shot(
            self.area,
            &herd.chars,
            &herd.species,
            self.cars,
            point(from),
            point(to),
        )?;
        use c2_core::trace::Hit;
        let (what, creature) = match hit {
            Hit::Ground => ("terrain", None),
            Hit::Water => ("water", None),
            Hit::Model => ("object", None),
            Hit::Character { index, .. } => (
                "creature",
                herd.chars.get(index).map(|c| c.uid).filter(|&u| u != 0),
            ),
        };
        Some(TraceHit {
            what,
            pos: shared(at),
            creature,
        })
    }

    fn next_time(&mut self, t: Option<Option<&'static str>>) -> Option<&'static str> {
        if let Some(t) = t {
            self.session.next_time = t;
        }
        self.session.next_time
    }

    fn random_point(&mut self, q: &PointQuery) -> Option<(f64, f64)> {
        use c2_core::collide::{WALK_MAX, WALK_MIN};
        let hunter = (f64::from(self.hunt.player.x), f64::from(self.hunt.player.z));
        let hunter = shared([hunter.0 as f32, 0.0, hunter.1 as f32]);
        // Water within `r` of (x, z), on a grid of cells.
        let water_near = |h: &Self, x: f64, z: f64, r: f64| {
            let steps = (r / 256.0).ceil() as i64;
            (-steps..=steps).any(|i| {
                (-steps..=steps).any(|j| {
                    let (dx, dz) = (i as f64 * 256.0, j as f64 * 256.0);
                    dx.hypot(dz) <= r && h.wet(x + dx, z + dz)
                })
            })
        };
        for _ in 0..512 {
            let mut pick = || {
                let r = f64::from(self.hunt.rng.rand()) * 32768.0 + f64::from(self.hunt.rng.rand());
                f64::from(WALK_MIN) + r / 1_073_741_824.0 * f64::from(WALK_MAX - WALK_MIN)
            };
            let (px, pz) = (pick() as f32, pick() as f32);
            let [x, _, z] = shared([px, 0.0, pz]);
            let ground = f64::from(self.area.land_height(px, pz));
            let d = (x - hunter[0]).hypot(z - hunter[2]);
            let ok = self.wet(x, z) == q.water
                && q.min_height.is_none_or(|h| ground >= h)
                && q.max_height.is_none_or(|h| ground <= h)
                && q.min_hunter_distance.is_none_or(|m| d >= m)
                && q.max_hunter_distance.is_none_or(|m| d <= m)
                && q.max_slope.is_none_or(|m| {
                    let s = 128.0;
                    let g = |x: f64, z: f64| self.ground(x, z).unwrap_or(ground);
                    let dx = g(x + s, z) - g(x - s, z);
                    let dz = g(x, z + s) - g(x, z - s);
                    dx.hypot(dz) / (2.0 * s) <= m
                })
                && q.species.is_none_or(|_| {
                    let mut p = [px, ground as f32, pz];
                    !c2_core::dino::check_place_collision(self.area, &mut p, true, true)
                })
                && q.near_water.is_none_or(|r| water_near(self, x, z, r))
                && q.away_from_water.is_none_or(|r| !water_near(self, x, z, r));
            if ok {
                return Some((x, z));
            }
        }
        None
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

    // What scripts change of the look and sound, and the input they read
    // (`look_host`).

    fn map_weather(&self) -> Option<MapWeather> {
        Some(look_host::map_weather(self.hunt, self.area))
    }

    fn draw_weather(&mut self, sky: Option<&WeatherDraw>) {
        look_host::draw_weather(self.hunt, self.area, sky);
    }

    fn strike(&mut self, strike: Strike) {
        look_host::strike(strike);
    }

    fn thunder(&mut self, strike: Strike) {
        look_host::thunder(strike);
    }

    fn wind(&self) -> Option<WindInfo> {
        Some(look_host::wind(self.hunt))
    }

    fn set_wind(&mut self, change: WindChange) -> bool {
        look_host::set_wind(self.hunt, change);
        true
    }

    fn hud_parts(&self) -> Vec<HudPart> {
        look_host::hud_parts()
    }

    fn set_hud(&mut self, name: &str, look: HudLook) {
        look_host::set_hud(name, look);
    }

    fn hunt_menu(&mut self, open: Option<bool>) -> bool {
        look_host::hunt_menu(self.hunt, open)
    }

    fn play_sound(&mut self, sound: &SoundPlay) -> bool {
        look_host::play_sound(sound)
    }

    fn set_ambience(&mut self, factor: f64) {
        look_host::set_ambience(factor);
    }

    fn key_down(&self, key: &str) -> bool {
        look_host::key_down(key)
    }

    fn mouse(&self) -> (f64, f64, bool, bool, bool) {
        look_host::mouse()
    }

    fn binding(&self, action: &str) -> (Option<String>, Option<String>) {
        look_host::binding(&look_host::hunt_keys(self.hunt), action)
    }

    fn time_scale(&mut self, factor: Option<f64>) -> f64 {
        look_host::time_scale(factor)
    }

    fn project(&self, pos: [f64; 3]) -> Option<(f64, f64)> {
        look_host::project(pos)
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

/// What scripts may change of a species, as the game loaded it.
fn restore_species(sp: &mut Species, o: &Species) {
    sp.info = o.info.clone();
    sp.tuning = o.tuning.clone();
    sp.mee = o.mee.clone();
    sp.kps = o.kps.clone();
    sp.ani_time = o.ani_time.clone();
    sp.anifx = o.anifx.clone();
}

/// Unloading the scripts undoes what they changed of the running hunt: its
/// rules and score factor are the game's again, its species as loaded (the
/// living ones made over to them), its fights its own; armor, harmless
/// creatures, teams, the species the call imitates, creatures a script
/// controls and the world's switches are dropped.
pub(super) fn undo(hunt: &mut Hunt, census: &mut Census) {
    hunt.rules = HuntTuning::default();
    hunt.health = hunt.health.min(hunt.rules.max_health);
    hunt.opts.score_factor = census.score_factor;
    for i in 0..hunt.herd.species.len() {
        let Some(o) = census.original.get(i) else {
            continue;
        };
        restore_species(&mut hunt.herd.species[i], o);
        apply_to_living(hunt, &mut census.living, i);
    }
    fights(hunt, &mut census.stash, census.own_fights);
    census.stash = None;
    census.armor.clear();
    census.harmless.clear();
    census.call = None;
    for c in &mut hunt.herd.chars {
        c.team = 0;
        c.control = None;
    }
    hunt.invisible = false;
    hunt.frozen = false;
    hunt.fogs = None;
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

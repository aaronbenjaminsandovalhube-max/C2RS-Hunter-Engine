//! A running hunt as the scripts' [`Host`], in the shared world frame
//! (`Herbivores/specs/ASSETS.md` section 5): the PC map transposed, shared
//! `x` = C2RS `z` and shared `z` = -C2RS `x`; the hunter's heading turned
//! by 90 degrees (his 0 looks along C2RS -z, a creature's along C2RS +x).

use std::collections::HashMap;

use c2_core::area::{Area, TimeOfDay};
use c2_core::dino::{ai, mee, Species};
use c2_core::game::{GameEvent, Hunt, WeaponState, MAX_HEALTH};
use c2_script::{
    CreatureChange, CreatureInfo, GameInfo, Host, Kill, PlayerChange, PlayerInfo, SpeciesInfo,
    Stage,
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
    SpeciesInfo {
        id: species_id(ns, &s.info.name),
        kind: index as i64,
        name: s.info.name.clone(),
        predator,
        huntable: a >= 10,
        dangerous: s.info.danger_call,
        flyer: mee::is_flyer(a),
        loaded: !s.ani_time.is_empty(),
        health: f64::from(s.info.health0),
        anim_count: s.ani_time.len() as i64,
        sound_count: 0,
    }
}

/// `<ns>:<name>`, the name in lower case with spaces as `_`
/// (`Herbivores/data/README.md`: `c2:t-rex`).
pub(super) fn species_id(ns: &str, name: &str) -> String {
    format!("{ns}:{}", name.trim().to_lowercase().replace(' ', "_"))
}

/// Per hunt: which creatures the scripts know, and whether they lived at
/// the last look.
#[derive(Default)]
pub(super) struct Census {
    alive: HashMap<u32, bool>,
    shots: u32,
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
    let mut seen = std::collections::HashSet::new();
    let mut new = Vec::new();
    let mut died = Vec::new();
    for (i, c) in hunt.herd.chars.iter_mut().enumerate() {
        if c.uid == 0 || !seen.insert(c.uid) {
            *next_id += 1;
            c.uid = *next_id;
            seen.insert(c.uid);
            new.push(c.uid);
        }
        let alive = c.health > 0;
        let was = census.alive.insert(c.uid, alive);
        if was == Some(true) && !alive {
            let by_hunter = shot.contains(&i);
            died.push(Kill {
                id: c.uid,
                killer: None,
                by_hunter,
                tranquilized: by_hunter && c.darted,
            });
        }
    }
    census.alive.retain(|id, _| seen.contains(id));
    (new, died)
}

/// Shots fired since the last look (`shot` events), with the weapon slot.
pub(super) fn shots(hunt: &Hunt, census: &mut Census) -> Option<i64> {
    let fired = hunt.shots_made;
    if fired == census.shots {
        return None;
    }
    census.shots = fired;
    Some(hunt.weapons.current as i64)
}

pub(super) struct HuntHost<'a> {
    pub(super) hunt: &'a mut Hunt,
    pub(super) area: &'a Area,
    pub(super) game: &'a GameInfo,
    pub(super) ns: &'a str,
    pub(super) next_id: &'a mut u32,
    pub(super) census: &'a mut Census,
    pub(super) message: &'a mut Option<(String, f32)>,
    pub(super) dt: f64,
}

impl HuntHost<'_> {
    fn index_of(&self, id: u32) -> Option<usize> {
        self.hunt.herd.chars.iter().position(|c| c.uid == id)
    }

    fn creature_at(&self, index: usize) -> Option<CreatureInfo> {
        let c = self.hunt.herd.chars.get(index)?;
        let sp = self.hunt.herd.species.get(c.ctype);
        let [tx, _, tz] = shared([c.tgx, 0.0, c.tgz]);
        Some(CreatureInfo {
            id: c.uid,
            index,
            species: c.ctype,
            alive: c.health > 0,
            pos: shared(c.pos),
            yaw: f64::from(c.alpha).to_degrees().rem_euclid(360.0),
            health: f64::from(c.health),
            max_health: sp.map_or(0, |s| s.info.health0).max(c.health).into(),
            scale: f64::from(c.scale),
            state: i64::from(c.state),
            afraid: f64::from(c.afraid_time) / 1000.0,
            target: (tx, tz),
            anim: c.phase as i64,
            anim_count: sp.map_or(0, |s| s.ani_time.len()) as i64,
            anim_time: f64::from(c.ftime) / 1000.0,
            swimming: c.state & c2_core::dino::CS_ON_WATER != 0,
            bleeding: f64::from(c.blood_time) / 1000.0,
        })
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
            max_health: f64::from(MAX_HEALTH) / 1000.0,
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
                self.hunt.health = ((health * 1000.0) as i32).clamp(1, MAX_HEALTH);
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
            .filter(|c| c.id != 0)
            .collect()
    }

    fn creature(&self, id: u32) -> Option<CreatureInfo> {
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
        match change {
            CreatureChange::Kill => {
                let done = self.hunt.kill_character(index);
                if done {
                    self.census.alive.insert(id, false);
                }
                return done;
            }
            CreatureChange::Remove => {
                self.hunt.remove_character(index);
                self.census.alive.remove(&id);
                return true;
            }
            _ => {}
        }
        let area = self.area;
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
            CreatureChange::Kill | CreatureChange::Remove => {}
        }
        true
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
}

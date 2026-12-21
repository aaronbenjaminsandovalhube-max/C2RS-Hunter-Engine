//! Scoring, ship collection and trophy-room management.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

use super::{GameEvent, Hunt, HuntKill, TrophyFate};
use crate::area::Area;
use crate::dino::mee::mee_ai;
use crate::ship::ShipEvent;
use c2_formats::sav::TrophyItem;

/// The most points one kill is worth, either way: however the factors or a
/// frontend's hook made them, so that the hunt's sums stay in range.
pub(crate) const MAX_KILL_POINTS: i32 = 1_000_000;

impl Hunt {
    /// `RemoveCharacter`, fixing up every index that refers past it.
    pub fn remove_character(&mut self, index: usize) {
        if index >= self.herd.chars.len() {
            return;
        }
        self.herd.chars.remove(index);
        self.character_removed(index);
    }

    /// Fixes up every stored index after the character at `index` has left
    /// `herd.chars` (removed by the caller, e.g. a multiplayer puppet), and
    /// clears the death state's reference to it.
    pub fn character_removed(&mut self, index: usize) {
        self.herd.forget(index);
        self.ship.character_removed(index);
        if let Some(d) = &mut self.herd.demo_index {
            if *d > index {
                *d -= 1;
            }
        }
        if let Some(d) = &mut self.death {
            if d.body > index {
                d.body -= 1;
            }
            d.killer = d.killer.and_then(|k| {
                if k == index {
                    None
                } else {
                    Some(k - usize::from(k > index))
                }
            });
        }
    }

    /// Whether killing `c` is a hunting success (score, ship, trophy): the
    /// original's `AI >= 10`. The dialect numbers its water animals, waders
    /// and wary flyer from 30 on, and its engine counts one of those only
    /// with a score or a trophy spot (`registerDamage`): without either it
    /// is wildlife. A land ambient (`AI < 10`) counts only with "allow all
    /// dinos to be trophies" and a trophy spot.
    pub(super) fn counts_as_trophy(&self, c: &crate::dino::Character) -> bool {
        if c.ai < 10 {
            return self.opts.all_trophies && self.has_trophy_spot(c);
        }
        let Some(own) = self.herd.species.get(c.ctype) else {
            return true;
        };
        if own.mee.as_ref().is_none_or(|m| m.ai < mee_ai::BRACH) {
            return true;
        }
        scoring_species(&self.herd.species, c.ctype).is_some_and(|s| s.info.base_score != 0.0)
            || self.has_trophy_spot(c)
    }

    /// Whether `c`'s species has a trophy spot. A recipe card member goes by
    /// its menu animal's.
    fn has_trophy_spot(&self, c: &crate::dino::Character) -> bool {
        let identity = self
            .herd
            .species
            .get(c.ctype)
            .and_then(|o| o.variant.as_ref())
            .map_or(c.ctype, |v| v.owner);
        self.herd
            .species
            .get(identity)
            .is_some_and(|s| s.tuning.trophy_spot)
    }

    /// Hides the plaque a kill put up before its time runs out. The trophy
    /// room's own plaque stays.
    pub fn dismiss_trophy_card(&mut self) {
        if !self.opts.trophy {
            self.trophy_time = 0;
            self.trophy_body = None;
        }
    }

    /// `AddShipTask`: call the ship for a trophy and record it.
    pub(super) fn add_ship_task(&mut self, area: &Area, index: usize, out: &mut Vec<GameEvent>) {
        let Some(c) = self.herd.chars.get(index) else {
            return;
        };
        // Asleep, not dead: the hunt's tranquilizer, or a dart (multi ammo).
        let tranq = c.tranquilized(self.opts.tranq);
        let weapon = c.hit_weapon.unwrap_or(self.weapons.current);
        let allow_trophy = self.weapons.info.get(weapon).is_none_or(|w| w.allow_trophy);
        if self.survival.is_some() {
            // No ship, trophy or score in a survival; the kill is recorded.
            let p = &self.player;
            let range =
                ((c.pos[0] - p.x).powi(2) + (c.pos[1] - p.y).powi(2) + (c.pos[2] - p.z).powi(2))
                    .sqrt()
                    / 64.0;
            self.kills.push(HuntKill {
                ctype: c.ctype,
                score: 0,
                range,
                weapon,
                scale: c.scale,
                tranq,
                off_target: false,
                trophy: TrophyFate::Unkept,
            });
            return;
        }
        let water = area.land_up_h(c.pos[0], c.pos[2]) - area.land_height(c.pos[0], c.pos[2]);
        if water < 100.0 && !tranq && allow_trophy && self.keeps_trophies() {
            self.ship.tasks.push_back(index);
            let slot = crate::ship::ship_sound::CALL;
            out.push(GameEvent::Ship(ShipEvent::Sound { slot, at: None }));
        }
        // The first free stand; in a dialect game the first free spot made
        // for this animal (none: no trophy, as `AddShipTask` there).
        let spots = &self.herd.trophy_spots;
        let identity = self
            .herd
            .species
            .get(c.ctype)
            .and_then(|s| s.variant.as_ref())
            .map_or(c.ctype, |v| v.owner);
        let t = if spots.is_empty() {
            plain_stand(&self.room.bodies)
        } else {
            // A spot made for it; else a plain stand past the spots (the
            // room's other landing cells, `Herd::place_trophies`), so a
            // combined game's animals without `tropinfo` aren't held to one
            // add-on's few spots; else any free spot.
            let free = |t: &usize| self.room.bodies[*t].ctype == 0;
            let all = self.room.bodies.len();
            let n = spots.len().min(all);
            (0..n)
                .filter(free)
                .find(|&t| spots[t].chars.contains(&identity))
                .or_else(|| (n..all).find(free))
                .or_else(|| (0..n).find(free))
        };
        // A variant scores by its parent's rules, whichever member was shot.
        let rules = scoring_species(&self.herd.species, c.ctype);
        let base = rules.map_or(0.0, |s| s.info.base_score);
        let mut score = base;
        if self.successes > 1 {
            score *= 1.0 + self.successes as f32 / self.rules.combo_div;
        }
        // The original halves a kill that isn't a target; the Modder's
        // Edition doesn't (`SubmitDinoScore`: the line is commented out).
        let dialect = rules.is_some_and(|s| s.tuning.mee_ai.is_some());
        let off_target = !dialect && !self.is_target(c);
        if off_target {
            score *= self.rules.off_target_k;
        }
        let no_call = self
            .call_bit(c)
            .is_some_and(|b| self.opts.no_call_bonus.has(b as usize));
        let night_bonus = match self.opts.dynamic_night {
            Some(true) if !self.opts.night_vision_active => 20,
            Some(_) => 0,
            None if area.time == crate::area::TimeOfDay::Night => 10,
            None => 0,
        };
        // Dynamic hunts reward the time of the kill, never the starting selection.
        for (on, k) in [
            (tranq, self.rules.tranq_k),
            (night_bonus != 0, 1.0 + night_bonus as f32 / 100.0),
            (no_call, 1.10),
            (self.opts.radar, self.rules.radar_k),
            (self.opts.scent, self.rules.scent_k),
            (self.opts.camo, self.rules.camo_k),
            (
                self.opts.advanced_binoculars,
                super::ADVANCED_BINOCULARS_SCORE,
            ),
            (self.opts.scuba, super::SCUBA_SCORE),
        ] {
            if on {
                score *= k;
            }
        }
        score *= self.opts.score_factor;
        let mut points = score as i32;
        let (ctype, scale, pos) = (c.ctype, c.scale, c.pos);
        if self.hooked("trophy") {
            let mut hook = super::Hook::Trophy { index, points };
            self.hook(area, &mut hook);
            if let super::Hook::Trophy { points: p, .. } = hook {
                points = p;
            }
        }
        let points = points.clamp(-MAX_KILL_POINTS, MAX_KILL_POINTS);
        self.room.score = self.room.score.saturating_add(points);
        let p = &self.player;
        let range = ((pos[0] - p.x).powi(2) + (pos[1] - p.y).powi(2) + (pos[2] - p.z).powi(2))
            .sqrt()
            / 64.0;
        out.push(GameEvent::Scored {
            ctype,
            score: points,
            range,
            tranq,
            night_bonus,
        });
        let kept = !tranq && allow_trophy && self.keeps_trophies();
        let trophy = match t {
            _ if !kept => TrophyFate::Unkept,
            None => TrophyFate::NoStand,
            Some(t) if self.room.bodies[t].ctype != 0 => TrophyFate::Replaced(t as u8),
            Some(t) => TrophyFate::Stand(t as u8),
        };
        self.kills.push(HuntKill {
            ctype,
            score: points,
            range,
            weapon,
            scale,
            tranq,
            off_target,
            trophy,
        });
        if let (true, Some(t)) = (kept, t) {
            let (y, mo, d, h, mi) = self.clock;
            self.room.bodies[t] = TrophyItem {
                ctype: ctype as i32,
                scale,
                weapon: weapon as i32,
                score: points,
                phase: self.real_time & 3,
                time: (h << 10) + mi,
                date: (y << 20) + (mo << 10) + d,
                range,
                ..Default::default()
            };
            self.room.bodies[t].set_area(self.area_no);
            let sp = &self.herd.species[ctype];
            if let Some(v) = sp.variant.as_ref().filter(|v| !v.registry) {
                self.room.bodies[t].set_variant_token(v.token);
            } else if let Some(id) = sp.trophy_id.as_ref() {
                self.room.bodies[t].set_registry_token(id.token);
            }
            self.trophy_time = 20 * 1000;
            self.trophy_body = Some(t);
            out.push(GameEvent::Trophy {
                slot: t,
                score: points,
            });
        }
    }

    /// Debug helper (screenshots, tools): kill character `index` outright as
    /// if by a vital shot, scoring it and calling the ship.
    pub fn debug_bag(&mut self, area: &Area, index: usize, out: &mut Vec<GameEvent>) {
        let Some(c) = self.herd.chars.get_mut(index) else {
            return;
        };
        if c.health == 0 {
            return;
        }
        c.health = 0;
        let ct = c.ctype;
        let trophy = self.counts_as_trophy(&self.herd.chars[index]);
        out.push(GameEvent::Killed { index, trophy });
        if trophy {
            self.successes += 1;
            self.add_ship_task(area, index, out);
        } else if self.is_wild(&self.herd.chars[index]) {
            self.tally.scan(ct);
        }
    }

    /// `ProcessTrophy`: the plaque of the trophy whose reading point the
    /// hunter stands within 148 units of. The original's point is 2.5 cells
    /// ahead of the nose; a dialect spot sets its own.
    pub(super) fn process_trophy(&mut self) {
        let p = [self.player.x, self.player.y, self.player.z];
        self.trophy_body = None;
        for c in &self.herd.chars {
            let [x, y, z] = c.plaque.unwrap_or([
                c.pos[0] + c.lookx * 256.0 * 2.5,
                c.pos[1],
                c.pos[2] + c.lookz * 256.0 * 2.5,
            ]);
            let d = ((x - p[0]).powi(2) + (y - p[1]).powi(2) + (z - p[2]).powi(2)).sqrt();
            if d < 148.0 {
                self.trophy_body = Some(c.state as usize);
            }
        }
    }

    /// `RemoveCurrentTrophy` (R in the trophy room): delete the trophy whose
    /// plaque is showing.
    pub fn remove_current_trophy(&mut self) {
        if !self.opts.trophy {
            return;
        }
        let Some(slot) = self.trophy_body else {
            return;
        };
        if self
            .room
            .bodies
            .get(slot)
            .is_none_or(|b| b.ctype == 0 || b.locked())
        {
            return;
        }
        self.room.bodies[slot].ctype = 0;
        if let Some(i) = self
            .herd
            .chars
            .iter()
            .position(|c| c.state as usize == slot)
        {
            self.herd.chars.remove(i);
        }
        self.trophy_time = 0;
        self.trophy_body = None;
    }

    /// Locks or unlocks the trophy whose plaque is showing (locked ones
    /// can't be removed). Whether it is now locked.
    pub fn toggle_lock_current(&mut self) -> Option<bool> {
        let slot = self.trophy_body.filter(|_| self.opts.trophy)?;
        let b = self.room.bodies.get_mut(slot).filter(|b| b.ctype != 0)?;
        b.set_locked(!b.locked());
        Some(b.locked())
    }

    /// Moves the trophy whose plaque is showing to the next free stand
    /// before it (`-1`) or after it (`1`); its stuffed animal goes there.
    pub fn move_current_trophy(&mut self, area: &Area, dir: i32) -> bool {
        let Some(slot) = self.trophy_body.filter(|_| self.opts.trophy) else {
            return false;
        };
        // Dialect rooms: the spots, then the plain stands past them.
        let n = if self.herd.trophy_spots.is_empty() {
            self.room.bodies.len().min(area.landings.len())
        } else {
            self.room.bodies.len()
        };
        if n < 2 || !matches!(dir, -1 | 1) || slot >= n {
            return false;
        }
        // The phone room is a closed walk around four walls. Its last
        // and first stands are neighbours at the northwest corner.
        let wraps = area.trophy_start.is_some() && self.herd.trophy_spots.is_empty();
        let mut t = slot as i32;
        let mut to = None;
        for _ in 1..n {
            t += dir;
            if wraps {
                t = t.rem_euclid(n as i32);
            } else if t < 0 || t >= n as i32 {
                break;
            }
            if self.room.bodies[t as usize].ctype == 0 {
                to = Some(t as usize);
                break;
            }
        }
        let Some(to) = to else { return false };
        self.room.bodies.swap(slot, to);
        let room = self.room.clone();
        self.herd.place_trophies(area, &room, &mut self.rng);
        self.trophy_body = Some(to);
        true
    }
}

/// The stand a kill takes in a room without a spot table: the first free of
/// the first 23, else the 24th (`AddShipTask`), which it overwrites. A locked
/// trophy is never overwritten (locks are not the original's): the last stand
/// that is free or unlocked, or none.
fn plain_stand(bodies: &[TrophyItem]) -> Option<usize> {
    bodies
        .iter()
        .take(23)
        .position(|b| b.ctype == 0)
        .or_else(|| bodies.iter().rposition(|b| b.ctype == 0 || !b.locked()))
}

/// The species whose scoring rules a kill uses: a recipe card member's
/// parent's (its menu animal's), otherwise the species' own. A species
/// registry skin scores by its own rules (docs/SPECIES-VARIANTS.md D16).
fn scoring_species(
    species: &[crate::dino::Species],
    ctype: usize,
) -> Option<&crate::dino::Species> {
    let own = species.get(ctype)?;
    let owner = own
        .variant
        .as_ref()
        .filter(|v| !v.registry)
        .map_or(ctype, |v| v.owner);
    species.get(owner)
}

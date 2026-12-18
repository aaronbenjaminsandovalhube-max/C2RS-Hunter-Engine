//! Animal replacement, hearing, detection and target identity.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

use super::Hunt;
use crate::area::Area;
use crate::dino::control::Told;
use crate::dino::eco::{Deferred, Spawn};
use crate::dino::{ai, Character, HunterView};
use crate::trace::trace_look;

/// What one animal makes of one hunter ([`Hunt::check_afraid_with`]).
struct Sense {
    /// The detection values (`None`: out of range, or not looking).
    noticed: Option<(f32, f32, f32)>,
    locked: bool,
    calm: bool,
    pos: [f32; 3],
    head_y: f32,
    /// Distance on the ground plane.
    dist: f32,
}

impl Hunt {
    /// `Characters_AddSecondaryOne`: replace a killed ambient animal. With
    /// an ecosystem, a replacement that finds no room or no spot is tried
    /// again later ([`Self::retry_replacements`]).
    pub(super) fn add_secondary_one(&mut self, area: &Area, ctype: usize) {
        if self.replace_one(area, ctype) == Some(false) {
            if let Some(e) = &mut self.herd.eco {
                e.defer(Deferred { ctype, group: None });
            }
        }
    }

    /// One try at [`Self::add_secondary_one`]. `None`: nothing is replaced
    /// in this hunt; `Some(false)`: no room or no spot this time.
    fn replace_one(&mut self, area: &Area, ctype: usize) -> Option<bool> {
        if self.survival.is_some() || self.herd.chars.len() > 64 {
            return None;
        }
        if !self.herd.eco_room(ctype) {
            return Some(false);
        }
        let (px, pz) = (self.player.x, self.player.z);
        for _ in 0..128 {
            let mut p = [
                px + self.rng.si_rand(20040) as f32,
                0.0,
                pz + self.rng.si_rand(20040) as f32,
            ];
            p[1] = area.land_height(p[0], p[2]);
            if crate::dino::check_place_collision_p(area, &mut p) {
                continue;
            }
            if !self
                .herd
                .hunter_clear(Spawn::Respawn, Some(ctype), &p, (px, pz))
                || !self.herd.eco_spot(ctype, &p, &mut self.rng)
            {
                continue;
            }
            let ctype = self.herd.select_variant(ctype, &mut self.rng)?;
            let mut c = Character {
                ctype,
                pos: p,
                tgx: p[0],
                tgz: p[2],
                home_zone: self.herd.eco_home(&p),
                ..Default::default()
            };
            if let Some(sp) = self.herd.species.get(ctype) {
                c.reset(sp, &mut self.rng, self.opts.opt_agres);
            }
            self.herd.chars.push(c);
            return Some(true);
        }
        Some(false)
    }

    /// The ecosystem's replacements that found no room or no spot are
    /// tried again every few seconds; those that fail wait on.
    pub(super) fn retry_replacements(&mut self, area: &Area, dt: i32) {
        let Some(due) = self.herd.eco.as_mut().map(|e| e.due(dt)) else {
            return;
        };
        let hunter = (self.player.x, self.player.z);
        let agres = self.opts.opt_agres;
        for d in due {
            let done = match d.group {
                Some(_) => self.herd.replace_in(area, d, hunter, &mut self.rng, agres),
                None => self.replace_one(area, d.ctype),
            };
            if done == Some(false) {
                if let Some(e) = &mut self.herd.eco {
                    e.defer(d);
                }
            }
        }
    }

    /// A shot fired by a remote hunter at `pos`: the noise the animals hear,
    /// as one of the local player's (`crouched`: a stealth hush).
    pub fn remote_shot_noise(&mut self, weapon: usize, pos: [f32; 3], crouched: bool) {
        let loud = self.weapons.info.get(weapon).map_or(1.0, |w| w.loud);
        let hush = if self.opts.stealth && crouched {
            0.5
        } else {
            1.0
        };
        let radius = self.opts.view_r as f32 * 200.0 * loud * hush;
        self.make_noise(pos, radius);
    }

    /// `MakeNoise`: startle everything within `range`. Dialect species hear
    /// `2 * hearK` times as far, only start an alarm if calm, and remember
    /// the shot (`heardShot`).
    pub fn make_noise(&mut self, pos: [f32; 3], range: f32) {
        // Script mods: the hunter no one notices.
        if self.invisible {
            return;
        }
        let flee = self.herd.flee.as_deref();
        // Creature behavior's hearing (a setting; `None`: the original's).
        let behavior = self.herd.behavior.as_deref();
        let heard = |ctype: usize, r: f32| behavior.map_or(r, |b| b.senses(ctype).heard_within(r));
        for c in &mut self.herd.chars {
            if c.health == 0 || c.tame() || c.puppet {
                continue;
            }
            // A script's hearing factor (1: exactly the game's range).
            let range = range * c.senses()[2];
            let l = ((c.pos[0] - pos[0]).powi(2)
                + (c.pos[1] - pos[1]).powi(2)
                + (c.pos[2] - pos[2]).powi(2))
            .sqrt();
            let sp = self.herd.species.get(c.ctype);
            if let Some(sp) = sp.filter(|s| s.mee.is_some()) {
                if l > heard(c.ctype, range * sp.info.hear_k * 2.0) {
                    continue;
                }
                if c.ai == ai::TREX {
                    if c.state == 0 {
                        c.state = 2;
                        c.aware_hunter = true;
                        c.heard_shot = true;
                        c.told = Some(Told::Shot);
                    }
                    continue;
                }
                // Fish and Mosasaurus do not hear shots (`Aquatic`).
                if crate::dino::mee::is_fish(c.ai) {
                    continue;
                }
                let ticks = ((10.0 + (range - l) / 256.0) as i32) * 1024;
                if !c.scare(ticks, flee.map(|t| t.limits(c.ctype))) {
                    continue;
                }
                if c.state == 0 {
                    c.state = 2;
                }
                c.no_find_cnt = 0;
                c.aware_hunter = true;
                c.heard_shot = true;
                c.told = Some(Told::Shot);
                continue;
            }
            if l > heard(c.ctype, range) {
                continue;
            }
            if c.ai == ai::TREX {
                if c.state == 0 {
                    c.state = 2;
                }
            } else {
                let ticks = ((10.0 + (range - l) / 256.0) as i32) * 1024;
                if !c.scare(ticks, flee.map(|t| t.limits(c.ctype))) {
                    continue;
                }
                c.state = 2;
                c.no_find_cnt = 0;
                // Read only by predation's hunter-first priority.
                c.aware_hunter = true;
                c.told = Some(Told::Shot);
            }
        }
        // The hunter relationship (a setting): a shot an animal hears is a
        // threat action.
        if let Some(t) = self.herd.trust.as_deref_mut() {
            for (i, c) in self
                .herd
                .chars
                .iter()
                .enumerate()
                .filter(|(_, c)| !c.puppet)
            {
                let l = ((c.pos[0] - pos[0]).powi(2)
                    + (c.pos[1] - pos[1]).powi(2)
                    + (c.pos[2] - pos[2]).powi(2))
                .sqrt();
                let k = self
                    .herd
                    .species
                    .get(c.ctype)
                    .filter(|s| s.mee.is_some())
                    .map_or(1.0, |s| s.info.hear_k * 2.0);
                if c.health != 0 && !c.tame() && l <= heard(c.ctype, range * k * c.senses()[2]) {
                    t.threat(i, c);
                }
            }
        }
        // Awareness (a setting): an alarmed animal in earshot takes the
        // hunter to be where the noise came from.
        if self.herd.awareness.is_some() {
            for c in self.herd.chars.iter_mut().filter(|c| !c.puppet) {
                let l = ((c.pos[0] - pos[0]).powi(2)
                    + (c.pos[1] - pos[1]).powi(2)
                    + (c.pos[2] - pos[2]).powi(2))
                .sqrt();
                let sp = self.herd.species.get(c.ctype);
                let k = sp
                    .filter(|s| s.mee.is_some())
                    .map_or(1.0, |s| s.info.hear_k * 2.0);
                let k = k * c.senses()[2];
                if c.health != 0 && c.state != 0 && !c.tame() && l <= heard(c.ctype, range * k) {
                    c.aware.heard(pos[0], pos[2]);
                }
            }
        }
    }

    /// `CheckAfraid`: can each big animal see or smell the hunter? `dt` is
    /// the time since the last check, ms (awareness's timers).
    #[cfg(test)]
    pub(super) fn check_afraid(&mut self, area: &Area, dt: i32) {
        self.check_afraid_with(area, dt, &[]);
    }

    /// [`Self::check_afraid`] with the remote hunters of a hosted hunt: an
    /// animal notices whichever hunter it takes in best, not only the local
    /// player.
    pub(super) fn check_afraid_with(&mut self, area: &Area, dt: i32, others: &[HunterView]) {
        if self.opts.trophy {
            return;
        }
        // Who can be noticed: the local player (unless dead, watching,
        // diving or invisible) and every remote hunter standing.
        let local =
            (self.health > 0 && !self.opts.observer && !self.player.underwater && !self.invisible)
                .then_some((
                    [self.player.x, self.player.y, self.player.z],
                    self.player.head_y,
                ));
        // A lazy list: no allocation per call (single-player, the 3DS).
        let viewers = || {
            local.into_iter().chain(
                others
                    .iter()
                    .filter(|h| h.alive && !h.underwater && !h.observer)
                    .map(|h| ([h.x, h.y, h.z], h.head_y)),
            )
        };
        if viewers().next().is_none() {
            return;
        }
        for i in 0..self.herd.chars.len() {
            let c = &self.herd.chars[i];
            // A puppet's senses are its owner's machine's.
            if c.puppet {
                continue;
            }
            let Some(sp) = self.herd.species.get(c.ctype) else {
                continue;
            };
            // The dialect keeps checking alarmed animals (renewing
            // `AfraidTime`), and asks the AI's table which ones look.
            let mee = sp.mee.is_some();
            let skip = if mee {
                !crate::dino::mee::ai_info(c.ai).sniffer
                    || (c.ai == ai::TREX && (c.afraid_time != 0 || c.state == 1))
            } else {
                // A predator chasing an animal still notices the hunter
                // (predation, a setting).
                let hunting = matches!(c.predation.goal, crate::dino::predation::Goal::Hunt(_));
                c.ai < 10 || (!hunting && (c.afraid_time != 0 || c.state == 1))
            };
            if c.health == 0 {
                continue;
            }
            // What each hunter looks like to this animal; the one it takes
            // in best (the smallest detection value) is the one it reacts to.
            let mut best: Option<Sense> = None;
            for (pos, head_y) in viewers() {
                let s = self.sense_of(area, i, skip, pos, head_y);
                let better = match (&best, &s.noticed) {
                    (None, _) => true,
                    (Some(b), Some(n)) => b.noticed.is_none_or(|bn| n.0 < bn.0),
                    (Some(b), None) => b.noticed.is_none() && s.dist < b.dist,
                };
                if better {
                    best = Some(s);
                }
            }
            let Some(Sense {
                noticed,
                locked,
                calm,
                pos,
                head_y,
                ..
            }) = best
            else {
                continue;
            };
            let hunter = (pos[0], pos[2]);
            if let Some((k_res, k_look, k_smell)) = noticed.filter(|n| n.0 < 1.0 && !locked) {
                let c = &mut self.herd.chars[i];
                if !mee && matches!(c.predation.goal, crate::dino::predation::Goal::Hunt(_)) {
                    // Noticed while chasing an animal: predation decides.
                    c.aware_hunter = true;
                } else {
                    c.afraid_time = (1.0 / (k_res + 0.1) * 10.0 * 1000.0) as i32;
                    if !mee || c.state == 0 {
                        c.state = 2;
                    }
                    c.aware_hunter = true;
                    if c.ai == ai::TREX && k_look > k_smell {
                        c.state = 3;
                    }
                    c.no_find_cnt = 0;
                }
                c.told = Some(if k_look <= k_smell {
                    Told::Sight
                } else {
                    Told::Smell
                });
            }
            // Awareness (a setting): what the animal makes of that.
            if self.herd.awareness.is_some() {
                let c = &self.herd.chars[i];
                let tracks = self
                    .herd
                    .awareness
                    .as_deref()
                    .is_some_and(|r| r.tracks(c.ctype));
                // An alarmed predator is tested again without the crouch.
                let k = if calm {
                    None
                } else if c.state != 0 && tracks {
                    self.notice_from(area, i, true, pos, head_y)
                } else {
                    noticed
                };
                if let Some(r) = self.herd.awareness.as_deref() {
                    r.sense(&mut self.herd.chars[i], k.map(|n| n.0), hunter, dt);
                }
            }
        }
    }

    /// How animal `i` takes in a hunter at `pos` with his head `head_y` up.
    fn sense_of(&mut self, area: &Area, i: usize, skip: bool, pos: [f32; 3], head_y: f32) -> Sense {
        let c = &self.herd.chars[i];
        let hunter = [pos[0], pos[2]];
        // Bounded fleeing's lockout: a calm animal that has fled ignores a
        // sight or smell of the hunter until its lockout runs out (a
        // predator chasing another animal is not held). Without awareness
        // nothing reads the senses meanwhile, so they are not tested.
        let locked = self.herd.flee.as_deref().is_some_and(|t| {
            c.state == 0
                && !matches!(c.predation.goal, crate::dino::predation::Goal::Hunt(_))
                && c.flight
                    .locked(t.lockout, &self.herd.pace, [c.pos[0], c.pos[2]], hunter)
        });
        let skip = skip || (locked && self.herd.awareness.is_none());
        // The hunter relationship (a setting): a trusted or friendly
        // animal is not alarmed by the sight or smell of him.
        let calm = c.tame()
            || self
                .herd
                .trust
                .as_deref()
                .is_some_and(|t| t.calm_toward(i, c, head_y));
        let dist = ((c.pos[0] - pos[0]).powi(2) + (c.pos[2] - pos[2]).powi(2)).sqrt();
        let noticed = if skip || calm {
            None
        } else {
            self.notice_from(area, i, false, pos, head_y)
        };
        Sense {
            noticed,
            locked,
            calm,
            pos,
            head_y,
            dist,
        }
    }

    /// The original's detection values for character `i`: the result (below
    /// 1: it notices the hunter), and its sight and smell parts. `None`:
    /// the hunter is out of range. `plain` leaves the stealth crouch out,
    /// taking the hunter as standing.
    #[cfg(test)]
    pub(super) fn notice(&mut self, area: &Area, i: usize, plain: bool) -> Option<(f32, f32, f32)> {
        let p = &self.player;
        let (ppos, head_y) = ([p.x, p.y, p.z], p.head_y);
        self.notice_from(area, i, plain, ppos, head_y)
    }

    /// [`Self::notice`] for a hunter at `ppos` with his head `head_y` up.
    pub(super) fn notice_from(
        &mut self,
        area: &Area,
        i: usize,
        plain: bool,
        ppos: [f32; 3],
        head_y: f32,
    ) -> Option<(f32, f32, f32)> {
        let wlook = self.wind.nv();
        let kmask = if self.opts.camo { 1.5 } else { 1.0 };
        let kscent = if self.opts.scent { 1.5 } else { 1.0 };
        // Crouched (`kstand`'s test) with stealth crouch on.
        let stealthy = !plain && self.opts.stealth && head_y <= 180.0;
        let c = &self.herd.chars[i];
        let sp = self.herd.species.get(c.ctype)?;
        let mut rlook = [ppos[0] - c.pos[0], ppos[1] - c.pos[1], ppos[2] - c.pos[2]];
        let rl = (rlook[0] * rlook[0] + rlook[1] * rlook[1] + rlook[2] * rlook[2]).sqrt();
        let mut kr = rl / 256.0 / (32.0 + self.opts.view_r as f32 / 2.0);
        if rl > 0.0 {
            rlook = [rlook[0] / rl, rlook[1] / rl, rlook[2] / rl];
        }
        kr *= 2.5 / (1.5 + self.opts.opt_sens as f32 / 128.0);
        kr /= self.opts.notice_k.clamp(0.1, 1.0);
        if kr > 3.0 {
            return None;
        }
        let kwind = (wlook[0] * rlook[0] + wlook[2] * rlook[2]) * self.wind.speed / 10.0;
        let klook = -(c.lookx * rlook[0] + c.lookz * rlook[2]);
        let kstand = if plain || head_y > 180.0 { 0.7 } else { 1.2 };

        let mut k_look = kr * ((klook + 3.0) / 3.0) * kstand * kmask;
        if klook > 0.3 {
            k_look *= 2.0;
        }
        if klook > 0.8 {
            k_look *= 2.0;
        }
        k_look /= sp.info.look_k.max(1e-3);
        // A script's sight and smell factors (1: the game's).
        let [sight, smell, _] = c.senses();
        k_look /= sight.max(1e-3);
        // Creature behavior's sight and smell (a setting).
        let senses = self.herd.senses(c.ctype);
        k_look = senses.sight_k(k_look, rl);
        let eye = [c.pos[0], c.pos[1] + 220.0, c.pos[2]];
        if k_look < 1.0 {
            let (blocked, n) = trace_look(area, eye, [ppos[0], ppos[1] + head_y / 2.0, ppos[2]]);
            self.objects_on_look = n;
            if blocked {
                k_look *= 1.3;
            }
        }
        if k_look < 1.0 {
            let (blocked, n) = trace_look(area, eye, [ppos[0], ppos[1] + head_y, ppos[2]]);
            self.objects_on_look = n;
            if blocked {
                k_look = 2.0;
            }
        }
        k_look *= 1.0 + self.objects_on_look as f32 / 6.0;
        if stealthy {
            k_look *= 2.0;
        }

        let mut k_smell = kr * ((kwind + 2.0) / 2.0) * ((klook + 3.0) / 3.0) * kscent;
        if kwind > 0.0 {
            k_smell *= 2.0;
        }
        k_smell /= sp.info.smell_k.max(1e-3);
        k_smell /= smell.max(1e-3);
        k_smell = senses.smell_k(k_smell, rl);
        // The hunter relationship: a hostile animal notices him sooner.
        if self.herd.trust.as_deref().is_some_and(|t| t.hostile(i)) {
            k_look *= 0.5;
            k_smell *= 0.5;
        }

        let k_res = k_look.min(k_smell);
        Some((
            if k_res < 1.0 { k_res.min(kr) } else { k_res },
            k_look,
            k_smell,
        ))
    }

    /// `ScanLifeForms`: the nearest visible animal close to the view centre.
    /// Whether `c` is one of the hunted species: in Modder's Edition data,
    /// picked by its resolved menu identity. Legacy tables without explicit
    /// identity retain their radar/call rules; original data uses AI (`TargetDino`).
    pub fn is_target(&self, c: &crate::dino::Character) -> bool {
        let Some(sp) = self.herd.species.get(c.ctype) else {
            return false;
        };
        if sp.tuning.menu_slot.is_some() {
            return self
                .call_bit(c)
                .is_some_and(|b| self.opts.targets.has(b as usize));
        }
        sp.tuning.radar.unwrap_or_else(|| {
            self.call_bit(c)
                .is_some_and(|b| self.opts.targets.has(b as usize))
        })
    }

    /// The target bit (call id) `c` is picked by: `10 + callNo` in Modder's
    /// Edition data, its AI in the original's. `None` for a dialect ambient,
    /// flyer or fish: its `callNo` is 0 when not given, which would make it
    /// the first menu animal (green on the radar when that one is hunted).
    pub fn call_bit(&self, c: &crate::dino::Character) -> Option<i32> {
        self.species_call(c.ctype)
    }

    /// [`Self::call_bit`] of species `s`.
    pub fn species_call(&self, s: usize) -> Option<i32> {
        let sp = self.herd.species.get(s)?;
        if let Some(slot) = sp.tuning.menu_slot {
            return (slot >= 0).then_some(10 + slot);
        }
        match &sp.mee {
            Some(m) if (10..=29).contains(&m.ai) => Some(10 + m.call_no),
            Some(_) => None,
            None => Some(sp.info.ai),
        }
    }

    /// A huntable animal (a menu animal, picked or not), not an ambient,
    /// flyer or fish.
    /// Whether `c` lives in the water (the dialect's fish and Mosasaurus
    /// AIs): never a radar target of its own accord.
    pub fn is_swimmer(&self, c: &crate::dino::Character) -> bool {
        self.herd
            .species
            .get(c.ctype)
            .and_then(|s| s.mee.as_ref())
            .is_some_and(|m| crate::dino::mee::is_fish(m.ai))
    }

    /// The menu's animals picked for this hunt (species indices; a skin
    /// variant counts as its parent, so it is left out).
    pub fn picked_species(&self) -> Vec<usize> {
        (0..self.herd.species.len())
            .filter(|&i| {
                let sp = &self.herd.species[i];
                let c = Character {
                    ctype: i,
                    ai: sp.info.ai,
                    ..Default::default()
                };
                sp.variant.is_none()
                    && (self.is_huntable(&c) || sp.tuning.menu_slot.is_some_and(|s| s >= 0))
                    && self
                        .call_bit(&c)
                        .is_some_and(|b| self.opts.targets.has(b as usize))
            })
            .collect()
    }

    /// Ambient wildlife or an aquatic animal (docs/SPECIES-VARIANTS.md
    /// P12): the Field Guide finds it by a sighting or a kill, as the
    /// record keeps them.
    pub fn is_wild(&self, c: &crate::dino::Character) -> bool {
        let ai = match self.herd.species.get(c.ctype).and_then(|s| s.mee.as_ref()) {
            Some(m) => m.ai,
            None => c.ai,
        };
        matches!(ai, 1..=9 | 30..=34)
    }

    pub fn is_huntable(&self, c: &crate::dino::Character) -> bool {
        match self.herd.species.get(c.ctype).and_then(|s| s.mee.as_ref()) {
            Some(m) => (10..=29).contains(&m.ai),
            None => c.ai >= 10,
        }
    }
}

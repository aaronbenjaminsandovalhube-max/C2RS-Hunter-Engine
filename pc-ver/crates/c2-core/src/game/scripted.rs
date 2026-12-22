//! What a frontend's script mods do to a hunt beyond reading it (c2-pc's
//! `lua` feature). Nothing here runs unless a script mod asks.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

use super::{GameEvent, Hunt};
use crate::area::Area;
use crate::dino::control::{self, Clip};
use crate::dino::{find_vector_alpha, hunt, DinoEvent};

impl Hunt {
    /// Adds a character of species `ctype` on the ground at (`x`, `z`),
    /// facing `alpha` (radians, the characters' convention). Its index, or
    /// `None` when the species cannot be added (no model, a cap), as
    /// [`crate::dino::Herd`] places the game's own.
    pub fn add_character(
        &mut self,
        area: &Area,
        ctype: usize,
        x: f32,
        z: f32,
        alpha: f32,
    ) -> Option<usize> {
        let y = area.land_height(x, z);
        if !self
            .herd
            .spawn(ctype, [x, y, z], &mut self.rng, self.opts.opt_agres)
        {
            return None;
        }
        let index = self.herd.chars.len() - 1;
        let c = &mut self.herd.chars[index];
        c.alpha = alpha;
        c.tgalpha = alpha;
        c.lookx = alpha.cos();
        c.lookz = alpha.sin();
        self.herd.uid_of(index);
        Some(index)
    }

    /// Ms before the hunter can call again.
    pub fn call_cooldown(&self) -> i32 {
        self.call_lock
    }

    pub fn set_call_cooldown(&mut self, ms: i32) {
        self.call_lock = ms.max(0);
    }

    /// Character `index` takes `damage` health as from a shot: unless
    /// `calm` it is alarmed (and knows of the hunter), if `bleed` it
    /// bleeds; at no health left it dies, the hunter's kill (scored, the
    /// ship called) when `by_hunter`, else no one's
    /// ([`Self::kill_character`]). Whether it died.
    pub fn hurt_character(
        &mut self,
        area: &Area,
        index: usize,
        damage: i32,
        calm: bool,
        bleed: bool,
        by_hunter: bool,
    ) -> bool {
        let Some(c) = self.herd.chars.get_mut(index).filter(|c| c.health > 0) else {
            return false;
        };
        if c.health <= damage {
            if by_hunter {
                self.debug_bag(area, index, &mut Vec::new());
                return true;
            }
            return self.kill_character(index);
        }
        c.health -= damage.max(0);
        if !calm {
            let blood = c.blood_ttime;
            let dialect = self
                .herd
                .species
                .get(c.ctype)
                .is_some_and(|s| s.mee.is_some());
            super::combat::wound(c, dialect);
            if let Some(sp) = self.herd.species.get(c.ctype) {
                crate::dino::interrupt_eating(c, sp);
            }
            if !bleed {
                c.blood_ttime = blood;
            }
        } else if bleed {
            c.blood_ttime += 90000;
        }
        false
    }

    /// Character `index` notices danger for `ms`: it flees or attacks, as
    /// its species does.
    pub fn alarm_character(&mut self, index: usize, ms: i32) {
        if let Some(c) = self.herd.chars.get_mut(index) {
            c.aware_hunter = true;
            c.told = Some(crate::dino::control::Told::Script);
            c.afraid_time = ms.max(0);
            if c.ai != crate::dino::ai::TREX || c.state == 0 {
                c.state = 2;
            }
        }
    }

    /// Kills character `index` outright, as no one's kill: no trophy, score
    /// or drop ship; its AI plays its death and leaves a body. False when
    /// it was not alive.
    pub fn kill_character(&mut self, index: usize) -> bool {
        match self.herd.chars.get_mut(index) {
            Some(c) if c.health > 0 => {
                c.health = 0;
                true
            }
            _ => false,
        }
    }

    /// Whether character `index`'s strike on the hunter is held back: a
    /// script made it tame, or its species' kill radius is 0.
    pub(super) fn spared(&self, index: usize) -> bool {
        self.herd.chars.get(index).is_some_and(|c| {
            c.tame()
                || self
                    .herd
                    .species
                    .get(c.ctype)
                    .is_some_and(|s| s.tuning.kill_radius == Some(0.0))
        })
    }

    /// Plays character `index`'s current animation on by `dt` ms (a
    /// script's `c:animate`, for characters whose AI is off). Whether it
    /// wrapped around.
    pub fn animate_character(&mut self, index: usize, dt: i32) -> bool {
        let Some(c) = self.herd.chars.get_mut(index) else {
            return false;
        };
        let len = self
            .herd
            .species
            .get(c.ctype)
            .map_or(1, |s| s.time(c.phase))
            .max(1);
        c.pp_morph_time = c.pp_morph_time.saturating_add(dt.max(0));
        let t = c.ftime + dt.max(0);
        c.ftime = t % len;
        t >= len
    }

    /// Character `index` plays its sound `sound` where it stands, on the
    /// next tick. False when its model has no such sound.
    pub fn character_sound(&mut self, index: usize, sound: usize) -> bool {
        let Some(c) = self.herd.chars.get(index) else {
            return false;
        };
        if self
            .herd
            .species
            .get(c.ctype)
            .is_none_or(|s| sound >= s.sounds)
        {
            return false;
        }
        self.queued.push(GameEvent::Dino(DinoEvent::Sound {
            index,
            sound,
            pos: c.pos,
        }));
        true
    }

    /// A new walk target for character `index` within `r`, picked as its
    /// AI picks one (no steep slope, objects or water); where it is.
    pub fn wander(&mut self, area: &Area, index: usize, r: f32) -> Option<(f32, f32)> {
        let c = self.herd.chars.get_mut(index).filter(|c| c.health > 0)?;
        c.set_new_target_place(area, &mut self.rng, r);
        c.tgtime = 0;
        Some((c.tgx, c.tgz))
    }

    /// Character `index` turns to (`x`, `z`) and plays its attack, when
    /// the point is within its reach plus `extra` (or with `force`).
    /// Whether it was.
    fn strike_at(&mut self, index: usize, x: f32, z: f32, extra: f32, force: bool) -> bool {
        let (chars, species) = (&mut self.herd.chars, &self.herd.species);
        let Some(c) = chars.get_mut(index).filter(|c| c.health > 0) else {
            return false;
        };
        let Some(sp) = species.get(c.ctype) else {
            return false;
        };
        let (dx, dz) = (x - c.pos[0], z - c.pos[2]);
        if !force && (dx * dx + dz * dz).sqrt() > control::reach(c, sp) + extra {
            return false;
        }
        c.alpha = find_vector_alpha(dx, dz);
        c.tgalpha = c.alpha;
        c.lookx = c.alpha.cos();
        c.lookz = c.alpha.sin();
        if let Some(phase) = control::clip(c, sp, Clip::Attack) {
            control::play(c, phase);
        }
        true
    }

    /// A script's attack on the hunter (`c:attackHunter`): within its reach
    /// of him (anywhere with `force`) character `index` turns to him and
    /// plays its attack. Whether it reached him; the kill is
    /// [`Self::creature_kills_hunter`], once the frontend's rules allow it.
    pub fn creature_attack(&mut self, index: usize, force: bool) -> bool {
        if self.health <= 0 || self.death.is_some() || self.opts.observer {
            return false;
        }
        let (x, z) = (self.player.x, self.player.z);
        self.strike_at(index, x, z, 0.0, force)
    }

    /// The hunter dies to character `index` (`AddDeadBody`), as when its
    /// AI's strike reaches him. The frontend asked its own rules first, so
    /// no hook is asked here.
    pub fn creature_kills_hunter(&mut self, area: &Area, index: usize) {
        let hooks = self.hooks.take();
        let mut out = Vec::new();
        self.kill_hunter(area, Some(index), hunt::EAT, true, &mut out);
        self.hooks = hooks;
        self.queued.extend(out);
    }

    /// A script's bite (`c:bite`): character `index` turns to `victim` and
    /// plays its attack. Whether the victim was within reach of its mouth
    /// (the damage is the frontend's, through [`Self::hurt_character`]).
    pub fn creature_bite(&mut self, index: usize, victim: usize) -> bool {
        let Some(v) = self.herd.chars.get(victim).filter(|v| v.health > 0) else {
            return false;
        };
        let body = self
            .herd
            .species
            .get(v.ctype)
            .map_or(0.0, |s| s.info.radius * v.scale);
        let (x, z) = (v.pos[0], v.pos[2]);
        index != victim && self.strike_at(index, x, z, body, false)
    }

    /// A script's jump (`c:jump`): character `index` plays its jump; with
    /// its AI off it leaps forward at its leaping speed while the clip
    /// lasts. False when its species has no jump.
    pub fn creature_jump(&mut self, index: usize) -> bool {
        let (chars, species) = (&mut self.herd.chars, &self.herd.species);
        let Some(c) = chars.get_mut(index).filter(|c| c.health > 0) else {
            return false;
        };
        let Some(sp) = species.get(c.ctype) else {
            return false;
        };
        let Some(phase) = control::clip(c, sp, Clip::Jump) else {
            return false;
        };
        control::play(c, phase);
        if !c.ai_on() {
            let leap = (sp.time(phase), control::leap_speed(c, sp));
            c.control_mut().leap = Some(leap);
        }
        true
    }

    /// A script's roar (`c:roar`): character `index` plays its roar and its
    /// sound while its AI pauses, turning to `face`; a species without a
    /// roar calls out with its model's first sound. False when it has
    /// neither.
    pub fn creature_roar(&mut self, index: usize, face: Option<[f32; 2]>) -> bool {
        let (chars, species) = (&mut self.herd.chars, &self.herd.species);
        let Some(c) = chars.get_mut(index).filter(|c| c.health > 0) else {
            return false;
        };
        let Some(sp) = species.get(c.ctype) else {
            return false;
        };
        let sound = match control::clip(c, sp, Clip::Roar) {
            Some(phase) => {
                control::play(c, phase);
                let k = c.control_mut();
                k.hold = sp.time(phase);
                k.face = face;
                sp.anifx
                    .get(crate::dino::anim(sp.anims(), phase))
                    .and_then(|&s| usize::try_from(s).ok())
            }
            None if sp.sounds > 0 => Some(0),
            None => return false,
        };
        if let Some(sound) = sound {
            self.character_sound(index, sound);
        }
        true
    }
}

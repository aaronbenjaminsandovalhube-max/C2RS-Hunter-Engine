//! What a frontend's script mods do to a hunt beyond reading it (c2-pc's
//! `lua` feature). Nothing here runs unless a script mod asks.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

use super::Hunt;
use crate::area::Area;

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
}

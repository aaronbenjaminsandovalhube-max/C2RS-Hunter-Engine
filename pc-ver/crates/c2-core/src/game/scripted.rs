//! What a frontend's script mods do to a hunt beyond reading it (c2-pc's
//! `lua` feature). Nothing here runs unless a script mod asks.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;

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

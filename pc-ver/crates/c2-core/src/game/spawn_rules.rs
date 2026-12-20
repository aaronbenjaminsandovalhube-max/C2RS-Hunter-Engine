//! An instance's spawn rules (`_RULES.TXT`, not in the original game; see
//! [`c2_formats::rules`]), applied once the area is populated: at most so
//! many of the picked animals on a map, and extra unpicked ones of a kind
//! placed at random.

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

use super::Hunt;
use crate::area::Area;
use crate::dino::eco::Spawn;
pub use crate::dino::index_named;
use crate::dino::{ai, Character, Species};
use c2_formats::rules::Rules;

/// Tries per animal before giving up on a crowded or watery map.
const TRIES: u32 = 2048;

/// The species called `name` (`Raptor #2`: the second one so named).
pub fn species_named(species: &[Species], name: &str) -> Option<usize> {
    index_named(species.iter().map(|s| s.info.name.as_str()), name)
}

impl Hunt {
    /// Applies `rules` for the map named `stem` (`area3`, a `.c2map`'s):
    /// the picked animals capped, then the extra ones placed anywhere on
    /// the map at least 40 cells from the hunter. Returns how many extra
    /// animals were placed. Call right after placing the animals (before
    /// the first tick); survival and the trophy room leave it out.
    pub fn apply_spawn_rules(&mut self, area: &Area, rules: &Rules, stem: &str) -> usize {
        if let Some(max) = rules.max_huntable(stem) {
            let picked: Vec<bool> = (0..self.herd.species.len())
                .map(|ctype| {
                    let c = Character {
                        ctype,
                        ai: self.herd.species[ctype].runs_as(),
                        ..Default::default()
                    };
                    self.is_target(&c)
                })
                .collect();
            self.herd
                .cap_population(max as usize, |ct| picked.get(ct).copied().unwrap_or(false));
        }
        let mut placed = 0;
        let secrets: Vec<(usize, u32)> = rules
            .secrets_on(stem)
            .filter_map(|s| {
                let ct = species_named(&self.herd.species, &s.name);
                #[cfg(feature = "std")]
                if ct.is_none() {
                    tracing::warn!(animal = %s.name, "rules: no such animal in this game");
                }
                Some((ct?, s.count))
            })
            .collect();
        for (ctype, count) in secrets {
            placed += self.place_extra(area, ctype, count);
        }
        placed
    }

    /// Up to `count` animals of `ctype` at random spots: anywhere the
    /// original's main population may stand (`PlaceCharacters`), at least
    /// 40 cells from the hunter.
    fn place_extra(&mut self, area: &Area, ctype: usize, count: u32) -> usize {
        let (px, pz) = (self.player.x, self.player.z);
        let opt_agres = self.opts.opt_agres;
        let mut placed = 0;
        let mut tries = 0;
        while placed < count as usize && tries < TRIES * count {
            tries += 1;
            let mut p = [
                512.0 * 256.0 + (self.rng.si_rand(50 * 256) * 10) as f32,
                0.0,
                512.0 * 256.0 + (self.rng.si_rand(50 * 256) * 10) as f32,
            ];
            p[1] = area.land_height(p[0], p[2]);
            // A fish or wader only where its kind can be (`Herd::spot_blocked`).
            if !self
                .herd
                .hunter_clear(Spawn::Extra, Some(ctype), &p, (px, pz))
                || self.herd.spot_blocked(area, ctype, &mut p)
                || !self.herd.eco_spot(ctype, &p, &mut self.rng)
            {
                continue;
            }
            self.herd.swim_height(area, ctype, &mut p);
            if !self.herd.spawn(ctype, p, &mut self.rng, opt_agres) {
                // No model (or an AI not implemented): none will spawn.
                break;
            }
            if let Some(c) = self.herd.chars.last_mut() {
                if matches!(c.ai, ai::DIMET | ai::PTERA) {
                    c.pos[1] += 2048.0;
                }
            }
            placed += 1;
        }
        placed
    }

    /// Puts one animal of `ctype` at the chosen spot `p` (x, z used; the
    /// height is taken from the ground) if its kind can stand there.
    /// Returns its index in `herd.chars`. The benchmark's cast: no hunter
    /// distance or ecosystem rule applies, the spot is chosen by the caller.
    pub fn cast_at(&mut self, area: &Area, ctype: usize, p: [f32; 2]) -> Option<usize> {
        let mut p = [p[0], area.land_height(p[0], p[1]), p[1]];
        if self.herd.spot_blocked(area, ctype, &mut p) {
            return None;
        }
        self.herd.swim_height(area, ctype, &mut p);
        let opt_agres = self.opts.opt_agres;
        let before = self.herd.chars.len();
        if !self.herd.spawn(ctype, p, &mut self.rng, opt_agres) || self.herd.chars.len() == before {
            return None;
        }
        Some(self.herd.chars.len() - 1)
    }

    /// Moves the animal at `index` to the chosen spot `p` (x, z) if its
    /// kind can stand there. The benchmark keeps its cast in view with it.
    pub fn recast_to(&mut self, area: &Area, index: usize, p: [f32; 2]) -> bool {
        let Some(ctype) = self.herd.chars.get(index).map(|c| c.ctype) else {
            return false;
        };
        let mut q = [p[0], area.land_height(p[0], p[1]), p[1]];
        if self.herd.spot_blocked(area, ctype, &mut q) {
            return false;
        }
        self.herd.swim_height(area, ctype, &mut q);
        if let Some(c) = self.herd.chars.get_mut(index) {
            c.pos = q;
            if matches!(c.ai, ai::DIMET | ai::PTERA) {
                c.pos[1] += 2048.0;
            }
        }
        true
    }
}

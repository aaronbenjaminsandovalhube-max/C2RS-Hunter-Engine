//! Wave animal placement and initialization.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;

use super::options::WAVE_HEALTH;
use super::tuning;
use crate::area::Area;
use crate::dino::{find_vector_alpha, Character};
use crate::game::Hunt;
use crate::rng::MsRand;

impl Hunt {
    /// One animal of wave `n` at a random spot in the box `[x, z, half x,
    /// half z]`, coming straight for the hunter: a few spots are tried for
    /// ground flat enough and clear of big objects, else the last is used.
    pub(super) fn spawn_in_box(&mut self, area: &Area, ctype: usize, n: u32, b: [f32; 4]) {
        let r = |rng: &mut MsRand, h: f32| (rng.r_rand(20000) as f32 / 10000.0 - 1.0) * h;
        let mut p = (b[0], b[1]);
        for _ in 0..tuning::SPAWN_TRIES {
            p = (b[0] + r(&mut self.rng, b[2]), b[1] + r(&mut self.rng, b[3]));
            let mut v = [p.0, 0.0, p.1];
            if !crate::dino::check_place_collision_survival(area, &mut v) {
                break;
            }
        }
        self.add_wave_animal(area, ctype, n, p);
    }

    fn add_wave_animal(&mut self, area: &Area, ctype: usize, n: u32, (x, z): (f32, f32)) {
        let Some(ctype) = self.herd.select_variant(ctype, &mut self.rng) else {
            return;
        };
        let Some(sp) = self.herd.species.get(ctype) else {
            return;
        };
        let (hx, hz) = (self.player.x, self.player.z);
        let mut c = Character {
            ctype,
            alpha: find_vector_alpha(hx - x, hz - z),
            pos: [x, area.land_height(x, z), z],
            ..Default::default()
        };
        c.reset(sp, &mut self.rng, self.opts.opt_agres);
        let classic_hunter = self
            .survival
            .as_ref()
            .is_some_and(|s| s.opts.classic_hunter);
        // Classic's shotgun hits three times as hard: each animal keeps its
        // own health, up to the strongest of the fixed list's.
        let most = if classic_hunter {
            tuning::WAVE_HEALTH
        } else {
            WAVE_HEALTH
        };
        c.health = c.health.clamp(1, most);
        c.wave = n;
        c.state = 2;
        c.afraid_time = tuning::ALERT_MS;
        c.direct_wave = true;
        c.aware_hunter = true;
        (c.tgx, c.tgz) = (hx, hz);
        self.herd.chars.push(c);
    }
}

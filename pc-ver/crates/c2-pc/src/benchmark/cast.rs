//! The animals in view: a herd chosen for the map, put ahead of the hunter
//! at the start and put back ahead of him every few seconds, because a
//! walking hunter leaves them behind. They run their normal AI.

use c2_core::dino::ai;
use c2_core::CELL;

use crate::hunt_view::bench_hooks::Kind;
use crate::hunt_view::HuntView;

/// Animals cast.
pub const COUNT: usize = 7;
/// Seconds between the casts that keep them in view.
pub const RECAST_S: f32 = 8.0;
/// Nearest and farthest a spot ahead is, in cells.
const NEAR: f32 = 15.0;
const FAR: f32 = 55.0;
/// An animal counts as in view within this many degrees of the heading, and
/// this far.
const HALF_VIEW: f32 = 40f32.to_radians();
const SEEN_FAR: f32 = 80.0;
const SEEN_NEAR: f32 = 6.0;

/// A small deterministic generator (the run must not depend on the clock).
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed | 1)
    }

    /// 0..1.
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
}

fn predator(ai: i32) -> bool {
    matches!(ai, ai::ALLO | ai::VELO | ai::SPINO | ai::CERAT | ai::TREX)
}

/// The species (`ctype`) of the cast, `n` of them: the two heaviest of the
/// kinds that do not hunt the hunter, then smaller ones round and round.
/// Huntable kinds only (AI 10 and up), else whatever there is.
pub fn roster(kinds: &[Kind], n: usize) -> Vec<usize> {
    let mut pool: Vec<Kind> = kinds.iter().copied().filter(|k| k.ai >= 10).collect();
    if pool.is_empty() {
        pool = kinds.to_vec();
    }
    if pool.iter().filter(|k| !predator(k.ai)).count() >= 2 {
        pool.retain(|k| !predator(k.ai));
    }
    pool.sort_by(|a, b| b.mass.total_cmp(&a.mass).then(a.ctype.cmp(&b.ctype)));
    if pool.is_empty() || n == 0 {
        return Vec::new();
    }
    let large = pool.len().min(2);
    let small: Vec<usize> = pool[large..].iter().rev().map(|k| k.ctype).collect();
    let mut out: Vec<usize> = pool[..large].iter().map(|k| k.ctype).collect();
    let mut i = 0;
    while out.len() < n {
        if small.is_empty() {
            out.push(pool[i % large].ctype);
        } else {
            out.push(small[i % small.len()]);
        }
        i += 1;
    }
    out.truncate(n);
    out
}

/// A spot in the cone ahead of a hunter at (`hx`, `hz`) facing `alpha`.
pub fn spot_ahead(rng: &mut Rng, hx: f32, hz: f32, alpha: f32) -> [f32; 2] {
    let a = alpha + (rng.next() * 2.0 - 1.0) * (HALF_VIEW * 0.8);
    let d = (NEAR + rng.next() * (FAR - NEAR)) * CELL;
    [hx + a.sin() * d, hz - a.cos() * d]
}

/// Whether (`x`, `z`) is in the hunter's view cone.
pub fn in_view(hx: f32, hz: f32, alpha: f32, x: f32, z: f32) -> bool {
    let (dx, dz) = (x - hx, z - hz);
    let d = dx.hypot(dz) / CELL;
    if !(SEEN_NEAR..=SEEN_FAR).contains(&d) {
        return false;
    }
    let tau = std::f32::consts::TAU;
    let diff =
        (dx.atan2(-dz) - alpha + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI;
    diff.abs() <= HALF_VIEW
}

/// The cast of one segment.
pub struct Cast {
    /// Indexes into the hunt's herd.
    indices: Vec<usize>,
    rng: Rng,
    clock: f32,
    /// Animals put back ahead of the hunter, in all.
    pub recasts: u32,
}

impl Cast {
    /// Empties the hunt's herd and puts `n` animals ahead of the hunter.
    pub fn new(hv: &mut HuntView, seed: u32, n: usize) -> Self {
        hv.bench_clear_herd();
        let mut cast = Cast {
            indices: Vec::new(),
            rng: Rng::new(seed),
            clock: 0.0,
            recasts: 0,
        };
        let (hx, hz, alpha) = hv.bench_hunter();
        for ctype in roster(&hv.bench_kinds(), n) {
            for _ in 0..80 {
                let at = spot_ahead(&mut cast.rng, hx, hz, alpha);
                if let Some(i) = hv.bench_cast(ctype, at) {
                    cast.indices.push(i);
                    break;
                }
            }
        }
        cast
    }

    /// Animals placed.
    pub fn len(&self) -> usize {
        self.indices.len()
    }

    /// Animals alive in the hunter's view cone.
    pub fn in_view(&self, hv: &HuntView) -> u32 {
        let (hx, hz, alpha) = hv.bench_hunter();
        let all = hv.bench_animals();
        self.indices
            .iter()
            .filter_map(|&i| all.get(i))
            .filter(|a| a.alive && in_view(hx, hz, alpha, a.x, a.z))
            .count() as u32
    }

    /// `dt` seconds on: every `RECAST_S` the ones out of view are put back
    /// ahead of the hunter.
    pub fn tick(&mut self, hv: &mut HuntView, dt: f32) {
        self.clock += dt;
        if self.clock < RECAST_S {
            return;
        }
        self.clock = 0.0;
        let (hx, hz, alpha) = hv.bench_hunter();
        let all = hv.bench_animals();
        for &i in &self.indices {
            let Some(a) = all.get(i) else { continue };
            if !a.alive || in_view(hx, hz, alpha, a.x, a.z) {
                continue;
            }
            for _ in 0..40 {
                let at = spot_ahead(&mut self.rng, hx, hz, alpha);
                if hv.bench_recast(i, at) {
                    self.recasts += 1;
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(ctype: usize, ai: i32, mass: f32) -> Kind {
        Kind { ctype, ai, mass }
    }

    #[test]
    fn the_roster_leads_with_the_two_heaviest_grazers() {
        let kinds = [
            kind(0, ai::PARA, 500.0),
            kind(1, ai::STEGO, 3000.0),
            kind(2, ai::ANKY, 2500.0),
            kind(3, ai::TREX, 9000.0),
            kind(4, ai::CHASM, 800.0),
            kind(5, 3, 20.0),
        ];
        let r = roster(&kinds, 7);
        assert_eq!(r.len(), 7);
        assert_eq!(&r[..2], &[1, 2]);
        assert!(!r.contains(&3), "no hunter of the hunter");
        assert!(!r.contains(&5), "huntable kinds only");
        assert_eq!(roster(&kinds, 7), r, "the same each time");
    }

    #[test]
    fn a_roster_falls_back_to_what_there_is() {
        let only = [kind(9, ai::TREX, 9000.0)];
        assert_eq!(roster(&only, 3), vec![9, 9, 9]);
        assert!(roster(&[], 3).is_empty());
    }

    #[test]
    fn spots_ahead_are_in_the_cone_and_repeatable() {
        let (hx, hz, alpha) = (50_000.0, 60_000.0, 1.0);
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        for _ in 0..200 {
            let s = spot_ahead(&mut a, hx, hz, alpha);
            assert_eq!(s, spot_ahead(&mut b, hx, hz, alpha));
            assert!(in_view(hx, hz, alpha, s[0], s[1]), "{s:?}");
        }
    }

    #[test]
    fn behind_and_far_are_out_of_view() {
        assert!(!in_view(0.0, 0.0, 0.0, 0.0, 50.0 * CELL), "behind");
        assert!(!in_view(0.0, 0.0, 0.0, 0.0, -300.0 * CELL), "too far");
        assert!(!in_view(0.0, 0.0, 0.0, 1.0 * CELL, -2.0 * CELL), "too near");
        assert!(in_view(0.0, 0.0, 0.0, 0.0, -50.0 * CELL));
    }
}

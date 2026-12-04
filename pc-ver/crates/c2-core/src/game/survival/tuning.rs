//! Survival's tuning: the fixed wave list, and the numbers its wave
//! animals, Classic's hunter and his shotgun go by.
//!
//! Direct waves ([`super::SurvivalOptions::direct_waves`]): wave animals
//! come hunting and never calm down, keep the hunter as their target every
//! step and never give up however far; they skip collision checks, so
//! nothing on the ground holds them up (they go through trees, rocks and
//! slopes); they leave no blood trail, and their bodies sink after 4 s and
//! are gone at 12 s ([`crate::dino::SINK_AFTER_MS`], [`crate::dino::SUNK_MS`]).
//!
//! Classic's hunter ([`super::SurvivalOptions::classic_hunter`]) starts on
//! the ravine's spot with its view, the shotgun already in hand; he cannot
//! jump and sees a narrower field of view; shots spend no shells, spread a
//! quarter as much, hit three times as hard, do not sway, and only animals
//! stop them.

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

/// The list's animals (name, model file), in [`WAVES`]' numbering:
/// Chasmosaurus, Allosaurus, Velociraptor, Spinosaurus, Ceratosaurus.
pub(super) const CAST: [(&str, &str); 5] = [
    ("chasmosaurus", "chasmosa.car"),
    ("allosaurus", "allo.car"),
    ("velociraptor", "velo2.car"),
    ("spinosaurus", "spino.car"),
    ("ceratosaurus", "cerato1.car"),
];

const C: u8 = 0;
const A: u8 = 1;
const R: u8 = 2;
const S: u8 = 3;
const CE: u8 = 4;

/// Waves 1 to 20, each animal in the order it is placed ([`CAST`]
/// numbers); every later wave is the last.
const WAVES: [&[u8]; 20] = [
    &[C, C],
    &[C, C, C],
    &[C, C, A],
    &[C, C, A, A],
    &[C, C, A, R],
    &[C, C, A, A, R],
    &[C, C, A, A, R, R],
    &[C, A, A, A, R, R],
    &[C, A, A, S],
    &[C, A, A, S, R],
    &[C, A, A, S, R, R],
    &[C, R, R, S, S],
    &[CE, CE],
    &[A, A, A, S, CE],
    &[R, R, R, R, R, R],
    &[C, A, R, S, CE],
    &[C, C, R, R, CE, CE],
    &[A, A, R, R, S, S],
    &[A, A, A, A, A, A],
    &[C, A, R, R, S, S, CE, A],
];

/// Wave `n` (from 1) of the list: the character types of `cast` (an
/// animal not loaded is left out), at most `cap`.
pub(super) fn wave(n: u32, cast: &[Option<usize>; 5], cap: usize) -> Vec<usize> {
    let i = (n.max(1) as usize - 1).min(WAVES.len() - 1);
    WAVES[i]
        .iter()
        .filter_map(|&k| cast[usize::from(k)])
        .take(cap)
        .collect()
}

/// A wave animal is alert this long (ms; 10,000 s: it never calms down).
pub const ALERT_MS: i32 = 10_000_000;
/// Random spots tried in the box for a wave animal; the last one is taken
/// if none is good.
pub(super) const SPAWN_TRIES: usize = 33;
/// A wave animal's health at most when Classic's shotgun hits harder
/// ([`DAMAGE_K`]): about the strongest list animal's, the Ceratosaurus.
/// Below it, each animal keeps its own.
pub const WAVE_HEALTH: i32 = 18;

/// Classic's hunter's view on the ravine's spot ([`super::Arena::ravine`]):
/// yaw and pitch (rad; a positive pitch looks down).
pub const HUNTER_ALPHA: f32 = -14.8125 * core::f32::consts::PI / 180.0;
pub const HUNTER_BETA: f32 = 6.5625 * core::f32::consts::PI / 180.0;
/// The field of view's angle is this share of the usual.
pub const FOV_K: f32 = 0.72;
/// A shot's spread is this share of the usual (0.0064 for 0.0256).
pub const SPREAD_K: f32 = 0.25;
/// Each pellet does this many times its weapon's power.
pub const DAMAGE_K: f32 = 3.0;
/// The aim's sway is held at its least (`shakel`, as when just drawn).
pub const SWAY: f32 = 0.2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_has_twenty_waves_then_its_last_for_ever() {
        let cast = [Some(10), Some(11), Some(12), Some(13), Some(14)];
        assert_eq!(wave(1, &cast, 8), [10, 10]);
        assert_eq!(wave(3, &cast, 8), [10, 10, 11]);
        assert_eq!(wave(13, &cast, 8), [14, 14]);
        assert_eq!(wave(15, &cast, 8), [12; 6]);
        let last = [10, 11, 12, 12, 13, 13, 14, 11];
        assert_eq!(wave(20, &cast, 8), last);
        assert_eq!(wave(21, &cast, 8), last);
        assert_eq!(wave(500, &cast, 8), last);
        // Counted by animal (`1C 2A 2R 2S 1Ce` and so on).
        let count = |n: u32, k: usize| wave(n, &cast, 8).iter().filter(|&&t| t == 10 + k).count();
        assert_eq!([0, 1, 2, 3, 4].map(|k| count(8, k)), [1, 3, 2, 0, 0]);
        assert_eq!([0, 1, 2, 3, 4].map(|k| count(14, k)), [0, 3, 0, 1, 1]);
        assert_eq!([0, 1, 2, 3, 4].map(|k| count(19, k)), [0, 6, 0, 0, 0]);
    }

    #[test]
    fn animals_not_loaded_are_left_out_and_the_cap_holds() {
        let cast = [Some(3), None, Some(5), None, None];
        assert_eq!(wave(5, &cast, 8), [3, 3, 5]);
        assert!(wave(13, &cast, 8).is_empty());
        assert_eq!(wave(20, &[Some(1); 5], 6).len(), 6);
    }

    #[test]
    fn the_hunter_view_faces_the_ravine() {
        // Toward the spawn box's centre, within a degree.
        let a = super::super::Arena::ravine();
        assert!((a.hunter_alpha - HUNTER_ALPHA).abs() < 1.0f32.to_radians());
    }
}

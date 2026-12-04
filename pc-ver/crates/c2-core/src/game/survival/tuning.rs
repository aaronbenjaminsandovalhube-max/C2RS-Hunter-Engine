//! Survival's tuning: the numbers its wave animals, Classic's hunter and
//! his shotgun go by. The scripted waves are [`super::script`].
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
    fn the_hunter_view_faces_the_ravine() {
        // Toward the spawn box's centre, within a degree.
        let a = super::super::Arena::ravine();
        assert!((a.hunter_alpha - HUNTER_ALPHA).abs() < 1.0f32.to_radians());
    }
}

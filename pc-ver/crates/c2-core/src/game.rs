//! A hunt in progress: the hunter, the herd, weapons, wind and detection,
//! advanced in fixed ticks (`Hunt2.cpp: ProcessGame`).
//!
//! Sources: `ProcessShoot`, `HideWeapon` (Hunt2.cpp), the weapon state
//! machine in `DrawPostObjects`, `MakeShot`, `MakeNoise`, `CheckAfraid`,
//! `AnimateProcesses` (wind), `AddDeadBody`, `ProcessDemoMovement`.

mod ammo_kinds;
mod aquatic;
mod arms;
mod audio;
mod binoculars;
pub mod breath;
mod combat;
mod death;
mod events;
pub mod hardcore;
mod health_bar;
mod hooks;
mod hunt_record;
mod mee_weapon;
pub mod mission;
pub mod mission_hud;
mod observer;
mod options;
pub mod radar;
mod scripted;
mod scuba;
mod session;
mod spawn_rules;
mod state;
mod summary;
mod survival;
mod tally;
mod teleport;
mod trophies;
pub mod trophy_room;
mod update;
mod view;
mod weapon_actions;
mod weapon_info;
mod weapons;
mod wildlife;

pub use aquatic::{has_water, AquaticRoam, FAR_M as AQUATIC_FAR_M, NEAR_M as AQUATIC_NEAR_M};
pub use binoculars::{Outline, ADVANCED_BINOCULARS_SCORE};
pub use death::{death_cam_view, DeathCam, TRANSPORT_CANCELLED};
pub use events::{GameEvent, HuntKill, TrophyFate, KNIFE_WEAPON};
pub use hardcore::Hardcore;
pub use health_bar::{
    HealthBar, HealthBarRects, HEALTH_BAR_ALPHA, HEALTH_BAR_BACK, HEALTH_BAR_FULL,
};
pub use hooks::{Harm, Hook, Hooks, HuntTuning};
pub use hunt_record::{HuntEnd, HuntRecord, MissionEnd, MissionUnlock};
pub use mee_weapon::{Aqua, MeeWeapon};
pub use mission::{Fail, MissionPlan, MissionPlay, MissionResult};
pub use mission_hud::{HudView, MissionStatus};
pub use options::{
    validate_session, Aim, HuntInput, HuntOptions, SessionRefusal, MAX_CALL, SESSION_VIEW_R,
};
pub use scuba::SCUBA_SCORE;
pub use session::{Outcome, RESPAWN_SHIELD_MS};
pub use spawn_rules::{index_named, species_named};
pub use state::{Hunt, Wind, MAX_HEALTH};
pub use summary::{Death, Ending, Finished, HuntKind, HuntSummary, SummaryKill, Unbanked};
pub use survival::{
    classic_identity, dangerous, dangerous_ai, is_trex, price_species, roster, survival_area,
    survival_weapon, wave_budget, Arena, Survival, SurvivalKind, SurvivalOptions, WaveList,
    WaveSetup, WAVE_HEALTH,
};
pub use tally::Tally;
pub use teleport::{Teleport, COOLDOWN_MS as TELEPORT_COOLDOWN_MS, DELAY_MS as TELEPORT_DELAY_MS};
pub use view::LifeInfo;
pub use weapon_info::WeaponInfo;
pub use weapons::{weapon_anim, Bullet, WeaponAnims, WeaponState, Weapons};

#[cfg(test)]
mod tests;

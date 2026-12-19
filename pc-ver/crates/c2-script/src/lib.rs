//! Script mods: Lua 5.4 running the shared script API 1 of The Herbivores
//! Project (`Herbivores/api/script-api-1.json`), written for C2RS from
//! that file and the HD edition's public modding guide.
//!
//! - A script mod is a folder with `main.lua` and usually `mod.json`
//!   ([`ScriptMod`]). Nothing here runs unless the game makes a
//!   [`Runtime`] for at least one mod.
//! - Each mod runs in its own environment: no `io`, `os` only for the
//!   clock and dates, `load` only for text, `require` only of its own
//!   files (or another enabled mod's, by `@id/`), at most 3 seconds per
//!   call ([`runtime::WATCHDOG`]) and a memory limit for all mods together.
//!   An error is reported with the file and line, and stops that mod.
//! - Determinism: the game calls [`Runtime::tick`] on its 10 ms tick, and
//!   timers count that game time ([`runtime::TICK_MS`] a tick, nothing
//!   while paused); a timer fires on the tick its time is reached.
//!   `math.random` is seeded by the game ([`Config::seed`],
//!   [`Runtime::new_hunt`]).
//! - The game is a [`Host`]: it answers in the shared world frame, and the
//!   scripts reach it only during a call from it.

#[cfg(feature = "runtime")]
mod api;
#[cfg(test)]
#[cfg(feature = "runtime")]
mod api_coverage;
#[cfg(feature = "runtime")]
mod color;
#[cfg(feature = "runtime")]
mod event_data;
pub mod host;
#[cfg(feature = "runtime")]
mod hud;
#[cfg(feature = "runtime")]
mod hunt;
pub mod json;
#[cfg(feature = "runtime")]
mod keys;
pub mod manifest;
mod paths;
#[cfg(feature = "runtime")]
mod pattern;
#[cfg(feature = "runtime")]
pub mod runtime;
#[cfg(feature = "runtime")]
mod sandbox;
#[cfg(feature = "runtime")]
mod sound;
#[cfg(feature = "runtime")]
mod species;
#[cfg(feature = "runtime")]
mod weather;
#[cfg(feature = "runtime")]
mod world;

#[cfg(test)]
#[cfg(feature = "runtime")]
mod tests;
#[cfg(test)]
#[cfg(feature = "runtime")]
mod tests_world;

pub use host::{
    CreatureChange, CreatureInfo, FogVolume, GameInfo, Host, HudLook, HudPart, HuntChange,
    HuntInfo, HuntStats, MapWeather, PlayerChange, PlayerInfo, Rgb, Rules, ShipInfo, SoundPlay,
    SpeciesChange, SpeciesInfo, Stage, Strike, SurviveInfo, TickEvent, TrophyInfo, WaterInfo,
    WeatherDraw, WeatherValues, WindChange, WindInfo,
};
pub use manifest::{ScriptMod, EDITION, HD_API, SCRIPT_API};
#[cfg(feature = "runtime")]
pub use runtime::{Config, Kill, Line, Runtime};

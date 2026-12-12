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

mod api;
pub mod host;
mod hunt;
pub mod json;
pub mod manifest;
mod paths;
pub mod runtime;
mod sandbox;
mod world;

#[cfg(test)]
mod tests;

pub use host::{
    CreatureChange, CreatureInfo, GameInfo, Host, HuntChange, HuntInfo, HuntStats, PlayerChange,
    PlayerInfo, Rules, ShipInfo, SpeciesChange, SpeciesInfo, Stage, SurviveInfo, TickEvent,
    TrophyInfo,
};
pub use manifest::{ScriptMod, HD_API, SCRIPT_API};
pub use runtime::{Config, Kill, Line, Runtime};

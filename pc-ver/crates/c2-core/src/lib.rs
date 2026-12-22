#![cfg_attr(not(feature = "std"), no_std)]

//! Platform-independent game logic.
//!
//! The default `std` feature enables the full game. Without it, only the
//! portable player, area, collision, random-number, color and model code
//! are available. `portable-dino` and `portable-hunt` additionally expose
//! the shared simulation on allocation-capable no_std targets.

extern crate alloc;

#[cfg(not(feature = "std"))]
mod portable_math;

pub mod area;
pub mod bench_plan;
pub mod collide;
pub mod color;
pub mod day_cycle;
pub mod dhc;
#[cfg(any(feature = "std", feature = "portable-dino"))]
pub mod dino;
#[cfg(any(feature = "std", feature = "portable-hunt"))]
pub mod effects;
pub mod figure;
pub mod fog;
// Floats' `rem_euclid` is std-only; no console uses the shared frame.
#[cfg(feature = "std")]
pub mod frame;
#[cfg(feature = "lan")]
pub mod from_pc;
#[cfg(any(feature = "std", feature = "portable-hunt"))]
pub mod game;
pub mod glare;
pub mod hands;
#[cfg(any(feature = "std", feature = "portable-load"))]
pub mod load;
// Portable simulation fixtures parse synthetic dialect definitions without
// enabling the VFS loader. This does not add MEE loading to portable-hunt builds.
#[cfg(any(
    feature = "std",
    feature = "portable-load",
    all(test, feature = "portable-hunt")
))]
pub mod mee;
pub mod model;
pub mod player;
#[cfg(any(feature = "std", feature = "portable-hunt"))]
pub mod prof;
pub mod profile;
pub mod record;
pub mod rng;
#[cfg(any(feature = "std", feature = "portable-hunt"))]
pub mod save_file;
#[cfg(any(feature = "std", feature = "portable-hunt"))]
pub mod save_queue;
#[cfg(any(feature = "std", feature = "portable-hunt"))]
pub mod scenario;
#[cfg(any(feature = "std", feature = "portable-hunt"))]
pub mod ship;
#[cfg(any(feature = "std", feature = "portable-hunt"))]
pub mod sound;
#[cfg(any(feature = "std", feature = "portable-hunt"))]
pub mod trace;
#[cfg(feature = "std")]
pub mod user_data;
#[cfg(any(feature = "std", feature = "portable-load"))]
pub mod variant_compare;

/// Height-map units to world units (`Hunt.h: ctHScale`).
pub const H_SCALE: f32 = 64.0;
/// World units per map cell.
pub const CELL: f32 = 256.0;

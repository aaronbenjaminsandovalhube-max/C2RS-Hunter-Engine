#![cfg_attr(not(feature = "std"), no_std)]

//! Parsers and writers for Carnivores 2 data files.
//!
//! Every layout here is taken from the original source (`Resources.cpp`,
//! `Hunt.h`) and documented in `docs/FORMATS.md`. All multi-byte values are
//! little-endian. Parsers never panic on input: every failure is a
//! [`FormatError`] carrying the file offset.
//!
//! Parsers return data *as stored on disk*. Load-time transforms the original
//! applies (vertex `*2` scaling, `z` flip, texture brightening, face sorting)
//! belong to the engine, not here.

extern crate alloc;

mod error;
mod reader;

pub mod behavior;
pub mod bits;
pub mod bmfont;
pub mod car;
pub mod cooked;
pub mod dhc;
pub mod dhc_theme;
pub mod ecosystem;
pub mod flee;
#[cfg(feature = "gltf")]
pub mod gltf;
pub mod guide_class;
pub mod hands;
pub mod hardcore;
pub mod hd_skin;
pub mod hfig;
pub mod item_keys;
pub mod limits;
pub mod map;
pub mod mee;
pub mod menu_txt;
pub mod mission;
pub mod mobile;
pub mod mobile_arcade;
pub mod mobile_area;
pub mod mobile_chars;
pub mod mobile_ui;
pub mod mobile_values;
pub mod model;
pub mod obx;
pub mod overview;
pub mod placement;
pub mod portrait;
pub mod predation;
pub mod res_txt;
pub mod rsc;
pub mod rules;
pub mod sav;
pub mod species_reg;
pub mod survival_waves;
pub mod tga;
pub mod three_df;
#[cfg(feature = "touch-theme")]
pub mod touch_theme;
pub mod wav;
pub mod weather_zone;
pub mod world;
pub mod zone;

pub use error::{FormatError, FormatErrorKind};

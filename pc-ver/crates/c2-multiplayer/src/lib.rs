//! Adapter between the multiplayer networking library (`hnet`) and C2RS (`c2-core`, `c2-formats`).
//!
//! P5 scope: the dedicated synthetic base (`dh:` species with 6, 8, and 4 clips
//! and the canonical synthetic grid), C2RS puppet management on [`c2_core::dino::Herd`],
//! and offline conformance replay reading dumps directly from C2RS's puppets.

pub mod content_check;
pub mod discovery;
pub mod extraction;
pub mod feed;
pub mod host;
mod host_figures;
pub mod hunter;
pub mod landing;
pub mod mod_join;
pub mod moderation;
pub mod observer;
pub mod puppets;
pub mod replay;
pub mod respawn;
pub mod rig;
pub mod sim;
pub mod spectate;
pub mod stats;
pub mod synthetic;
pub mod world_fx;

#[cfg(test)]
mod rejoin_tests;

pub use hnet;
pub use hnet_mods;
pub use hnet_proto;

use thiserror::Error;

/// Errors returned by the multiplayer adapter.
#[derive(Debug, Error)]
pub enum Error {
    /// I/O error from socket or transport driver.
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    /// A session state machine error.
    #[error("session error: {0}")]
    Session(String),

    /// A recording could not be opened or replayed.
    #[error("replay error: {0}")]
    Replay(#[from] hnet::record::RecordError),

    /// A dump could not be parsed or compared.
    #[error("dump error: {0}")]
    Dump(String),

    /// A species in the session's id table is missing or has the wrong clip count.
    #[error("species mismatch for {id}: {detail}")]
    Species {
        /// The `dh:` content identifier.
        id: String,
        /// What failed validation.
        detail: String,
    },
}

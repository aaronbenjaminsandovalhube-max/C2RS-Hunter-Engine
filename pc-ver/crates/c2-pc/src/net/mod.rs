//! Multiplayer network session adapters (P6: observer client, P9: active hunter client, P10: host).
//!
//! All multiplayer networking in `c2-pc` is gated behind `#[cfg(feature = "multiplayer")]`.

pub mod held_weapons;
pub mod host;
pub mod hunter;
pub mod hunter_figures;
pub mod local_legs;
pub mod multicast;
pub mod observer;

pub use host::HostSession;
pub use hunter::HunterSession;
pub use observer::ObserverSession;

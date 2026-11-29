//! Running tests: which ones and in what order ([`select`]), one at a time
//! with their prerequisites, a lock, time limits and cancellation
//! ([`Runner`]), and the processes behind them ([`process`]).
//!
//! Tests run one after another: GPU captures, emulators and builds must not
//! share a computer, and no host test is declared safe to run beside others.

mod captures;
mod execute;
mod hashes;
pub mod process;
mod select;
mod session;

pub use select::{select, Planned, Selection};
pub use session::{lock, passed, Event, RunLock, Runner};

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;

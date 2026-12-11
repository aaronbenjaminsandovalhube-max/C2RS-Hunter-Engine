//! Getting a game from the PC launcher over the local network (`docs/LAN.md`,
//! "Writing a client"): the screens that find the PC, pair with it, list its
//! builds, and download and install one.
//!
//! The whole flow is here, as blocking code over a [`Platform`], so the 3DS,
//! the Wii U and Android show the same screens and install the same way, and
//! the PC tests it against the real server. An app supplies sockets, files, a
//! screen and input.
//!
//! A PC has to prove it is the one this device paired with before anything is
//! taken from it. It is still not trusted further than that: a build can only
//! write the files its kind is made of ([`Target`]), and nothing installed is touched until the whole replacement
//! is on the card and its hashes match ([`install`]). The same screens also
//! replace the app itself ([`update`]).

mod flow;
mod install;
mod pairing;
mod remote;
#[cfg(feature = "std")]
mod std_io;
mod target;
#[cfg(all(test, feature = "std"))]
mod tests;
mod update;
mod view;

use alloc::{string::String, vec::Vec};

pub use c2_formats::net::lan::{Link, MAX_REPLY};
pub use flow::{run, Config, Installed, Other, Outcome};
pub use install::recover;
pub use pairing::Address;
#[cfg(feature = "std")]
pub use std_io::{connect, discover, PollLink, StdCard};
pub use target::Target;
pub use update::{confirm, recover as recover_app, RunningApp};
pub use view::{wrap, Input, Item, View, KEY_COLUMNS};

/// What is at a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Nothing,
    /// A file of this many bytes.
    File(u64),
    Folder,
}

/// The SD card, or an Android app's files folder. Paths are relative to its
/// root and `/`-separated. One file is written at a time.
///
/// An implementation may keep the file it last read open; it must let go of it
/// in [`create`](Self::create), [`rename`](Self::rename) and
/// [`remove`](Self::remove).
pub trait Card {
    fn kind(&mut self, path: &str) -> Result<Kind, String>;
    /// Reads from `offset`; how many bytes, 0 at the end.
    fn read_at(&mut self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, String>;
    /// Opens `path` for writing, empty or (`append`) at its end. The folder
    /// must exist ([`make_dir`](Self::make_dir)).
    fn create(&mut self, path: &str, append: bool) -> Result<(), String>;
    fn write(&mut self, data: &[u8]) -> Result<(), String>;
    /// Flushes and closes the file being written.
    fn close(&mut self) -> Result<(), String>;
    /// `to` must not exist.
    fn rename(&mut self, from: &str, to: &str) -> Result<(), String>;
    /// A file or an empty folder.
    fn remove(&mut self, path: &str) -> Result<(), String>;
    /// The folder and any missing parents; fine if it is there.
    fn make_dir(&mut self, path: &str) -> Result<(), String>;
    /// A folder's entries: name, and whether it is a folder. Empty if there
    /// is no such folder.
    fn list(&mut self, path: &str) -> Result<Vec<(String, bool)>, String>;
    /// Free bytes, if the system can say.
    fn free(&mut self) -> Option<u64>;
}

/// A PC found on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub address: Address,
    pub name: String,
}

/// What an app does for the flow.
pub trait Platform {
    type Link: Link;
    fn card(&mut self) -> &mut dyn Card;
    /// Broadcasts for the launcher and collects the answers for a second or
    /// two.
    fn discover(&mut self) -> Vec<Found>;
    /// A TCP connection whose reads and writes give up in time, and when the
    /// player cancels.
    fn connect(&mut self, at: Address) -> Result<Self::Link, String>;
    /// Fills `out` from a secure generator: pairing's secrecy rests on it.
    /// `false` if there is none to be had.
    #[must_use]
    fn random(&mut self, out: &mut [u8]) -> bool;
    /// One frame of a screen that waits for the player: shows `view` and
    /// returns what was pressed.
    fn frame(&mut self, view: &View) -> Option<Input>;
    /// Called often while the flow works: shows `view` (redrawing at most a
    /// few times a second) without waiting, and returns `false` once the
    /// player wants to stop.
    fn working(&mut self, view: &View) -> bool;
    /// The system wants the app gone.
    fn closing(&self) -> bool;
    /// Installs a title from the `.cia` at `path` (a 3DS title updating
    /// itself). The system keeps the old title until the new one is whole.
    fn install_title(&mut self, _path: &str) -> Result<(), String> {
        Err("this device cannot install apps".into())
    }
}

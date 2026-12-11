//! The LAN endpoint (`docs/LAN.md`): consoles and phones on the same network
//! download this PC's console builds. It is off until the person at the
//! launcher turns it on, and again after every restart.
//!
//! Nothing here touches the window (`app/lan.rs` does), so the whole endpoint
//! is tested over loopback (`lan/tests.rs`).

mod catalog;
mod interfaces;
mod pairing;
mod server;
#[cfg(test)]
mod tests;

use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub use catalog::{Library, Roots};
use interfaces::{lans, Lan};
use pairing::{Event, Gate};
use server::Server;

use c2_formats::net::lan::{DISCOVERY_PORT, PORT};

/// What the launcher calls itself to a device. Not the computer's name,
/// which would be broadcast to the whole network.
const NAME: &str = "C2RS launcher";

/// A lock that stays usable if a thread panicked while holding it: every
/// writer here leaves the value whole.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What to tell the person at the launcher about the last pairing.
pub fn pairing_event_text(event: &Event) -> String {
    match event {
        Event::Paired(name) => format!("Paired: {name}."),
        Event::Blocked(name) => format!(
            "{name} sent 5 wrong codes and is blocked until you unblock it. Pairing is closed; \
             starting it again gives a new code."
        ),
        Event::TooManyTries => "Too many wrong codes: pairing is closed. Starting it again gives \
                                a new code."
            .into(),
    }
}

/// The paired and blocked devices' file.
fn state_file() -> PathBuf {
    crate::config::data_dir().join("lan.toml")
}

/// The launcher's sharing: the devices it knows, and the server while on.
#[derive(Default)]
pub struct Share {
    gate: Option<Result<Arc<Mutex<Gate>>, String>>,
    server: Option<(Server, Lan)>,
    library: Arc<Library>,
    /// The networks to choose from, as last looked up.
    pub lans: Vec<Lan>,
    /// Whether they have been looked up.
    pub looked: bool,
    /// The chosen one's address.
    pub chosen: Option<Ipv4Addr>,
    /// What to say about the console apps, as of the last look.
    pub app_advice: Vec<String>,
}

impl Share {
    /// The paired and blocked devices, loaded on first use. An unreadable
    /// file is an error, not an empty list: that would unblock everyone.
    pub fn gate(&mut self) -> Result<Arc<Mutex<Gate>>, String> {
        self.gate
            .get_or_insert_with(|| Gate::load(&state_file()).map(|g| Arc::new(Mutex::new(g))))
            .clone()
    }

    /// Forgets a failed load, so the file is read again.
    pub fn reload_devices(&mut self) {
        if matches!(self.gate, Some(Err(_))) {
            self.gate = None;
        }
    }

    /// The network being shared on, and the port, while sharing.
    pub fn running(&self) -> Option<(&Lan, u16, bool)> {
        self.server
            .as_ref()
            .map(|(s, lan)| (lan, s.address().port(), s.discoverable()))
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    /// Looks through the output folders again, and at the console apps in
    /// the tools folder.
    pub fn rescan(&mut self, tools: Option<&Path>) {
        let builds = self.library.rescan();
        let installs: Vec<_> = builds
            .iter()
            .filter(|b| !b.version.is_empty())
            .map(|b| {
                let platform = match b.target.as_str() {
                    "wuhb" | "rpx" => "wiiu",
                    _ => "3ds",
                };
                (platform, b.folder.as_str(), b.version.as_str())
            })
            .collect();
        let apps = crate::console_app::tool_apps(|name| crate::find_tool(name, tools));
        self.app_advice = crate::console_app::advice(&apps, &installs);
    }

    /// Looks the networks up once, for the choice shown before sharing.
    pub fn look_for_lans(&mut self) {
        if !self.looked {
            self.refresh_lans();
        }
    }

    fn refresh_lans(&mut self) {
        self.looked = true;
        self.lans = lans();
        if !self.lans.iter().any(|l| Some(l.address) == self.chosen) {
            self.chosen = self.lans.first().map(|l| l.address);
        }
    }

    /// Starts sharing on the chosen network.
    pub fn start(&mut self) -> Result<(), String> {
        self.stop();
        let gate = self.gate()?;
        self.refresh_lans();
        let lan = self
            .lans
            .iter()
            .find(|l| Some(l.address) == self.chosen)
            .cloned()
            .ok_or("No local network found. Connect this PC to your router first.")?;
        let server = Server::start(
            server::Options {
                listen: SocketAddrV4::new(lan.address, PORT),
                // Broadcasts only arrive on the wildcard address; the server
                // answers none from outside the chosen network.
                discovery: SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT),
                subnet: lan.subnet(),
                name: NAME.into(),
                limits: Default::default(),
            },
            gate,
            self.library.clone(),
        )
        .map_err(|e| {
            format!(
                "Sharing could not start on {}: {e}. Is another launcher already sharing?",
                lan.address
            )
        })?;
        self.server = Some((server, lan));
        Ok(())
    }

    /// Stops sharing: connections are closed and any pairing code is gone.
    pub fn stop(&mut self) {
        self.server = None;
        if let Some(Ok(gate)) = &self.gate {
            lock(gate).close();
        }
    }
}

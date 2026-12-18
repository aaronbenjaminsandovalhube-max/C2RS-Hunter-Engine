//! Multiplayer launch arguments for `c2-pc` (`--mp-host`, `--mp-join`, `--mp-observe`).

use eframe::egui;

/// Default UDP port for `c2-pc` multiplayer sessions.
pub const DEFAULT_MP_PORT: u16 = 29170;

/// Multiplayer mode selected in the launcher before starting `c2-pc`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum MultiplayerLaunchMode {
    /// Normal single-player launch (no `--mp-*` arguments).
    #[default]
    SinglePlayer,
    /// Host an authoritative multiplayer session on `port`.
    Host { port: u16, session_name: String },
    /// Join an existing session as an active hunter at `addr`.
    Join { addr: String },
    /// Join an existing session as a read-only observer at `addr`.
    Observe { addr: String },
}

/// Multiplayer launch options forwarded to `c2-pc play`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiplayerLaunch {
    pub mode: MultiplayerLaunchMode,
    pub player_name: String,
    pub password: String,
}

impl Default for MultiplayerLaunch {
    fn default() -> Self {
        Self {
            mode: MultiplayerLaunchMode::SinglePlayer,
            player_name: String::new(),
            password: String::new(),
        }
    }
}

impl MultiplayerLaunch {
    /// Whether a multiplayer mode (host, join, or observe) is active.
    pub fn is_active(&self) -> bool {
        !matches!(self.mode, MultiplayerLaunchMode::SinglePlayer)
    }

    /// Formats the `c2-pc play` CLI arguments for this configuration.
    pub fn to_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        match &self.mode {
            MultiplayerLaunchMode::SinglePlayer => return args,
            MultiplayerLaunchMode::Host { port, session_name } => {
                args.push("--mp-host".into());
                if *port != 0 && *port != DEFAULT_MP_PORT {
                    args.push("--mp-port".into());
                    args.push(port.to_string());
                }
                let session_name = session_name.trim();
                if !session_name.is_empty() {
                    args.push("--mp-session".into());
                    args.push(session_name.to_owned());
                }
            }
            MultiplayerLaunchMode::Join { addr } => {
                let addr = addr.trim();
                if addr.is_empty() {
                    return args;
                }
                args.push("--mp-join".into());
                args.push(addr.to_owned());
            }
            MultiplayerLaunchMode::Observe { addr } => {
                let addr = addr.trim();
                if addr.is_empty() {
                    return args;
                }
                args.push("--mp-observe".into());
                args.push(addr.to_owned());
            }
        }
        let name = self.player_name.trim();
        if !name.is_empty() {
            args.push("--mp-name".into());
            args.push(name.to_owned());
        }
        if !self.password.is_empty() {
            args.push("--mp-password".into());
            args.push(self.password.clone());
        }
        args
    }
}

impl super::Launcher {
    /// Multiplayer toggle (`[settings] enable_multiplayer`) and optional
    /// quick-launch mode (`--mp-host`, `--mp-join`, `--mp-observe`) on the
    /// instance editor's Base game page.
    pub(super) fn multiplayer_ui(&mut self, ui: &mut egui::Ui) -> bool {
        ui.label(super::RichText::new("Multiplayer").color(super::theme::section()));
        let changed = ui
            .checkbox(&mut self.cfg.multiplayer, "Enable multiplayer")
            .changed();
        super::help(
            ui,
            "Off by default; each instance has its own (saved in recipe.toml as \
             enable_multiplayer). On, the game's main menu offers Multiplayer (requires a \
             c2-pc build with the multiplayer feature), and you can optionally launch straight \
             into hosting, joining, or observing below.",
        );
        if self.cfg.multiplayer && self.plays_with_balance() {
            ui.label(
                super::RichText::new(
                    "⚠ Multiplayer hunts are refused while balance changes are on. Remove the \
                     Balance changes and keep PC rules (not Phone) to host or join.",
                )
                .color(super::theme::warn()),
            );
        }
        ui.add_enabled_ui(self.cfg.multiplayer, |ui| {
            ui.indent("multiplayer_setup", |ui| {
                let mp = &mut self.ui.multiplayer;
                ui.horizontal_wrapped(|ui| {
                    ui.label("Launch:");
                    let is_single = matches!(mp.mode, MultiplayerLaunchMode::SinglePlayer);
                    let is_host = matches!(mp.mode, MultiplayerLaunchMode::Host { .. });
                    let is_join = matches!(mp.mode, MultiplayerLaunchMode::Join { .. });
                    let is_observe = matches!(mp.mode, MultiplayerLaunchMode::Observe { .. });
                    if ui.radio(is_single, "In-game menu").clicked() && !is_single {
                        mp.mode = MultiplayerLaunchMode::SinglePlayer;
                    }
                    if ui.radio(is_host, "Host").clicked() && !is_host {
                        mp.mode = MultiplayerLaunchMode::Host {
                            port: DEFAULT_MP_PORT,
                            session_name: String::new(),
                        };
                    }
                    if ui.radio(is_join, "Join").clicked() && !is_join {
                        mp.mode = MultiplayerLaunchMode::Join {
                            addr: format!("127.0.0.1:{DEFAULT_MP_PORT}"),
                        };
                    }
                    if ui.radio(is_observe, "Observe").clicked() && !is_observe {
                        mp.mode = MultiplayerLaunchMode::Observe {
                            addr: format!("127.0.0.1:{DEFAULT_MP_PORT}"),
                        };
                    }
                });
                match &mut mp.mode {
                    MultiplayerLaunchMode::SinglePlayer => {}
                    MultiplayerLaunchMode::Host { port, session_name } => {
                        ui.horizontal(|ui| {
                            ui.label("Port:");
                            ui.add(egui::DragValue::new(port).range(1..=u16::MAX));
                            ui.label("Session:");
                            ui.text_edit_singleline(session_name);
                        });
                    }
                    MultiplayerLaunchMode::Join { addr }
                    | MultiplayerLaunchMode::Observe { addr } => {
                        ui.horizontal(|ui| {
                            ui.label("Address:");
                            ui.text_edit_singleline(addr);
                        });
                    }
                }
                if mp.is_active() {
                    ui.horizontal(|ui| {
                        ui.label("Player name:");
                        ui.text_edit_singleline(&mut mp.player_name);
                        ui.label("Password:");
                        ui.add(egui::TextEdit::singleline(&mut mp.password).password(true));
                    });
                }
            });
        });
        changed
    }

    /// Play would pass `--balance`, which sessions refuse: the edited
    /// instance's balance (else the one in use) or the phone's rules.
    pub(super) fn plays_with_balance(&self) -> bool {
        let own = match &self.ui.recipe_edit {
            Some(e) => e
                .recipe
                .settings
                .balance
                .as_ref()
                .is_some_and(|b| !b.is_empty()),
            None => self.ui.balance.file().is_some(),
        };
        own || self.phone_rules().is_some_and(|b| !b.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::{MultiplayerLaunch, MultiplayerLaunchMode, DEFAULT_MP_PORT};

    #[test]
    fn single_player_emits_no_multiplayer_args() {
        let mp = MultiplayerLaunch::default();
        assert!(!mp.is_active());
        assert!(mp.to_args().is_empty());
    }

    #[test]
    fn host_emits_host_port_session_name_and_password() {
        let mp = MultiplayerLaunch {
            mode: MultiplayerLaunchMode::Host {
                port: 29175,
                session_name: "Dino Hunt".into(),
            },
            player_name: "Alice".into(),
            password: "secret".into(),
        };
        assert!(mp.is_active());
        assert_eq!(
            mp.to_args(),
            vec![
                "--mp-host",
                "--mp-port",
                "29175",
                "--mp-session",
                "Dino Hunt",
                "--mp-name",
                "Alice",
                "--mp-password",
                "secret",
            ]
        );
    }

    #[test]
    fn host_on_default_port_omits_mp_port() {
        let mp = MultiplayerLaunch {
            mode: MultiplayerLaunchMode::Host {
                port: DEFAULT_MP_PORT,
                session_name: String::new(),
            },
            player_name: String::new(),
            password: String::new(),
        };
        assert_eq!(mp.to_args(), vec!["--mp-host"]);
    }

    #[test]
    fn join_and_observe_emit_target_address_and_name() {
        let join = MultiplayerLaunch {
            mode: MultiplayerLaunchMode::Join {
                addr: " 192.168.1.42:29170 ".into(),
            },
            player_name: "Bob".into(),
            password: String::new(),
        };
        assert_eq!(
            join.to_args(),
            vec!["--mp-join", "192.168.1.42:29170", "--mp-name", "Bob"]
        );

        let obs = MultiplayerLaunch {
            mode: MultiplayerLaunchMode::Observe {
                addr: "127.0.0.1:29170".into(),
            },
            player_name: String::new(),
            password: String::new(),
        };
        assert_eq!(obs.to_args(), vec!["--mp-observe", "127.0.0.1:29170"]);
    }
}

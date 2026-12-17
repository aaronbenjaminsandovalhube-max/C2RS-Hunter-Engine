//! Settings > Send games to consoles: turning the LAN endpoint
//! (`crate::lan`) on, pairing a device, and the paired and blocked ones.

use std::time::{Duration, Instant};

use c2_net::lan::PackageKind;

use super::*;
use crate::lan::{pairing_event_text, Roots};

/// What was clicked in the device lists, done after the lock is released.
enum Action {
    Pair,
    StopPairing,
    Forget(usize),
    Unblock(usize),
}

impl Launcher {
    /// Keeps a running endpoint looking in the folders now set, whichever
    /// page is showing.
    pub(super) fn lan_follow_outputs(&mut self) {
        if self.ui.lan.running().is_some() {
            let roots = self.console_outputs();
            self.ui.lan.library().set_roots(roots);
        }
    }

    /// Every folder this launcher has built console and Android games into.
    fn console_outputs(&self) -> Roots {
        let each = self.cfg.instance_builds.values();
        let mut three_ds: Vec<PathBuf> = std::iter::once(&self.cfg.three_ds)
            .chain(each.clone().map(|b| &b.three_ds))
            .filter_map(|t| t.out.clone())
            .collect();
        let mut wiiu: Vec<PathBuf> = std::iter::once(&self.cfg.wiiu)
            .chain(each.map(|b| &b.wiiu))
            .filter_map(|w| w.out.clone())
            .collect();
        let mut android: Vec<PathBuf> = std::iter::once(&self.cfg.android_out)
            .chain(self.cfg.instance_builds.values().map(|b| &b.android_out))
            .filter_map(Clone::clone)
            .collect();
        for list in [&mut three_ds, &mut wiiu, &mut android] {
            list.sort();
            list.dedup();
        }
        Roots {
            three_ds,
            wiiu,
            android,
        }
    }

    pub(super) fn lan_panel(&mut self, ui: &mut egui::Ui) {
        let roots = self.console_outputs();
        self.ui.lan.library().set_roots(roots);
        let mut problem = None;
        panel(ui, |ui| {
            ui.label(RichText::new("Send games to consoles").color(theme::section()));
            help(
                ui,
                "Lets a 3DS, Wii U or Android device on your own network download the 3DS, Wii U \
                 and Android games you built here (a build's SD card or folder has to be \
                 connected), and update the 3DS and Wii U app of an install. Off each time the launcher starts. Only your local network can reach it, never a VPN. The \
                 transfer is not encrypted, so use a network you trust. Your system may ask to \
                 let the launcher through its firewall.",
            );
            let gate = match self.ui.lan.gate() {
                Ok(g) => g,
                Err(e) => {
                    ui.label(RichText::new(e).color(theme::red()));
                    if ui.button("Try again").clicked() {
                        self.ui.lan.reload_devices();
                    }
                    return;
                }
            };
            let pairing_ready = !self.busy();
            ui.add_enabled_ui(pairing_ready, |ui| {
                self.lan_switch_ui(ui, &mut problem);
            })
            .response
            .on_disabled_hover_text("Finish the running job before changing LAN sharing.");
            let running = self.ui.lan.running().is_some();
            let now = Instant::now();
            let (code, event, paired, blocked) = {
                let g = gate
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                (
                    g.showing(now),
                    g.event().map(pairing_event_text),
                    g.paired()
                        .iter()
                        .map(|d| d.name.clone())
                        .collect::<Vec<_>>(),
                    g.blocked()
                        .iter()
                        .map(|b| format!("{} ({})", b.name, b.address))
                        .collect::<Vec<_>>(),
                )
            };
            let mut action = None;
            if running {
                ui.add_space(6.0);
                match code {
                    Some((code, left)) => {
                        ui.label("Type this code on the console:");
                        ui.label(
                            RichText::new(code)
                                .size(40.0)
                                .monospace()
                                .color(theme::yellow())
                                .strong(),
                        );
                        let s = left.as_secs();
                        help(ui, &format!("Expires in {}:{:02}.", s / 60, s % 60));
                        if ui
                            .add_enabled(pairing_ready, egui::Button::new("Stop pairing"))
                            .on_disabled_hover_text("Finish the running job before pairing.")
                            .clicked()
                        {
                            action = Some(Action::StopPairing);
                        }
                    }
                    None => {
                        if ui
                            .add_enabled(pairing_ready, egui::Button::new("Pair a console..."))
                            .on_disabled_hover_text("Finish the running job before pairing.")
                            .clicked()
                        {
                            action = Some(Action::Pair);
                        }
                    }
                }
                if let Some(text) = event {
                    ui.label(RichText::new(text).color(theme::warn()));
                }
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
            if !paired.is_empty() {
                ui.add_space(6.0);
                ui.label("Paired:");
                for (i, name) in paired.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(name);
                        if ui
                            .add_enabled(pairing_ready, egui::Button::new("Forget").small())
                            .clicked()
                        {
                            action = Some(Action::Forget(i));
                        }
                    });
                }
            }
            if !blocked.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new("Blocked after 5 wrong codes:").color(theme::warn()));
                for (i, who) in blocked.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(who);
                        if ui
                            .add_enabled(pairing_ready, egui::Button::new("Unblock").small())
                            .clicked()
                        {
                            action = Some(Action::Unblock(i));
                        }
                    });
                }
            }
            if let Some(action) = action {
                let mut g = gate
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let done = match action {
                    Action::Pair => g.open(now),
                    Action::StopPairing => {
                        g.close();
                        Ok(())
                    }
                    Action::Forget(i) => g.forget(i),
                    Action::Unblock(i) => g.unblock(i),
                };
                problem = done.err();
                ui.ctx().request_repaint();
            }
        });
        if let Some(e) = problem {
            self.ui.note = Some((e, theme::red()));
        }
    }

    /// The on switch, the network, and what is offered.
    fn lan_switch_ui(&mut self, ui: &mut egui::Ui, problem: &mut Option<String>) {
        let tools = self.cfg.tools.clone();
        let share = &mut self.ui.lan;
        let mut on = share.running().is_some();
        if ui.checkbox(&mut on, "Share on my network").changed() {
            if on {
                *problem = share.start().err();
                share.rescan(tools.as_deref());
            } else {
                share.stop();
            }
        }
        let Some((lan, port, discoverable)) = share.running() else {
            share.look_for_lans();
            if share.lans.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Network:");
                    for l in &share.lans {
                        let label = format!("{} ({})", l.name, l.address);
                        ui.radio_value(&mut share.chosen, Some(l.address), label);
                    }
                    if ui.small_button("Look again").clicked() {
                        share.lans.clear();
                        share.looked = false;
                    }
                });
            }
            return;
        };
        ui.label(
            RichText::new(format!(
                "On {}: address {}, port {port}.",
                lan.name, lan.address
            ))
            .color(theme::text()),
        );
        help(
            ui,
            "A console that does not find this PC by itself can be given that address.",
        );
        if !discoverable {
            ui.label(
                RichText::new(
                    "Consoles cannot find this PC by themselves (the discovery port is in use): \
                     type the address on the console.",
                )
                .color(theme::warn()),
            );
        }
        let builds = share.library().builds();
        if builds.is_empty() {
            ui.label(
                RichText::new("Nothing to send yet: build a game for 3DS, Wii U or Android first.")
                    .color(theme::warn()),
            );
        }
        for b in builds.iter() {
            let p = b.package();
            let kind = match b.kind {
                PackageKind::WiiUInstall => "Wii U",
                PackageKind::AndroidGame => "Android",
                PackageKind::ConsoleApp if matches!(b.target.as_str(), "wuhb" | "rpx") => "Wii U",
                _ => "3DS",
            };
            let text = if b.kind == PackageKind::ConsoleApp {
                format!(
                    "{kind}: {} {} (.{}, for updating the console)",
                    b.title, b.version, b.target
                )
            } else {
                format!(
                    "{kind}: {} ({:.0} MB)",
                    b.title,
                    p.bytes as f64 / 1_000_000.0
                )
            };
            help(ui, &text);
        }
        for line in &share.app_advice {
            ui.label(RichText::new(line).color(theme::warn()));
        }
        if ui.small_button("Look for builds again").clicked() {
            share.rescan(tools.as_deref());
        }
    }
}

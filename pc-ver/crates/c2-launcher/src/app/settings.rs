//! Launcher settings and first-run preferences.
use super::*;

/// A part of the Settings page, picked on its left.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Section {
    #[default]
    Appearance,
    Folders,
    Scripts,
    Hunts,
    Consoles,
    Multiplayer,
    Storage,
    Advanced,
}

impl Section {
    pub(super) const ALL: [Section; 8] = [
        Section::Appearance,
        Section::Folders,
        Section::Scripts,
        Section::Hunts,
        Section::Consoles,
        Section::Multiplayer,
        Section::Storage,
        Section::Advanced,
    ];

    fn label(self) -> &'static str {
        match self {
            Section::Appearance => "Appearance",
            Section::Folders => "Folders",
            Section::Scripts => "Script mods",
            Section::Hunts => "Hunts",
            Section::Consoles => "Consoles",
            Section::Multiplayer => "Multiplayer",
            Section::Storage => "Storage",
            Section::Advanced => "Advanced",
        }
    }
}

impl Launcher {
    pub(super) fn settings_tab(&mut self, ui: &mut egui::Ui) {
        heading(ui, "Settings");
        let mode = self.ui.mode;
        let phone = mode == Mode::Phone;
        if section_hidden(self.ui.settings_section, mode) {
            self.ui.settings_section = Section::Appearance;
        }
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(150.0, 0.0),
                egui::Layout::top_down_justified(egui::Align::Min),
                |ui| {
                    ui.set_width(150.0);
                    ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
                    for section in Section::ALL {
                        if section_hidden(section, mode) {
                            continue;
                        }
                        let on = self.ui.settings_section == section;
                        let text = RichText::new(section.label()).color(if on {
                            theme::gold()
                        } else {
                            theme::text()
                        });
                        if ui.add(egui::Button::selectable(on, text)).clicked() {
                            self.ui.settings_section = section;
                        }
                    }
                },
            );
            ui.add_space(8.0);
            ui.vertical(|ui| match self.ui.settings_section {
                Section::Appearance => self.appearance_ui(ui),
                Section::Folders => {
                    self.source_folders_button(ui);
                    ui.add_space(8.0);
                    self.search_dirs_ui(ui);
                    if !phone {
                        ui.add_space(8.0);
                        self.tools_ui(ui);
                    }
                }
                Section::Scripts => self.script_mods_ui(ui),
                Section::Hunts => self.animals_ui(ui),
                Section::Consoles => self.lan_panel(ui),
                Section::Multiplayer => self.phone_multiplayer_ui(ui),
                Section::Storage => self.storage_panel(ui),
                Section::Advanced => self.advanced_ui(ui),
            });
        });
    }

    /// The launcher's look and window size.
    fn appearance_ui(&mut self, ui: &mut egui::Ui) {
        if panel(ui, |ui| {
            ui.label(RichText::new("Look").color(theme::section()));
            help(
                ui,
                "The launcher's colours, fonts and frames. Legacy is the launcher's earlier look. \
                 The game's own menus have their own settings.",
            );
            let mut changed = false;
            for (look, name) in [
                (theme::Look::Clean, "Clean (default)"),
                (theme::Look::Dhc, "DHC OS"),
                (theme::Look::Legacy, "Legacy"),
            ] {
                changed |= ui.radio_value(&mut self.cfg.look, look, name).changed();
            }
            changed
        }) {
            theme::set_look(self.cfg.look);
            style(ui.ctx());
            self.save();
        }
        ui.add_space(8.0);
        if panel(ui, |ui| {
            ui.label(RichText::new("Window").color(theme::section()));
            self.ui_scale_ui(ui)
        }) {
            self.save();
        }
        ui.add_space(8.0);
        self.updates_ui(ui);
    }

    /// Where the game programs and build tools are, and whether each is
    /// found: a one-line summary, with the list behind it.
    fn tools_ui(&mut self, ui: &mut egui::Ui) {
        panel(ui, |ui| {
            ui.label(RichText::new("Tools folder").color(theme::section()));
            help(
                ui,
                "Where c2-pc, c2-vr, c2-cook and c2-3ds.3dsx (and for .cia builds c2-3ds.elf, makerom \
                 and bannertool) are, if not beside the launcher.",
            );
            ui.horizontal(|ui| {
                let shown = self
                    .cfg
                    .tools
                    .as_ref()
                    .map_or("beside the launcher".to_string(), |p| {
                        p.display().to_string()
                    });
                ui.label(RichText::new(shown).color(theme::path()));
                if ui.button("Browse...").clicked() {
                    if let Some(p) = crate::pick::FileDialog::new().pick_folder() {
                        self.cfg.tools = Some(p);
                        self.save();
                    }
                }
                if self.cfg.tools.is_some() && ui.button("Reset").clicked() {
                    self.cfg.tools = None;
                    self.save();
                }
            });
            let found: Vec<(&str, Option<PathBuf>)> = [
                "c2-pc",
                "c2-vr",
                "c2-cook",
                "c2-3ds.3dsx",
                "c2-3ds.elf",
                "makerom",
                "bannertool",
                crate::wiiu::APP,
            ]
            .into_iter()
            .filter(|tool| {
                !((["c2-3ds.3dsx", "c2-3ds.elf", "makerom", "bannertool"].contains(tool)
                    && !self.shows_3ds())
                    || (*tool == crate::wiiu::APP && !self.shows_wiiu()))
            })
            .map(|tool| (tool, find_tool(tool, self.cfg.tools.as_deref())))
            .collect();
            let missing = found.iter().filter(|(_, p)| p.is_none()).count();
            let (summary, col) = if missing == 0 {
                (format!("All {} tools found.", found.len()), theme::text())
            } else {
                (
                    format!("{missing} of {} tools not found.", found.len()),
                    theme::red(),
                )
            };
            ui.label(RichText::new(summary).color(col));
            egui::CollapsingHeader::new("Each tool")
                .id_salt("settings-tools")
                .default_open(false)
                .show(ui, |ui| {
                    for (tool, p) in &found {
                        let (text, col) = match p {
                            Some(p) => (format!("{tool}: {}", p.display()), theme::path()),
                            None => (format!("{tool}: not found"), theme::red()),
                        };
                        ui.label(RichText::new(text).color(col));
                    }
                });
        });
    }

    /// Options for modpack makers (the PC's switch for the instance editor's
    /// Advanced tab) and the game's Overhauled graphics. The phone has no
    /// switch: its instance editor always shows the tab.
    fn advanced_ui(&mut self, ui: &mut egui::Ui) {
        if has_advanced_switch(self.ui.mode)
            && panel(ui, |ui| {
                ui.label(RichText::new("Advanced").color(theme::section()));
                let changed = ui
                    .checkbox(
                        &mut self.cfg.show_advanced,
                        "Show the Advanced tab in the instance editor",
                    )
                    .changed();
                help(
                    ui,
                    "For modpack makers: the base game's parts, times of day, settings fixed for \
                     players, spawn rules, and experimental options that may change between \
                     versions.",
                );
                changed
            })
        {
            self.save();
        }
        if shows_rt_mode(self.ui.mode) {
            ui.add_space(8.0);
            self.rt_mode_ui(ui);
        }
    }

    /// RT MODE: the opt-in lighting preset, kept in the game's settings file
    /// (the game's own menus do not offer it).
    fn rt_mode_ui(&mut self, ui: &mut egui::Ui) {
        use crate::game_cfg::{flag, rt_tier, set_flag, set_rt_tier, RT_MODE};
        panel(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Overhauled graphics").color(theme::section()));
                ui.label(RichText::new("Work in progress").color(theme::gold()));
            });
            ui.label(RichText::new(RT_MODE_WIP_WARNING).color(theme::gold()));
            let mut on = flag(RT_MODE);
            if ui.checkbox(&mut on, "Overhauled graphics").changed() {
                if let Err(e) = set_flag(RT_MODE, on) {
                    self.ui.note = Some((format!("Saving the game's settings: {e}"), theme::red()));
                }
            }
            if on {
                let tiers = ["Low", "Standard", "High"];
                let mut tier = rt_tier();
                let before = tier;
                egui::ComboBox::from_id_salt("rt_tier")
                    .selected_text(tiers[tier as usize])
                    .show_ui(ui, |ui| {
                        for (i, name) in tiers.iter().enumerate() {
                            ui.selectable_value(&mut tier, i as i32, *name);
                        }
                    });
                if tier != before {
                    if let Err(e) = set_rt_tier(tier) {
                        self.ui.note =
                            Some((format!("Saving the game's settings: {e}"), theme::red()));
                    }
                }
                help(
                    ui,
                    "Quality: Low is the sun, moon and hard-edged shadows. Standard adds soft \
                     shadows, contact shadows, height fog and light shafts through the fog. High \
                     uses more samples and marches the fog.",
                );
            }
            help(
                ui,
                "Experimental lighting for the PC game: the sun and moon cross the sky with \
                 Dynamic time, and the night keeps starlight and moonlight. It covers the \
                 Sun and moon glow and Sun through fog options, which are hidden while it \
                 is on (their values are kept). Off by default, and not run on the GL \
                 backend unless forced.",
            );
            false
        });
    }

    /// The Android launcher's switch for the instance editor's Multiplayer
    /// page (off by default, as the phone has no multiplayer client yet).
    fn phone_multiplayer_ui(&mut self, ui: &mut egui::Ui) {
        if panel(ui, |ui| {
            ui.label(RichText::new("Multiplayer").color(theme::section()));
            let changed = ui
                .checkbox(
                    &mut self.cfg.phone_multiplayer,
                    "Show multiplayer in the instance editor",
                )
                .changed();
            help(
                ui,
                "Off by default on the phone. On, an instance's Base game page offers Enable \
                 multiplayer, saved in the instance as on the PC.",
            );
            changed
        }) {
            self.save();
        }
    }

    /// Where instances' downloads are looked for.
    pub(super) fn search_dirs_ui(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        panel(ui, |ui| {
            ui.label(RichText::new("Mod and add-on folders").color(theme::section()));
            help(
                ui,
                "Where Play, the builds and Fix missing look for an instance's base game and \
                 downloads (each folder in it, up to 4 folders down). Unpack each download \
                 (.zip, .rar, .7z) into its own folder inside one mods folder, add that folder \
                 here, and keep a clean copy of your game there or add its folder too. With \
                 none added: source, source/mods, addons and mods beside the recipes folder.",
            );
            if self.cfg.search_dirs().is_empty() {
                ui.label(RichText::new("No folders yet.").color(theme::dim()));
            }
            let mut remove = None;
            let phone = crate::touch::phone();
            for (i, d) in self.cfg.search_dirs().iter().enumerate() {
                let removable = !self.cfg.mod_dirs.is_empty();
                let path = d.display().to_string();
                if phone {
                    // Long storage paths: a smaller, dimmer line of their own
                    // (wrapped, so the whole path shows), then a finger-sized Remove.
                    ui.add(
                        egui::Label::new(RichText::new(path).size(12.0).color(theme::dim())).wrap(),
                    );
                    if removable && remove_button(ui) {
                        remove = Some(i);
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(path).color(theme::path()));
                        if removable && ui.small_button("Remove").clicked() {
                            remove = Some(i);
                        }
                    });
                }
            }
            if let Some(i) = remove {
                self.cfg.mod_dirs.remove(i);
                changed = true;
            }
            ui.horizontal(|ui| {
                if ui.button("Add folder...").clicked() {
                    crate::pick::ask(
                        crate::pick::Intent::Downloads,
                        crate::pick::Spec::new(crate::pick::Want::Folder),
                    );
                }
                if !self.cfg.mod_dirs.is_empty() && ui.button("Reset").clicked() {
                    self.cfg.mod_dirs.clear();
                    changed = true;
                }
            });
        });
        if changed {
            self.save();
        }
    }

    /// The script mods Play runs, and whether each loads.
    pub(super) fn script_mods_ui(&mut self, ui: &mut egui::Ui) {
        let dir = self.ui.scripts_dir.clone();
        panel(ui, |ui| {
            ui.label(RichText::new("Script mods (Lua)").color(theme::section()));
            help(ui, crate::touch::SCRIPT_MODS_HELP.get());
            ui.horizontal(|ui| {
                ui.label(RichText::new(dir.display().to_string()).color(theme::path()));
                if ui.small_button("Refresh").clicked() {
                    self.ui.scripts = None;
                }
            });
            let mods = self
                .ui
                .scripts
                .get_or_insert_with(|| crate::scripts::list(&dir));
            if mods.is_empty() {
                ui.label(RichText::new("No script mods.").color(theme::dim()));
            }
            for m in mods.iter() {
                ui.horizontal_wrapped(|ui| {
                    let title = if m.version.is_empty() {
                        m.name.clone()
                    } else {
                        format!("{} {}", m.name, m.version)
                    };
                    ui.label(RichText::new(title).color(theme::text()));
                    match &m.problem {
                        None => ui.label(RichText::new("loads").color(theme::green())),
                        Some(why) => ui.label(
                            RichText::new(format!("does not load: {why}")).color(theme::red()),
                        ),
                    };
                });
            }
        });
    }
}

/// A phone-sized Remove button; whether it was tapped.
fn remove_button(ui: &mut egui::Ui) -> bool {
    ui.add(egui::Button::new("Remove").min_size(egui::vec2(120.0, crate::touch::TOUCH)))
        .clicked()
}

/// Whether Settings has the switch for the instance editor's Advanced tab.
/// The phone always shows the tab (a short page), so it has no switch.
pub(super) fn has_advanced_switch(mode: Mode) -> bool {
    mode != Mode::Phone
}

/// Whether Settings hides `section` in `mode`: script mods and hunts need a
/// game to play, consoles and the LAN panel are PC-side, and the phone's
/// multiplayer page is opt-in. Advanced is always there, as the phone's home
/// of Overhauled graphics.
pub(super) fn section_hidden(section: Section, mode: Mode) -> bool {
    let phone = mode == Mode::Phone;
    (section == Section::Scripts && !mode.plays())
        || (section == Section::Hunts && !mode.plays())
        || (section == Section::Consoles && phone)
        || (section == Section::Multiplayer && !phone)
}

/// Shown in the RT MODE panel, on or off, until lower-end hardware is tested.
const RT_MODE_WIP_WARNING: &str = "Work in progress: performance has not been tested on lower-end \
     hardware. Expect frame-rate drops on older or low-power GPUs.";

/// Whether Settings > Advanced offers RT MODE: wherever the game is played,
/// the PC and the phone alike (the game itself runs it on Vulkan only).
pub(super) fn shows_rt_mode(mode: Mode) -> bool {
    mode.plays()
}

/// Whether the instance editor shows the Advanced tab in `mode`, given the
/// PC's `show_advanced` switch.
pub(super) fn shows_advanced_tab(mode: Mode, show_advanced: bool) -> bool {
    !has_advanced_switch(mode) || show_advanced
}

/// Whether the instance editor offers the Multiplayer page in `mode`: the
/// PC launcher always, the phone only once Settings > Multiplayer is on.
pub(super) fn shows_multiplayer(mode: Mode, phone_multiplayer: bool) -> bool {
    mode != Mode::Phone || phone_multiplayer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rt_mode_is_offered_on_the_pc_and_the_phone() {
        assert!(shows_rt_mode(Mode::Phone));
        assert_eq!(shows_rt_mode(Mode::Full), Mode::Full.plays());
    }

    #[test]
    fn the_phone_settings_show_advanced_and_its_overhauled_graphics() {
        assert!(!section_hidden(Section::Advanced, Mode::Phone));
        assert!(!section_hidden(Section::Advanced, Mode::Full));
        assert!(section_hidden(Section::Consoles, Mode::Phone));
        assert!(section_hidden(Section::Multiplayer, Mode::Full));
        assert!(!section_hidden(Section::Multiplayer, Mode::Phone));
    }

    #[test]
    fn the_phone_always_has_the_advanced_tab_and_no_switch() {
        assert!(!has_advanced_switch(Mode::Phone));
        assert!(has_advanced_switch(Mode::Full));
        assert!(shows_advanced_tab(Mode::Phone, false));
        assert!(
            !shows_advanced_tab(Mode::Full, false),
            "the PC's switch rules"
        );
        assert!(shows_advanced_tab(Mode::Full, true));
    }

    #[test]
    fn multiplayer_is_hidden_on_the_phone_until_switched_on() {
        let off = Config::default();
        assert!(!off.phone_multiplayer, "off by default");
        assert!(!shows_multiplayer(Mode::Phone, off.phone_multiplayer));
        assert!(shows_multiplayer(Mode::Phone, true));
        assert!(shows_multiplayer(Mode::Full, false), "the PC is unchanged");
    }

    #[test]
    fn the_phone_multiplayer_switch_is_stored_and_old_configs_load_it_off() {
        let on: Config = toml::from_str("phone_multiplayer = true").expect("config");
        assert!(on.phone_multiplayer);
        let back: Config = toml::from_str(&toml::to_string(&on).expect("text")).expect("back");
        assert!(back.phone_multiplayer);
        let old: Config = toml::from_str("show_advanced = true").expect("old config");
        assert!(!old.phone_multiplayer);
    }

    #[test]
    fn a_touch_target_is_finger_sized() {
        const { assert!(crate::touch::TOUCH >= 44.0) };
    }
}

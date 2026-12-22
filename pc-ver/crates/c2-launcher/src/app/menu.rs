//! The PC menu choice: the original's, the mod's, Ice Age's, Android's
//! (a game built from an APK) or any standalone game's own (owner request
//! 2026-11-05: an instance with several standalones and/or an APK picks
//! whose menu screens it shows). The 3DS takes the title art only.
use super::*;

impl Launcher {
    /// The game played has a base built from an APK (with or without
    /// standalones beside it).
    pub(super) fn has_phone_base(&self) -> bool {
        match self.active_recipe() {
            Some(r) => self
                .recipe_game(r)
                .first()
                .is_some_and(|g| crate::config::is_phone_game(g)),
            None => self
                .cfg
                .base
                .as_deref()
                .is_some_and(crate::config::is_phone_game),
        }
    }

    /// The standalone games played, each `(name, game folder)`: the
    /// recipe's (by entry id) or the Add-ons tab's that are on.
    pub(super) fn menu_games(&self) -> Vec<(String, PathBuf)> {
        let root = |p: &Path| c2_mods::pack::find_game_root(p).unwrap_or_else(|| p.to_path_buf());
        match self.active_recipe() {
            Some(u) => c2_mods::recipe::Recipe::load(&u.path)
                .map(|r| {
                    r.standalones
                        .iter()
                        .filter_map(|m| Some((m.id.clone(), root(u.folders.get(&m.id)?))))
                        .collect()
                })
                .unwrap_or_default(),
            None => self
                .cfg
                .standalones
                .iter()
                .filter(|a| a.enabled)
                .map(|a| (a.name(), root(&a.path)))
                .collect(),
        }
    }

    /// The menu the game is played with. A phone game on its own has the
    /// phone's menus only; beside standalones it has Android's, Ice Age's
    /// or a standalone's (its own folder has no PC frames). Android needs
    /// the APK's pictures: without a phone base it is the mod's.
    pub(super) fn menu_style(&self) -> MenuStyle {
        if self.plays_phone_game() {
            return MenuStyle::Mobile;
        }
        let phone = self.has_phone_base();
        let fallback = if phone {
            MenuStyle::Mobile
        } else {
            MenuStyle::Mod
        };
        match self.cfg.menu_style {
            MenuStyle::Mobile if !phone => MenuStyle::Mod,
            MenuStyle::Original | MenuStyle::Mod if phone => MenuStyle::Mobile,
            MenuStyle::Game if self.menu_game_dir().is_none() => fallback,
            s => s,
        }
    }

    /// The standalone whose menu is picked, if it is played.
    fn menu_game_dir(&self) -> Option<PathBuf> {
        let want = self.cfg.menu_game.as_deref()?;
        self.menu_games()
            .into_iter()
            .find(|(n, _)| n == want)
            .map(|(_, d)| d)
    }

    /// A Carnivores 2 install for the original's menus: the instance's own
    /// game if its base is the retail game (`bases/c2-vanilla.toml`), else
    /// another instance's that is. Never the old Game tab's folder (owner's
    /// report 2026-11-05: every instance showed JPHL's menus, the folder
    /// left there).
    pub(super) fn original_c2(&self) -> Option<PathBuf> {
        let vanilla = |u: &RecipeUse| {
            c2_mods::recipe::Recipe::load(&u.path).is_ok_and(|r| r.recipe.base == "c2-vanilla")
        };
        self.active_recipe()
            .into_iter()
            .chain(&self.cfg.remembered)
            .filter(|u| vanilla(u))
            .filter_map(|u| u.game.clone())
            .find(|g| describe_game(g).is_some())
    }

    /// `c2-pc` arguments for the menu (`--menu-art DIR`, `--mobile-menu`).
    pub(super) fn menu_args(&self) -> Vec<String> {
        let art = match self.menu_style() {
            MenuStyle::Original => self.original_c2(),
            MenuStyle::IceAge => self.cfg.ice_age.clone(),
            MenuStyle::Game => self.menu_game_dir(),
            MenuStyle::Mod => None,
            MenuStyle::Mobile => return vec!["--mobile-menu".into()],
        };
        art.map(|a| vec!["--menu-art".into(), a.display().to_string()])
            .unwrap_or_default()
    }

    /// Menu style choice (PC: the game's menus; the 3DS: the title art).
    pub(super) fn menu_style_ui(&mut self, ui: &mut egui::Ui, three_ds: bool) -> bool {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Menu:");
            if three_ds {
                let t = &mut self.cfg.three_ds;
                changed |= ui
                    .radio_value(&mut t.ice_age_title, false, "Carnivores 2")
                    .changed();
                changed |= ui
                    .radio_value(&mut t.ice_age_title, true, "Ice Age")
                    .changed();
            } else if self.plays_phone_game() {
                ui.label(
                    RichText::new("Android (a game built from an APK has the phone's menus only)")
                        .color(theme::sand()),
                );
            } else {
                changed |= self.pc_menu_choices(ui);
            }
        });
        let wants_ia = if three_ds {
            self.cfg.three_ds.ice_age_title
        } else {
            self.menu_style() == MenuStyle::IceAge
        };
        if wants_ia {
            changed |= self.ice_age_folder_ui(ui);
        }
        if !three_ds {
            self.dhc_terminal_ui(ui);
            changed |= self.advanced_dhc_ui(ui);
        }
        changed
    }

    /// "Advanced DHC OS UI: Always On", for this instance: shown only while
    /// the DHC OS terminal is on (the game ignores it otherwise). True when
    /// it changed.
    fn advanced_dhc_ui(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.edited_id().is_some_and(crate::game_cfg::terminal) {
            return false;
        }
        let changed = ui
            .checkbox(
                &mut self.cfg.advanced_dhc_ui,
                "Advanced DHC OS UI: Always On",
            )
            .changed();
        help(ui, crate::touch::DHC_ADVANCED_HELP.get());
        changed
    }

    /// The id of the instance being edited, as saved: the game reads the
    /// saved recipe, so an id changed in the editor counts once it is saved.
    fn edited_id(&self) -> Option<&str> {
        self.ui.recipe_edit.as_ref().map(|e| e.saved_id())
    }

    /// The DHC OS terminal switch of the instance being edited: the game's
    /// own `dhc_terminal` setting there (the same as its Options > Game row).
    fn dhc_terminal_ui(&mut self, ui: &mut egui::Ui) {
        use crate::game_cfg::{set_terminal, terminal};
        let Some(id) = self.edited_id().map(str::to_owned) else {
            return;
        };
        let mut on = terminal(&id);
        if ui
            .checkbox(&mut on, "DHC OS terminal (main menu and hunt setup)")
            .changed()
        {
            if let Err(e) = set_terminal(&id, on) {
                self.ui.note = Some((format!("Saving the game's settings: {e}"), theme::red()));
            }
        }
        help(
            ui,
            "An in-universe DinoHunt Corp terminal in place of the main menu and hunt setup, \
             with the game's own pictures and prices. On, it takes over from the menu chosen \
             above, the Android menus too (the hunt keeps the phone's touch controls). The same \
             switch as the game's Options > Game > DHC OS terminal, for this instance only: it \
             applies at once, without Save, and Cancel does not undo it. Never shown in Play \
             Vanilla. PC and Android only for now.",
        );
    }

    fn pc_menu_choices(&mut self, ui: &mut egui::Ui) -> bool {
        let phone = self.has_phone_base();
        let mut choices: Vec<(MenuStyle, Option<String>, String)> = Vec::new();
        if phone {
            choices.push((MenuStyle::Mobile, None, "Android".into()));
        } else {
            choices.push((MenuStyle::Original, None, "Original".into()));
            choices.push((MenuStyle::Mod, None, "Mod".into()));
        }
        choices.push((MenuStyle::IceAge, None, "Ice Age".into()));
        for (name, _) in self.menu_games() {
            choices.push((MenuStyle::Game, Some(name.clone()), name));
        }
        let now = self.menu_style();
        let mut changed = false;
        for (style, game, label) in choices {
            let on = now == style && (style != MenuStyle::Game || self.cfg.menu_game == game);
            let hover = match style {
                MenuStyle::Game => "This standalone game's own menu screens.",
                MenuStyle::Mobile => "The phone game's menus (from your APK).",
                _ => "",
            };
            let r = ui.radio(on, label);
            let r = if hover.is_empty() {
                r
            } else {
                r.on_hover_text(hover)
            };
            if r.clicked() && !on {
                self.cfg.menu_style = style;
                if game.is_some() {
                    self.cfg.menu_game = game;
                }
                changed = true;
            }
        }
        if !phone {
            ui.add_enabled(false, egui::RadioButton::new(false, "Android"))
                .on_disabled_hover_text(
                    "The Android menus need a game built from your APK as the base \
                     (its call, binocular, map and menu pictures).",
                );
        }
        changed
    }

    fn ice_age_folder_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            let shown = self
                .cfg
                .ice_age
                .as_ref()
                .map_or("Ice Age folder: not set".to_string(), |p| {
                    format!("Ice Age folder: {}", p.display())
                });
            let ok = self
                .cfg
                .ice_age
                .as_deref()
                .is_some_and(|p| describe_game(p).is_some());
            ui.label(RichText::new(shown).color(if ok { theme::path() } else { theme::red() }));
            if ui.button("Browse...").clicked() {
                if let Some(p) = crate::pick::FileDialog::new().pick_folder() {
                    self.cfg.ice_age = Some(p);
                    changed = true;
                }
            }
        });
        help(
            ui,
            "Your own Carnivores: Ice Age folder (the one with HUNTDAT); its menu art only.",
        );
        changed
    }
}

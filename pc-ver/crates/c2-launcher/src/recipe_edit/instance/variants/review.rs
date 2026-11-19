//! The species registry's decisions in the instance's last build
//! (docs/SPECIES-VARIANTS.md D42, D21): how each variant is picked from the
//! hunt menu, with a correction the user can store in the recipe, and the
//! variant IDs lost since an earlier build, to rebind or dismiss. Answers go
//! into `[settings.species]` and act at the next build; the panel only
//! reads the built game.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use c2_formats::mee::MenuIdentity;
use c2_mods::recipe::Recipe;
use c2_mods::species::review::{self, Review, SourceReview, VariantReview};
use c2_mods::species::settings::{MenuChoice, SpeciesSettings};
use eframe::egui::{self, RichText};

use crate::app::help;
use crate::theme;

/// One read: the folder, its `SPECIES.TOML`'s time, what it held.
type Read = (PathBuf, Option<SystemTime>, Result<Option<Review>, String>);

/// The last read of the built game, reread when its `SPECIES.TOML`
/// changes.
#[derive(Default)]
pub(in crate::recipe_edit::instance) struct Cache {
    read: Option<Read>,
}

impl Cache {
    fn get(&mut self, huntdat: &Path) -> &Result<Option<Review>, String> {
        let stamp = std::fs::metadata(huntdat.join("SPECIES.TOML"))
            .and_then(|m| m.modified())
            .ok();
        let stale = !matches!(&self.read, Some((p, s, _)) if p == huntdat && *s == stamp);
        if stale {
            self.read = Some((huntdat.to_path_buf(), stamp, review::read(huntdat)));
        }
        match &self.read {
            Some((_, _, r)) => r,
            None => &Ok(None),
        }
    }
}

/// Where `c2-pc play --recipe` builds the instance (`mods_cli::recipe_pack_dir`).
fn huntdat(r: &Recipe) -> PathBuf {
    let id = c2_mods::manifest::slug(&r.recipe.id);
    let id = if id.is_empty() { "recipe".into() } else { id };
    crate::config::data_dir()
        .join("packs")
        .join(format!("recipe-{id}"))
        .join("HUNTDAT")
}

/// A change a row asks for. Applied after the rows are drawn.
enum Act {
    Identity(String, Option<MenuChoice>),
    Rebind(String, String),
    Dismiss(String),
    ForgetLost(String),
}

fn identity_text(i: MenuIdentity, menu: &[(String, String, usize)]) -> String {
    match i {
        MenuIdentity::Slot(k) => match menu.iter().find(|(_, _, s)| *s == k) {
            Some((_, name, _)) => format!("picked with {name} (slot {k})"),
            None => format!("slot {k}"),
        },
        MenuIdentity::Roaming => "roaming".into(),
        MenuIdentity::Unselectable => "never picked (spawns by its own rules)".into(),
    }
}

fn choice_text(c: &MenuChoice, menu: &[(String, String, usize)]) -> String {
    match c {
        MenuChoice::Roaming => "Roaming".into(),
        MenuChoice::Unselectable => "Never picked".into(),
        MenuChoice::With(id) => match menu.iter().find(|(m, _, _)| m == id) {
            Some((_, name, _)) => format!("With {name}"),
            None => format!("With {id}"),
        },
    }
}

/// The panel.
pub(super) fn section_ui(ui: &mut egui::Ui, r: &mut Recipe, cache: &mut Cache) {
    let path = huntdat(r);
    egui::CollapsingHeader::new(
        RichText::new("Last build: what the registry decided").color(theme::sand()),
    )
    .id_salt("species-review")
    .default_open(false)
    .show(ui, |ui| {
        help(
            ui,
            "How each animal of the last build is picked from the hunt menu, by source and \
                 species. Choose another identity where the registry got one wrong; your choice \
                 is saved in the recipe, so anyone using it gets the same fix, and acts at the \
                 next build. Lost IDs are skins whose model moved or went away since an earlier \
                 build: rebind each to its new ID so its trophies and found skins follow.",
        );
        let review = match cache.get(&path) {
            Ok(Some(rv)) => rv.clone(),
            Ok(None) => {
                help(
                    ui,
                    "No registry in the last build yet: play or rebuild the instance once.",
                );
                return;
            }
            Err(e) => {
                ui.label(
                    RichText::new(format!("Could not read the last build: {e}"))
                        .color(theme::dim()),
                );
                return;
            }
        };
        let mut acts = Vec::new();
        for src in &review.sources {
            source_ui(
                ui,
                &r.settings.species,
                src,
                &review.menu_species,
                &mut acts,
            );
        }
        let s = &mut r.settings.species;
        for a in acts {
            match a {
                Act::Identity(v, c) => s.set_identity(&v, c),
                Act::Rebind(old, new) => s.rebind(&old, &new),
                Act::Dismiss(old) => s.dismiss(&old),
                Act::ForgetLost(old) => s.forget_lost(&old),
            }
        }
    });
}

fn source_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    src: &SourceReview,
    menu: &[(String, String, usize)],
    acts: &mut Vec<Act>,
) {
    let chosen = src
        .species
        .iter()
        .flat_map(|sp| &sp.variants)
        .filter(|v| s.identity_of(&v.id).is_some())
        .count();
    let mut title = format!("{} — {} species", src.id, src.species.len());
    if chosen > 0 {
        title.push_str(&format!(", {chosen} corrected"));
    }
    if !src.lost.is_empty() {
        title.push_str(&format!(", {} lost IDs", src.lost.len()));
    }
    egui::CollapsingHeader::new(title)
        .id_salt(("species-review-source", &src.id))
        .default_open(false)
        .show(ui, |ui| {
            for l in &src.lost {
                lost_ui(ui, s, l, acts);
            }
            for sp in &src.species {
                ui.label(RichText::new(&sp.name).color(theme::gold()));
                for v in &sp.variants {
                    ui.push_id(&v.id, |ui| variant_ui(ui, s, v, menu, acts));
                }
            }
        });
}

fn variant_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    v: &VariantReview,
    menu: &[(String, String, usize)],
    acts: &mut Vec<Act>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.add_space(12.0);
        let mut name = v.name.clone();
        if v.confirmed {
            name.push_str(" (confirmed by you)");
        }
        ui.label(RichText::new(name).color(theme::text()));
        ui.label(RichText::new(identity_text(v.identity, menu)).color(theme::dim()));
        let current = s.identity_of(&v.id);
        let shown = current.map_or("As decided".to_string(), |c| {
            format!("{} (next build)", choice_text(c, menu))
        });
        egui::ComboBox::from_id_salt("menu-identity")
            .width(220.0)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(current.is_none(), "As decided")
                    .clicked()
                {
                    acts.push(Act::Identity(v.id.clone(), None));
                }
                let mut options = vec![MenuChoice::Roaming, MenuChoice::Unselectable];
                options.extend(menu.iter().map(|(id, _, _)| MenuChoice::With(id.clone())));
                for c in options {
                    let on = current == Some(&c);
                    if ui.selectable_label(on, choice_text(&c, menu)).clicked() {
                        acts.push(Act::Identity(v.id.clone(), Some(c)));
                    }
                }
            });
    });
}

fn lost_ui(
    ui: &mut egui::Ui,
    s: &SpeciesSettings,
    l: &c2_mods::species::rebind::Lost,
    acts: &mut Vec<Act>,
) {
    let old = &l.old.id.0;
    ui.push_id(("lost", old), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("Lost: {} ({old})", l.old.name)).color(theme::text()));
            match s.rebound(old) {
                Some(new) => {
                    ui.label(
                        RichText::new(format!("rebound to {new} (next build)")).color(theme::dim()),
                    );
                }
                None if s.answered_lost(old) => {
                    ui.label(RichText::new("no replacement").color(theme::dim()));
                }
                None => {
                    for p in &l.proposals {
                        if ui.small_button(format!("Rebind to {p}")).clicked() {
                            acts.push(Act::Rebind(old.clone(), p.0.clone()));
                        }
                    }
                    if ui.small_button("No replacement").clicked() {
                        acts.push(Act::Dismiss(old.clone()));
                    }
                }
            }
            if s.answered_lost(old) && ui.small_button("Undo").clicked() {
                acts.push(Act::ForgetLost(old.clone()));
            }
        });
    });
}

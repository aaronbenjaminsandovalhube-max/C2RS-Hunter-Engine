//! The review of earlier skin confirmations (docs/SPECIES-VARIANTS.md D54).
//!
//! A `[[settings.species.confirm]]` written before 0.8.0 only named a skin
//! as another species' in the record and the Field Guide. Since D53 a
//! placement also makes the skin picked with its species. A build keeps the
//! earlier keys' original meaning; this lists, from the preview, each
//! confirmed animal that would behave differently if converted, with what
//! changes, and offers Keep original behaviour (saved as
//! `legacy_confirm = "kept"`) or Convert to the new variant system (the
//! recipe file backed up first; the editor's Save keeps it, Discard undoes
//! it). Opening or reading the review saves nothing.

use std::path::{Path, PathBuf};

use c2_formats::mee::MenuIdentity;
use c2_mods::recipe::Recipe;
use c2_mods::species::review::Review;
use c2_mods::species::settings::{LegacyConfirm, SpeciesSettings};
use eframe::egui::{self, RichText};

use super::fix::identity_words;
use crate::app::help;
use crate::theme;

/// A confirmed animal whose hunt-menu identity conversion would change.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Item {
    pub id: String,
    pub label: String,
    /// The species it was confirmed into, and its name.
    pub target: String,
    pub target_name: String,
    pub now: MenuIdentity,
    pub after: MenuIdentity,
    /// The species has custom rarity (which already redraws its skin).
    pub rarity: bool,
}

/// The earlier confirmations of animals with an entry of their own whose
/// identity would change if converted, read from the registry the recipe
/// makes now (`rv`, which keeps their original meaning).
pub(crate) fn items(s: &SpeciesSettings, rv: Option<&Review>) -> Vec<Item> {
    let Some(rv) = rv else { return Vec::new() };
    let species = || rv.sources.iter().flat_map(|s| &s.species);
    let mut out = Vec::new();
    for c in &s.confirm {
        let Some(v) = species()
            .flat_map(|sp| &sp.variants)
            .find(|v| v.id == c.candidate)
        else {
            // A model with no entry, or not in the game: a conversion
            // changes nothing for it.
            continue;
        };
        let Some(target) = species().find(|sp| sp.id == c.species) else {
            continue;
        };
        let after = match target.menu_slot {
            Some(k) => MenuIdentity::Slot(k),
            None => match target
                .variants
                .iter()
                .find(|o| o.id != v.id)
                .map(|o| o.identity)
            {
                Some(i) => i,
                None => continue,
            },
        };
        if after != v.identity {
            out.push(Item {
                id: v.id.clone(),
                label: v.name.clone(),
                target: target.id.clone(),
                target_name: target.name.clone(),
                now: v.identity,
                after,
                rarity: s.rarity_of(&target.id).is_some(),
            });
        }
    }
    out
}

/// Whether the review asks for an answer: earlier confirmations that would
/// change, not kept yet.
pub(crate) fn asking(s: &SpeciesSettings, items: &[Item]) -> bool {
    s.legacy_confirm.is_none() && !items.is_empty()
}

/// What converting `i` changes: `(what, how)`.
pub(crate) fn changes(i: &Item, rv: Option<&Review>) -> Vec<(&'static str, String)> {
    let t = &i.target_name;
    let spawning = match i.after {
        MenuIdentity::Slot(_) => format!(
            "Picking {t} on the hunt menu also counts as picking it, so it can spawn where its \
             own rules allow whenever {t} is picked."
        ),
        MenuIdentity::Roaming => "Offered as a roaming animal, as its species is.".into(),
        MenuIdentity::Unselectable => {
            "Never picked from the menu; it spawns only by its own rules.".into()
        }
    };
    vec![
        (
            "Hunt menu",
            format!(
                "Now {}; converted, {}.",
                identity_words(i.now, rv),
                identity_words(i.after, rv)
            ),
        ),
        ("Spawning", spawning),
        (
            "Rarity",
            if i.rarity {
                format!("Unchanged: {t}'s custom rarity already includes it.")
            } else {
                "Unchanged.".into()
            },
        ),
        ("Grouping", format!("Unchanged: already a skin of {t}.")),
        ("Stats and score", "Unchanged: its own.".into()),
        (
            "Record and trophies",
            format!("Unchanged: already recorded as {t}; trophies keep their identity."),
        ),
    ]
}

/// A free backup name beside `path`.
fn backup_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map_or("recipe.toml".into(), |n| n.to_string_lossy().into_owned());
    (1..)
        .map(|n| match n {
            1 => path.with_file_name(format!("{name}.before-variant-conversion.bak")),
            n => path.with_file_name(format!("{name}.before-variant-conversion-{n}.bak")),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| path.with_file_name(format!("{name}.bak")))
}

/// Converts the recipe's earlier keys after copying its file (as saved)
/// beside it. Returns where the copy is (none: no file saved yet).
pub(crate) fn convert(r: &mut Recipe, path: &Path) -> Result<Option<PathBuf>, String> {
    let backup = if path.is_file() {
        let to = backup_path(path);
        std::fs::copy(path, &to).map_err(|e| format!("backing up the recipe: {e}"))?;
        Some(to)
    } else {
        None
    };
    r.settings.species.convert_legacy();
    Ok(backup)
}

/// The review, when the recipe has earlier confirmations that would change.
pub(crate) fn ui(
    ui: &mut egui::Ui,
    r: &mut Recipe,
    items: &[Item],
    path: &Path,
    rv: Option<&Review>,
) {
    if items.is_empty() {
        return;
    }
    let s = &r.settings.species;
    let mut keep = false;
    let mut convert_now = false;
    if s.legacy_confirm == Some(LegacyConfirm::Kept) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} earlier skin confirmation(s) keep their original meaning.",
                    items.len()
                ))
                .color(theme::dim()),
            );
            convert_now = ui
                .small_button("Convert to the new variant system")
                .clicked();
        });
    } else {
        ui.label(
            RichText::new(format!(
                "Earlier skin confirmations ({}): their meaning changed in 0.8.0",
                items.len()
            ))
            .color(theme::gold()),
        );
        help(
            ui,
            "This recipe confirms animals as skins of another species the way earlier versions \
             did: their names in the record and the Field Guide only. They keep that meaning \
             until you convert them. Converted, each is also picked with its species, as below.",
        );
        for i in items {
            ui.push_id(("legacy", &i.id), |ui| {
                ui.label(
                    RichText::new(format!("{} as {}", i.label, i.target_name)).color(theme::text()),
                );
                egui::Grid::new("changes")
                    .num_columns(2)
                    .spacing([8.0, 2.0])
                    .show(ui, |ui| {
                        for (what, how) in changes(i, rv) {
                            ui.label(RichText::new(what).color(theme::sand()));
                            ui.add(egui::Label::new(RichText::new(how).color(theme::dim())).wrap());
                            ui.end_row();
                        }
                    });
            });
        }
        ui.horizontal(|ui| {
            keep = ui
                .button("Keep original behaviour")
                .on_hover_text("Saved in the recipe; nothing about the game changes.")
                .clicked();
            convert_now = ui
                .button("Convert to the new variant system")
                .on_hover_text(
                    "The recipe file is backed up first; Save keeps the conversion, Discard \
                     changes undoes it.",
                )
                .clicked();
        });
    }
    if keep {
        r.settings.species.legacy_confirm = Some(LegacyConfirm::Kept);
    }
    if convert_now {
        let note = match convert(r, path) {
            Ok(Some(b)) => format!("Converted; the recipe as it was is in {}.", b.display()),
            Ok(None) => "Converted.".into(),
            Err(e) => format!("Not converted: {e}"),
        };
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("legacy-convert-note"), note));
    }
    if let Some(note) = ui
        .ctx()
        .data(|d| d.get_temp::<String>(egui::Id::unique("legacy-convert-note")))
    {
        ui.label(RichText::new(note).color(theme::dim()));
    }
    ui.add_space(6.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_mods::species::review::{SourceReview, SpeciesReview, VariantReview};
    use c2_mods::species::settings::Confirm;

    fn variant(id: &str, identity: MenuIdentity) -> VariantReview {
        VariantReview {
            id: id.into(),
            name: id.into(),
            file: String::new(),
            identity,
            confirmed: true,
            secret: false,
            before: None,
            declared: None,
            declared_name: None,
            source_score: None,
            built_score: 0.0,
        }
    }

    fn review() -> Review {
        Review {
            sources: vec![SourceReview {
                id: "base".into(),
                species: vec![SpeciesReview {
                    id: "base:menu:stego".into(),
                    name: "Stegosaurus".into(),
                    menu_slot: Some(0),
                    variants: vec![
                        variant("base:stego.car", MenuIdentity::Slot(0)),
                        // Confirmed into Stegosaurus, never picked (as
                        // before 0.8.0).
                        variant("base:troodon.car", MenuIdentity::Unselectable),
                    ],
                    ..Default::default()
                }],
                lost: Vec::new(),
            }],
            ..Default::default()
        }
    }

    fn settings() -> SpeciesSettings {
        let mut s = SpeciesSettings::default();
        s.confirm.push(Confirm {
            candidate: "base:troodon.car".into(),
            species: "base:menu:stego".into(),
        });
        // A model with no entry: nothing would change for it.
        s.confirm.push(Confirm {
            candidate: "base:models/stego_df.car".into(),
            species: "base:menu:stego".into(),
        });
        s
    }

    #[test]
    fn only_confirmations_that_would_change_are_listed_and_viewing_saves_nothing() {
        let s = settings();
        let list = items(&s, Some(&review()));
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].now, MenuIdentity::Unselectable);
        assert_eq!(list[0].after, MenuIdentity::Slot(0));
        assert!(asking(&s, &list));
        let what: Vec<&str> = changes(&list[0], None).iter().map(|c| c.0).collect();
        assert_eq!(
            what,
            [
                "Hunt menu",
                "Spawning",
                "Rarity",
                "Grouping",
                "Stats and score",
                "Record and trophies"
            ]
        );
        // Reading the list changed nothing.
        assert_eq!(s, settings());
        // Kept: no longer asking, keys untouched.
        let mut kept = s.clone();
        kept.legacy_confirm = Some(LegacyConfirm::Kept);
        assert!(!asking(&kept, &items(&kept, Some(&review()))));
        assert_eq!(kept.confirm.len(), 2);
        // No preview yet: nothing claimed.
        assert!(items(&s, None).is_empty());
    }

    #[test]
    fn converting_backs_up_the_recipe_file_first() {
        let dir = std::env::temp_dir().join(format!("c2rs-legacy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("genesis.toml");
        let mut r = Recipe::default();
        r.settings.species = settings();
        std::fs::write(&path, r.to_toml()).expect("write");
        let backup = convert(&mut r, &path)
            .expect("converted")
            .expect("a backup");
        assert!(r.settings.species.confirm.is_empty());
        assert_eq!(
            r.settings.species.confirmed("base:troodon.car").as_deref(),
            Some("base:menu:stego")
        );
        let saved = std::fs::read_to_string(&backup).expect("backup");
        assert!(saved.contains("[[settings.species.confirm]]"));
        assert!(
            !backup.to_string_lossy().ends_with(".toml"),
            "not listed as a recipe"
        );
        // A second conversion keeps the first backup.
        std::fs::write(&path, "x").expect("write");
        let second = convert(&mut Recipe::default(), &path)
            .expect("ok")
            .expect("backup");
        assert_ne!(second, backup);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

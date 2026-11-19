//! The Variant manager's view (docs/SPECIES-VARIANTS.md D53): a red mark
//! while a skin needs a decision, the skins with issues (each with Fix),
//! the registry level, then every entry with its skins, the cross-mod
//! links, and the variant cards from earlier versions.
//!
//! Same-source groupings (the registry's, from each mod's own data) and
//! cross-mod links (the recipe's) are shown together but stay apart in the
//! recipe: a skin's place is `[[settings.species.skin]]`, a link
//! `[[settings.species.link]]`.

mod fix;
mod issues;
mod picker;

use c2_formats::mee::MenuIdentity;
use c2_mods::recipe::Recipe;
use c2_mods::species::review::Review;
use c2_mods::species::settings::{Entry, MenuChoice, RegistryMode};
use eframe::egui::{self, RichText};

use super::review::{self, Act};
use super::{cards, Dinos, Editor};
use crate::app::help;
use crate::theme;

use issues::{Issue, Why};

/// The manager's own state: the Fix window and the entries' filter.
#[derive(Default)]
pub(super) struct State {
    fix: Option<fix::Fix>,
    filter: String,
}

/// A source's name for people: the catalog's, the base game's, else its
/// ID.
pub(super) fn source_name(names: &[(String, String)], id: &str) -> String {
    if id == "base" {
        return "Base game".into();
    }
    names
        .iter()
        .find(|(i, _)| i == id)
        .map_or_else(|| id.to_string(), |(_, n)| n.clone())
}

/// The menu choice that gives identity `i` back (a slot: its menu
/// species).
fn choice_for(i: MenuIdentity, review: &Review) -> Option<MenuChoice> {
    Some(match i {
        MenuIdentity::Slot(k) => {
            MenuChoice::With(review.menu_species.iter().find(|m| m.2 == k)?.0.clone())
        }
        MenuIdentity::Roaming => MenuChoice::Roaming,
        MenuIdentity::Unselectable => MenuChoice::Unselectable,
    })
}

pub(super) fn ui(
    ui: &mut egui::Ui,
    r: &mut Recipe,
    dinos: Dinos,
    state: &mut Editor,
    handle: &mut crate::jobs::Handle,
    tools: Option<&std::path::Path>,
) {
    let catalog = dinos.catalog;
    let built = review::read(r, &mut state.review);
    let rv = built.as_ref().ok().and_then(Option::as_ref);
    let names: Vec<(String, String)> = catalog
        .map(|c| {
            c.species
                .iter()
                .map(|s| (s.source.clone(), s.source_name.clone()))
                .collect()
        })
        .unwrap_or_default();
    let list = issues::issues(&r.settings.species, catalog, rv);
    let all = rv.map_or_else(Vec::new, |rv| {
        picker::choices(rv, &r.settings.species, &names)
    });

    ui.horizontal(|ui| {
        ui.label(RichText::new("Variant manager").color(theme::section()));
        if !list.is_empty() {
            ui.label(RichText::new("!").color(theme::red()).strong())
                .on_hover_text(format!(
                    "{} skin{} need{} your decision",
                    list.len(),
                    if list.len() == 1 { "" } else { "s" },
                    if list.len() == 1 { "s" } else { "" }
                ));
        }
    });
    help(
        ui,
        "Every hunt-menu entry with the skins that spawn as it, each mod's skins and the ones \
         you joined. Spawn shares, scores, menu identities and Field Guide secrets are set per \
         entry; skins the registry could not place are listed first. Your choices are saved in \
         the recipe, so sharing it shares them, and act at the next build.",
    );
    if dinos.reading {
        ui.label(RichText::new("Reading the add-ons…").color(theme::dim()));
    }
    registry_level(ui, r);
    ui.add_space(4.0);

    let mut acts: Vec<Act> = Vec::new();
    let mut fix_req: Option<(String, String, bool, Option<String>)> = None;
    issues_ui(ui, r, &list, rv, &mut acts, &mut fix_req);
    ui.add_space(6.0);

    match &built {
        Ok(Some(rv)) => {
            ui.horizontal(|ui| {
                ui.label("Find an entry");
                ui.add(egui::TextEdit::singleline(&mut state.manager.filter).desired_width(200.0));
            });
            review::entries_ui(
                ui,
                r,
                rv,
                &mut state.review,
                handle,
                tools,
                &state.manager.filter,
                &names,
                &mut acts,
            );
        }
        Ok(None) => help(
            ui,
            "The entries appear once the instance has been played or built with the species \
             registry.",
        ),
        Err(e) => {
            ui.label(
                RichText::new(format!("Could not read the last build: {e}")).color(theme::dim()),
            );
        }
    }
    let mut moved = None;
    review::apply(r, acts, &mut moved);
    if let Some((id, label, model)) = moved {
        fix_req = Some((id, label, model, None));
    }
    if let Some((id, label, model, suggested)) = fix_req {
        state.manager.fix = Some(fix::Fix::new(
            &id,
            &label,
            model,
            suggested.as_deref(),
            &all,
        ));
    }
    ui.add_space(6.0);
    cards::section_ui(ui, r, dinos, state);

    // The Fix window, over the page.
    if let Some(f) = state.manager.fix.as_mut() {
        match fix::window(ui.ctx(), f, &all, rv, &r.settings.species) {
            Some(fix::Outcome::Apply) => {
                f.apply(&mut r.settings.species);
                state.manager.fix = None;
            }
            Some(fix::Outcome::Cancel) => state.manager.fix = None,
            None => {}
        }
    }
}

/// The registry's level for this instance.
fn registry_level(ui: &mut egui::Ui, r: &mut Recipe) {
    ui.horizontal(|ui| {
        let s = &mut r.settings.species;
        ui.label("Species registry");
        egui::ComboBox::from_id_salt("species-registry-mode")
            .selected_text(s.registry.label())
            .show_ui(ui, |ui| {
                for m in [
                    RegistryMode::Off,
                    RegistryMode::Shadow,
                    RegistryMode::Active,
                ] {
                    ui.selectable_value(&mut s.registry, m, m.label());
                }
            })
            .response
            .on_hover_text(
                "Active (the default): the hunt menu, the record and the Field Guide follow the \
                 registry and the choices below. Shadow only writes a report; Off leaves the \
                 registry out.",
            );
    });
}

/// The skins with issues, each with what answers it.
fn issues_ui(
    ui: &mut egui::Ui,
    r: &mut Recipe,
    list: &[Issue],
    rv: Option<&Review>,
    acts: &mut Vec<Act>,
    fix: &mut Option<(String, String, bool, Option<String>)>,
) {
    if list.is_empty() {
        ui.label(RichText::new("No skins need a decision.").color(theme::dim()));
        return;
    }
    let unplaced = list.iter().filter(|i| !i.why.is_review()).count();
    let reviews = list.len() - unplaced;
    ui.label(RichText::new(format!("Skins with issues ({})", list.len())).color(theme::red()));
    let s = &r.settings.species;
    for i in list.iter().filter(|i| !i.why.is_review()) {
        ui.push_id(("issue", &i.id), |ui| match &i.why {
            Why::Lost => {
                let lost = rv.and_then(|rv| {
                    rv.sources
                        .iter()
                        .flat_map(|s| &s.lost)
                        .find(|l| l.old.id.0 == i.id)
                });
                if let Some(l) = lost {
                    review::lost_ui(ui, s, l, acts);
                }
            }
            why => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&i.label).color(theme::text()));
                    let reason = match why {
                        Why::Unplaced { .. } if i.model_only => "a model no entry uses",
                        Why::Unplaced { .. } => "not declared a skin of any species by its mod",
                        Why::Pending => "taken out of its entry, no place yet",
                        Why::NoTemplate => "its own entry needs an animal to copy",
                        _ => "",
                    };
                    ui.label(
                        RichText::new(format!("({}: {reason})", i.source)).color(theme::dim()),
                    );
                    if ui.small_button("Fix").clicked() {
                        let suggested = match why {
                            Why::Unplaced { suggested } => suggested.clone(),
                            _ => None,
                        };
                        *fix = Some((i.id.clone(), i.label.clone(), i.model_only, suggested));
                    }
                });
            }
        });
    }
    if reviews == 0 {
        return;
    }
    ui.add_space(4.0);
    ui.label(
        RichText::new(format!(
            "Changes since earlier versions ({reviews}): this recipe was made before 0.8.0"
        ))
        .color(theme::gold()),
    );
    help(
        ui,
        "The species registry changes how some animals are picked, grouped and spawned. Keep \
         each change or answer otherwise; each answer is saved in the recipe.",
    );
    let mut keep_all = false;
    let mut keep: Vec<(String, String)> = Vec::new();
    for i in list.iter().filter(|i| i.why.is_review()) {
        ui.push_id(("review", &i.id), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&i.label).color(theme::text()));
                match &i.why {
                    Why::Identity { before, now } => {
                        ui.label(
                            RichText::new(format!(
                                "was {}, now {}",
                                fix::identity_words(*before, rv),
                                fix::identity_words(*now, rv)
                            ))
                            .color(theme::dim()),
                        );
                        if let Some(rv) = rv {
                            if let Some(c) = choice_for(*now, rv) {
                                if ui.small_button("Keep").clicked() {
                                    acts.push(Act::Identity(i.id.clone(), Some(c)));
                                }
                            }
                            if let Some(c) = choice_for(*before, rv) {
                                if ui.small_button("As before").clicked() {
                                    acts.push(Act::Identity(i.id.clone(), Some(c)));
                                }
                            }
                        }
                    }
                    Why::AutoSkin { species } | Why::Grouped { species } => {
                        let name = rv
                            .and_then(|rv| {
                                rv.sources
                                    .iter()
                                    .flat_map(|s| &s.species)
                                    .find(|sp| sp.id == *species)
                            })
                            .map_or(species.as_str(), |sp| sp.name.as_str());
                        let what = if matches!(i.why, Why::AutoSkin { .. }) {
                            format!("now spawns as a skin of {name}")
                        } else {
                            format!("now a skin of {name}")
                        };
                        ui.label(RichText::new(what).color(theme::dim()));
                        if ui.small_button("Keep").clicked() {
                            keep.push((i.id.clone(), species.clone()));
                        }
                        if ui.small_button("Fix").clicked() {
                            *fix = Some((i.id.clone(), i.label.clone(), i.model_only, None));
                        }
                    }
                    _ => {}
                }
            });
        });
    }
    if ui
        .button("Keep all remaining changes")
        .on_hover_text("Marks this recipe as reviewed for 0.8.0; nothing above is asked again.")
        .clicked()
    {
        keep_all = true;
    }
    for (id, species) in keep {
        r.settings
            .species
            .set_entry(&id, Some(Entry::Species(species)));
    }
    if keep_all {
        r.settings.species.mark_reviewed();
    }
}

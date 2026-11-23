//! The Needs review cards (docs/SPECIES-VARIANTS.md D53): one per skin
//! without a place, with the three corrections the registry supports.
//!
//! - **Make secret**: the skin stays where the build puts it and is
//!   hidden in the Field Guide until found (`secret = true`). Secrecy is
//!   independent of placement; a skin taken out of its entry is kept as an
//!   entry of its own at the same time.
//! - **Separate option**: the skin is its own species and keeps its menu
//!   identity (`own`). A model-only skin has no entry to keep, so it asks
//!   which animal's entry to copy (the Fix window).
//! - **Move to existing menu entry**: placed in a chosen species
//!   (`[[settings.species.skin]] entry`), a gendered group merged first.
//!
//! None of them touches the mod's files or changes the skin's source.

use c2_mods::species::review::Review;
use c2_mods::species::settings::SpeciesSettings;
use eframe::egui::{self, RichText};

use super::fix::{identity_words, Fix, Mode};
use super::issues::{Issue, Why};
use super::picker::{self, Choice};
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Secret,
    Separate,
    Move,
}

/// One card's choices, kept while the user decides.
#[derive(Debug, Default)]
pub(super) struct Card {
    pub action: Option<Action>,
    pub dest: Option<String>,
    pub search: String,
}

/// What a card's Apply asks for.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Do {
    Secret {
        id: String,
        pending: bool,
    },
    Own {
        id: String,
    },
    /// A model-only skin's own entry: the Fix window asks for the template.
    Template {
        id: String,
        label: String,
    },
    Move {
        id: String,
        label: String,
        model_only: bool,
        to: Choice,
    },
}

/// Saves `d` in `s`. A model-only skin's own entry returns the Fix
/// window to open (its template is a choice the user makes there).
pub(super) fn apply(d: Do, s: &mut SpeciesSettings, all: &[Choice]) -> Option<Fix> {
    match d {
        Do::Secret { id, pending } => {
            if pending {
                s.set_own(&id, None, None);
            }
            s.set_secret(&id, true);
            None
        }
        Do::Own { id } => {
            s.set_own(&id, None, None);
            None
        }
        Do::Template { id, label } => {
            let mut f = Fix::new(&id, &label, true, None, all);
            f.mode = Mode::Own;
            Some(f)
        }
        Do::Move {
            id,
            label,
            model_only,
            to,
        } => {
            let mut f = Fix::new(&id, &label, model_only, None, all);
            f.target = Some(to);
            f.apply(s);
            None
        }
    }
}

fn reason(i: &Issue) -> &'static str {
    match &i.why {
        Why::Unplaced { .. } if i.model_only => "A model no entry uses.",
        Why::Unplaced { .. } => "Its mod does not declare it a skin of any species.",
        Why::Pending => "Taken out of its entry; no place yet.",
        Why::NoTemplate => "Its own entry needs an animal to copy.",
        _ => "",
    }
}

/// One card for `i`. Returns what Apply asked, and whether "More
/// options…" (the Fix window) was clicked.
pub(super) fn card(
    ui: &mut egui::Ui,
    i: &Issue,
    c: &mut Card,
    all: &[Choice],
    rv: Option<&Review>,
    source: &str,
) -> (Option<Do>, bool) {
    let mut done = None;
    let mut more = false;
    ui.group(|ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&i.label).strong().color(theme::text()));
            let tag = match &i.why {
                Why::Pending => "Taken out",
                _ => "Unassigned",
            };
            ui.label(RichText::new(tag).color(theme::red()).small());
        });
        ui.label(
            RichText::new(format!("Detected in {source}. {}", reason(i)))
                .color(theme::dim())
                .small(),
        );
        if let Some(v) = rv.and_then(|rv| {
            rv.sources
                .iter()
                .flat_map(|s| &s.species)
                .flat_map(|sp| &sp.variants)
                .find(|v| v.id == i.id)
        }) {
            let score = v
                .source_score
                .map_or(String::new(), |s| format!(" · score {s}"));
            ui.label(
                RichText::new(format!("{}{score}", identity_words(v.identity, rv)))
                    .color(theme::dim())
                    .small(),
            );
        }
        ui.radio_value(&mut c.action, Some(Action::Secret), "Make secret")
            .on_hover_text(
                "Hidden in the Field Guide until found. Where it spawns does not change.",
            );
        ui.radio_value(&mut c.action, Some(Action::Separate), "Separate option")
            .on_hover_text("Its own animal with its own menu identity.");
        ui.radio_value(
            &mut c.action,
            Some(Action::Move),
            "Move to existing menu entry",
        );
        if c.action == Some(Action::Move) {
            let label = all
                .iter()
                .find(|x| Some(&x.id) == c.dest.as_ref())
                .map_or("Choose a menu entry".to_string(), |x| x.label.clone());
            egui::ComboBox::from_id_salt(("needs-dest", &i.id))
                .width(260.0)
                .selected_text(label)
                .show_ui(ui, |ui| {
                    if let Some(p) =
                        picker::ui(ui, "needs-dest-list", &mut c.search, all, c.dest.as_deref())
                    {
                        c.dest = Some(p.id.clone());
                        ui.close();
                    }
                });
        }
        let ready = match c.action {
            None => false,
            Some(Action::Move) => c.dest.is_some(),
            Some(_) => true,
        };
        ui.horizontal(|ui| {
            if ui.add_enabled(ready, egui::Button::new("Apply")).clicked() {
                done = match c.action {
                    Some(Action::Secret) => Some(Do::Secret {
                        id: i.id.clone(),
                        pending: matches!(i.why, Why::Pending),
                    }),
                    Some(Action::Separate) if i.model_only => Some(Do::Template {
                        id: i.id.clone(),
                        label: i.label.clone(),
                    }),
                    Some(Action::Separate) => Some(Do::Own { id: i.id.clone() }),
                    Some(Action::Move) => {
                        all.iter()
                            .find(|x| Some(&x.id) == c.dest.as_ref())
                            .map(|to| Do::Move {
                                id: i.id.clone(),
                                label: i.label.clone(),
                                model_only: i.model_only,
                                to: to.clone(),
                            })
                    }
                    None => None,
                };
            }
            more = ui
                .small_button("More options…")
                .on_hover_text("Also: leave it out of this modpack, with what each answer changes.")
                .clicked();
        });
    });
    (done, more)
}

/// Whether a candidate is answered by the recipe without a placement: a
/// secret mark keeps it where the registry puts it.
pub(super) fn kept_secret(s: &SpeciesSettings, id: &str) -> bool {
    s.secret(id) && s.entry_of(id).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_mods::species::settings::Entry;

    fn choice(id: &str) -> Choice {
        Choice {
            id: id.into(),
            label: id.into(),
            source: "b".into(),
            merge: None,
        }
    }

    #[test]
    fn make_secret_keeps_the_place_and_only_hides_it() {
        let mut s = SpeciesSettings::default();
        assert!(apply(
            Do::Secret {
                id: "g:a".into(),
                pending: false
            },
            &mut s,
            &[]
        )
        .is_none());
        assert!(s.secret("g:a"));
        assert_eq!(s.entry_of("g:a"), None);
        assert!(kept_secret(&s, "g:a"));
    }

    #[test]
    fn a_secret_skin_taken_out_is_kept_as_its_own_animal() {
        let mut s = SpeciesSettings::default();
        s.set_entry("g:a", Some(Entry::Pending));
        apply(
            Do::Secret {
                id: "g:a".into(),
                pending: true,
            },
            &mut s,
            &[],
        );
        assert_eq!(s.entry_of("g:a"), Some(Entry::Own));
        assert!(s.secret("g:a"));
    }

    #[test]
    fn separate_and_move_save_the_skin_and_secrecy_stays_independent() {
        let mut s = SpeciesSettings::default();
        s.set_secret("g:a", true);
        apply(Do::Own { id: "g:a".into() }, &mut s, &[]);
        assert_eq!(s.entry_of("g:a"), Some(Entry::Own));
        assert!(s.secret("g:a"), "placement keeps the secret mark");
        let to = choice("b:menu:stego");
        apply(
            Do::Move {
                id: "g:a".into(),
                label: "A".into(),
                model_only: false,
                to,
            },
            &mut s,
            &[],
        );
        assert_eq!(
            s.entry_of("g:a"),
            Some(Entry::Species("b:menu:stego".into()))
        );
        assert!(s.secret("g:a"));
    }

    #[test]
    fn a_model_only_skin_needs_a_template_for_its_own_entry() {
        let mut s = SpeciesSettings::default();
        let f = apply(
            Do::Template {
                id: "g:m".into(),
                label: "m.car".into(),
            },
            &mut s,
            &[],
        )
        .expect("the Fix window");
        assert_eq!(f.mode, Mode::Own);
        assert!(!f.ready());
        assert_eq!(
            s.entry_of("g:m"),
            None,
            "nothing saved until it is answered"
        );
    }
}

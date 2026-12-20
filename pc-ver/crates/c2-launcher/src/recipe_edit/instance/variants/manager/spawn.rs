//! A dinosaur's spawn rules in the Variant manager: a secret animal (it
//! roams the map but the player never picked it) and kept off the hunt
//! menu, and for an aquatic one, listed in it (`offered`). They are the
//! recipe's `[settings.rules]` `secrets`, `hidden` and `offered`,
//! by the record names of the dinosaur's species.

use c2_mods::rules::{Rules, SecretRule};
use eframe::egui::{self, RichText};

use crate::app::help;
use crate::recipe_edit::rules::with_missing;
use crate::theme;

fn named(list: &[String], name: &str) -> bool {
    list.iter().any(|h| h.eq_ignore_ascii_case(name))
}

fn is_secret(r: &Rules, names: &[String]) -> bool {
    r.secrets.iter().any(|s| named(names, &s.animal))
}

fn is_hidden(r: &Rules, names: &[String]) -> bool {
    r.hidden.iter().any(|h| named(names, h))
}

fn is_offered(r: &Rules, names: &[String]) -> bool {
    r.offered.iter().any(|h| named(names, h))
}

/// Lists every name in the hunt menu (aquatics), or none.
fn set_offered(r: &mut Rules, names: &[String], on: bool) {
    r.offered.retain(|h| !named(names, h));
    if on {
        r.offered.extend(names.iter().cloned());
    }
}

/// Makes every name a secret animal (one at a time, anywhere) or none.
fn set_secret(r: &mut Rules, names: &[String], on: bool) {
    if on {
        for n in names {
            if !r.secrets.iter().any(|s| s.animal.eq_ignore_ascii_case(n)) {
                r.secrets.push(SecretRule {
                    animal: n.clone(),
                    count: 1,
                    areas: Vec::new(),
                });
            }
        }
    } else {
        r.secrets.retain(|s| !named(names, &s.animal));
    }
}

/// Keeps every name off the hunt menu, or none.
fn set_hidden(r: &mut Rules, names: &[String], on: bool) {
    r.hidden.retain(|h| !named(names, h));
    if on {
        r.hidden.extend(names.iter().cloned());
    }
}

/// The two switches for the dinosaur called `names`, and its secret
/// rules (how many, on which areas) while it is secret.
pub(super) fn ui(
    ui: &mut egui::Ui,
    r: &mut Rules,
    names: &[String],
    areas: &[String],
    aquatic: bool,
) {
    if names.is_empty() {
        return;
    }
    let (secret, hidden) = (is_secret(r, names), is_hidden(r, names));
    ui.horizontal_wrapped(|ui| {
        let mut on = secret;
        if ui
            .checkbox(&mut on, "Secret animal")
            .on_hover_text(
                "Roams the map at random, at least 40 cells from the hunter, though the player \
                 never picked it.",
            )
            .changed()
        {
            set_secret(r, names, on);
        }
        let mut off = hidden;
        if ui
            .checkbox(&mut off, "Not in the hunt menu")
            .on_hover_text("Stays in the game but can't be picked; it only appears as a secret.")
            .changed()
        {
            set_hidden(r, names, off);
        }
        if aquatic {
            let mut on = is_offered(r, names);
            if ui
                .checkbox(&mut on, "Allow selectable in hunt menu")
                .on_hover_text(
                    "Lists this aquatic in the hunt menu. It needs a score or a trophy spot; \
                     unscored aquatics are never offered. On a map without water it won't spawn.",
                )
                .changed()
            {
                set_offered(r, names, on);
            }
        }
    });
    if !secret {
        return;
    }
    for (k, s) in r
        .secrets
        .iter_mut()
        .enumerate()
        .filter(|(_, s)| named(names, &s.animal))
    {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(16.0);
            ui.label(RichText::new(&s.animal).color(theme::dim()));
            ui.add(
                egui::DragValue::new(&mut s.count)
                    .range(1..=32)
                    .prefix("× "),
            );
            ui.push_id(("secret-areas", k), |ui| areas_menu(ui, s, areas));
        });
    }
    help(
        ui,
        "Counts and areas apply to each secret animal of this dinosaur.",
    );
}

/// The areas a secret rule places its animals on.
fn areas_menu(ui: &mut egui::Ui, s: &mut SecretRule, areas: &[String]) {
    let shown = if s.areas.is_empty() {
        "every area".to_string()
    } else {
        s.areas.join(", ")
    };
    ui.menu_button(format!("on {shown}"), |ui| {
        let mut every = s.areas.is_empty();
        if ui.checkbox(&mut every, "Every area").changed() {
            s.areas.clear();
            if !every {
                s.areas.extend(areas.first().cloned());
            }
        }
        ui.separator();
        for (a, here) in with_missing(areas, &s.areas) {
            let mut on = named(&s.areas, &a);
            let text = if here {
                a.clone()
            } else {
                format!("{a} (not in this game)")
            };
            if ui.checkbox(&mut on, text).changed() {
                if on {
                    s.areas.push(a.clone());
                } else {
                    s.areas.retain(|x| !x.eq_ignore_ascii_case(&a));
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn secret_keeps_existing_rules_and_off_removes_all_of_them() {
        let mut r = Rules::default();
        r.secrets.push(SecretRule {
            animal: "rex".into(),
            count: 3,
            areas: vec!["A".into()],
        });
        let n = names(&["Rex", "Raptor"]);
        set_secret(&mut r, &n, true);
        assert_eq!(r.secrets.len(), 2);
        assert_eq!((r.secrets[0].count, r.secrets[0].areas.len()), (3, 1));
        assert!(is_secret(&r, &n));
        set_secret(&mut r, &n, false);
        assert!(r.secrets.is_empty());
    }

    #[test]
    fn hidden_toggles_without_doubling_and_leaves_other_animals() {
        let mut r = Rules {
            hidden: names(&["REX", "Spino"]),
            ..Rules::default()
        };
        let n = names(&["Rex"]);
        set_hidden(&mut r, &n, true);
        assert_eq!(r.hidden, ["Spino", "Rex"]);
        set_hidden(&mut r, &n, false);
        assert_eq!(r.hidden, ["Spino"]);
        assert!(!is_hidden(&r, &n));
    }

    #[test]
    fn offered_toggles_without_doubling() {
        let mut r = Rules::default();
        let n = names(&["Moschops"]);
        set_offered(&mut r, &n, true);
        set_offered(&mut r, &n, true);
        assert_eq!(r.offered, ["Moschops"]);
        assert!(is_offered(&r, &names(&["moschops"])));
        set_offered(&mut r, &n, false);
        assert!(r.offered.is_empty());
    }
}

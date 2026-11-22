//! Creature behavior's per-animal rows (`[[settings.behavior.animals]]`,
//! `c2_mods::behavior`): archetype, senses, capabilities, friends, foes,
//! juveniles and the hunter relationship. Auto mode's guess is shown beside
//! each animal, read-only, until auto mode exists (`docs/BEHAVIOR.md`,
//! phase 6).

use c2_formats::behavior::{self as fmt, Archetype, Capability};
use c2_mods::balance::Balance;
use c2_mods::behavior::{Animal, Behavior};
use c2_mods::recipe::Recipe;
use eframe::egui::{self, RichText};

use crate::app::{help, panel};
use crate::theme;

/// The capabilities the engine acts on, editable per animal.
fn editable() -> impl Iterator<Item = Capability> {
    Capability::ALL.into_iter().filter(|c| c.applied())
}

/// Auto mode's guess for the animal called `name` with AI number `ai`.
fn guess(r: &Recipe, name: &str, ai: Option<i32>) -> Option<Archetype> {
    let herbivore = r.settings.predation.as_ref().is_some_and(|p| {
        p.animals
            .iter()
            .any(|a| a.name.eq_ignore_ascii_case(name) && a.diet.eq_ignore_ascii_case("herbivore"))
    });
    Archetype::guess(ai?, herbivore)
}

/// An optional multiplier: "×1.00" (its own) until set.
fn factor_ui(ui: &mut egui::Ui, label: &str, v: &mut Option<f32>) {
    ui.label(label);
    let Some(x) = v else {
        if ui
            .button(RichText::new("×1.00").weak())
            .on_hover_text("Its own. Click to set.")
            .clicked()
        {
            *v = Some(1.0);
        }
        return;
    };
    let lo = fmt::SENSE_RANGE.0 as f32 / 100.0;
    let hi = fmt::SENSE_RANGE.1 as f32 / 100.0;
    let mut clear = false;
    ui.horizontal(|ui| {
        ui.add(
            egui::DragValue::new(x)
                .range(lo..=hi)
                .speed(0.01)
                .prefix("×"),
        );
        clear = ui.small_button("✕").on_hover_text("Its own").clicked();
    });
    if clear {
        *v = None;
    }
}

/// An optional range cap in cells: "no cap" until set.
fn cap_ui(ui: &mut egui::Ui, label: &str, v: &mut Option<u32>) {
    ui.label(label);
    let Some(x) = v else {
        if ui
            .button(RichText::new("no cap").weak())
            .on_hover_text("As far as its senses reach. Click to set.")
            .clicked()
        {
            *v = Some(40);
        }
        return;
    };
    let (lo, hi) = fmt::DETECT_RANGE;
    let mut clear = false;
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(x).range(lo..=hi).suffix(" cells"));
        clear = ui.small_button("✕").on_hover_text("No cap").clicked();
    });
    if clear {
        *v = None;
    }
}

fn archetype_ui(ui: &mut egui::Ui, id: &str, own: &mut Animal, guessed: Option<Archetype>) {
    let current = own.archetype.as_deref().and_then(Archetype::from_name);
    let text = match (&own.archetype, current) {
        (_, Some(a)) => RichText::new(a.name()),
        (Some(bad), None) => RichText::new(format!("{bad}?")).color(theme::red()),
        (None, None) => RichText::new("original").weak(),
    };
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(("archetype", id))
            .selected_text(text)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(own.archetype.is_none(), "original")
                    .clicked()
                {
                    own.archetype = None;
                }
                for a in Archetype::ALL {
                    if ui.selectable_label(current == Some(a), a.name()).clicked() {
                        own.archetype = Some(a.name().into());
                    }
                }
            });
        if let Some(g) = guessed.filter(|g| current != Some(*g)) {
            if ui
                .small_button(RichText::new(format!("guess: {}", g.name())).weak())
                .on_hover_text("Auto mode's guess from its AI. Click to use it.")
                .clicked()
            {
                own.archetype = Some(g.name().into());
            }
        }
    });
}

fn senses_ui(ui: &mut egui::Ui, id: &str, own: &mut Animal) {
    let s = &mut own.senses;
    let label = if s.is_empty() { "its own" } else { "changed" };
    ui.menu_button(label, |ui| {
        egui::Grid::new(("senses", id))
            .num_columns(2)
            .show(ui, |ui| {
                for (name, v) in [
                    ("Sight", &mut s.sight),
                    ("Hearing", &mut s.hearing),
                    ("Smell", &mut s.smell),
                ] {
                    factor_ui(ui, name, v);
                    ui.end_row();
                }
                for (name, v) in [
                    ("Sight range", &mut s.sight_range),
                    ("Hearing range", &mut s.hearing_range),
                    ("Smell range", &mut s.smell_range),
                ] {
                    cap_ui(ui, name, v);
                    ui.end_row();
                }
            });
    });
}

fn capabilities_ui(ui: &mut egui::Ui, own: &mut Animal) {
    let arch = own.archetype.as_deref().and_then(Archetype::from_name);
    let set = editable()
        .filter(|c| own.capabilities.contains_key(c.name()))
        .count();
    let label = if set == 0 {
        "default".to_string()
    } else {
        format!("{set} set")
    };
    ui.menu_button(label, |ui| {
        help(
            ui,
            "Default: the archetype's, else the original behavior. Investigate and search need \
             awareness on; scavenge and defend steer through predation. Herd: keeps with its \
             own kind and mutual friends and shares their alarms; juveniles: its young follow \
             an adult and hide behind it; circle: adults ring the young against a threat; \
             coordinate: packmates share prey and close in from different sides.",
        );
        egui::Grid::new("caps").num_columns(2).show(ui, |ui| {
            for c in editable() {
                let base = match arch {
                    Some(a) if a.defaults().has(c) => "default (on)",
                    Some(_) => "default (off)",
                    None => "default (original)",
                };
                ui.label(c.name());
                let mut v = own.capabilities.get(c.name()).copied();
                let was = v;
                ui.horizontal(|ui| {
                    ui.radio_value(&mut v, None, base);
                    ui.radio_value(&mut v, Some(true), "on");
                    ui.radio_value(&mut v, Some(false), "off");
                });
                ui.end_row();
                if v != was {
                    match v {
                        Some(on) => {
                            own.capabilities.insert(c.name().into(), on);
                        }
                        None => {
                            own.capabilities.remove(c.name());
                        }
                    }
                }
            }
        });
    });
}

/// A menu of checkboxes over every animal for `list`.
fn names_ui(ui: &mut egui::Ui, list: &mut Vec<String>, all: &[String]) {
    let label = if list.is_empty() {
        "none".to_string()
    } else {
        list.join(", ")
    };
    ui.menu_button(label, |ui| {
        for n in all {
            let mut on = list.iter().any(|x| x.eq_ignore_ascii_case(n));
            if ui.checkbox(&mut on, n).changed() {
                if on {
                    list.push(n.clone());
                } else {
                    list.retain(|x| !x.eq_ignore_ascii_case(n));
                }
            }
        }
    });
}

/// Its juveniles: species that are its young, and its own smaller members.
fn juveniles_ui(ui: &mut egui::Ui, own: &mut Animal, all: &[String]) {
    let mut parts = own.juveniles.clone();
    if let Some(p) = own.juvenile_scale {
        parts.push(format!("under {p}%"));
    }
    let label = if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(", ")
    };
    ui.menu_button(label, |ui| {
        help(
            ui,
            "Needs the herd and juveniles capabilities. Species ticked here are its young; \
             with a size set, so are its own members below that share of its largest size.",
        );
        for n in all.iter().filter(|n| !n.eq_ignore_ascii_case(&own.name)) {
            let mut on = own.juveniles.iter().any(|x| x.eq_ignore_ascii_case(n));
            if ui.checkbox(&mut on, n).changed() {
                if on {
                    own.juveniles.push(n.clone());
                } else {
                    own.juveniles.retain(|x| !x.eq_ignore_ascii_case(n));
                }
            }
        }
        ui.separator();
        let mut by_size = own.juvenile_scale.is_some();
        if ui.checkbox(&mut by_size, "Smaller members").changed() {
            own.juvenile_scale = by_size.then_some(85);
        }
        if let Some(v) = &mut own.juvenile_scale {
            let (lo, hi) = fmt::JUVENILE_SCALE_RANGE;
            ui.add(
                egui::DragValue::new(v)
                    .range(lo..=hi)
                    .prefix("under ")
                    .suffix("% of its largest"),
            );
        }
    });
}

/// Its relationship with the hunter: the level it starts at, whether
/// quiet company earns its trust, and a carnivore's opt-in. Time and reset
/// mode are recipe keys (`hunter = { time, reset }`).
fn hunter_ui(ui: &mut egui::Ui, own: &mut Animal, carnivore: bool) {
    let mut h = own.hunter.clone().unwrap_or_default();
    let start = h.start.as_deref().and_then(fmt::Level::from_name);
    let mut label = match (&h.start, start) {
        (_, Some(l)) => l.name().to_string(),
        (Some(bad), None) => format!("{bad}?"),
        (None, None) => "wary".into(),
    };
    if h.eligible == Some(true) {
        label.push_str(", coexists");
    }
    let off = carnivore && h.predator_ok != Some(true) && !h.is_empty();
    let text = if off {
        RichText::new(label).color(theme::red())
    } else if h.is_empty() {
        RichText::new(label).weak()
    } else {
        RichText::new(label)
    };
    ui.menu_button(text, |ui| {
        help(
            ui,
            "Wary: the original behavior. Trusted: a crouched hunter nearby no longer alarms it, \
             and it keeps 10 to 20 cells from him. Friendly: standing or walking nearby does not \
             alarm it either, and it keeps closer. Shots, wounds and running alarm it as usual. \
             Coexistence: crouching quietly 6 to 24 cells away (no shots or calls) makes it \
             trusted after half its time (300 s by default) and friendly after all of it. \
             Hitting it or a herdmate makes the herd hostile for the rest of the hunt. No score \
             effect. PC and Android only.",
        );
        ui.horizontal(|ui| {
            ui.label("Starts");
            for l in fmt::Level::ALL {
                let on = start.unwrap_or_default() == l;
                if ui.selectable_label(on, l.name()).clicked() {
                    h.start = (l != fmt::Level::Wary).then(|| l.name().to_string());
                }
            }
        });
        let mut coexist = h.eligible == Some(true);
        if ui
            .checkbox(&mut coexist, "Coexistence: quiet company earns its trust")
            .changed()
        {
            h.eligible = coexist.then_some(true);
        }
        if carnivore {
            let mut ok = h.predator_ok == Some(true);
            if ui
                .checkbox(&mut ok, "Predator ok: a carnivore may trust the hunter")
                .on_hover_text("Without it a carnivore stays wary whatever is set here.")
                .changed()
            {
                h.predator_ok = ok.then_some(true);
            }
        }
    });
    own.hunter = (!h.is_empty()).then_some(h);
}

/// The per-animal rows of creature behavior.
pub(super) fn creature_ui(ui: &mut egui::Ui, r: &Recipe, b: &mut Behavior, values: &Balance) {
    if values.animals.is_empty() {
        return;
    }
    help(
        ui,
        "Archetype: a set of default capabilities (original: none, its own AI only). Senses \
         multiply its own sight, hearing and smell and can cap how far each reaches. Friends \
         are never hunted, charged or fled from; foes are hunted by a carnivore, charged by a \
         defender and fled from by other herbivores, and they share its alarms. A listing \
         applies only to the animal that lists it; friends listed on both sides with the herd \
         capability herd together. Hunter: how it stands toward you (see its menu).",
    );
    ui.label(
        RichText::new(
            "Guesses may be unrealistic for unfamiliar modded creatures; set values explicitly \
             where it matters.",
        )
        .color(theme::gold()),
    );
    let all: Vec<String> = values.animals.iter().map(|a| a.name.clone()).collect();
    egui::CollapsingHeader::new("Per animal")
        .id_salt("creature-animals")
        .default_open(true)
        .show(ui, |ui| {
            panel(ui, |ui| {
                egui::Grid::new("creature-grid")
                    .striped(true)
                    .num_columns(8)
                    .show(ui, |ui| {
                        for h in [
                            "Animal",
                            "Archetype",
                            "Senses",
                            "Capabilities",
                            "Friends",
                            "Foes",
                            "Juveniles",
                            "Hunter",
                        ] {
                            ui.label(RichText::new(h).color(theme::sand()));
                        }
                        ui.end_row();
                        for x in &values.animals {
                            ui.label(&x.name);
                            let mut own = b
                                .animal(&x.name)
                                .cloned()
                                .unwrap_or_else(|| Animal::named(&x.name));
                            let was = own.clone();
                            ui.push_id(&x.name, |ui| {
                                archetype_ui(ui, &x.name, &mut own, guess(r, &x.name, x.ai));
                            });
                            ui.push_id(("s", &x.name), |ui| senses_ui(ui, &x.name, &mut own));
                            ui.push_id(("c", &x.name), |ui| capabilities_ui(ui, &mut own));
                            ui.push_id(("f", &x.name), |ui| names_ui(ui, &mut own.friends, &all));
                            ui.push_id(("e", &x.name), |ui| names_ui(ui, &mut own.foes, &all));
                            ui.push_id(("j", &x.name), |ui| juveniles_ui(ui, &mut own, &all));
                            let carnivore = guess(r, &x.name, x.ai).is_some_and(|a| a.predator());
                            ui.push_id(("h", &x.name), |ui| hunter_ui(ui, &mut own, carnivore));
                            ui.end_row();
                            if own != was {
                                let name = own.name.clone();
                                *b.animal_mut(&name) = own;
                            }
                        }
                    });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_mods::behavior::HunterRel;

    #[test]
    fn the_guess_respects_a_herbivore_tag() {
        let r: Recipe = toml::from_str(
            "[recipe]\nname = \"t\"\n[settings.predation]\nenabled = true\n\
             [[settings.predation.animals]]\nname = \"Rex\"\ndiet = \"herbivore\"\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(guess(&r, "Rex", Some(18)), Some(Archetype::Grazer));
        assert_eq!(guess(&r, "Other", Some(18)), Some(Archetype::Apex));
        assert_eq!(guess(&r, "Other", None), None);
    }

    /// The rows are laid out in a headless frame without a clash of ids
    /// or a panic.
    #[test]
    fn the_rows_are_laid_out() {
        let r = Recipe::default();
        let mut b = Behavior {
            enabled: true,
            ..Behavior::default()
        };
        b.animal_mut("Rex").archetype = Some("apex".into());
        b.animal_mut("Raptor").archetype = Some("lurker".into());
        b.animal_mut("Rex").juveniles = vec!["Raptor".into()];
        b.animal_mut("Rex").juvenile_scale = Some(80);
        b.animal_mut("Rex").hunter = Some(HunterRel {
            eligible: Some(true),
            ..HunterRel::default()
        });
        b.animal_mut("Raptor").hunter = Some(HunterRel {
            start: Some("fond".into()),
            ..HunterRel::default()
        });
        let values = Balance {
            animals: ["Rex", "Raptor"]
                .iter()
                .map(|n| c2_mods::balance::Item {
                    name: (*n).into(),
                    ai: Some(18),
                    ..Default::default()
                })
                .collect(),
            ..Balance::default()
        };
        let ctx = egui::Context::default();
        let before = b.clone();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            creature_ui(ui, &r, &mut b, &values);
        });
        out.textures_delta.clear();
        assert_eq!(b, before, "drawing changes nothing");
    }
}

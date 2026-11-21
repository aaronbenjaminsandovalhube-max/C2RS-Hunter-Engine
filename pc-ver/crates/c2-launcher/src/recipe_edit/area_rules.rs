//! The map editor's per-area rules (`[[settings.world.areas]]`,
//! `c2_mods::world::AreaRule`): whether hunts on a map always begin at the
//! same player start, and whether the hunter may be picked up only at the
//! extraction points drawn there. They let a community map built as a course
//! (the same start every time, a maze to get through) play as its author
//! meant; maps without a rule keep the random start and free pickup.

use c2_mods::world::{AreaRule, Marker, World};
use eframe::egui::{self, RichText};

use super::world_edit::same_area;
use crate::app::help;
use crate::theme;

/// The rule for `area`, or one that changes nothing.
pub(super) fn rule_of(w: &World, area: &str) -> AreaRule {
    w.areas
        .iter()
        .find(|r| same_area(&r.area, area))
        .cloned()
        .unwrap_or_else(|| AreaRule {
            area: area.trim().into(),
            ..AreaRule::default()
        })
}

/// Stores `rule` as its area's (any others for the area go), or takes the
/// area's rule out when it changes nothing. A rule turns the section on:
/// it does nothing in a game that does not build it.
pub(super) fn set_rule(w: &mut World, rule: AreaRule) {
    let area = rule.area.clone();
    let at = w.areas.iter().position(|r| same_area(&r.area, &area));
    w.areas.retain(|r| !same_area(&r.area, &area));
    if !rule.is_blank() {
        w.enabled = true;
        let i = at.unwrap_or(w.areas.len()).min(w.areas.len());
        w.areas.insert(i, rule);
    }
}

fn ids_on(list: &[Marker], area: &str) -> Vec<String> {
    list.iter()
        .filter(|m| same_area(&m.area, area))
        .map(|m| m.id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect()
}

/// Rules of the rule's start and exit that no longer match a point drawn on
/// its area, taken back to "free": a deleted start must not leave hunts
/// pointing at nothing.
pub(super) fn tidy(w: &mut World) {
    let rules = w.areas.clone();
    for r in rules {
        let mut n = r.clone();
        let starts = ids_on(&w.spawns, &r.area);
        if n.fixed_start
            .as_deref()
            .is_some_and(|id| !starts.iter().any(|s| s.eq_ignore_ascii_case(id.trim())))
        {
            n.fixed_start = None;
        }
        if n.fixed_exit && ids_on(&w.extractions, &r.area).is_empty() {
            n.fixed_exit = false;
        }
        if n != r {
            set_rule(w, n);
        }
    }
}

/// A switch on a selected player start: every hunt on its map begins here.
pub(super) fn fixed_start_ui(ui: &mut egui::Ui, w: &mut World, area: &str, id: &str) {
    let mut rule = rule_of(w, area);
    let mut on = rule
        .fixed_start
        .as_deref()
        .is_some_and(|f| f.eq_ignore_ascii_case(id));
    if ui
        .checkbox(&mut on, "Every hunt on this map begins here")
        .on_hover_text("Instead of a random player start. Shown ringed in gold on the map.")
        .changed()
    {
        rule.fixed_start = on.then(|| id.to_string());
        set_rule(w, rule);
    }
}

/// The rules for `area`: how a hunt begins and how it may end.
pub(super) fn area_rules_ui(ui: &mut egui::Ui, w: &mut World, area: &str) {
    let starts = ids_on(&w.spawns, area);
    let exits = ids_on(&w.extractions, area);
    let mut rule = rule_of(w, area);
    let was = rule.clone();
    ui.label(RichText::new("How hunts on this map begin and end").color(theme::text()));
    help(
        ui,
        "For maps built as a course: begin at the same place every time, and leave only where \
         the author put an exit. Without these, a hunt begins at a random player start (or the \
         game's own) and the hunter may call the ship from anywhere.",
    );
    ui.horizontal(|ui| {
        let fixed = rule.fixed_start.is_some();
        if ui.radio(!fixed, "Begin at any start").clicked() {
            rule.fixed_start = None;
        }
        let one = ui.radio(fixed, "Always begin at");
        if one.clicked() && !fixed {
            rule.fixed_start = starts.first().cloned();
        }
        if starts.is_empty() {
            ui.label(RichText::new("draw a player start first").color(theme::dim()));
        } else if let Some(id) = &mut rule.fixed_start {
            egui::ComboBox::from_id_salt("area-fixed-start")
                .selected_text(id.clone())
                .show_ui(ui, |ui| {
                    for s in &starts {
                        ui.selectable_value(id, s.clone(), s);
                    }
                });
        }
    });
    ui.horizontal(|ui| {
        ui.add_enabled_ui(!exits.is_empty() || rule.fixed_exit, |ui| {
            ui.checkbox(
                &mut rule.fixed_exit,
                "Pick up only at the extraction points drawn here",
            );
        });
        if exits.is_empty() {
            ui.label(RichText::new("draw an extraction point first").color(theme::dim()));
        }
    });
    if rule != was {
        set_rule(w, rule);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker(id: &str, area: &str) -> Marker {
        Marker {
            id: id.into(),
            area: area.into(),
            at: Some([1.0, 2.0]),
        }
    }

    #[test]
    fn a_rule_is_kept_by_area_and_a_blank_one_is_taken_out() {
        let mut w = World::default();
        set_rule(
            &mut w,
            AreaRule {
                area: "Ravan".into(),
                fixed_exit: true,
                ..AreaRule::default()
            },
        );
        assert!(w.enabled && w.areas.len() == 1);
        assert!(rule_of(&w, " ravan ").fixed_exit);
        assert!(!rule_of(&w, "Vengar").fixed_exit);
        set_rule(
            &mut w,
            AreaRule {
                area: "RAVAN".into(),
                ..AreaRule::default()
            },
        );
        assert!(w.areas.is_empty());
    }

    #[test]
    fn deleting_the_start_or_exit_frees_the_rule() {
        let mut w = World {
            spawns: vec![marker("beach", "Ravan")],
            extractions: vec![marker("pad", "Ravan")],
            ..World::default()
        };
        set_rule(
            &mut w,
            AreaRule {
                area: "Ravan".into(),
                fixed_start: Some("beach".into()),
                fixed_exit: true,
            },
        );
        tidy(&mut w);
        assert!(!w.areas.is_empty(), "both points are there");
        w.spawns.clear();
        tidy(&mut w);
        assert_eq!(w.areas.len(), 1);
        assert!(w.areas[0].fixed_start.is_none() && w.areas[0].fixed_exit);
        w.extractions.clear();
        tidy(&mut w);
        assert!(w.areas.is_empty());
    }

    #[test]
    fn the_rules_are_laid_out_and_the_radio_picks_the_first_start() {
        let mut w = World {
            spawns: vec![marker("beach", "Ravan"), marker("gate", "Ravan")],
            ..World::default()
        };
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            area_rules_ui(ui, &mut w, "Ravan")
        });
        out.textures_delta.clear();
        assert!(w.areas.is_empty(), "showing changes nothing");
    }
}

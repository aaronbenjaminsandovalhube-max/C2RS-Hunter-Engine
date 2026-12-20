//! The recipe editor's Advanced page, instance rules
//! (`[settings.rules]`, `c2_mods::rules`): the times of day offered,
//! settings fixed by the instance (and hidden from the in-game settings),
//! and the picked animals allowed per area (secret animals and animals kept
//! off the hunt menu are the Variant manager's); and extra equipment (scuba gear). Nothing set: the game is as it was.

use std::collections::BTreeMap;
use std::path::PathBuf;

use c2_formats::rules::{Lock, TIMES};
use c2_mods::recipe::Recipe;
use c2_mods::rules::{AreaRule, LockValue, Rules};
use eframe::egui::{self, RichText};

use super::instance::Extras;
use crate::app::{help, hover_or_note};
use crate::theme;

/// Each lockable setting's name in the launcher, its hint, and the value
/// it starts at when locked.
/// The survival budget is set with the rest of survival's setup (the Base
/// game page's Game modes), not here.
const LOCKS: [(Lock, &str, &str, u32); 10] = [
    (
        Lock::DynamicTime,
        "Dynamic time",
        "The one-hour day/night cycle.",
        0,
    ),
    (
        Lock::AdvancedObserver,
        "Advanced observer mode",
        "Observing: unlimited instant teleports, flying and stopping time.",
        0,
    ),
    (
        Lock::MultiAmmo,
        "Multi ammo",
        "With the tranquilizer: half lethal rounds, half darts.",
        0,
    ),
    (
        Lock::MobileRadar,
        "Mobile radar",
        "The map as the mobile game draws it.",
        0,
    ),
    (
        Lock::Teleport,
        "Teleport (map)",
        "Teleporting by the map.",
        0,
    ),
    (
        Lock::AllHuntable,
        "All dinos huntable",
        "Every huntable animal in the hunt menu, roaming add-ons too.",
        0,
    ),
    (
        Lock::SecretDinos,
        "Secret dinos per map",
        "Unpicked huntable animals per map (0: none).",
        10,
    ),
    (
        Lock::SecretRadar,
        "Show secret dinosaurs on radar",
        "On: unmarked huntable animals, and picked ones the mod hides, show blue. Off: the original's radar. The player's own default is off; locking starts at off.",
        0,
    ),
    (
        Lock::Blood,
        "Blood",
        "Off: no blood sprays or wounded animals' trails. Applies in Play Vanilla and VR too.",
        0,
    ),
    (
        Lock::DeathAnimation,
        "Death animation",
        "Off: when the hunter dies, a black screen and the prompt at once. Applies in Play Vanilla and VR too.",
        0,
    ),
];

/// Whether time `t` is offered by `r` (none listed: all three).
fn offered(r: &Rules, t: &str) -> bool {
    r.times.is_empty() || r.times.iter().any(|x| x.eq_ignore_ascii_case(t))
}

/// The times of day offered: at least one stays.
pub(super) fn times_ui(ui: &mut egui::Ui, r: &mut Rules) {
    ui.label(RichText::new("Times of day").color(theme::sand()).strong());
    help(
        ui,
        "The times of day the hunt menu offers. At least one stays. Survival keeps its own.",
    );
    let on: Vec<bool> = TIMES.iter().map(|t| offered(r, t)).collect();
    let count = on.iter().filter(|&&b| b).count();
    let mut next = on.clone();
    ui.horizontal(|ui| {
        for (i, label) in ["Dawn", "Day", "Night"].into_iter().enumerate() {
            let last = on[i] && count == 1;
            ui.add_enabled(!last, egui::Checkbox::new(&mut next[i], label))
                .on_disabled_hover_text("One time of day must stay.");
        }
    });
    if next != on {
        r.times = if next.iter().all(|&b| b) {
            Vec::new()
        } else {
            (0..3)
                .filter(|&i| next[i])
                .map(|i| TIMES[i].to_string())
                .collect()
        };
    }
}

/// The settings fixed by the instance.
pub(super) fn locks_ui(ui: &mut egui::Ui, r: &mut Rules) {
    ui.label(
        RichText::new("Locked settings")
            .color(theme::sand())
            .strong(),
    );
    help(
        ui,
        "A locked setting is fixed at the value here and removed from the in-game settings, \
         so the instance plays as you meant it. Unlocked, players choose. The 3DS and Wii U \
         lock the ones they have. A lock is a setting, not tamper protection: an app or \
         launcher older than the lock ignores it (consoles need a rebuilt game), and anyone \
         who can edit the instance or the built game, or install another build, can remove \
         it.",
    );
    // On the phone a grid column sizes to its wrapped hint note and squeezes
    // the title; rows there stack at the full width instead.
    let phone = crate::touch::phone();
    let rows = |ui: &mut egui::Ui| {
        for (lock, name, hint, start) in LOCKS {
            if phone {
                ui.separator();
            }
            match r.locks.field(lock) {
                LockValue::Switch(v) => {
                    let mut locked = v.is_some();
                    let changed = ui
                        .vertical(|ui| {
                            let c = ui.checkbox(&mut locked, name);
                            let changed = c.changed();
                            hover_or_note(ui, c, hint);
                            changed
                        })
                        .inner;
                    if changed {
                        *v = locked.then_some(start != 0);
                    }
                    if let Some(b) = v {
                        ui.horizontal(|ui| {
                            ui.radio_value(b, true, "On");
                            ui.radio_value(b, false, "Off");
                        });
                    } else {
                        ui.label(RichText::new("player's choice").color(theme::dim()));
                    }
                }
                LockValue::Number(v) => {
                    let mut locked = v.is_some();
                    let changed = ui
                        .vertical(|ui| {
                            let c = ui.checkbox(&mut locked, name);
                            let changed = c.changed();
                            hover_or_note(ui, c, hint);
                            changed
                        })
                        .inner;
                    if changed {
                        *v = locked.then_some(start);
                    }
                    if let Some(n) = v {
                        let max = if lock == Lock::SecretDinos {
                            255
                        } else {
                            1_000_000
                        };
                        ui.add(egui::DragValue::new(n).range(0..=max));
                    } else {
                        ui.label(RichText::new("player's choice").color(theme::dim()));
                    }
                }
            }
            ui.end_row();
        }
    };
    if phone {
        ui.vertical(rows);
    } else {
        egui::Grid::new("rules-locks")
            .striped(true)
            .num_columns(3)
            .spacing([16.0, 4.0])
            .show(ui, rows);
    }
}

/// Extra equipment the gear page offers (not in the original): off, the
/// game is as it was.
pub(super) fn gear_ui(ui: &mut egui::Ui, r: &mut Rules) {
    ui.label(
        RichText::new("Extra equipment")
            .color(theme::sand())
            .strong(),
    );
    help(
        ui,
        "Equipment that is not in the original game, offered on the hunt menu's gear list. \
         PC and Android; Play Vanilla leaves it out.",
    );
    let c = ui.checkbox(&mut r.scuba_gear, "Scuba gear");
    hover_or_note(
        ui,
        c,
        "30 points: dive and swim faster, see twice as far under water, and an oxygen \
         tank that makes drowning take twice as long. Kills score 15% less.",
    );
}

/// `names` with any of `kept` it lacks (marked as not in this game).
pub(super) fn with_missing(names: &[String], kept: &[String]) -> Vec<(String, bool)> {
    let mut v: Vec<(String, bool)> = names.iter().map(|n| (n.clone(), true)).collect();
    for k in kept {
        if !k.is_empty() && !names.iter().any(|n| n.eq_ignore_ascii_case(k)) {
            v.push((k.clone(), false));
        }
    }
    v
}

impl Extras {
    /// Spawn rules over the instance's areas and animals.
    pub(super) fn spawn_ui(
        &mut self,
        ui: &mut egui::Ui,
        r: &mut Recipe,
        game: &[PathBuf],
        folders: &BTreeMap<String, PathBuf>,
        handle: &mut crate::jobs::Handle,
    ) {
        ui.label(RichText::new("Spawn rules").color(theme::sand()).strong());
        help(
            ui,
            "Cap the picked animals per area. Secret animals and animals kept off the hunt menu \
             are set per dinosaur in the Variant manager (Add-ons page).",
        );
        let Some(values) = self.read_values(ui, r, game, folders, handle) else {
            return;
        };
        let areas: Vec<String> = values.areas.iter().map(|a| a.name.clone()).collect();
        let rules = &mut r.settings.rules;
        ui.add_space(4.0);
        area_caps_ui(ui, rules, &areas);
    }
}

/// Per area: at most so many picked animals.
fn area_caps_ui(ui: &mut egui::Ui, r: &mut Rules, areas: &[String]) {
    ui.label(RichText::new("Picked animals per area").color(theme::text()));
    let kept: Vec<String> = r.areas.iter().map(|a| a.area.clone()).collect();
    egui::Grid::new("rules-area-caps")
        .striped(true)
        .num_columns(2)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            for (name, here) in with_missing(areas, &kept) {
                let i = r
                    .areas
                    .iter()
                    .position(|a| a.area.eq_ignore_ascii_case(&name));
                let mut capped = i.and_then(|i| r.areas[i].max_huntable).is_some();
                let label = if here {
                    RichText::new(&name).color(theme::text())
                } else {
                    RichText::new(format!("{name} (not in this game)")).color(theme::dim())
                };
                let changed = ui
                    .checkbox(&mut capped, label)
                    .on_hover_text("At most this many of the picked animals spawn here.")
                    .changed();
                match (i, capped) {
                    (Some(i), true) => {
                        if let Some(n) = &mut r.areas[i].max_huntable {
                            ui.add(egui::DragValue::new(n).range(0..=64).suffix(" at most"));
                        }
                    }
                    (None, true) if changed => {
                        r.areas.push(AreaRule {
                            area: name.clone(),
                            max_huntable: Some(4),
                        });
                        ui.label("");
                    }
                    _ => {
                        ui.label(RichText::new("as the game places them").color(theme::dim()));
                    }
                }
                if changed && !capped {
                    r.areas.retain(|a| !a.area.eq_ignore_ascii_case(&name));
                }
                ui.end_row();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_left_from_another_game_are_still_listed() {
        let names = ["Rex".to_string(), "Raptor".to_string()];
        let v = with_missing(&names, &["raptor".into(), "Spino".into()]);
        assert_eq!(
            v,
            [
                ("Rex".into(), true),
                ("Raptor".into(), true),
                ("Spino".into(), false)
            ]
        );
    }

    #[test]
    fn every_lock_has_a_row_and_blood_and_death_start_off() {
        for l in Lock::ALL {
            // The survival budget is on the Base game page's Game modes.
            let want = usize::from(l != Lock::SurvivalBudget);
            assert_eq!(LOCKS.iter().filter(|r| r.0 == l).count(), want, "{l:?}");
        }
        for (l, _, _, start) in LOCKS {
            assert!(!l.is_content() || start == 0, "{l:?}");
        }
    }

    #[test]
    fn every_time_offered_is_kept_as_none_listed() {
        let mut r = Rules {
            times: vec!["day".into()],
            ..Rules::default()
        };
        assert!(offered(&r, "day") && !offered(&r, "night"));
        r.times.clear();
        assert!(TIMES.iter().all(|t| offered(&r, t)));
    }
}

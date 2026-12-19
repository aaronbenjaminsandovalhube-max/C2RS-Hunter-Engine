//! The mission editor's rules on every mission
//! (`[settings.world.mission_rules]`, `c2_mods::mission::Rules`): when the
//! hard missions unlock, what each tier costs, whether mission kills can be
//! trophies, and the colours of the mission list's bar and glow.

use c2_formats::mission as fmt;
use c2_mods::mission::Rules;
use eframe::egui::{self, RichText};

use crate::theme;

/// A tri-state switch kept as `Option<bool>`: unset is the default.
fn switch(ui: &mut egui::Ui, value: &mut Option<bool>, default: bool, label: &str, tip: &str) {
    let mut on = value.unwrap_or(default);
    if ui.checkbox(&mut on, label).on_hover_text(tip).changed() {
        *value = (on != default).then_some(on);
    }
}

fn cost(ui: &mut egui::Ui, value: &mut Option<u32>, default: u32, label: &str) {
    let mut v = value.unwrap_or(default);
    ui.horizontal(|ui| {
        ui.label(label);
        if ui
            .add(
                egui::DragValue::new(&mut v)
                    .range(0..=fmt::COST_MAX)
                    .suffix(" pts"),
            )
            .changed()
        {
            *value = (v != default).then_some(v);
        }
    });
}

/// `#rrggbb` text, kept when it is one.
fn colour(ui: &mut egui::Ui, value: &mut Option<String>, default: u32, label: &str) {
    let mut text = value.clone().unwrap_or_else(|| format!("#{default:06x}"));
    ui.horizontal(|ui| {
        ui.label(label);
        if ui
            .add(egui::TextEdit::singleline(&mut text).desired_width(80.0))
            .changed()
        {
            *value = (text != format!("#{default:06x}")).then(|| text.clone());
        }
        let ok =
            text.len() == 7 && text.starts_with('#') && u32::from_str_radix(&text[1..], 16).is_ok();
        if !ok {
            ui.label(RichText::new("#rrggbb").color(theme::red()));
        }
    });
}

pub(super) fn mission_rules_ui(ui: &mut egui::Ui, r: &mut Rules) {
    let d = fmt::MissionRules::default();
    egui::CollapsingHeader::new(RichText::new("Rules on every mission").color(theme::text()))
        .id_salt("mission-rules")
        .show(ui, |ui| {
            switch(
                ui,
                &mut r.hard_after_easy,
                d.hard_after_easy,
                "Hard missions unlock after every easy mission is cleared",
                "Off: the hard tab opens at once.",
            );
            switch(
                ui,
                &mut r.hard_open,
                d.hard_open,
                "Hard missions playable from the start",
                "Overrides the unlock above; a mission's own 'unlocked by' still applies.",
            );
            switch(
                ui,
                &mut r.free_all,
                d.free_all,
                "All missions are free",
                "No points are charged.",
            );
            switch(
                ui,
                &mut r.free_hard,
                d.free_hard,
                "All hard missions are free",
                "The hard tier's flat price and its gear are not charged.",
            );
            cost(ui, &mut r.easy_cost, d.easy_cost, "Easy mission price");
            cost(
                ui,
                &mut r.hard_cost,
                d.hard_cost,
                "Hard mission price (plus its gear)",
            );
            switch(
                ui,
                &mut r.trophies,
                d.trophies,
                "Mission kills may be trophies",
                "Off: no mission's kills are trophies, whatever its own setting.",
            );
            colour(ui, &mut r.done_color, d.done_color, "Completed bar colour");
            colour(
                ui,
                &mut r.failed_color,
                d.failed_color,
                "Tried-and-failed glow colour",
            );
        });
}

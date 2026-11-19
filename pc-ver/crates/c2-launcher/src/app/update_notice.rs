//! A notice shown once after an update that changes how existing recipes
//! behave (the species registry and its variant rework in 0.8.0,
//! docs/SPECIES-VARIANTS.md). Each notice has an ID; once dismissed it is
//! kept in the launcher's settings (`notices_seen`) and never shown again.

use eframe::egui::{self, RichText};

use crate::theme;

/// The 0.8.0 notice's ID.
pub(crate) const VARIANTS_080: &str = "0.8.0-species-registry";

const TITLE: &str = "Recipes made before v0.8.0 can behave differently";

const TEXT: &[&str] = &[
    "This version reworks how dinosaurs and their skins are put together. The species \
     registry is now on for every instance: it groups each mod's skins, decides how each \
     animal is picked from the hunt menu, and keeps your record and trophies by animal.",
    "Instances you made with an earlier version may differ: some animals are now skins of \
     another (and spawn as that species' skins), a few are no longer offered on the hunt \
     menu, and add-on skins without an entry of their own now spawn.",
    "Check your instances in the Variant manager on the Add-ons page after playing or \
     building each once: a red mark shows when a skin needs a decision, and an instance made \
     before 0.8.0 lists what changed in it to keep or answer. Your answers are saved in the \
     recipe. Variant cards from earlier versions keep working there and can be converted to \
     cross-mod links.",
];

/// Whether a notice with `id` still has to be shown.
pub(crate) fn pending(seen: &std::collections::BTreeSet<String>, id: &str) -> bool {
    !seen.contains(id)
}

impl super::Launcher {
    /// The update notice, until it is dismissed.
    pub(super) fn update_notice(&mut self, ctx: &egui::Context) {
        if !pending(&self.cfg.notices_seen, VARIANTS_080) || self.ui.dialog.is_some() {
            return;
        }
        let mut ok = false;
        egui::Modal::new(egui::Id::unique("update-notice-080")).show(ctx, |ui| {
            ui.set_width(480.0);
            ui.label(RichText::new(TITLE).color(theme::gold()).strong());
            ui.add_space(6.0);
            for p in TEXT {
                ui.label(RichText::new(*p).color(theme::text()));
                ui.add_space(4.0);
            }
            ui.add_space(4.0);
            ok = ui.button("Got it").clicked();
        });
        if ok {
            self.cfg.notices_seen.insert(VARIANTS_080.to_string());
            self.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_points_to_the_variant_manager() {
        let text = TEXT.concat();
        assert!(text.contains("Variant manager"));
        assert!(!text.contains("Species and skins"));
    }

    #[test]
    fn a_notice_shows_until_seen() {
        let mut seen = std::collections::BTreeSet::new();
        assert!(pending(&seen, VARIANTS_080));
        seen.insert(VARIANTS_080.to_string());
        assert!(!pending(&seen, VARIANTS_080));
        // Kept in the settings file.
        let cfg = crate::config::Config {
            notices_seen: seen,
            ..Default::default()
        };
        let back: crate::config::Config =
            toml::from_str(&toml::to_string(&cfg).expect("toml")).expect("parse");
        assert!(!pending(&back.notices_seen, VARIANTS_080));
    }
}

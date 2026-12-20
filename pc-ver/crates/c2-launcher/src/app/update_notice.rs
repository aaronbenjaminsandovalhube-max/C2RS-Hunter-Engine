//! Notices shown once after an update that changes how existing recipes or
//! saves behave (the species registry and its variant rework in 0.8.0,
//! docs/SPECIES-VARIANTS.md; trophy saves and backups in 0.8.4). Each notice has
//! an ID; once dismissed it is kept in the launcher's settings (`notices_seen`)
//! and never shown again. Notices are shown one at a time, in `NOTICES` order.
//! Someone starting for the first time upgrades nothing ([`new_player`]), so
//! every notice there is counts as seen.

use std::collections::BTreeSet;
use std::path::Path;

use eframe::egui::{self, RichText};

use crate::theme;

/// The 0.8.0 notice's ID.
pub(crate) const VARIANTS_080: &str = "0.8.0-species-registry";

/// The 0.8.4 notice's ID (saves and backups).
pub(crate) const SAVES_084: &str = "0.8.4-saves-and-backups";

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

const SAVES_TITLE: &str = "Back up your saves before upgrading";

const SAVES_TEXT: &[&str] = &[
    "Back up your save folder before you upgrade or rebuild a modpack. On PC it is the c2rs \
     folder in your user data (~/.local/share/c2rs on Linux, %APPDATA%\\c2rs on Windows); on \
     the 3DS, the c2rs folder on the SD card.",
    "Older trophies can still load, but they are not guaranteed to show as before. A trophy \
     made before the species registry takes its animal from its old index until the first \
     load with the registry on. If the instance's animals have since changed order or skins, \
     that trophy can show a different animal. Check the trophy room after the first run.",
    "A trophy hidden because its skin is missing from the instance is not deleted. It returns \
     when the skin does, or when the recipe answers its rebind. Settings > Storage removes only \
     leftover install and backup folders; game folders and saves are never deleted.",
];

/// A notice: its ID, its title and its paragraphs.
struct Notice {
    id: &'static str,
    title: &'static str,
    text: &'static [&'static str],
}

/// Every notice, in the order they are shown.
const NOTICES: &[Notice] = &[
    Notice {
        id: VARIANTS_080,
        title: TITLE,
        text: TEXT,
    },
    Notice {
        id: SAVES_084,
        title: SAVES_TITLE,
        text: SAVES_TEXT,
    },
];

/// Whether any of the update notices still has to be shown.
pub(crate) fn any_pending(seen: &BTreeSet<String>) -> bool {
    next(seen).is_some()
}

/// Whether a notice with `id` still has to be shown.
pub(crate) fn pending(seen: &BTreeSet<String>, id: &str) -> bool {
    !seen.contains(id)
}

/// The first notice that still has to be shown.
fn next(seen: &BTreeSet<String>) -> Option<&'static Notice> {
    NOTICES.iter().find(|n| pending(seen, n.id))
}

/// Whether nothing in the data folder `data` was made by an earlier use:
/// no launcher settings (or set-aside ones) and no saved hunter, which
/// `c2-pc` alone makes too. Ask before the settings are loaded.
pub(super) fn new_player(data: &Path) -> bool {
    let settings = names(data).any(|n| {
        ["launcher.toml", "balance.toml"]
            .iter()
            .any(|f| n.starts_with(f))
    });
    // `c2-pc/src/save.rs`: the shared saves, the Ice Age profile's, and a
    // folder per instance.
    let instances = data.join("instances");
    let saved = [data.to_path_buf(), data.join("ice-age")]
        .into_iter()
        .chain(names(&instances).map(|n| instances.join(n)))
        .any(|d| names(&d).any(|n| n.starts_with("trophy0") && n.ends_with(".sav")));
    !settings && !saved
}

/// The names in `dir`, in lower case; none if it can't be listed.
fn names(dir: &Path) -> impl Iterator<Item = String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_ascii_lowercase())
}

/// Every notice there is, taken as seen.
pub(super) fn mark_all_seen(seen: &mut BTreeSet<String>) {
    seen.extend(NOTICES.iter().map(|n| n.id.to_string()));
    seen.insert(super::sources::WHATS_NEW.to_string());
}

impl super::Launcher {
    /// The next pending notice, until it is dismissed.
    pub(super) fn update_notice(&mut self, ctx: &egui::Context) {
        if self.ui.dialog.is_some() {
            return;
        }
        let Some(notice) = next(&self.cfg.notices_seen) else {
            return;
        };
        let mut ok = false;
        egui::Modal::new(egui::Id::unique(notice.id)).show(ctx, |ui| {
            ui.set_width(480.0);
            ui.label(RichText::new(notice.title).color(theme::gold()).strong());
            ui.add_space(6.0);
            for p in notice.text {
                ui.label(RichText::new(*p).color(theme::text()));
                ui.add_space(4.0);
            }
            ui.add_space(4.0);
            ok = ui.button("Got it").clicked();
        });
        if ok {
            self.cfg.notices_seen.insert(notice.id.to_string());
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

    #[test]
    fn notices_show_in_order_and_only_once() {
        let mut seen = std::collections::BTreeSet::new();
        assert_eq!(next(&seen).map(|n| n.id), Some(VARIANTS_080));
        seen.insert(VARIANTS_080.to_string());
        assert_eq!(next(&seen).map(|n| n.id), Some(SAVES_084));
        seen.insert(SAVES_084.to_string());
        assert!(next(&seen).is_none());
    }

    #[test]
    fn the_saves_notice_covers_backups_trophies_and_storage() {
        let text = SAVES_TEXT.concat();
        assert!(text.contains("Back up your save folder"));
        assert!(text.contains("not guaranteed to show as before"));
        assert!(text.contains("hidden because"));
        assert!(text.contains("not deleted"));
        assert!(text.contains("never deleted"));
        // Never promise that every historical trophy identity survives.
        assert!(!text.contains("still load. "));
    }
}

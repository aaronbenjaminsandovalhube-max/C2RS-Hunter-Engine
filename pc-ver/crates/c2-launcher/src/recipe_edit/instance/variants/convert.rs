//! Converting a recipe card into a registry link (docs/SPECIES-VARIANTS.md
//! §4, D50): the differences from the last build are shown first, and the
//! card is replaced only when the user converts.

use c2_mods::recipe::Recipe;
use c2_mods::species::convert::{convert, Conversion};
use c2_mods::species::packed::Packed;
use eframe::egui::{self, RichText};

use crate::theme;

/// A card being converted: its ID and what converting it gives.
pub(super) type Pending = Option<(String, Result<Conversion, String>)>;

/// Card `id` as a link, from the instance's last build.
fn read(r: &Recipe, id: &str) -> Result<Conversion, String> {
    let huntdat = super::review::huntdat(r);
    let text = |name: &str| {
        std::fs::read_to_string(huntdat.join(name))
            .map_err(|_| format!("the last build has no {name}: build or play the instance once"))
    };
    let legacy: c2_mods::variants::Packed =
        toml::from_str(&text("VARIANTS.TOML")?).map_err(|e| format!("VARIANTS.TOML: {e}"))?;
    let p = Packed::parse(&text("SPECIES.TOML")?)?;
    if !p.active {
        return Err("the last build's species registry was not active".into());
    }
    convert(id, &legacy, &p, &r.settings.species.link)
}

/// The card's "Convert to a link" row, and its preview when asked for.
/// `Some(link)`: the user converted it.
pub(super) fn ui(
    ui: &mut egui::Ui,
    r: &Recipe,
    id: &str,
    pending: &mut Pending,
) -> Option<c2_mods::species::settings::LinkChoice> {
    let open = pending.as_ref().is_some_and(|(p, _)| p == id);
    if !open {
        if ui
            .small_button("Convert to a species-registry link…")
            .on_hover_text(
                "Links work on the 3DS and Wii U too, and keep each skin's own score. \
                 The differences are shown before anything changes.",
            )
            .clicked()
        {
            *pending = Some((id.to_string(), read(r, id)));
        }
        return None;
    }
    let mut out = None;
    let mut close = false;
    if let Some((_, result)) = pending.as_ref() {
        match result {
            Err(e) => {
                ui.label(RichText::new(format!("Can't convert: {e}")).color(theme::gold()));
            }
            Ok(c) => {
                ui.label(
                    RichText::new(format!(
                        "As a link: {} with {}. What changes:",
                        c.link.owner,
                        c.link.members.join(", ")
                    ))
                    .color(theme::sand()),
                );
                for d in &c.differences {
                    ui.label(RichText::new(format!("• {d}")).color(theme::text()));
                }
                if ui.button("Convert").clicked() {
                    out = Some(c.link.clone());
                }
            }
        }
    }
    if ui.small_button("Cancel").clicked() || out.is_some() {
        close = true;
    }
    if close {
        *pending = None;
    }
    out
}

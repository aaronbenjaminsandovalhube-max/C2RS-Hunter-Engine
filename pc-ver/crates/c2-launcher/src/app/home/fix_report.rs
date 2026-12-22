//! Fix missing's message: success only when every download was found and
//! the base game was checked and taken.

use eframe::egui::Color32;

use crate::recipe_page::BaseProblem;
use crate::source_text as text;
use crate::theme;

/// The message for the entries still `missing`, those made from an APK
/// (`from_apk`, a line each) and the base game's problems, with its colour. `apk`: the base is built from an APK.
pub(super) fn report(
    missing: &[String],
    from_apk: Vec<String>,
    base: &[BaseProblem],
    apk: bool,
) -> (String, Color32) {
    let downloads = (!missing.is_empty()).then(|| {
        format!(
            "still missing {}. Download each from its page and unpack it into its own folder \
             inside your mods folder, add that folder under Settings (Mod and add-on folders), \
             then run Fix missing again; or give their folders with Edit.",
            missing.join(", ")
        )
    });
    let lines: Vec<String> = downloads
        .into_iter()
        .chain(from_apk)
        .chain(base.iter().map(|p| about(p, apk)))
        .collect();
    if lines.is_empty() {
        ("Fix missing: everything was found.".into(), theme::text())
    } else {
        (format!("Fix missing: {}", lines.join("\n")), theme::red())
    }
}

fn about(problem: &BaseProblem, apk: bool) -> String {
    match problem {
        BaseProblem::NoGame(_) if apk => text::FIX_APK_GONE.into(),
        BaseProblem::NoGame(None) => {
            "there is no game folder: choose the base game with Edit, on the Base game page.".into()
        }
        BaseProblem::NoGame(Some(dir)) => format!(
            "there is no game in {} (no HUNTDAT folder there): choose the base game with Edit, \
             on the Base game page.",
            dir.display()
        ),
        BaseProblem::Unchecked(why) => format!("the base game can't be checked: {why}"),
        BaseProblem::Differs => "the base game isn't the one the instance expects: Edit it.".into(),
    }
}

//! Simulated encounter estimates beside each skin (docs/SPECIES-VARIANTS.md
//! D20, D51): `c2-pc mod estimate` places the last build's animals many
//! times per map, time and pick, and the panel shows how often each skin
//! appeared. Labelled as estimates, with the hunt count.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use c2_mods::species::estimates::{Context, Estimates, FILE};
use eframe::egui::{self, RichText};

use crate::jobs::Step;
use crate::theme;

/// Hunts simulated per map, time of day and pick.
const HUNTS: u32 = 200;

/// The last read of the game's estimates, reread when the file changes.
#[derive(Default)]
pub(super) struct Cache {
    read: Option<(PathBuf, Option<SystemTime>, Option<Estimates>)>,
}

fn stamp(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

impl Cache {
    /// The estimates of `game`, and whether they are older than its last
    /// build's registry.
    pub fn get(&mut self, game: &Path) -> (Option<&Estimates>, bool) {
        let s = stamp(&game.join(FILE));
        if !matches!(&self.read, Some((p, t, _)) if p == game && *t == s) {
            let e = Estimates::read(game).ok().flatten();
            self.read = Some((game.to_path_buf(), s, e));
        }
        let built = stamp(&game.join("HUNTDAT").join("SPECIES.TOML"));
        let stale = matches!((s, built), (Some(e), Some(b)) if e < b);
        let e = self.read.as_ref().and_then(|r| r.2.as_ref());
        (e, stale)
    }
}

fn time_name(t: u8) -> &'static str {
    match t {
        0 => "at dusk",
        2 => "at night",
        _ => "by day",
    }
}

fn where_(c: &Context) -> String {
    format!("map {} {}", c.area, time_name(c.time))
}

/// A skin's estimate as a short line and a longer hover text.
pub(super) fn text(e: &Estimates, id: &str) -> Option<(String, String)> {
    let Some(row) = e.row(id) else {
        return Some((
            "est.: not met".into(),
            format!(
                "Not met in any of the {} simulated hunts per map and time.",
                e.hunts
            ),
        ));
    };
    let picked = e.summary(row, true);
    let none = e.summary(row, false);
    let pct = |s: Option<(f64, &Context, f64)>| s.map_or(0.0, |s| s.0 * 100.0);
    let short = format!(
        "est.: {:.0}% of hunts with everything picked, {:.0}% with nothing",
        pct(picked),
        pct(none)
    );
    let mut long = format!(
        "Estimate from {} simulated hunts per map, time of day and pick (seeds 1 to {}): the \
         share of hunts it appeared in, averaged over the maps and times.",
        e.hunts, e.hunts
    );
    if let Some((_, c, b)) = picked.filter(|p| p.2 > 0.0) {
        long.push_str(&format!(
            "\nMost often with everything picked: {} ({:.0}%).",
            where_(c),
            b * 100.0
        ));
    }
    if let Some((_, c, b)) = none.filter(|p| p.2 > 0.0) {
        long.push_str(&format!(
            "\nMost often with nothing picked: {} ({:.0}%).",
            where_(c),
            b * 100.0
        ));
    }
    Some((short, long))
}

/// The estimates' status and the button that (re)makes them.
pub(super) fn section_ui(
    ui: &mut egui::Ui,
    game: &Path,
    est: (Option<&Estimates>, bool),
    handle: &mut crate::jobs::Handle,
    tools: Option<&Path>,
) {
    ui.horizontal_wrapped(|ui| {
        let (status, color) = match est {
            (None, _) => ("No encounter estimates yet.".to_string(), theme::dim()),
            (Some(_), true) => (
                "Encounter estimates are older than the last build.".to_string(),
                theme::gold(),
            ),
            (Some(e), false) => (
                format!(
                    "Encounter estimates: {} simulated hunts per map and time.",
                    e.hunts
                ),
                theme::dim(),
            ),
        };
        ui.label(RichText::new(status).color(color));
        let busy = handle.busy();
        let button = ui
            .add_enabled(!busy, egui::Button::new("Estimate encounters"))
            .on_hover_text(
                "Places the last build's animals many times on every map, time of day, with \
                 everything and with nothing picked, the way a hunt does (custom rarity and \
                 links included). The result is an estimate, not an exact chance.",
            );
        if button.clicked() {
            match crate::find_tool("c2-pc", tools) {
                None => {
                    ui.label(
                        RichText::new("c2-pc not found: set the tools folder in Settings.")
                            .color(theme::red()),
                    );
                }
                Some(pc) => {
                    let args = vec![
                        "mod".into(),
                        "estimate".into(),
                        game.display().to_string(),
                        "--hunts".into(),
                        HUNTS.to_string(),
                    ];
                    let _ = handle.start(
                        "Estimating encounters",
                        vec![Step::Run { program: pc, args }],
                    );
                }
            }
        }
    });
}

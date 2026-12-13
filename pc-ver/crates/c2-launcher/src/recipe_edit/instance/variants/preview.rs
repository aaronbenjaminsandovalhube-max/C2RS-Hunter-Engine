//! The Variant manager's species-registry preview (docs/SPECIES-VARIANTS.md
//! D54): the registry a build of the recipe would make, without building.
//!
//! `c2-pc recipe preview` runs a build's own steps and stops before the
//! game is written, into a cache folder of the launcher's
//! (`previews/recipe-<id>`), on a thread of its own so the window never
//! waits. The recipe is passed as the editor has it (saved or not), so the
//! preview follows every change. A change waits a moment before a new
//! preview starts (several edits make one); a preview that takes longer
//! than [`TIMEOUT`] is stopped and said so.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use c2_mods::recipe::Recipe;
use c2_mods::species::preview::Status;
use c2_mods::species::review::Review;

/// How long the recipe must stay unchanged before a preview starts.
const SETTLE: Duration = Duration::from_millis(800);

/// The longest a preview may take.
const TIMEOUT: Duration = Duration::from_secs(300);

/// What the preview is made from: the recipe and where its files are.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Inputs {
    pub recipe: Recipe,
    pub recipe_path: PathBuf,
    /// The game, then its overlays.
    pub game: Vec<PathBuf>,
    /// Each recipe entry's folder.
    pub folders: Vec<(String, PathBuf)>,
    /// `--accept-overlay` arguments (`Config::accept_overlay_args`).
    pub accept: Vec<String>,
    pub tool: Option<PathBuf>,
}

/// A finished preview.
pub(super) type Outcome = Result<(Status, Option<Review>), String>;

#[derive(Default)]
pub(super) struct State {
    /// What the shown result was made from.
    shown: Option<Inputs>,
    result: Option<Outcome>,
    /// A change not previewed yet, and when it was seen.
    pending: Option<(Inputs, Instant)>,
    running: Option<(Inputs, Receiver<Outcome>, Instant)>,
}

/// The cache folder of a recipe's preview.
fn cache_dir(r: &Recipe) -> PathBuf {
    let id = c2_mods::manifest::slug(&r.recipe.id);
    let id = if id.is_empty() { "recipe".into() } else { id };
    crate::config::data_dir()
        .join("previews")
        .join(format!("recipe-{id}"))
}

/// `c2-pc recipe preview`'s arguments for `i`, reading the recipe from
/// `text` (a copy in the cache) and writing into `out`.
pub(super) fn args(i: &Inputs, text: &Path, out: &Path) -> Vec<String> {
    let mut a = vec![
        "recipe".to_string(),
        "preview".into(),
        text.display().to_string(),
        "--recipe-path".into(),
        i.recipe_path.display().to_string(),
        "--out".into(),
        out.display().to_string(),
    ];
    if let Some(g) = i.game.first() {
        a.extend(["--base".into(), g.display().to_string()]);
    }
    for o in i.game.iter().skip(1) {
        a.extend(["--overlay".into(), o.display().to_string()]);
    }
    for (id, dir) in &i.folders {
        a.extend(["--mods".into(), format!("{id}={}", dir.display())]);
    }
    a.extend(i.accept.iter().cloned());
    a
}

/// Why no preview runs without `c2-pc`.
pub(super) const MISSING_TOOL: &str = "c2-pc not found: set the tools folder in Settings";

/// Whether a preview's error is worth showing: on the phone, the game is
/// the app's other activity and no `c2-pc` exists, so its absence is no
/// problem to report.
pub(super) fn error_shown(error: &str, phone: bool) -> bool {
    !error.is_empty() && !(phone && error == MISSING_TOOL)
}

/// Runs one preview to the end (or the timeout) and reads it.
fn run(i: &Inputs) -> Outcome {
    let Some(tool) = &i.tool else {
        return Err(MISSING_TOOL.into());
    };
    if i.game.is_empty() {
        return Err("choose the base game first (Base game page)".into());
    }
    let dir = cache_dir(&i.recipe);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let text = dir.join("recipe.toml");
    std::fs::write(&text, i.recipe.to_toml()).map_err(|e| format!("{}: {e}", text.display()))?;
    let out = dir.join("out");
    let mut cmd = std::process::Command::new(tool);
    cmd.args(args(i, &text, &out))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("starting c2-pc: {e}"))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() > TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "the preview took longer than {} seconds and was stopped",
                    TIMEOUT.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return Err(format!("waiting for c2-pc: {e}")),
        }
    }
    // A failed preview still writes its status with the reason.
    c2_mods::species::preview::read(&out)
}

impl State {
    /// Follows `now` (this frame's inputs): starts a preview once a change
    /// has settled, and takes a finished one. `ctx` is repainted when it
    /// finishes.
    pub(super) fn update(&mut self, now: &Inputs, ctx: &eframe::egui::Context) {
        if let Some((for_inputs, rx, _)) = &self.running {
            if let Ok(outcome) = rx.try_recv() {
                self.shown = Some(for_inputs.clone());
                self.result = Some(outcome);
                self.running = None;
            }
        }
        let current = self.shown.as_ref() == Some(now)
            || self.running.as_ref().is_some_and(|(i, ..)| i == now);
        if current {
            self.pending = None;
            return;
        }
        match &self.pending {
            Some((i, _)) if i == now => {}
            _ => self.pending = Some((now.clone(), Instant::now())),
        }
        let settled = self
            .pending
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() >= SETTLE);
        if !settled {
            ctx.request_repaint_after(SETTLE);
            return;
        }
        if self.running.is_some() {
            // Started again once the running one finishes.
            ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }
        let Some((inputs, _)) = self.pending.take() else {
            return;
        };
        let (tx, rx) = channel();
        let job = inputs.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(run(&job));
            ctx.request_repaint();
        });
        self.running = Some((inputs, rx, Instant::now()));
    }

    /// The last finished preview, and whether it is of the current inputs.
    pub(super) fn result(&self, now: &Inputs) -> Option<(&Outcome, bool)> {
        self.result
            .as_ref()
            .map(|r| (r, self.shown.as_ref() == Some(now)))
    }

    /// Forgets which inputs the shown preview was of, so a new one starts
    /// (mod files changed on disk, which the inputs don't show).
    pub(super) fn refresh(&mut self) {
        self.shown = None;
    }

    /// Since when a preview has been running, if one is.
    pub(super) fn running_since(&self) -> Option<Instant> {
        self.running.as_ref().map(|(_, _, at)| *at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_tool_is_not_reported_on_the_phone() {
        assert!(error_shown(MISSING_TOOL, false));
        assert!(!error_shown(MISSING_TOOL, true));
        assert!(error_shown("other", true));
        assert!(!error_shown("", false));
    }

    #[test]
    fn the_preview_is_asked_for_the_recipe_as_edited_and_its_folders() {
        let i = Inputs {
            recipe: Recipe::default(),
            recipe_path: PathBuf::from("/r/genesis.toml"),
            game: vec![PathBuf::from("/g"), PathBuf::from("/me")],
            folders: vec![("anach".into(), PathBuf::from("/m/anach"))],
            accept: vec!["--accept-overlay".into(), "me".into()],
            tool: None,
        };
        let a = args(&i, Path::new("/c/recipe.toml"), Path::new("/c/out"));
        assert_eq!(
            a,
            [
                "recipe",
                "preview",
                "/c/recipe.toml",
                "--recipe-path",
                "/r/genesis.toml",
                "--out",
                "/c/out",
                "--base",
                "/g",
                "--overlay",
                "/me",
                "--mods",
                "anach=/m/anach",
                "--accept-overlay",
                "me"
            ]
        );
        // No tool: said so, nothing run.
        assert!(run(&i).is_err_and(|e| e.contains("c2-pc not found")));
    }
}

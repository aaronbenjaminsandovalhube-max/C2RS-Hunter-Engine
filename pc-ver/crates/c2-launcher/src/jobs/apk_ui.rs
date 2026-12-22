//! Extract the phone's interface from the player's APK as a UI-only overlay
//! (`c2_mods::mobile_base::build_ui`) before publishing it to the UI.
use super::{Completion, Job};
use crate::apk_repair::{is_free, rebuild_target, Difference};
use c2_mods::recipe::{check_folder, RecipeMod};
use std::path::{Path, PathBuf};

pub(crate) fn build(job: &Job, apk: PathBuf, to: PathBuf) -> Result<Completion, String> {
    extract(job, &apk, &to, true)?;
    let game_id = c2_mods::mobile_base::apk_game_id(&apk).map_err(|e| e.to_string())?;
    Ok(Completion::ApkUi {
        out: to,
        apk,
        game_id,
    })
}

/// An overlay made again for an instance.
pub(crate) struct Rebuilt {
    pub recipe: PathBuf,
    /// The entry it is made for.
    pub id: String,
    pub out: PathBuf,
    /// The first file that is not as the recipe pins it.
    pub differs: Option<Difference>,
}

/// Makes the overlay `entry` of the instance `recipe` again: into its
/// `original` folder if that is absent or empty, else into a new folder in
/// `built`; then compares it with the entry's pins.
pub(crate) fn rebuild(
    job: &Job,
    apk: PathBuf,
    original: Option<PathBuf>,
    built: &Path,
    name: &str,
    recipe: PathBuf,
    entry: &RecipeMod,
) -> Result<Completion, String> {
    let out = rebuild_target(original.as_deref(), built, name);
    if let Some(old) = original.filter(|old| *old != out) {
        job.log(format!(
            "{} isn't empty, so it was left alone. Building into {} instead.",
            old.display(),
            out.display()
        ));
    }
    extract(job, &apk, &out, false)?;
    Ok(Completion::OverlayRebuilt(Box::new(Rebuilt {
        recipe,
        id: entry.id.clone(),
        differs: Difference::first(&check_folder(entry, &out, true), entry),
        out,
    })))
}

/// `replace`: an earlier overlay at `to` may be replaced.
fn extract(job: &Job, apk: &Path, to: &Path, replace: bool) -> Result<(), String> {
    job.log(format!("Reading {}", apk.display()));
    let stage = crate::publish::Staged::new(to)?;
    let b = match c2_mods::mobile_base::build_ui(apk, &stage.path) {
        Ok(b) => b,
        Err(e) => return Err(stage.abort(e.to_string())),
    };
    if !c2_mods::mobile_base::is_ui_overlay(&stage.path) {
        return Err(stage.abort("The extraction did not write its marker".into()));
    }
    if !replace && !is_free(to) {
        let why = format!(
            "{} isn't empty anymore, so nothing was replaced",
            to.display()
        );
        return Err(stage.abort(why));
    }
    if let Some(warning) = stage.publish()? {
        job.log(warning);
    }
    job.log(format!(
        "{} sprites kept ({} per-item ones left out to the game's own pictures), {} files",
        b.sprites, b.dropped, b.files
    ));
    job.log(format!("Overlay digest {}", b.digest));
    for n in b.notes {
        job.log(format!("  {n}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_invalid_apk_publishes_nothing_and_keeps_the_previous_overlay() {
        let temp = crate::publish::tests::Temp::new();
        let out = temp.0.join("ui");
        std::fs::create_dir(&out).unwrap();
        std::fs::write(out.join("previous"), b"keep").unwrap();
        let job = Job::start("test", vec![]);
        assert!(build(&job, temp.0.join("missing.apk"), out.clone()).is_err());
        assert_eq!(std::fs::read(out.join("previous")).unwrap(), b"keep");
        assert!(crate::publish::pending(&temp.0).is_empty());
    }
}

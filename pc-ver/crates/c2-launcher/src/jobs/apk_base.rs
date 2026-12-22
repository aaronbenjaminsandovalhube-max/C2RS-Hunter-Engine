//! Rebuild an APK base before publishing its destination to the UI.
use super::{ApkTarget, Completion, Job};
use std::path::{Path, PathBuf};
pub(crate) fn build(
    job: &Job,
    apk: PathBuf,
    to: PathBuf,
    target: ApkTarget,
) -> Result<Completion, String> {
    job.log(format!("Reading {}", apk.display()));
    let stage = crate::publish::Staged::new(&to)?;
    let b = match c2_mods::mobile_base::build(&apk, &stage.path) {
        Ok(b) => b,
        Err(e) => return Err(stage.abort(e.to_string())),
    };
    if !stage.path.join("HUNTDAT/_RES.TXT").is_file() {
        return Err(stage.abort("Build did not produce HUNTDAT/_RES.TXT".into()));
    }
    // A rebuild never replaces anything, whatever appeared while building.
    if matches!(target, ApkTarget::Repair(_)) && !crate::apk_repair::is_free(&to) {
        let why = format!("{} is no longer empty; nothing was replaced", to.display());
        return Err(stage.abort(why));
    }
    if let Some(warning) = stage.publish()? {
        job.log(warning);
    }
    job.log(format!(
        "{} areas, {} animals, {} weapons",
        b.areas.len(),
        b.animals.len(),
        b.weapons.len()
    ));
    for n in b.notes {
        job.log(format!("  {n}"));
    }
    Ok(Completion::ApkBase {
        out: to,
        apk,
        target,
    })
}

/// Builds the game again for the instance `recipe`: into its `original`
/// folder if that is absent or empty, else into a new folder in `apk_base`.
/// A game there that this build would only repeat is taken instead (`want`:
/// the APK's hash).
pub(crate) fn rebuild(
    job: &Job,
    apk: PathBuf,
    want: &str,
    original: Option<PathBuf>,
    apk_base: &Path,
    name: &str,
    recipe: PathBuf,
) -> Result<Completion, String> {
    if let Some(out) = crate::apk_repair::current_copy(apk_base, want) {
        job.log(format!("Already built from that APK: {}", out.display()));
        return Ok(Completion::ApkBase {
            out,
            apk,
            target: ApkTarget::Repair(recipe),
        });
    }
    let to = crate::apk_repair::rebuild_target(original.as_deref(), apk_base, name);
    if let Some(old) = original.filter(|old| *old != to) {
        job.log(format!(
            "{} is not empty; it was left untouched. Building into {} instead.",
            old.display(),
            to.display()
        ));
    }
    build(job, apk, to, ApkTarget::Repair(recipe))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_apk_does_not_publish_or_remove_the_previous_game() {
        let temp = crate::publish::tests::Temp::new();
        let out = temp.0.join("game");
        std::fs::create_dir(&out).unwrap();
        std::fs::write(out.join("previous"), b"keep").unwrap();
        let job = Job::start("test", vec![]);
        for target in [ApkTarget::Game, ApkTarget::Recipe] {
            assert!(build(&job, temp.0.join("missing.apk"), out.clone(), target).is_err());
            assert_eq!(std::fs::read(out.join("previous")).unwrap(), b"keep");
            assert!(crate::publish::pending(&temp.0).is_empty());
        }
    }
}

//! Extract the phone's interface from the player's APK as a UI-only overlay
//! (`c2_mods::mobile_base::build_ui`) before publishing it to the UI.
use super::{Completion, Job};
use std::path::PathBuf;

pub(crate) fn build(job: &Job, apk: PathBuf, to: PathBuf) -> Result<Completion, String> {
    job.log(format!("Reading {}", apk.display()));
    let stage = crate::publish::Staged::new(&to)?;
    let b = match c2_mods::mobile_base::build_ui(&apk, &stage.path) {
        Ok(b) => b,
        Err(e) => return Err(stage.abort(e.to_string())),
    };
    if !c2_mods::mobile_base::is_ui_overlay(&stage.path) {
        return Err(stage.abort("The extraction did not write its marker".into()));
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
    Ok(Completion::ApkUi { out: to })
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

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
    let made = install(job, &to, &mut |stage| convert(&apk, stage));
    let built = made.map_err(|e| match e {
        Failure::Build(why) | Failure::Folder(why) => why,
    })?;
    Ok(finish(job, built, apk, to, target))
}

/// Why nothing was installed.
enum Failure {
    /// The APK did not give a game; another folder would not help.
    Build(String),
    /// The destination could not be written.
    Folder(String),
}

fn convert(apk: &Path, stage: &Path) -> Result<c2_mods::mobile_base::Built, String> {
    let built = c2_mods::mobile_base::build(apk, stage).map_err(|e| e.to_string())?;
    if !stage.join("HUNTDAT/_RES.TXT").is_file() {
        return Err("Build finished without producing HUNTDAT/_RES.TXT".into());
    }
    Ok(built)
}

/// Makes the game in a staging folder and publishes it to `to`, only if `to`
/// is still free: a folder with files is never replaced.
fn install<T>(
    job: &Job,
    to: &Path,
    make: &mut dyn FnMut(&Path) -> Result<T, String>,
) -> Result<T, Failure> {
    let stage = crate::publish::Staged::new(to).map_err(Failure::Folder)?;
    let made = match make(&stage.path) {
        Ok(made) => made,
        Err(e) => return Err(Failure::Build(stage.abort(e))),
    };
    // Whatever appeared while building.
    if !crate::apk_repair::is_free(to) {
        let why = format!(
            "{} isn't empty anymore, so nothing was replaced",
            to.display()
        );
        return Err(Failure::Folder(stage.abort(why)));
    }
    if let Some(warning) = stage.publish().map_err(Failure::Folder)? {
        job.log(warning);
    }
    Ok(made)
}

fn finish(
    job: &Job,
    b: c2_mods::mobile_base::Built,
    apk: PathBuf,
    out: PathBuf,
    target: ApkTarget,
) -> Completion {
    job.log(format!(
        "{} areas, {} animals, {} weapons",
        b.areas.len(),
        b.animals.len(),
        b.weapons.len()
    ));
    for n in b.notes {
        job.log(format!("  {n}"));
    }
    Completion::ApkBase { out, apk, target }
}

/// Builds the game again for the instance `recipe`: into its `original`
/// folder if that is absent or empty, else into a new folder in `apk_base`.
/// A folder that cannot be written is passed over for the next new one.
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
        job.log(format!("Already built from this APK: {}", out.display()));
        return Ok(Completion::ApkBase {
            out,
            apk,
            target: ApkTarget::Repair(recipe),
        });
    }
    let (to, built) = install_first(job, original.as_deref(), apk_base, name, &mut |stage| {
        job.log(format!("Reading {}", apk.display()));
        convert(&apk, stage)
    })?;
    Ok(finish(job, built, apk, to, ApkTarget::Repair(recipe)))
}

/// [`install`] into the first of the rebuild's folders that can be written.
fn install_first<T>(
    job: &Job,
    original: Option<&Path>,
    apk_base: &Path,
    name: &str,
    make: &mut dyn FnMut(&Path) -> Result<T, String>,
) -> Result<(PathBuf, T), String> {
    let mut targets = crate::apk_repair::rebuild_targets(original, apk_base, name);
    let Some(mut to) = targets.next() else {
        return Err(format!(
            "Couldn't find a writable folder to build into under {}.",
            apk_base.display()
        ));
    };
    if let Some(old) = original.filter(|old| *old != to) {
        job.log(format!(
            "{} isn't empty, so it was left alone. Building into {} instead.",
            old.display(),
            to.display()
        ));
    }
    loop {
        let why = match install(job, &to, make) {
            Ok(made) => return Ok((to, made)),
            Err(Failure::Build(why)) => return Err(why),
            Err(Failure::Folder(why)) => why,
        };
        let Some(next) = targets.next() else {
            return Err(format!(
                "Couldn't write the game to {}: {why}",
                to.display()
            ));
        };
        job.log(format!(
            "Couldn't write to {}; building into {} instead.",
            to.display(),
            next.display()
        ));
        job.log(format!("  {why}"));
        to = next;
    }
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

    use crate::publish::tests::Temp;

    /// Stands in for the converter.
    fn make(stage: &Path) -> Result<(), String> {
        std::fs::write(stage.join("game"), b"game").map_err(|e| e.to_string())
    }

    fn rebuild_into(temp: &Temp, original: &Path) -> (Result<PathBuf, String>, String) {
        let job = Job::start("test", vec![]);
        let apk_base = temp.0.join("apk-base");
        let done = install_first(&job, Some(original), &apk_base, "sa", &mut make);
        (done.map(|(to, ())| to), job.lines().join("\n"))
    }

    fn entries(dir: &Path) -> usize {
        std::fs::read_dir(dir).map_or(0, Iterator::count)
    }

    #[test]
    fn a_folder_with_files_is_never_replaced() {
        let temp = Temp::new();
        let out = temp.0.join("game");
        std::fs::create_dir(&out).unwrap();
        std::fs::write(out.join("keep"), b"keep").unwrap();
        let job = Job::start("test", vec![]);
        assert!(install(&job, &out, &mut make).is_err());
        assert_eq!(std::fs::read(out.join("keep")).unwrap(), b"keep");
        assert_eq!(entries(&out), 1);
        assert!(crate::publish::pending(&temp.0).is_empty());
    }

    #[test]
    fn a_writable_original_folder_is_used() {
        let temp = Temp::new();
        let original = temp.0.join("mine/game");
        let (to, log) = rebuild_into(&temp, &original);
        assert_eq!(to.unwrap(), original);
        assert!(original.join("game").is_file());
        assert!(!log.contains("instead"), "{log}");
        assert!(!temp.0.join("apk-base").exists());
    }

    #[test]
    fn an_occupied_original_is_left_alone() {
        let temp = Temp::new();
        let original = temp.0.join("apk-base/sa");
        std::fs::create_dir_all(&original).unwrap();
        std::fs::write(original.join("keep"), b"keep").unwrap();
        let (to, log) = rebuild_into(&temp, &original);
        assert_eq!(to.unwrap(), temp.0.join("apk-base/sa-2"));
        assert!(log.contains("isn't empty"), "{log}");
        assert_eq!(entries(&original), 1);
        assert_eq!(std::fs::read(original.join("keep")).unwrap(), b"keep");
    }

    /// An interrupted install blocks its destination on every platform.
    fn block(dir: &Path) {
        let name = dir.file_name().unwrap().to_string_lossy();
        let reserved = dir.with_file_name(format!(".c2rs-install-{name}"));
        std::fs::create_dir_all(reserved).unwrap();
    }

    #[test]
    fn a_blocked_folder_is_passed_over() {
        let temp = Temp::new();
        let original = temp.0.join("mine/game");
        block(&original);
        block(&temp.0.join("apk-base/sa"));
        let (to, log) = rebuild_into(&temp, &original);
        assert_eq!(to.unwrap(), temp.0.join("apk-base/sa-2"));
        assert!(log.contains("Couldn't write to"), "{log}");
        assert!(!original.exists() && !temp.0.join("apk-base/sa").exists());
    }

    #[test]
    fn with_no_writable_folder_the_path_is_named() {
        let temp = Temp::new();
        let original = temp.0.join("mine/game");
        block(&original);
        for name in ["sa", "sa-2", "sa-3", "sa-4", "sa-5"] {
            block(&temp.0.join("apk-base").join(name));
        }
        let (to, _) = rebuild_into(&temp, &original);
        let why = to.unwrap_err();
        let last = temp.0.join("apk-base/sa-5");
        let named = format!("Couldn't write the game to {}:", last.display());
        assert!(why.starts_with(&named), "{why}");
        // Only the reservations made above are there.
        assert_eq!(entries(&temp.0.join("apk-base")), 5);
        assert!(!original.exists());
    }

    #[test]
    fn an_apk_base_that_is_no_folder_ends_the_search() {
        let temp = Temp::new();
        let apk_base = temp.0.join("apk-base");
        std::fs::write(&apk_base, b"file").unwrap();
        let (to, _) = rebuild_into(&temp, &temp.0.join("apk-base/sa"));
        let why = to.unwrap_err();
        assert!(why.contains(&apk_base.display().to_string()), "{why}");
        assert_eq!(std::fs::read(&apk_base).unwrap(), b"file");
    }

    #[test]
    fn a_failed_build_tries_no_other_folder() {
        let temp = Temp::new();
        let job = Job::start("test", vec![]);
        let apk_base = temp.0.join("apk-base");
        let mut calls = 0;
        let done = install_first::<()>(&job, None, &apk_base, "sa", &mut |_| {
            calls += 1;
            Err("bad APK".into())
        });
        assert_eq!(done.unwrap_err(), "bad APK");
        assert_eq!((calls, entries(&apk_base)), (1, 0));
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_under_a_link_is_passed_over() {
        let temp = Temp::new();
        std::fs::create_dir(temp.0.join("real")).unwrap();
        std::os::unix::fs::symlink(temp.0.join("real"), temp.0.join("link")).unwrap();
        let (to, log) = rebuild_into(&temp, &temp.0.join("link/game"));
        assert_eq!(to.unwrap(), temp.0.join("apk-base/sa"));
        assert!(log.contains("Couldn't write to"), "{log}");
        assert_eq!(entries(&temp.0.join("real")), 0);
    }

    /// Makes `dir` read-only; `false` if that does not stop writing here
    /// (as for root), so there is nothing to test.
    #[cfg(unix)]
    fn read_only(dir: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let stopped = std::fs::write(dir.join("probe"), b"").is_err();
        if !stopped {
            eprintln!("skipped: {} stays writable for this user", dir.display());
        }
        stopped
    }

    #[cfg(unix)]
    fn writable(dir: &Path) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn read_only_folders_are_passed_over_then_named() {
        let temp = Temp::new();
        let (parent, apk_base) = (temp.0.join("mine"), temp.0.join("apk-base"));
        std::fs::create_dir(&parent).unwrap();
        if !read_only(&parent) {
            return;
        }
        let original = parent.join("game");
        let (to, _) = rebuild_into(&temp, &original);
        assert_eq!(to.unwrap(), apk_base.join("sa"));

        std::fs::remove_dir_all(&apk_base).unwrap();
        std::fs::create_dir(&apk_base).unwrap();
        assert!(read_only(&apk_base));
        let (to, _) = rebuild_into(&temp, &original);
        let why = to.unwrap_err();
        assert!(why.contains(&apk_base.display().to_string()), "{why}");
        assert_eq!((entries(&parent), entries(&apk_base)), (0, 0));
        writable(&parent);
        writable(&apk_base);
    }

    /// Linux does not move a read-only folder elsewhere, so publishing over
    /// an empty one fails after the build.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_that_cannot_be_published_to_is_passed_over() {
        let temp = Temp::new();
        let original = temp.0.join("mine/game");
        std::fs::create_dir_all(&original).unwrap();
        if !read_only(&original) {
            return;
        }
        let (to, log) = rebuild_into(&temp, &original);
        assert_eq!(to.unwrap(), temp.0.join("apk-base/sa"));
        assert!(log.contains("Couldn't write to"), "{log}");
        assert_eq!(entries(&original), 0);
        assert_eq!(entries(&temp.0.join("mine")), 1, "no staging left");
        writable(&original);
    }
}

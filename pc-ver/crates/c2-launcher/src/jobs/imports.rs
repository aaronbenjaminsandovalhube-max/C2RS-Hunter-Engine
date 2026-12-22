//! Import workers. Publication finishes before the UI receives a result.
use super::{Completion, Job};
use crate::config::AddonOrigin;
use std::path::{Path, PathBuf};

fn file_name(apk: &Path) -> String {
    let name = apk.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// What is recorded of the APK add-ons are imported from.
fn origin_of(apk: &Path) -> Result<AddonOrigin, String> {
    let game_id = c2_mods::mobile_base::apk_game_id(apk).map_err(|e| e.to_string())?;
    let hash = c2_mods::recipe::sha256_file(apk).map_err(|e| format!("{}: {e}", apk.display()))?;
    Ok(AddonOrigin {
        apk: hash,
        game_id: game_id.into(),
        file: file_name(apk),
    })
}

/// What an import from an APK gave.
pub(crate) struct ApkImport {
    pub apk: PathBuf,
    pub origin: AddonOrigin,
    /// The folder of each add-on, wherever in the import folders it is.
    pub addons: Vec<PathBuf>,
    /// The phone's values for this game.
    pub values: Option<PathBuf>,
}

/// `mobile/<rel>`, then the same in `<import>-2`, `<import>-3`, ... (the
/// import folder is the first name of `rel`).
fn places<'a>(mobile: &'a Path, rel: &'a Path) -> impl Iterator<Item = PathBuf> + 'a {
    let mut names = rel.components();
    let import = names.next().map(|c| c.as_os_str().to_string_lossy());
    let import = import.unwrap_or_default();
    let rest = names.as_path();
    let sibling = move |n: u32| mobile.join(format!("{import}-{n}")).join(rest);
    std::iter::once(mobile.join(rel)).chain((2..).map(sibling))
}

/// Whether two files, or two folders with all in them, are the same.
fn same(a: &Path, b: &Path) -> std::io::Result<bool> {
    if !a.is_dir() || !b.is_dir() {
        return Ok(a.is_file() && b.is_file() && std::fs::read(a)? == std::fs::read(b)?);
    }
    let names = |d: &Path| -> std::io::Result<std::collections::BTreeSet<std::ffi::OsString>> {
        std::fs::read_dir(d)?.map(|e| Ok(e?.file_name())).collect()
    };
    let inside = names(a)?;
    if inside != names(b)? {
        return Ok(false);
    }
    for name in inside {
        if !same(&a.join(&name), &b.join(&name))? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Puts `from`, made in `stage`, at `mobile/<rel>`, and says where it is.
/// What is there already is never replaced: the same files are taken as
/// they are, and others stay while `from` goes to the next import folder.
pub(super) fn keep(
    stage: &crate::publish::Staged,
    from: &Path,
    mobile: &Path,
    rel: &Path,
) -> Result<PathBuf, String> {
    for to in places(mobile, rel) {
        if crate::apk_repair::is_free(&to) {
            stage.place(from, &to)?;
            return Ok(to);
        }
        if same(from, &to).map_err(|e| format!("{}: {e}", to.display()))? {
            return Ok(to);
        }
    }
    Err("no folder for the import".into())
}

/// Imports the add-ons of `apk` into `mobile/<name>`, beside what other
/// instances have there.
pub(crate) fn mobile(
    job: &Job,
    apk: &Path,
    bases: &[PathBuf],
    mobile: &Path,
    name: &str,
) -> Result<Completion, String> {
    job.log(format!("Reading {}", apk.display()));
    let origin = origin_of(apk)?;
    let base = c2_mods::vanilla(bases).map_err(|e| e.to_string())?;
    let stage = crate::publish::Staged::new(&mobile.join(name))?;
    let done = match c2_mods::mobile::import(apk, &base, &stage.path) {
        Ok(done) => done,
        Err(e) => return Err(stage.abort(e.to_string())),
    };
    if done.added.is_empty() {
        return Err(stage.abort(
            "No compatible mobile add-ons were imported; previous install preserved.".into(),
        ));
    }
    let kept = keep_all(job, &stage, mobile, name);
    let (addons, values) = match kept {
        Ok(kept) => kept,
        Err(e) => return Err(stage.abort(e)),
    };
    if let Some(warning) = stage.discard() {
        job.log(warning);
    }
    for s in done.skipped {
        job.log(format!("Not imported: {s}"));
    }
    for a in done.added {
        job.log(format!("{} (kind of the {})", a.name, a.donor));
        for n in a.notes {
            job.log(format!("  {n}"));
        }
    }
    Ok(Completion::ApkImported(Box::new(ApkImport {
        apk: apk.to_path_buf(),
        origin,
        addons,
        values,
    })))
}

/// [`keep`] for everything in `stage`: the add-ons' folders, and the
/// phone's values.
fn keep_all(
    job: &Job,
    stage: &crate::publish::Staged,
    mobile: &Path,
    name: &str,
) -> Result<(Vec<PathBuf>, Option<PathBuf>), String> {
    let entries = std::fs::read_dir(&stage.path).map_err(|e| e.to_string())?;
    let mut made: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    made.sort();
    let (mut addons, mut values) = (Vec::new(), None);
    for from in made {
        let Some(file) = from.file_name() else {
            continue;
        };
        let rel = Path::new(name).join(file);
        let to = keep(stage, &from, mobile, &rel)?;
        if to != mobile.join(&rel) {
            job.log(format!(
                "{} has other files; it was left untouched. Using {} instead.",
                mobile.join(&rel).display(),
                to.display()
            ));
        }
        if to.is_dir() {
            addons.push(to);
        } else if file == c2_mods::mobile::MOBILE_VALUES {
            values = Some(to);
        }
    }
    Ok((addons, values))
}

pub(crate) fn ice_age(
    job: &Job,
    ia: PathBuf,
    bases: Vec<PathBuf>,
    to: PathBuf,
) -> Result<Completion, String> {
    job.log(format!("Reading {}", ia.display()));
    let base = c2_mods::vanilla(&bases).map_err(|e| e.to_string())?;
    let stage = crate::publish::Staged::new(&to)?;
    let done = match c2_mods::ice_age::import(&ia, &base, &stage.path) {
        Ok(done) => done,
        Err(e) => return Err(stage.abort(e.to_string())),
    };
    if done.added.is_empty() {
        return Err(stage.abort(
            "No compatible Ice Age add-ons were imported; previous install preserved.".into(),
        ));
    }
    let added: Vec<_> = done
        .added
        .iter()
        .filter_map(|p| p.strip_prefix(&stage.path).ok().map(|p| to.join(p)))
        .collect();
    if let Some(warning) = stage.publish()? {
        job.log(warning);
    }
    for s in done.skipped {
        job.log(format!("Not imported: {s}"));
    }
    for d in added {
        job.log(d.display().to_string());
    }
    Ok(Completion::Imported { out: to })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_is_the_apks_hash_and_game() {
        let t = crate::publish::tests::Temp::new();
        let apk = t.0.join("a.apk");
        assert!(origin_of(&apk).is_err());
        for (file, id) in [
            ("lib/arm64-v8a/libiceAge.so", "iceage-apk"),
            ("lib/arm64-v8a/libdinHunter.so", "dinohunter-apk"),
        ] {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&apk).unwrap());
            z.start_file(file, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.finish().unwrap();
            let want = AddonOrigin {
                apk: c2_mods::recipe::sha256(&std::fs::read(&apk).unwrap()),
                game_id: id.into(),
                file: "a.apk".into(),
            };
            assert_eq!(origin_of(&apk), Ok(want));
        }
    }
}

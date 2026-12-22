//! Animals and weapons imported from an APK, made again for an instance.
//! The import runs in a staging folder; only the entries the instance lacks
//! are copied out of it, and only when they are as its recipe pins them.
use super::imports::keep;
use super::{Completion, Job};
use crate::apk_repair::addons::{Build, Need};
use crate::apk_repair::Difference;
use crate::config::AddonOrigin;
use crate::source_text as text;
use c2_mods::recipe::{locate, Recipe};
use c2_vfs::Vfs;
use std::path::{Path, PathBuf};

/// An add-on that is the instance's again.
pub(crate) struct Placed {
    /// Its recipe entry.
    pub id: String,
    pub dir: PathBuf,
    pub origin: AddonOrigin,
}

pub(crate) struct Rebuilt {
    /// The instance.
    pub recipe: PathBuf,
    pub placed: Vec<Placed>,
    /// A line for each add-on that could not be made as pinned.
    pub stuck: Vec<String>,
}

pub(crate) fn rebuild(
    job: &Job,
    recipe: PathBuf,
    builds: &[Build],
    bases: &[PathBuf],
    mobile: &Path,
) -> Result<Completion, String> {
    let base = c2_mods::vanilla(bases).map_err(|e| e.to_string())?;
    let (mut placed, mut stuck) = (Vec::new(), Vec::new());
    for build in builds {
        if let Err(why) = one(job, build, &base, mobile, &mut placed, &mut stuck) {
            let ids: Vec<&str> = build.needs.iter().map(|n| n.entry.id.as_str()).collect();
            stuck.push(text::addon_rebuild_failed(&ids, &why));
        }
    }
    stuck.iter().for_each(|line| job.log(line));
    Ok(Completion::AddonsRebuilt(Box::new(Rebuilt {
        recipe,
        placed,
        stuck,
    })))
}

/// The add-ons of one APK; an error is about the import as a whole.
fn one(
    job: &Job,
    build: &Build,
    base: &Vfs,
    mobile: &Path,
    placed: &mut Vec<Placed>,
    stuck: &mut Vec<String>,
) -> Result<(), String> {
    let Some(first) = build.needs.first() else {
        return Ok(());
    };
    job.log(format!("Reading {}", build.apk.display()));
    let stage = crate::publish::Staged::new(&mobile.join("rebuild"))?;
    let now = build.apk.file_name().unwrap_or_default().to_string_lossy();
    let name = match first.origin.file.as_str() {
        "" => &*now,
        then => then,
    };
    if let Err(e) = c2_mods::mobile::import_named(&build.apk, name, base, &stage.path) {
        return Err(stage.abort(e.to_string()));
    }
    for need in &build.needs {
        match take(&stage, need, mobile) {
            Ok(dir) => {
                job.log(format!("{}: {}", need.entry.id, dir.display()));
                placed.push(Placed {
                    id: need.entry.id.clone(),
                    dir,
                    origin: need.origin.clone(),
                });
            }
            Err(line) => stuck.push(line),
        }
    }
    if let Some(warning) = stage.discard() {
        job.log(warning);
    }
    Ok(())
}

/// Copies the add-on of `need` out of `stage` if it is as pinned: to its own
/// folder if that is free, else beside it. The error says why not.
fn take(stage: &crate::publish::Staged, need: &Need, mobile: &Path) -> Result<PathBuf, String> {
    let id = need.entry.id.as_str();
    let wanted = Recipe {
        mods: vec![need.entry.clone()],
        ..Default::default()
    };
    let found = locate(&wanted, std::slice::from_ref(&stage.path)).pop();
    let made = found
        .as_ref()
        .and_then(|l| Some((l, l.root.as_deref()?)))
        .filter(|(_, root)| root.starts_with(&stage.path));
    let Some((l, root)) = made else {
        return Err(text::addon_not_made(id));
    };
    if let Some(d) = Difference::first(l, &need.entry) {
        return Err(text::addon_still_differs(id, &d));
    }
    let rel = need.folder.strip_prefix(mobile);
    let rel = rel.map_err(|_| format!("{} is not an import", need.folder.display()))?;
    keep(stage, root, mobile, rel).map_err(|e| text::addon_rebuild_failed(&[id], &e))
}

//! Import workers. Publication finishes before the UI receives a result.
use super::{Completion, Job};
use crate::config::AddonOrigin;
use std::path::{Path, PathBuf};

/// What is recorded of the APK add-ons are imported from.
fn origin_of(apk: &Path) -> Result<AddonOrigin, String> {
    let game_id = c2_mods::mobile_base::apk_game_id(apk).map_err(|e| e.to_string())?;
    let hash = c2_mods::recipe::sha256_file(apk).map_err(|e| format!("{}: {e}", apk.display()))?;
    Ok(AddonOrigin {
        apk: hash,
        game_id: game_id.into(),
    })
}

pub(crate) fn mobile(
    job: &Job,
    apk: PathBuf,
    bases: Vec<PathBuf>,
    to: PathBuf,
) -> Result<Completion, String> {
    job.log(format!("Reading {}", apk.display()));
    let origin = origin_of(&apk)?;
    let base = c2_mods::vanilla(&bases).map_err(|e| e.to_string())?;
    let stage = crate::publish::Staged::new(&to)?;
    let done = match c2_mods::mobile::import(&apk, &base, &stage.path) {
        Ok(done) => done,
        Err(e) => return Err(stage.abort(e.to_string())),
    };
    if done.added.is_empty() {
        return Err(stage.abort(
            "No compatible mobile add-ons were imported; previous install preserved.".into(),
        ));
    }
    if let Some(warning) = stage.publish()? {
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
    Ok(Completion::Imported {
        out: to,
        origin: Some(origin),
    })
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
    Ok(Completion::Imported {
        out: to,
        origin: None,
    })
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
            };
            assert_eq!(origin_of(&apk), Ok(want));
        }
    }
}

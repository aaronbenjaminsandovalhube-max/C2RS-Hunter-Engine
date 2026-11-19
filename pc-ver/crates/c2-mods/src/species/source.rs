//! A base game's or standalone's registry, read from its own folders
//! (shared by the command line's reports, recipe builds and the
//! launcher's candidate list).

use std::path::PathBuf;

use super::{discover, model_key, Registry, Source};

/// The registry of the source `id` whose game is `dirs` (a base may have
/// overlays). `models`: read each model for fingerprints and rig evidence
/// (a build); the launcher's list of candidates goes without.
pub fn from_dirs(id: &str, dirs: &[PathBuf], models: bool) -> Result<Registry, String> {
    let v = crate::vanilla(dirs).map_err(|e| format!("reading source '{id}': {e}"))?;
    let data = v
        .read("HUNTDAT/_RES.TXT")
        .map_err(|e| format!("source '{id}': {e}"))?;
    let res = c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(&data))
        .map_err(|e| format!("source '{id}': {e}"))?;
    let parts = if dirs.len() > 1 {
        crate::standalone::base_parts(dirs)
    } else {
        dirs.first().and_then(|d| crate::standalone::parts(d))
    }
    .ok_or_else(|| format!("source '{id}': no game menu"))?;
    let areas: Vec<u32> = (1..=parts.areas as u32).collect();
    let loose: Vec<String> = v
        .files()
        .map(|(p, _)| p.to_string())
        .filter(|p| {
            let up = p.to_ascii_uppercase();
            up.ends_with(".CAR") && !up.starts_with("HUNTDAT/WEAPONS/")
        })
        .filter_map(|p| p.get("HUNTDAT/".len()..).map(str::to_string))
        // The engine's own models (ship, bag, muzzle flash) sit at the root.
        .filter(|p| p.contains('/'))
        .collect();
    let read = |file: &str| -> Option<Vec<u8>> {
        let key = model_key(file);
        v.read(&format!("HUNTDAT/{key}")).ok()
    };
    discover(&Source {
        id,
        res: &res,
        menu: &parts.huntables,
        areas: &areas,
        loose_models: &loose,
        model: models.then_some(&read as super::ModelReader<'_>),
    })
    .map_err(|e| e.to_string())
}

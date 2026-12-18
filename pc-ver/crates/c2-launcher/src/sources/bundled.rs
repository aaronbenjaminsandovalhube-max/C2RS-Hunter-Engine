//! The hash lists of the four base games ([`Title::base_id`]), built into
//! the launcher. A phone has no `recipes/bases/` folder (its recipes live
//! in the app's data folder), so an instance made there would name a base
//! whose list is not on disk and could never be checked.

use std::io::Write;
use std::path::Path;

use super::Title;

/// The built-in hash list of the base `id`, if it is one of the four.
pub fn text(id: &str) -> Option<&'static str> {
    Some(match id {
        "c2-vanilla" => include_str!("../../../../../recipes/bases/c2-vanilla.toml"),
        "ice-age" => include_str!("../../../../../recipes/bases/ice-age.toml"),
        "dinosaur-hunter-apk" => {
            include_str!("../../../../../recipes/bases/dinosaur-hunter-apk.toml")
        }
        "ice-age-apk" => include_str!("../../../../../recipes/bases/ice-age-apk.toml"),
        _ => return None,
    })
}

/// Writes `bases/<title's list>.toml` under `recipes_dir` unless a file is
/// there already (a list the player edited or a newer copy is kept).
/// Returns whether a file was written.
pub fn ensure(recipes_dir: &Path, title: Title) -> std::io::Result<bool> {
    let id = title.base_id();
    let Some(body) = text(id) else {
        return Ok(false);
    };
    let dir = recipes_dir.join("bases");
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(format!("{id}.toml"));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
    {
        Ok(mut f) => f.write_all(body.as_bytes()).map(|()| true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_mods::recipe::Base;

    #[test]
    fn every_title_has_a_list_that_parses() {
        for t in Title::ALL {
            let body = text(t.base_id()).unwrap_or_else(|| panic!("{t:?}: no list"));
            let b = Base::parse(body).unwrap_or_else(|e| panic!("{t:?}: {e}"));
            assert_eq!(b.base.id, t.base_id());
        }
    }

    #[test]
    fn ensure_makes_the_list_once_and_keeps_an_existing_one() {
        let dir = std::env::temp_dir().join(format!("c2rs-bundled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let first = ensure(&dir, Title::DhcApk);
        let file = dir.join("bases/dinosaur-hunter-apk.toml");
        let made = std::fs::read_to_string(&file).unwrap_or_default();
        std::fs::write(&file, "kept").unwrap_or_else(|e| panic!("{e}"));
        let second = ensure(&dir, Title::DhcApk);
        let after = std::fs::read_to_string(&file).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(first.is_ok_and(|w| w));
        assert!(Base::parse(&made).is_ok());
        assert!(second.is_ok_and(|w| !w));
        assert_eq!(after, "kept");
    }
}

//! Fix missing for the add-ons and menu overlays made from the player's
//! APKs, on small made-up folders.
use super::*;
use c2_mods::recipe::sha256;

/// The recipe `r.toml` with no base and one add-on `amarg` of one file
/// holding `data`, remembered in `folder`; its game is another made-up one.
fn addon_recipe(w: &mut Window, scratch: &Path, data: &[u8], folder: &Path) -> PathBuf {
    let dir = scratch.join("recipes");
    let path = recipe(&dir, "");
    let mut text = std::fs::read_to_string(&path).unwrap();
    text += &format!(
        "\n[[mods]]\nid = 'amarg'\nloose = true\n[mods.files]\n'AMARG.CAR' = '{}'\n",
        sha256(data)
    );
    std::fs::write(&path, text).unwrap();
    remember(w, &path, Some(game(&dir.join("game"), b"game")));
    let used = w.app.cfg.remembered.last_mut().unwrap();
    used.folders.insert("amarg".into(), folder.to_path_buf());
    path
}

/// A made-up import of the add-on, its file holding `data`.
fn imported(dir: &Path, data: &[u8]) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("AMARG.CAR"), data).unwrap();
    dir.to_path_buf()
}

fn folder_of(w: &Window, path: &Path, id: &str) -> Option<PathBuf> {
    w.app.cfg.remembered(path)?.folders.get(id).cloned()
}

#[test]
fn an_addon_is_found_among_the_imports_by_its_hashes() {
    isolated(
        "apk_addons::an_addon_is_found_among_the_imports_by_its_hashes",
        |scratch| {
            let mobile = crate::config::data_dir().join("mobile");
            let mut w = Window::past_notices(scratch);
            let gone = mobile.join("old/Amarg");
            let path = addon_recipe(&mut w, scratch, b"amarg", &gone);
            // The same name with other contents is not it.
            imported(&mobile.join("a/Amarg"), b"other");
            let note = fixed(&mut w, &path);
            assert!(note.contains("amarg"), "{note}");
            assert_eq!(folder_of(&w, &path, "amarg"), Some(gone));
            let good = imported(&mobile.join("b/Amarg"), b"amarg");
            let note = fixed(&mut w, &path);
            assert!(note.contains("everything was found"), "{note}");
            assert_eq!(folder_of(&w, &path, "amarg"), Some(good));
            // The player's own search folders are as they were.
            assert_eq!(w.app.cfg.mod_dirs.len(), 1);
        },
    );
}

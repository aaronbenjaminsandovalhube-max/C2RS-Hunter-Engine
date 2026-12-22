//! Fix missing for an instance built from an APK, on small made-up APKs
//! and game folders.
use super::*;
use crate::sources::Title;

/// The recipe `r.toml` on a base built from the APK holding `apk`.
fn apk_recipe(dir: &Path, apk: &[u8]) -> PathBuf {
    let path = recipe(dir, "sa");
    std::fs::create_dir_all(dir.join("bases")).unwrap();
    std::fs::write(
        dir.join("bases/sa.toml"),
        format!(
            "[base]\nid = 'sa'\napk = '{}'\n",
            c2_mods::recipe::sha256(apk)
        ),
    )
    .unwrap();
    path
}

/// A made-up game folder built from the APK holding `apk`.
fn built(dir: &Path, apk: &[u8]) -> PathBuf {
    std::fs::create_dir_all(dir.join("HUNTDAT")).unwrap();
    std::fs::write(
        dir.join(c2_mods::mobile_base::SOURCE_APK),
        format!("{}\n", c2_mods::recipe::sha256(apk)),
    )
    .unwrap();
    dir.to_path_buf()
}

fn remembered_game(w: &Window, path: &Path) -> Option<PathBuf> {
    w.app.cfg.remembered(path).and_then(|r| r.game.clone())
}

#[test]
fn a_gone_apk_folder_is_found_again_among_the_built_games() {
    isolated(
        "apk_repair::a_gone_apk_folder_is_found_again_among_the_built_games",
        |scratch| {
            let dir = scratch.join("recipes");
            let path = apk_recipe(&dir, b"apk");
            let apk_base = crate::config::data_dir().join("apk-base");
            built(&apk_base.join("other"), b"other apk");
            // Half-built leftovers are never taken.
            built(&apk_base.join(".c2rs-install-game/data"), b"apk");
            let copy = built(&apk_base.join("game"), b"apk");
            let mut w = Window::past_notices(scratch);
            remember(&mut w, &path, Some(dir.join("gone")));
            let note = fixed(&mut w, &path);
            assert!(note.contains("everything was found"), "{note}");
            assert_eq!(remembered_game(&w, &path), Some(copy));
        },
    );
}

#[test]
fn building_from_an_apk_assigns_it() {
    isolated("apk_repair::building_from_an_apk_assigns_it", |scratch| {
        let apk = scratch.join("Dino Hunter.apk");
        std::fs::write(&apk, b"apk").unwrap();
        for (id, title) in [
            ("dinohunter-apk", Title::DhcApk),
            ("iceage-apk", Title::IceAgeApk),
        ] {
            let out = built(&scratch.join(id), b"apk");
            let marker = out.join(c2_mods::mobile_base::SOURCE_APK);
            std::fs::write(marker, format!("sha256:00\ngame_id {id}\n")).unwrap();
            let mut w = Window::past_notices(scratch);
            w.app.apk_base_done(out, &apk, false);
            assert_eq!(w.app.cfg.sources.path(title), Some(apk.as_path()));
            let size = w.app.cfg.sources.paths[&title].size;
            assert_eq!(size, Some(3));
            // Kept in the settings file.
            assert_eq!(
                Window::start().app.cfg.sources.path(title),
                Some(apk.as_path())
            );
        }
    });
}

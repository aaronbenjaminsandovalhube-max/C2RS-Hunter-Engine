//! Importing add-ons from a made-up APK with one weapon, which a game with
//! Modder's Edition rules takes.
use super::*;

/// The add-on [`weapon_apk`] gives, by its folder's name.
pub(super) const WEAPON: &str = "Raygun";
/// The error for a game without Modder's Edition rules.
const REFUSED: &str =
    "importing mobile animals needs a Modder's Edition game: add its folder as an overlay";

/// A made-up APK with one weapon of a triangle; `tint` tells one APK (and
/// its weapon's model) from another.
pub(super) fn weapon_apk(path: &Path, tint: u16) -> PathBuf {
    use std::io::Write as _;
    let mut model = Vec::new();
    for v in [3u32, 1, 0] {
        model.extend_from_slice(&v.to_le_bytes());
    }
    model.extend_from_slice(&[0; 36]);
    for v in [[0.0f32, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 5.0]] {
        v.iter()
            .for_each(|f| model.extend_from_slice(&f.to_le_bytes()));
        model.extend_from_slice(&[0; 4]);
    }
    for v in [0i32, 1, 2] {
        model.extend_from_slice(&v.to_le_bytes());
    }
    model.extend_from_slice(&tint.to_le_bytes());
    model.extend_from_slice(&[0; 38]);
    let cat = "carnivores_character\n[general]\ntitle = \"Raygun\"\nmodel = \"raygun.3dn\"\n";
    let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, data) in [
        ("lib/arm64-v8a/libdinHunter.so", &b""[..]),
        ("assets/characters/raygun.cat", cat.as_bytes()),
        ("assets/models/weapons/raygun.3dn", &model),
    ] {
        z.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap();
    path.to_path_buf()
}

/// A game folder with the rules `characters` and one weapon.
fn rules(dir: &Path, characters: &str) -> PathBuf {
    std::fs::create_dir_all(dir.join("HUNTDAT")).unwrap();
    let text = format!(
        "weapons {{\n{{\n name = 'Pistol'\n file = 'pistol.car'\n power = 1\n price = 10\n}}\n}}\n\
         characters {{\n{{\n name = 'Rex'\n file = 'rex.car'\n ai = 10\n{characters}}}\n}}\n.\n"
    );
    std::fs::write(dir.join("HUNTDAT/_RES.TXT"), text).unwrap();
    dir.to_path_buf()
}

/// The plain game: no Modder's Edition rules.
pub(super) fn plain_game(dir: &Path) -> PathBuf {
    rules(dir, "")
}

/// The Modder's Edition.
pub(super) fn modders_edition(dir: &Path) -> PathBuf {
    rules(dir, " runAnim = 0\n walkAnim = 1\n")
}

/// The recipe `r.toml` with the Modder's Edition `me` as a pinned overlay,
/// its folder kept, over the plain game.
pub(super) fn me_instance(w: &mut Window, scratch: &Path) -> PathBuf {
    let dir = scratch.join("recipes");
    let me = modders_edition(&scratch.join("me"));
    let path = recipe(&dir, "");
    let mut text = std::fs::read_to_string(&path).unwrap();
    text += "\n[[overlays]]\nid = 'me'\n[overlays.files]\n";
    for (file, hash) in c2_mods::recipe::pin_game(&me).unwrap().files {
        text += &format!("'{file}' = '{hash}'\n");
    }
    std::fs::write(&path, text).unwrap();
    remember(w, &path, Some(plain_game(&scratch.join("game"))));
    let used = w.app.cfg.remembered.last_mut().unwrap();
    used.folders.insert("me".into(), me);
    path
}

/// The import of `apk` run in the editor of the instance `path`.
pub(super) fn import(w: &mut Window, path: &Path, apk: PathBuf) {
    w.app.edit_recipe(path);
    w.settle();
    w.app.import_apk(apk);
    w.settle();
}

pub(super) fn log(w: &Window) -> String {
    w.app.job.current().unwrap().lines().join("\n")
}

#[test]
fn an_import_reads_the_pinned_modders_edition() {
    isolated(
        "apk_imports::an_import_reads_the_pinned_modders_edition",
        |scratch| {
            let mut w = Window::past_notices(scratch);
            let path = me_instance(&mut w, scratch);
            let apk = weapon_apk(&scratch.join("game.apk"), 1);
            import(&mut w, &path, apk);
            let out = crate::config::data_dir().join("mobile/game").join(WEAPON);
            assert!(
                out.join("WEAPONS/RAYGUN.CAR").is_file(),
                "{}: {}",
                w.note(),
                log(&w)
            );
            // It is pinned in the instance.
            let e = w.app.ui.recipe_edit.as_ref().unwrap();
            assert_eq!(e.recipe.mods.len(), 1, "{}", log(&w));
            assert_eq!(e.draft.folders.get(&e.recipe.mods[0].id), Some(&out));
        },
    );
}

#[test]
fn an_import_without_a_modders_edition_is_refused() {
    isolated(
        "apk_imports::an_import_without_a_modders_edition_is_refused",
        |scratch| {
            let mut w = Window::past_notices(scratch);
            let path = recipe(&scratch.join("recipes"), "");
            remember(&mut w, &path, Some(plain_game(&scratch.join("game"))));
            let apk = weapon_apk(&scratch.join("game.apk"), 1);
            import(&mut w, &path, apk);
            assert!(log(&w).contains(REFUSED), "{}", log(&w));
            assert!(!crate::config::data_dir().join("mobile/game").exists());
        },
    );
}

/// The weapon's model in the add-on `rel` of the launcher's `mobile/`.
fn model(rel: &str) -> Vec<u8> {
    let dir = crate::config::data_dir().join("mobile").join(rel);
    std::fs::read(dir.join("WEAPONS/RAYGUN.CAR")).unwrap()
}

#[test]
fn an_import_never_replaces_what_is_there() {
    isolated(
        "apk_imports::an_import_never_replaces_what_is_there",
        |scratch| {
            let mobile = crate::config::data_dir().join("mobile");
            // Another instance's animal, from an APK of the same name.
            let other = mobile.join("game/Other");
            std::fs::create_dir_all(&other).unwrap();
            std::fs::write(other.join("OTHER.CAR"), b"theirs").unwrap();
            let mut w = Window::past_notices(scratch);
            let path = me_instance(&mut w, scratch);
            let apk = weapon_apk(&scratch.join("game.apk"), 1);
            // The second time, the same files are there: taken as they are.
            for _ in 0..2 {
                import(&mut w, &path, apk.clone());
                let e = w.app.ui.recipe_edit.take().unwrap();
                assert_eq!(e.recipe.mods.len(), 1, "only its own add-ons");
                assert!(!mobile.join("game-2").exists());
            }
            let first = model("game/Raygun");
            // Another APK by that name: its own folder, the first one kept.
            weapon_apk(&apk, 2);
            import(&mut w, &path, apk);
            assert_eq!(model("game/Raygun"), first);
            assert_ne!(model("game-2/Raygun"), first);
            let e = w.app.ui.recipe_edit.as_ref().unwrap();
            let folder = e.draft.folders.get(&e.recipe.mods[0].id);
            assert_eq!(folder, Some(&mobile.join("game-2/Raygun")));
            assert_eq!(std::fs::read(other.join("OTHER.CAR")).unwrap(), b"theirs");
            assert!(crate::publish::pending(&crate::config::data_dir()).is_empty());
            // Each add-on's record names its own APK.
            let of = |rel: &str| w.app.cfg.addon_origins[&mobile.join(rel)].apk.clone();
            assert_ne!(of("game/Raygun"), of("game-2/Raygun"));
        },
    );
}

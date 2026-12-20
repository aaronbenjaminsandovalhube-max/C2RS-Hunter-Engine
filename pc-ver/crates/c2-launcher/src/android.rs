//! An instance for the Android app: the engine APK beside the merged game,
//! laid out as the app's files folder, and its install over adb.
//!
//! The APK holds no game data (docs/DEVELOPMENT.md §2); the game goes to
//! `Android/data/<package>/files/game` on the device (android-ver/README.md).
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::jobs::Step;

pub mod rename;

pub(crate) const MARKER: &str = ".c2rs-android-package";
/// The app's package name (android-ver/AndroidManifest.xml).
pub const PACKAGE: &str = "io.github.c2rs";
/// Its name on the phone.
pub const LABEL: &str = "c2rs";
/// The engine APK, as `android-ver/build-apk.sh` names it.
pub const APK: &str = "c2rs.apk";
/// What the app reads from its files folder, beside `game/`.
const BALANCE: &str = "balance.toml";
/// Marker beside the game: the app offers survival (`--offer-survival`),
/// since it takes no arguments. Read by `c2-android`.
const SURVIVAL: &str = "offer-survival";
/// Marker beside the game: the app offers multiplayer (`--offer-multiplayer`),
/// since it takes no arguments. Read by `c2-android`.
const MULTIPLAYER: &str = "offer-multiplayer";

/// The package of the app named `name` on the phone: the shared app when
/// empty, else one of its own (`io.github.c2rs.<name>`), so that instances
/// given different names install side by side, each with its own files.
pub fn app_package(name: &str) -> String {
    let mut seg = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            // A package segment starts with a letter.
            if !(seg.is_empty() && c.is_ascii_digit()) {
                seg.push(c.to_ascii_lowercase());
            }
        } else if !seg.is_empty() && !seg.ends_with('_') {
            seg.push('_');
        }
    }
    let seg = seg.trim_end_matches('_');
    match (name.trim().is_empty(), seg.is_empty()) {
        (true, _) => PACKAGE.to_string(),
        (false, true) => format!("{PACKAGE}.app"),
        (false, false) => format!("{PACKAGE}.{seg}"),
    }
}

/// Another saved instance whose own app is also `package` (names such as
/// "+++" and "!!!" both sanitise to `io.github.c2rs.app`), so installing
/// one would replace the other. The shared app (an empty name) is meant to
/// be shared and never clashes.
pub fn package_clash<'a>(
    package: &str,
    own: &Path,
    builds: &'a std::collections::BTreeMap<PathBuf, crate::config::InstanceBuilds>,
) -> Option<&'a Path> {
    if package == PACKAGE {
        return None;
    }
    builds
        .iter()
        .find(|(p, b)| {
            p.as_path() != own
                && !b.android_name.trim().is_empty()
                && app_package(&b.android_name) == package
        })
        .map(|(p, _)| p.as_path())
}

/// The files folder on the device of the app `package`.
pub fn device_files(package: &str) -> String {
    format!("/sdcard/Android/data/{package}/files")
}

pub fn validate_apk(path: &Path) -> Result<(), String> {
    let mut head = [0; 4];
    let ok = fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && head == *b"PK\x03\x04";
    if ok {
        Ok(())
    } else {
        Err(format!("{} is not an Android APK.", path.display()))
    }
}

/// A game the Android app takes: one built from a mobile APK (phone
/// menus), or a PC Carnivores 2 game (locked into the DHC OS menu).
pub fn validate_base(base: &Path) -> Result<(), String> {
    let has_data = fs::read_dir(base).is_ok_and(|mut rd| {
        rd.any(|e| {
            e.is_ok_and(|e| {
                e.file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("HUNTDAT")
            })
        })
    });
    if has_data {
        Ok(())
    } else {
        Err(format!(
            "{} has no HUNTDAT folder. Choose the base game on the instance's Base game page: \
             Choose game folder... for your PC Carnivores 2 install, or {}",
            base.display(),
            crate::touch::APK_BUTTON.get()
        ))
    }
}

/// Shown when no game layer of an instance has the phone's kit.
pub const UI_OVERLAY_PROBLEM: &str = "Please use the Android APK as an overlay. This game has no \
    phone menus or touch screen art, so the app would offer only the DHC OS terminal. Your own \
    Android APK (Carnivores: Dinosaur Hunter or Ice Age) gives it the phone's menus and touch \
    controls, with the game's own animals, weapons and maps unchanged.";

/// Whether the game folder `dir` has the phone's kit (`HUNTDAT/MOBILE`).
pub fn has_phone_kit(dir: &Path) -> bool {
    crate::config::find_ci(dir, "HUNTDAT")
        .and_then(|h| crate::config::find_ci(&h, "MOBILE"))
        .is_some_and(|m| m.is_dir())
}

/// Whether the game folder `dir` has the PC's main menu picture
/// (`HUNTDAT/MENU/MENUM.TGA`), which the app draws as the PC menu.
pub fn has_pc_menu(dir: &Path) -> bool {
    crate::config::find_ci(dir, "HUNTDAT")
        .and_then(|h| crate::config::find_ci(&h, "MENU"))
        .and_then(|m| crate::config::find_ci(&m, "MENUM.TGA"))
        .is_some_and(|f| f.is_file())
}

/// Why an instance made of `layers` (its base game, then overlays in
/// order) would reach the app with no menu to show, if it would: no layer
/// has the phone's kit (the base built from an APK, or a UI-only overlay,
/// `c2-pc mobile-ui`) and none has the PC's menu pictures. A game with the
/// PC pictures is played with the PC menu (the app asks first, once, and
/// the player can switch to the DHC OS terminal). The launcher does not
/// build a DHC-OS-only package.
pub fn phone_kit_problem(layers: &[PathBuf]) -> Option<&'static str> {
    (!layers.iter().any(|l| has_phone_kit(l) || has_pc_menu(l))).then_some(UI_OVERLAY_PROBLEM)
}

/// Writes `out`: `c2rs.apk` and `files/` (`game/` from the merged `game`,
/// with the base's APK marker and Survive waves, and `balance.toml`).
#[allow(clippy::too_many_arguments)]
pub fn package(
    game: &Path,
    base: &Path,
    apk: &Path,
    balance: Option<&Path>,
    survival: bool,
    multiplayer: bool,
    app: &str,
    out: &Path,
) -> io::Result<()> {
    validate_apk(apk).map_err(io::Error::other)?;
    crate::windows::replace_generated(out, &[game, base], MARKER, "Android", |stage| {
        let files = stage.join("files");
        let dest = files.join("game");
        crate::windows::copy_tree(game, &dest)?;
        // The app goes by the marker; the merge leaves it out.
        for name in [
            c2_mods::mobile_base::SOURCE_APK,
            c2_mods::mobile::MOBILE_SURVIVAL,
        ] {
            let src = base.join(name);
            if src.is_file() && !dest.join(name).exists() {
                fs::copy(&src, dest.join(name))?;
            }
        }
        if let Some(b) = balance {
            fs::copy(b, files.join(BALANCE))?;
        }
        if survival {
            fs::write(files.join(SURVIVAL), "")?;
        }
        if multiplayer {
            fs::write(files.join(MULTIPLAYER), "")?;
        }
        fs::copy(apk, stage.join(APK))?;
        fs::write(
            stage.join("LICENSE-engine.txt"),
            include_str!("../../../../LICENSE"),
        )?;
        fs::write(
            stage.join("README.txt"),
            format!(
                "Install {APK} on the device, then copy the contents of files/ to \
                 Android/data/{app}/files/ (start the app once first so the folder \
                 exists). Saves and settings stay in files/c2rs/ on the device. This package \
                 contains your own game/mod data; engine downloads do not include it.\n"
            ),
        )?;
        Ok(())
    })
}

/// The steps that put a package on the device `adb` sees: the APK, then
/// its `game/` pushed beside the old one and swapped in only once it is
/// all there (saves and other folders are left alone).
pub fn install_steps(adb: &Path, package: &Path, app: &str) -> Vec<Step> {
    let r = device_files(app);
    let run = |args: Vec<String>| Step::Run {
        program: adb.to_path_buf(),
        args,
    };
    let shell = |cmd: String| run(vec!["shell".into(), cmd]);
    let mut steps = vec![
        run(vec![
            "install".into(),
            "-r".into(),
            package.join(APK).display().to_string(),
        ]),
        shell(format!("mkdir -p '{r}' && rm -rf '{r}/game.new'")),
        run(vec![
            "push".into(),
            package.join("files/game").display().to_string(),
            format!("{r}/game.new"),
        ]),
    ];
    let balance = package.join("files").join(BALANCE);
    steps.push(if balance.is_file() {
        run(vec![
            "push".into(),
            balance.display().to_string(),
            format!("{r}/{BALANCE}"),
        ])
    } else {
        shell(format!("rm -f '{r}/{BALANCE}'"))
    });
    steps.push(if package.join("files").join(SURVIVAL).is_file() {
        shell(format!(": > '{r}/{SURVIVAL}'"))
    } else {
        shell(format!("rm -f '{r}/{SURVIVAL}'"))
    });
    steps.push(if package.join("files").join(MULTIPLAYER).is_file() {
        shell(format!(": > '{r}/{MULTIPLAYER}'"))
    } else {
        shell(format!("rm -f '{r}/{MULTIPLAYER}'"))
    });
    steps.push(shell(format!(
        "rm -rf '{r}/game.old' && if [ -d '{r}/game' ]; then mv '{r}/game' '{r}/game.old'; fi \
         && mv '{r}/game.new' '{r}/game' && rm -rf '{r}/game.old'"
    )));
    steps
}

/// `adb`: the tools folder, PATH, or the Android SDK's platform tools.
pub fn find_adb(tools: Option<&Path>) -> Option<PathBuf> {
    crate::find_tool("adb", tools).or_else(|| {
        let name = if cfg!(windows) { "adb.exe" } else { "adb" };
        Some(sdk_dir()?.join("platform-tools").join(name)).filter(|p| p.is_file())
    })
}

/// The Android SDK: `ANDROID_HOME`, `ANDROID_SDK_ROOT`, else its usual
/// place (`~/Android/Sdk`, `%LOCALAPPDATA%\Android\Sdk`).
pub fn sdk_dir() -> Option<PathBuf> {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    var("ANDROID_HOME")
        .or_else(|| var("ANDROID_SDK_ROOT"))
        .or_else(|| {
            if cfg!(windows) {
                var("LOCALAPPDATA").map(|d| d.join("Android").join("Sdk"))
            } else if cfg!(target_os = "macos") {
                var("HOME").map(|h| h.join("Library/Android/sdk"))
            } else {
                var("HOME").map(|h| h.join("Android/Sdk"))
            }
        })
}

/// The source tree an engine APK was built from, when it sits where
/// `android-ver/build-apk.sh` puts it (`android-ver/target/c2rs.apk`).
pub fn engine_source_root(apk: &Path) -> Option<PathBuf> {
    let root = apk.parent()?.parent()?.parent()?;
    (apk.parent()?.ends_with("android-ver/target")
        && root.join("android-ver/build-apk.sh").is_file())
    .then(|| root.to_path_buf())
}

/// Whether engine source changed after `apk` was built: a package made
/// from it would carry fixes the app doesn't have (an old engine shipped
/// with a newer game folder looks like a bug in the new code).
pub fn engine_is_stale(root: &Path, apk: &Path) -> bool {
    let Ok(built) = fs::metadata(apk).and_then(|m| m.modified()) else {
        return false;
    };
    let dirs = [
        root.join("pc-ver/crates"),
        root.join("android-ver/c2-android"),
    ];
    let files = [
        root.join("pc-ver/Cargo.toml"),
        root.join("pc-ver/Cargo.lock"),
        root.join("android-ver/Cargo.toml"),
        root.join("android-ver/Cargo.lock"),
    ];
    let newer = |p: &Path| {
        fs::metadata(p)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t > built)
    };
    files.iter().any(|f| newer(f)) || dirs.iter().any(|d| source_newer(d, &newer))
}

/// Whether any engine source file (`.rs`, `.toml`, `.wgsl`) under `dir`
/// is `newer`; build output, hidden folders and the launcher itself (the
/// APK doesn't contain it) are skipped.
fn source_newer(dir: &Path, newer: &dyn Fn(&Path) -> bool) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    rd.flatten().any(|e| {
        let p = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        if p.is_dir() {
            name != "target"
                && name != "c2-launcher"
                && !name.starts_with('.')
                && source_newer(&p, newer)
        } else {
            matches!(
                p.extension().and_then(|x| x.to_str()),
                Some("rs" | "toml" | "wgsl")
            ) && newer(&p)
        }
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn an_engine_older_than_its_source_is_stale() {
        use std::time::{Duration, SystemTime};
        let t = crate::publish::tests::Temp::new();
        let root = &t.0;
        let apk = root.join("android-ver/target/c2rs.apk");
        fs::create_dir_all(apk.parent().unwrap()).unwrap();
        fs::write(root.join("android-ver/build-apk.sh"), "#!/bin/sh\n").unwrap();
        fs::write(&apk, "apk").unwrap();
        let src = root.join("pc-ver/crates/c2-core/src/area.rs");
        fs::create_dir_all(src.parent().unwrap()).unwrap();
        fs::write(&src, "// engine").unwrap();
        let at = |p: &Path, t: SystemTime| {
            fs::File::options()
                .write(true)
                .open(p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        };
        let now = SystemTime::now();
        at(&src, now - Duration::from_secs(100));
        at(&apk, now - Duration::from_secs(50));
        assert_eq!(engine_source_root(&apk).as_deref(), Some(root.as_path()));
        assert!(!engine_is_stale(root, &apk), "built after the last edit");
        at(&src, now);
        assert!(engine_is_stale(root, &apk), "edited after the build");
        // Build output and non-source files don't count.
        at(&src, now - Duration::from_secs(100));
        let out = root.join("pc-ver/crates/c2-core/target/x.rs");
        fs::create_dir_all(out.parent().unwrap()).unwrap();
        fs::write(&out, "").unwrap();
        fs::write(root.join("pc-ver/crates/notes.md"), "").unwrap();
        assert!(!engine_is_stale(root, &apk));
        // An APK elsewhere (a tools folder) isn't tied to a tree.
        assert!(engine_source_root(&root.join("c2rs.apk")).is_none());
    }

    #[test]
    fn a_package_holds_the_apk_the_game_and_its_marker() {
        let t = crate::publish::tests::Temp::new();
        let (base, game) = (t.0.join("base"), t.0.join("merged"));
        fs::create_dir_all(game.join("HUNTDAT")).unwrap();
        fs::create_dir_all(&base).unwrap();
        fs::write(game.join("HUNTDAT/_RES.TXT"), "synthetic").unwrap();
        // The build's identity (`c2-pc recipe build`) goes with the game.
        let identity = c2_net::PackIdentity::new(c2_net::Fingerprint([7; 32]));
        c2_mods::fingerprint::write_info(&game, identity.fingerprint).unwrap();
        fs::write(base.join(c2_mods::mobile_base::SOURCE_APK), "sha256:0").unwrap();
        let apk = t.0.join("engine.apk");
        fs::write(&apk, b"PK\x03\x04rest").unwrap();
        let bal = t.0.join("b.toml");
        fs::write(&bal, "").unwrap();
        let out = t.0.join("out/instance");
        fs::create_dir_all(base.join("HUNTDAT")).unwrap();
        assert!(validate_base(&game).is_ok(), "a PC game is taken too");
        assert!(validate_base(&base).is_ok());
        assert!(validate_base(&t.0.join("nothing")).is_err());
        package(&game, &base, &apk, Some(&bal), true, true, PACKAGE, &out).unwrap();
        assert!(out.join(APK).is_file());
        assert!(out.join("files/game/HUNTDAT/_RES.TXT").is_file());
        let info = out.join("files/game").join(c2_net::INFO_PATH);
        assert_eq!(
            c2_net::PackIdentity::parse(&fs::read_to_string(info).unwrap()),
            Some(identity)
        );
        assert!(out
            .join("files/game")
            .join(c2_mods::mobile_base::SOURCE_APK)
            .is_file());
        assert!(out.join("files/balance.toml").is_file());
        assert!(out.join("files/offer-survival").is_file());
        assert!(out.join("files/offer-multiplayer").is_file());
        // A rebuild replaces it; a folder it did not make is left alone.
        package(&game, &base, &apk, None, false, false, PACKAGE, &out).unwrap();
        assert!(!out.join("files/balance.toml").exists());
        assert!(!out.join("files/offer-survival").exists());
        assert!(!out.join("files/offer-multiplayer").exists());
        assert!(package(&game, &base, &apk, None, false, false, PACKAGE, &game).is_err());
        fs::write(&apk, b"ELF").unwrap();
        assert!(package(&game, &base, &apk, None, false, false, PACKAGE, &out).is_err());
        let steps = install_steps(Path::new("adb"), &out, PACKAGE);
        assert_eq!(steps.len(), 7);
    }

    /// A PC game with the UI-only overlay merged over it: the package keeps
    /// the kit (the app takes `HUNTDAT/MOBILE` for the cue to use the
    /// phone's menus) and never claims the game was built from an APK.
    /// A PC game with its menu pictures needs no overlay: the app plays it
    /// with the PC menu.
    #[test]
    fn a_pc_game_with_its_menu_pictures_needs_no_overlay() {
        let t = crate::publish::tests::Temp::new();
        let pc = t.0.join("pc");
        fs::create_dir_all(pc.join("HUNTDAT/MENU")).unwrap();
        assert!(!has_pc_menu(&pc));
        assert!(phone_kit_problem(std::slice::from_ref(&pc)).is_some());
        fs::write(pc.join("HUNTDAT/MENU/MENUM.TGA"), "").unwrap();
        assert!(has_pc_menu(&pc));
        assert!(phone_kit_problem(std::slice::from_ref(&pc)).is_none());
    }

    #[test]
    fn a_pc_game_with_the_ui_overlay_keeps_its_kit_and_gains_no_apk_marker() {
        let t = crate::publish::tests::Temp::new();
        let (base, game) = (t.0.join("base"), t.0.join("merged"));
        fs::create_dir_all(base.join("HUNTDAT")).unwrap();
        fs::create_dir_all(game.join("HUNTDAT/MOBILE")).unwrap();
        fs::write(game.join("HUNTDAT/_RES.TXT"), "synthetic").unwrap();
        fs::write(game.join("HUNTDAT/MOBILE/SPRITES.CFG"), "").unwrap();
        fs::write(game.join(c2_mods::mobile_base::UI_MARKER), "marker").unwrap();
        let apk = t.0.join("engine.apk");
        fs::write(&apk, b"PK\x03\x04rest").unwrap();
        let out = t.0.join("out/instance");
        assert!(phone_kit_problem(std::slice::from_ref(&base)).is_some());
        assert!(phone_kit_problem(&[base.clone(), game.clone()]).is_none());
        package(&game, &base, &apk, None, false, false, PACKAGE, &out).unwrap();
        let shipped = out.join("files/game");
        assert!(has_phone_kit(&shipped));
        assert!(shipped.join(c2_mods::mobile_base::UI_MARKER).is_file());
        assert!(!shipped.join(c2_mods::mobile_base::SOURCE_APK).exists());
        assert!(!shipped.join(c2_mods::mobile::MOBILE_SURVIVAL).exists());
    }

    #[test]
    fn a_name_makes_an_app_of_its_own() {
        assert_eq!(app_package(""), PACKAGE);
        assert_eq!(app_package("  "), PACKAGE);
        assert_eq!(app_package("Vanilla"), "io.github.c2rs.vanilla");
        assert_eq!(
            app_package("JPHL: Special Ed."),
            "io.github.c2rs.jphl_special_ed"
        );
        assert_eq!(app_package("2 Ice Age"), "io.github.c2rs.ice_age");
        assert_eq!(app_package("+++"), "io.github.c2rs.app");
        assert_eq!(
            device_files(&app_package("Vanilla")),
            "/sdcard/Android/data/io.github.c2rs.vanilla/files"
        );
    }

    #[test]
    fn names_that_meet_in_one_package_clash() {
        use crate::config::InstanceBuilds;
        let named = |n: &str| InstanceBuilds {
            android_name: n.into(),
            ..Default::default()
        };
        let builds = [
            (PathBuf::from("a.toml"), named("+++")),
            (PathBuf::from("b.toml"), named("")),
            (PathBuf::from("c.toml"), named("Ice Age")),
        ]
        .into_iter()
        .collect();
        let own = Path::new("me.toml");
        let clash = |name: &str| package_clash(&app_package(name), own, &builds);
        assert_eq!(clash("!!!"), Some(Path::new("a.toml")));
        assert_eq!(clash("ice-age"), Some(Path::new("c.toml")));
        assert_eq!(clash("Vanilla"), None);
        // The shared app, and an instance's own saved name, never clash.
        assert_eq!(clash(""), None);
        assert_eq!(
            package_clash(&app_package("+++"), Path::new("a.toml"), &builds),
            None
        );
    }
}

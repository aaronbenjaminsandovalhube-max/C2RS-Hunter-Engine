//! c2rs for Android: the PC frontend (`c2-pc play`) in a NativeActivity.
//!
//! Nothing of any game is in the APK (docs/DEVELOPMENT.md §2). The player
//! copies their own files into the app's folder on the phone
//! (`Android/data/<package>/files/`, see android-ver/README.md):
//!
//! - `game/`: a game built from their own mobile APK (Dinosaur Hunter or Ice
//!   Age; `c2-pc mobile-base APK --out game`, or the launcher's "Build from my
//!   APK"), or that game with standalones combined beside it on the PC
//!   (`c2-pc combine`, which keeps its `from-apk.txt`), or a PC game (their
//!   Carnivores 2 install or a standalone, with or without add-ons) with the
//!   UI-only overlay over it (`c2-pc mobile-ui APK --out DIR`): any game with
//!   `HUNTDAT/MOBILE` plays with the phone's own menus and touch buttons
//!   (`--mobile-menu`; the DHC OS terminal stays a choice in the options). A
//!   game without it has no phone art, so it is locked into the DHC OS menu
//!   (`--dhc-only`).
//! - `addons/` (optional): add-on folders, combined over the game in name
//!   order.
//! - `scripts/` (optional): Lua script mods, one folder each (`main.lua`,
//!   `mod.json`), run in name order (`c2-pc play --script-mod`).
//! - `balance.toml` (optional): prices and scores (`c2-pc play --balance`),
//!   as the launcher's Android package writes it.
//!
//! With no game, the app offers "Get from PC": it downloads `game/` and what
//! goes beside it from the PC launcher over the local network (docs/LAN.md).
//!
//! Saves, settings and combined games go to `files/c2rs/`, the log to
//! `files/c2rs.log`, and a recovery copy of a hunt that couldn't be saved to
//! `files/c2rs-recovery/`.

use std::path::{Path, PathBuf};

use anyhow::{ensure, Result};

/// Most animals and most weapons one hunt takes on a phone (owner,
/// 2026-11-06: more gets too hectic on a small touch screen, for now).
pub const MAX_PICKS: usize = 8;

/// The game folder, beside the add-ons, in the app's files folder.
pub const GAME_DIR: &str = "game";
pub const ADDONS_DIR: &str = "addons";
pub const SCRIPTS_DIR: &str = "scripts";
pub const BALANCE_FILE: &str = "balance.toml";
/// Empty marker file: the instance offers survival (`--offer-survival`);
/// the launcher's Android package writes it.
pub const SURVIVAL_FILE: &str = "offer-survival";
/// Empty marker file: the instance offers multiplayer (`--offer-multiplayer`);
/// the launcher's Android package writes it.
pub const MULTIPLAYER_FILE: &str = "offer-multiplayer";
pub const RECOVERY_DIR: &str = "c2rs-recovery";

/// The `c2-pc` arguments for the files in `root`; an error says what is
/// missing.
pub fn launch_args(root: &Path) -> Result<Vec<String>> {
    let game = root.join(GAME_DIR);
    ensure!(
        game.is_dir(),
        "no game: copy a game built from your mobile APK or PC install to {}",
        game.display()
    );
    let mut args: Vec<String> = vec!["play".into(), path_arg(&game)];
    // A game with the phone's kit (`HUNTDAT/MOBILE`: built from a mobile
    // APK, or any game with the UI-only overlay over it) has the phone's
    // menus, and the player can still switch to the DHC OS terminal in the
    // options. Without the kit a game is locked into the DHC OS menu.
    if has_phone_kit(&game) {
        args.push("--mobile-menu".into());
    } else {
        args.push("--dhc-only".into());
    }
    args.extend(["--max-picks".into(), MAX_PICKS.to_string()]);
    let addons = root.join(ADDONS_DIR);
    if has_entries(&addons) {
        args.extend(["--mod".into(), path_arg(&addons)]);
    }
    let scripts = root.join(SCRIPTS_DIR);
    if has_entries(&scripts) {
        args.extend(["--script-mod".into(), path_arg(&scripts)]);
    }
    let balance = root.join(BALANCE_FILE);
    if balance.is_file() {
        args.extend(["--balance".into(), path_arg(&balance)]);
    }
    if root.join(SURVIVAL_FILE).is_file() {
        args.push("--offer-survival".into());
    }
    if root.join(MULTIPLAYER_FILE).is_file() {
        args.push("--offer-multiplayer".into());
    } else {
        args.push("--no-multiplayer".into());
    }
    Ok(args)
}

/// Whether `game` plays with the phone's kit: `HUNTDAT/MOBILE` (any case),
/// or the marker of a game built from a mobile APK.
fn has_phone_kit(game: &Path) -> bool {
    let child = |dir: &Path, name: &str| {
        std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
            })
    };
    child(game, "HUNTDAT")
        .and_then(|h| child(&h, "MOBILE"))
        .is_some_and(|m| m.is_dir())
        || game.join(c2_mods::mobile_base::SOURCE_APK).is_file()
}

/// Where a hunt that couldn't be saved is copied
/// (`c2_pc::use_recovery_places`): beside the saves' folder in the app's
/// `files`, which the player can copy from, and in the app's `private`
/// storage, should that not be writable.
fn recovery_places(files: &Path, private: Option<&Path>) -> (PathBuf, Option<PathBuf>) {
    let private = private.filter(|p| *p != files);
    (
        files.join(RECOVERY_DIR),
        private.map(|p| p.join(RECOVERY_DIR)),
    )
}

/// What the screen says when there is nothing to play yet, above its "Get
/// from PC" button.
fn how_to_get_a_game(root: &Path) -> Vec<String> {
    vec![
        "In the PC launcher, build your game for Android and turn on \"Share on my network\". \
         Then press Get from PC."
            .into(),
        format!(
            "Or copy your PC Carnivores 2 install, or a game built from your mobile APK, to {}.",
            root.join(GAME_DIR).display()
        ),
    ]
}

/// Free bytes on the volume `dir` is on.
#[allow(unsafe_code)] // statvfs has no equivalent in std
fn free_space(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt as _;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: `path` is a C string and `volume` is written before it is read.
    let volume = unsafe {
        let mut volume = std::mem::zeroed::<libc::statvfs>();
        (libc::statvfs(path.as_ptr(), &mut volume) == 0).then_some(volume)?
    };
    // The two fields' widths differ between targets.
    #[allow(clippy::useless_conversion)]
    Some(u64::from(volume.f_bavail).saturating_mul(u64::from(volume.f_frsize)))
}

/// Development arguments file in the files folder (see [`run`]).
pub const DEV_ARGS_FILE: &str = "args.txt";

/// One argument per non-empty line, trimmed.
fn dev_args(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

fn path_arg(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn has_entries(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut rd| {
        rd.any(|e| e.is_ok_and(|e| !e.file_name().to_string_lossy().starts_with('.')))
    })
}

/// Logs to `root/c2rs.log` (adb logcat shows nothing of `tracing`).
///
/// Once per process: Android can start the activity again in the same
/// process, and a second subscriber would panic.
fn init_logging(root: &Path) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| start_log(root));
}

fn start_log(root: &Path) {
    let filter = tracing_subscriber::EnvFilter::new("info,wgpu_core=warn,wgpu_hal=warn,naga=warn");
    match std::fs::File::create(root.join("c2rs.log")) {
        Ok(f) => tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(f))
            .init(),
        Err(_) => tracing_subscriber::fmt().with_env_filter(filter).init(),
    }
    std::panic::set_hook(Box::new(|info| tracing::error!("panic: {info}")));
}

/// Runs the game from the files in `root`, with saves under `root/c2rs`;
/// `private`: the app's own storage.
pub fn run(root: PathBuf, private: Option<PathBuf>) -> Result<()> {
    init_logging(&root);
    let (reachable, private) = recovery_places(&root, private.as_deref());
    c2_pc::use_recovery_places(reachable, private);
    // `c2-pc`'s data folder is `$XDG_DATA_HOME/c2rs`; Android sets no home.
    std::env::set_var("XDG_DATA_HOME", &root);
    std::env::set_current_dir(&root)?;
    // A download that stopped while its files were moving into place.
    if let Err(e) = c2_pc::finish_download(&root) {
        tracing::error!("unfinished download: {e:#}");
    }
    // Development: `files/args.txt` (one argument per line) replaces the
    // arguments, e.g. a fixed `area` view for frame-time measurements.
    let dev_args = std::fs::read_to_string(root.join(DEV_ARGS_FILE))
        .ok()
        .map(|t| dev_args(&t));
    let args = match dev_args.map_or_else(|| launch_args(&root), Ok) {
        Ok(args) => args,
        // Nothing to play yet: offer to get it from the PC.
        Err(e) => {
            tracing::error!("{e:#}");
            let detail = how_to_get_a_game(&root);
            return c2_pc::get_from_pc(root, free_space, detail);
        }
    };
    tracing::info!("c2rs {}: {args:?}", env!("CARGO_PKG_VERSION"));
    c2_pc::set_from_pc_host(root, free_space);
    c2_pc::cli::run(args)
}

#[cfg(target_os = "android")]
#[allow(unsafe_code)] // looked up by name by android-activity
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    let Some(root) = app
        .external_data_path()
        .or_else(|| app.internal_data_path())
    else {
        return;
    };
    let _ = std::fs::create_dir_all(&root);
    let private = app.internal_data_path();
    c2_pc::set_android_app(app);
    if let Err(e) = run(root, private) {
        tracing::error!("{e:#}");
    }
    // One event loop per process (winit): end it, so the next start is new.
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("c2-android-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::create_dir_all(&d);
        d
    }

    #[test]
    fn dev_args_take_one_argument_per_line() {
        let args = dev_args("area\n  /x/AREA2.MAP \n\n--view\n384\n");
        assert_eq!(args, ["area", "/x/AREA2.MAP", "--view", "384"]);
    }

    #[test]
    fn needs_a_game() {
        let root = temp("none");
        assert!(launch_args(&root).is_err());
    }

    #[test]
    fn with_no_game_the_screen_offers_the_pc_or_either_kind_of_copy() {
        let root = temp("notice");
        let text = how_to_get_a_game(&root).join("\n");
        assert!(text.contains("Get from PC"), "{text}");
        assert!(text.contains("PC Carnivores 2"), "{text}");
        assert!(text.contains("mobile APK"), "{text}");
        assert!(text.contains(GAME_DIR), "{text}");
    }

    #[test]
    fn the_volume_says_how_much_is_free() {
        assert!(free_space(&std::env::temp_dir()).is_some_and(|n| n > 0));
        assert_eq!(free_space(Path::new("/no/such/folder")), None);
    }

    #[test]
    fn a_pc_game_without_the_phone_kit_is_locked_into_the_dhc_os_menu() -> Result<()> {
        let root = temp("pc");
        std::fs::create_dir_all(root.join(GAME_DIR).join("HUNTDAT"))?;
        let args = launch_args(&root)?;
        assert!(args.contains(&"--dhc-only".to_string()));
        assert!(!args.contains(&"--mobile-menu".to_string()));
        assert!(args.windows(2).any(|w| w == ["--max-picks", "8"]));
        Ok(())
    }

    #[test]
    fn a_pc_game_with_the_ui_overlay_has_the_phone_menus_and_no_lock() -> Result<()> {
        let root = temp("pc-ui");
        // No from-apk.txt: the game is a PC base with the overlay's MOBILE
        // folder over it (any case).
        std::fs::create_dir_all(root.join(GAME_DIR).join("huntdat").join("mobile"))?;
        let args = launch_args(&root)?;
        assert!(args.contains(&"--mobile-menu".to_string()));
        assert!(!args.contains(&"--dhc-only".to_string()));
        // A plain file of that name is not the kit.
        let other = temp("pc-file");
        std::fs::create_dir_all(other.join(GAME_DIR).join("HUNTDAT"))?;
        std::fs::write(other.join(GAME_DIR).join("HUNTDAT").join("MOBILE"), "x")?;
        assert!(launch_args(&other)?.contains(&"--dhc-only".to_string()));
        Ok(())
    }

    #[test]
    fn apk_game_with_and_without_addons() -> Result<()> {
        let root = temp("apk");
        std::fs::create_dir_all(root.join(GAME_DIR))?;
        std::fs::write(
            root.join(GAME_DIR).join(c2_mods::mobile_base::SOURCE_APK),
            "x",
        )?;
        let vanilla = launch_args(&root)?;
        assert!(vanilla.contains(&"--mobile-menu".to_string()));
        assert!(!vanilla.contains(&"--dhc-only".to_string()));
        assert!(vanilla.windows(2).any(|w| w == ["--max-picks", "8"]));
        assert!(!vanilla.contains(&"--mod".to_string()));
        assert!(!vanilla.iter().any(|a| a == "--standalone"));
        std::fs::create_dir_all(root.join(ADDONS_DIR).join("some-addon"))?;
        let modded = launch_args(&root)?;
        assert!(modded.contains(&"--mod".to_string()));
        assert!(!modded.contains(&"--balance".to_string()));
        std::fs::write(root.join(BALANCE_FILE), "")?;
        assert!(launch_args(&root)?.contains(&"--balance".to_string()));
        assert!(!launch_args(&root)?.contains(&"--script-mod".to_string()));
        std::fs::create_dir_all(root.join(SCRIPTS_DIR).join("some-script"))?;
        let scripted = launch_args(&root)?;
        let at = scripted.iter().position(|a| a == "--script-mod");
        assert_eq!(
            at.and_then(|i| scripted.get(i + 1)),
            Some(&path_arg(&root.join(SCRIPTS_DIR)))
        );
        Ok(())
    }

    #[test]
    fn survival_is_offered_when_the_package_says_so() -> Result<()> {
        let root = temp("survival");
        std::fs::create_dir_all(root.join(GAME_DIR))?;
        assert!(!launch_args(&root)?.contains(&"--offer-survival".to_string()));
        std::fs::write(root.join(SURVIVAL_FILE), "")?;
        assert!(launch_args(&root)?.contains(&"--offer-survival".to_string()));
        Ok(())
    }

    #[test]
    fn multiplayer_is_offered_when_the_package_says_so() -> Result<()> {
        let root = temp("multiplayer");
        std::fs::create_dir_all(root.join(GAME_DIR))?;
        let off = launch_args(&root)?;
        assert!(off.contains(&"--no-multiplayer".to_string()));
        assert!(!off.contains(&"--offer-multiplayer".to_string()));
        std::fs::write(root.join(MULTIPLAYER_FILE), "")?;
        let on = launch_args(&root)?;
        assert!(on.contains(&"--offer-multiplayer".to_string()));
        assert!(!on.contains(&"--no-multiplayer".to_string()));
        Ok(())
    }

    #[test]
    fn recovery_copies_go_to_the_files_folder_then_the_apps_own() {
        let (files, private) = (Path::new("/ext/files"), Path::new("/data/files"));
        assert_eq!(
            recovery_places(files, Some(private)),
            (
                files.join("c2rs-recovery"),
                Some(private.join("c2rs-recovery"))
            )
        );
        // Not the saves' folder; one place where there is no other.
        assert!(!recovery_places(files, None)
            .0
            .starts_with(files.join("c2rs")));
        assert_eq!(recovery_places(private, Some(private)).1, None);
    }
}

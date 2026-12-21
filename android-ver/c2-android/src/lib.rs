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

#[cfg(any(target_os = "android", test))]
mod phone;
#[cfg(target_os = "android")]
mod share;

use anyhow::{ensure, Result};

/// Most animals and most weapons one hunt takes on a phone (owner,
/// 2026-11-06: more gets too hectic on a small touch screen, for now).
pub const MAX_PICKS: usize = 8;

/// The game folder, beside the add-ons, in the app's files folder.
pub const GAME_DIR: &str = "game";
pub const ADDONS_DIR: &str = "addons";
pub const SCRIPTS_DIR: &str = "scripts";

/// The script mods' folder in the app's files folder `root`.
pub fn scripts_dir(root: &Path) -> PathBuf {
    root.join(SCRIPTS_DIR)
}

pub const BALANCE_FILE: &str = "balance.toml";
/// Empty marker file: the instance offers survival (`--offer-survival`);
/// the launcher's Android package writes it.
pub const SURVIVAL_FILE: &str = "offer-survival";
/// Empty marker file: the instance offers multiplayer (`--offer-multiplayer`);
/// the launcher's Android package writes it.
pub const MULTIPLAYER_FILE: &str = "offer-multiplayer";
pub const RECOVERY_DIR: &str = "c2rs-recovery";
/// The launcher activity's choice for the game activity: the `c2-pc`
/// arguments of the instance to play, one per line (`phone.rs`). The game
/// reads it once and deletes it, so an ordinary start is not affected.
pub const LAUNCH_ARGS_FILE: &str = "launch-args.txt";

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
    args.extend(menu_args(&game));
    args.extend(["--max-picks".into(), MAX_PICKS.to_string()]);
    let addons = root.join(ADDONS_DIR);
    if has_entries(&addons) {
        args.extend(["--mod".into(), path_arg(&addons)]);
    }
    let scripts = scripts_dir(root);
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

/// The arguments the launcher asked for (`LAUNCH_ARGS_FILE`), with the
/// phone's flags: the menus the game offers (`has_phone_kit`) and the limit
/// on picks. `text`'s first line is `play`, the second the game's folder.
pub fn instance_args(text: &str) -> Vec<String> {
    let mut args = dev_args(text);
    let game = args.get(1).filter(|a| !a.starts_with("--")).cloned();
    if args.first().map(String::as_str) == Some("play") {
        if let Some(g) = game {
            args.extend(menu_args(Path::new(&g)));
        }
        args.extend(["--max-picks".into(), MAX_PICKS.to_string()]);
    }
    args
}

/// Reads and deletes the launcher's request; none when it did not make one.
fn take_launch_args(root: &Path) -> Option<Vec<String>> {
    let file = root.join(LAUNCH_ARGS_FILE);
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    let args = instance_args(&text);
    (!args.is_empty()).then_some(args)
}

/// Written in the files folder when the player chooses "Don't show again"
/// on the advisory that comes before the PC menu (`--pc-menu-advisory`).
/// Relative: the app's working folder is the files folder.
pub const ADVISORY_HIDDEN_FILE: &str = "pc-menu-advisory-hidden";

/// The menu a game at `game` is played with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuKind {
    /// The phone's menus (`HUNTDAT/MOBILE`: built from a mobile APK, or any
    /// game with the UI-only overlay over it). The player can still switch
    /// to the DHC OS terminal in the options.
    Phone,
    /// The PC's classic board, drawn from the game's own menu pictures,
    /// with touch and pad input as on the PC.
    Pc,
    /// A game with neither is locked into the DHC OS menu.
    Dhc,
}

fn menu_kind(game: &Path) -> MenuKind {
    if has_phone_kit(game) {
        MenuKind::Phone
    } else if has_pc_menu(game) {
        MenuKind::Pc
    } else {
        MenuKind::Dhc
    }
}

/// The `c2-pc` arguments that choose the menu of the game at `game`.
fn menu_args(game: &Path) -> Vec<String> {
    match menu_kind(game) {
        MenuKind::Phone => vec!["--mobile-menu".into()],
        // No flag: without `--dhc-only` or `--mobile-menu` the game starts
        // on the classic board, as on the PC.
        MenuKind::Pc => vec!["--pc-menu-advisory".into(), ADVISORY_HIDDEN_FILE.into()],
        MenuKind::Dhc => vec!["--dhc-only".into()],
    }
}

/// The entry of `dir` called `name`, in any case.
fn child_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
        })
}

/// Whether `game` has the PC's main menu picture (`HUNTDAT/MENU/MENUM.TGA`,
/// any case).
fn has_pc_menu(game: &Path) -> bool {
    child_ci(game, "HUNTDAT")
        .and_then(|h| child_ci(&h, "MENU"))
        .and_then(|m| child_ci(&m, "MENUM.TGA"))
        .is_some_and(|f| f.is_file())
}

/// Whether `game` plays with the phone's kit: `HUNTDAT/MOBILE` (any case),
/// or the marker of a game built from a mobile APK.
fn has_phone_kit(game: &Path) -> bool {
    child_ci(game, "HUNTDAT")
        .and_then(|h| child_ci(&h, "MOBILE"))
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
fn init_logging(root: &Path, file: &str) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| start_log(root, file));
}

fn start_log(root: &Path, file: &str) {
    let filter = tracing_subscriber::EnvFilter::new("info,wgpu_core=warn,wgpu_hal=warn,naga=warn");
    match std::fs::File::create(root.join(file)) {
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
    init_logging(&root, "c2rs.log");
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
    // The launcher's choice is read (and deleted) first, so it never lingers.
    let launched = take_launch_args(&root);
    let args = match dev_args.or(launched).map_or_else(|| launch_args(&root), Ok) {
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

/// The system file picker's answer: the copies' paths (none when cancelled),
/// or why they could not be copied. Called by `LauncherActivity.nativePicked`.
#[cfg(target_os = "android")]
#[allow(unsafe_code)] // looked up by name by the JVM
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_c2rs_LauncherActivity_nativePicked(
    mut env: jni::JNIEnv,
    _class: jni::objects::JClass,
    paths: jni::objects::JObjectArray,
    error: jni::objects::JString,
) {
    let n = env.get_array_length(&paths).unwrap_or(0).max(0);
    // A local frame per call: the references read here are freed at its end.
    let answer = env.with_local_frame(n * 2 + 16, |env| -> jni::errors::Result<_> {
        let mut out = Vec::new();
        for i in 0..n {
            let obj = env.get_object_array_element(&paths, i)?;
            let js = jni::objects::JString::from(obj);
            let text = String::from(env.get_string(&js)?);
            out.push(PathBuf::from(text));
        }
        let error = if error.is_null() {
            None
        } else {
            Some(String::from(env.get_string(&error)?))
        };
        Ok((out, error))
    });
    match answer {
        Ok((out, error)) => c2_launcher::phone_picked(out, error),
        Err(e) => c2_launcher::phone_picked(Vec::new(), Some(e.to_string())),
    }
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
    // The launcher activity runs in a process of its own.
    if phone::is_launcher_process() {
        run_launcher(app, root);
        std::process::exit(0);
    }
    // The benchmark's results screen shares through the share sheet.
    let sharer = app.clone();
    c2_pc::set_share_hook(Box::new(move |text| share::share_text(&sharer, text)));
    c2_pc::set_android_app(app);
    if let Err(e) = run(root, private) {
        tracing::error!("{e:#}");
    }
    // One event loop per process (winit): end it, so the next start is new.
    std::process::exit(0);
}

/// The launcher activity: the launcher's screens over the app's files folder,
/// with the game started as the other activity.
#[cfg(target_os = "android")]
fn run_launcher(app: winit::platform::android::activity::AndroidApp, root: PathBuf) {
    init_logging(&root, "c2rs-launcher.log");
    // The launcher's data folder is `$XDG_DATA_HOME/c2rs`, the game's; Android
    // sets no home and its default temporary folder is not writable.
    std::env::set_var("XDG_DATA_HOME", &root);
    let tmp = root.join("tmp");
    let _ = std::fs::create_dir_all(&tmp);
    std::env::set_var("TMPDIR", &tmp);
    let _ = std::env::set_current_dir(&root);
    let starter = app.clone();
    let files = root.clone();
    let host = c2_launcher::PhoneHost {
        scripts: scripts_dir(&root),
        files: root,
        start_game: Box::new(move |args| phone::start_game(&starter, &files, args)),
    };
    if let Err(e) = c2_launcher::run_android(app, host) {
        tracing::error!("launcher: {e}");
    }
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
    fn the_launchers_choice_gets_the_phone_flags_for_the_game_it_names() {
        let kit = temp("launched-kit");
        std::fs::create_dir_all(kit.join("HUNTDAT").join("MOBILE")).expect("kit");
        let text = format!("play\n{}\n--mod\n/x/addon\n", kit.display());
        let args = instance_args(&text);
        assert_eq!(args[..2], ["play".to_string(), path_arg(&kit)]);
        assert!(args.contains(&"--mobile-menu".to_string()));
        assert!(!args.contains(&"--dhc-only".to_string()));
        assert!(args.windows(2).any(|w| w == ["--mod", "/x/addon"]));
        assert!(args.windows(2).any(|w| w == ["--max-picks", "8"]));
        let plain = temp("launched-pc");
        let text = format!("play\n{}\n", plain.display());
        assert!(instance_args(&text).contains(&"--dhc-only".to_string()));
        // Anything but a hunt is left as it is.
        assert_eq!(instance_args("area\n/x\n"), ["area", "/x"]);
    }

    #[test]
    fn the_launchers_choice_is_read_once() {
        let root = temp("take");
        assert_eq!(take_launch_args(&root), None);
        std::fs::write(root.join(LAUNCH_ARGS_FILE), "play\n/g\n").expect("write");
        assert!(take_launch_args(&root).is_some());
        assert!(!root.join(LAUNCH_ARGS_FILE).exists());
        assert_eq!(take_launch_args(&root), None);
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
    fn a_pc_game_with_its_menu_pictures_starts_on_the_classic_board() -> Result<()> {
        let root = temp("pc-board");
        let menu = root.join(GAME_DIR).join("huntdat").join("menu");
        std::fs::create_dir_all(&menu)?;
        std::fs::write(menu.join("menum.tga"), "x")?;
        let game = root.join(GAME_DIR);
        assert_eq!(menu_kind(&game), MenuKind::Pc);
        let args = launch_args(&root)?;
        assert!(!args.contains(&"--dhc-only".to_string()));
        assert!(!args.contains(&"--mobile-menu".to_string()));
        assert!(args
            .windows(2)
            .any(|w| w == ["--pc-menu-advisory", ADVISORY_HIDDEN_FILE]));
        // The launcher's choice is treated the same way.
        let text = format!("play\n{}\n", game.display());
        assert!(instance_args(&text).contains(&"--pc-menu-advisory".to_string()));
        // The kit wins over the PC pictures; neither locks the DHC OS menu.
        std::fs::create_dir_all(game.join("huntdat").join("mobile"))?;
        assert_eq!(menu_kind(&game), MenuKind::Phone);
        let none = temp("pc-none");
        std::fs::create_dir_all(none.join("HUNTDAT").join("MENU"))?;
        assert_eq!(menu_kind(&none), MenuKind::Dhc);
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

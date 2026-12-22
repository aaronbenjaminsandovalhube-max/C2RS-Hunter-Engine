//! What the launcher remembers, in `launcher.toml` in the game's data folder
//! (beside the saves): the game folders, the add-ons and the 3DS build.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod accepted;
mod game_root;
mod instance_apks;
mod origins;
mod persist;
mod search;
pub use game_root::game_root;
use game_root::same_game;
pub use origins::{AddonOrigin, Imported};

use c2_mods::recipe::{Pictures, Settings, Tuning};
use serde::{Deserialize, Serialize};

/// The data folder `c2-pc` uses (`c2-pc/src/save.rs`: `data_dir`).
pub fn data_dir() -> PathBuf {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(windows) {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))
    };
    base.unwrap_or_else(|| PathBuf::from(".")).join("c2rs")
}

/// The folder `c2-pc` keeps instance `id`'s saves in, beside which its
/// other per-instance files go (`c2-pc/src/save.rs`: `saves_dir`, the id
/// hex-encoded so it cannot alias another or leave the folder).
pub fn instance_data_dir(id: &str) -> PathBuf {
    let key: String = id.bytes().map(|b| format!("{b:02x}")).collect();
    data_dir().join("instances").join(key)
}

/// Instance `id`'s survival waves file (the launcher's "Edit waves").
pub fn survival_waves_file(id: &str) -> PathBuf {
    instance_data_dir(id).join(c2_formats::survival_waves::FILE)
}

/// Writes the built-in waves to `file` unless it exists; the file.
pub fn ensure_waves_file(file: &Path) -> std::io::Result<&Path> {
    if !file.exists() {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(file, c2_formats::survival_waves::DEFAULT)?;
    }
    Ok(file)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AddOn {
    /// A folder (archives are unpacked into the data folder first).
    pub path: PathBuf,
    pub enabled: bool,
    /// A standalone game's areas, huntables and weapons left out on PC
    /// (the Add-ons tab's "Pick parts").
    #[serde(default, skip_serializing_if = "c2_mods::standalone::Skip::is_empty")]
    pub skip: c2_mods::standalone::Skip,
}

impl AddOn {
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Target {
    /// Old 3DS / 2DS: smaller textures, shorter view.
    #[default]
    Old,
    New,
}

impl Target {
    pub fn arg(self) -> &'static str {
        match self {
            Target::Old => "o3ds",
            Target::New => "n3ds",
        }
    }
}

/// Which menu the PC game shows (its frames and buttons).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum MenuStyle {
    /// The game's own (with a mod's frames if it brings them).
    #[default]
    Mod,
    /// The original Carnivores 2's.
    Original,
    /// Carnivores: Ice Age's (needs its folder).
    IceAge,
    /// A touch-style layout after the mobile game's (experimental).
    Mobile,
    /// A standalone game's own menu frames (`Config::menu_game`).
    Game,
}

impl MenuStyle {
    /// Its name in a recipe's `[settings]`.
    pub fn name(self) -> &'static str {
        match self {
            MenuStyle::Mod => "mod",
            MenuStyle::Original => "original",
            MenuStyle::IceAge => "ice-age",
            MenuStyle::Mobile => "mobile",
            MenuStyle::Game => "game",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        [
            MenuStyle::Mod,
            MenuStyle::Original,
            MenuStyle::IceAge,
            MenuStyle::Mobile,
        ]
        .into_iter()
        .find(|m| m.name().eq_ignore_ascii_case(s))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ThreeDs {
    pub target: Target,
    /// The install's name: its SD folder (`3ds/<name>/`) and app file.
    pub name: String,
    /// The SD card (or any folder to copy from by hand).
    pub out: Option<PathBuf>,
    pub vanilla_pack: bool,
    pub addons_pack: bool,
    /// A pack per standalone game that is on (`<game>.c2pk`, each played
    /// on its own: the 3DS has no combined game).
    pub standalone_packs: bool,
    /// Also a `.cia` (needs `makerom` and `bannertool`).
    pub cia: bool,
    /// The user's home-menu icon (48x48 PNG), banner (256x128 PNG) and
    /// banner sound (WAV/OGG); plain placeholders if not set.
    pub icon: Option<PathBuf>,
    pub banner: Option<PathBuf>,
    pub banner_sound: Option<PathBuf>,
    /// The title screen: Ice Age's art instead of Carnivores 2's.
    pub ice_age_title: bool,
    /// Icon and banner not set: taken from this game's menu pictures
    /// (`ArtFrom`).
    pub art_from: ArtFrom,
}

/// Where a `.cia`'s icon and banner come from when not picked.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum ArtFrom {
    /// The base game's menu pictures.
    #[default]
    Base,
    /// A standalone game's (its folder).
    Game(PathBuf),
    /// Plain placeholders.
    Plain,
}

impl Default for ThreeDs {
    fn default() -> Self {
        Self {
            target: Target::Old,
            name: "c2rs".into(),
            out: None,
            vanilla_pack: true,
            addons_pack: true,
            standalone_packs: true,
            cia: false,
            icon: None,
            banner: None,
            banner_sound: None,
            ice_age_title: false,
            art_from: ArtFrom::Base,
        }
    }
}

/// The Wii U build (`crate::wiiu`): which installs, each its own Wii U
/// Menu entry and SD folder.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WiiU {
    /// The SD card (or any folder to copy from by hand).
    pub out: Option<PathBuf>,
    /// RPX for Homebrew Launcher or WUHB for Aroma's Wii U Menu.
    pub format: WiiUFormat,
    /// Custom display names keyed by the install's stable default folder.
    pub names: BTreeMap<String, String>,
    /// The original game (`carnivores2`).
    pub original: bool,
    /// The game with the overlays and add-ons (`carnivores2-addons`).
    pub addons: bool,
    /// One install per standalone game.
    pub standalones: bool,
    /// The user's own Wii U Menu art, by install name (its SD folder); any
    /// not picked is cut from the game's menu picture.
    pub art: std::collections::BTreeMap<String, WiiUArt>,
}

/// A Wii U install's own art: icon (128x128), and the start screens shown
/// while it loads, the TV's (1280x720) and the GamePad's (854x480); PNGs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct WiiUArt {
    pub icon: Option<PathBuf>,
    pub tv: Option<PathBuf>,
    pub drc: Option<PathBuf>,
}

impl WiiUArt {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for WiiU {
    fn default() -> Self {
        WiiU {
            out: None,
            format: WiiUFormat::default(),
            names: Default::default(),
            original: true,
            addons: true,
            standalones: true,
            art: Default::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum WiiUFormat {
    Rpx,
    #[default]
    Wuhb,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Config {
    /// The original game folder (with `HUNTDAT`).
    pub base: Option<PathBuf>,
    /// Folders copied over it first (the Modder's Edition, which most
    /// add-ons are made for).
    pub overlays: Vec<PathBuf>,
    /// In load order: later ones win.
    pub addons: Vec<AddOn>,
    /// Standalone games (whole games made from Carnivores 2), combined
    /// beside the base on PC (README M16).
    pub standalones: Vec<AddOn>,
    /// Full launcher: the 3DS section shown (asked on first launch).
    pub show_3ds: Option<bool>,
    /// None preserves the previously visible Wii U section.
    pub show_wiiu: Option<bool>,
    /// The instance editor's Advanced tab shown (Settings; off by
    /// default).
    pub show_advanced: bool,
    /// The Android launcher shows the instance editor's Multiplayer page
    /// (Settings > Multiplayer; off by default). The PC launcher always
    /// shows it.
    pub phone_multiplayer: bool,
    /// Survival offered in the games' menus: the instance in use's choice
    /// (its recipe's `[settings]`; off by default). A game built from the
    /// APK always offers it.
    pub survival: bool,
    /// Multiplayer enabled for the instance in use (its recipe's
    /// `[settings] enable_multiplayer`; off by default).
    pub multiplayer: bool,
    /// The instance in use's survival setup (Game modes > Survival mode;
    /// its recipe's `[settings.rules.survival]`): Modded and Hardcore's wave
    /// source and animals, and whether Hardcore survival is offered. The
    /// default is the game as it was.
    pub survival_setup: c2_mods::rules::Survival,
    /// Its survival starting budget (`[settings.rules.locks]
    /// survival_budget`); 0: automatic, no lock.
    pub survival_budget: u32,
    /// "Advanced DHC OS UI: Always On": the instance in use's choice (its
    /// recipe's `[settings.rules] advanced_dhc_ui`; off by default). It
    /// forces the game's Advanced DHC OS UI on and fixes its switch, only
    /// while DHC OS is on, and turns on nothing else.
    pub advanced_dhc_ui: bool,
    /// The launcher's colours and shapes (Settings > Look): the DHC OS
    /// terminal's look, or Legacy, the launcher's earlier olive panels.
    pub look: crate::theme::Look,
    pub windows_out: Option<PathBuf>,
    /// Where Android packages are written (one folder per instance).
    pub android_out: Option<PathBuf>,
    /// The Android app's name on the phone; set, it is also its own app
    /// (`crate::android::app_package`), installed beside the others.
    pub android_name: String,
    pub three_ds: ThreeDs,
    pub wiiu: WiiU,
    /// Where `c2-pc`, `c2-cook` and `c2-3ds.3dsx` are, if not beside the
    /// launcher.
    pub tools: Option<PathBuf>,
    /// The mobile game's values for this game (`mobile-values.toml` from
    /// the last APK import), offered in the balance editor.
    pub mobile_values: Option<PathBuf>,
    /// The PC menu style, and the Ice Age folder it (and the 3DS title)
    /// can take art from.
    pub menu_style: MenuStyle,
    /// With `MenuStyle::Game`: the standalone whose menu is used (its
    /// name in the list, or its id in a recipe).
    pub menu_game: Option<String>,
    pub ice_age: Option<PathBuf>,
    /// The launcher window's interface size (1.0 = the system's); `None`:
    /// fit the screen (handheld PCs, Steam's Big Picture / game mode).
    pub ui_scale: Option<f32>,
    /// A recipe set up on the Add-ons tab (`crate::recipe_page`).
    pub recipe: Option<RecipeUse>,
    /// The folders each recipe was last given, so an instance plays again
    /// without being set up again.
    pub remembered: Vec<RecipeUse>,
    /// Instance -> the game folder the player chose to use although its
    /// files differ from the recipe's base ("Use this game anyway"), so
    /// the choice isn't asked again each launch. Only that folder: another
    /// game is checked afresh.
    pub accepted_bases: BTreeMap<PathBuf, PathBuf>,
    /// Instance -> pinned overlay id -> the folder the player chose to use
    /// although its files differ from the recipe's ("Use this folder
    /// anyway"). Only that folder: another is checked afresh.
    pub accepted_overlays: BTreeMap<PathBuf, BTreeMap<String, PathBuf>>,
    /// Imported add-on's folder -> the APK it was made from.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub addon_origins: BTreeMap<PathBuf, AddonOrigin>,
    /// Instance -> the APK of a game chosen for it only (`instance_apks.rs`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub instance_apks: BTreeMap<PathBuf, BTreeMap<crate::sources::Title, PathBuf>>,
    /// Local output paths and packaging choices, separate from shareable recipes.
    pub instance_builds: BTreeMap<PathBuf, InstanceBuilds>,
    /// Where an instance's downloads are looked for, besides the ones it
    /// was last given; empty: `source/`, `source/mods`, `addons/` and
    /// `mods/` beside the recipes folder, those that exist.
    pub mod_dirs: Vec<PathBuf>,
    /// The 3DS and Wii U hunt pictures: the phone's (from a game built
    /// from the APK) or the game's own, each.
    pub pictures: Pictures,
    /// The phone game's rules (shotgun, scoring, animals' health) over a PC
    /// game, each (`c2_mods::balance::Balance::phone_tuning`).
    pub tuning: Tuning,
    /// Seconds each instance (by recipe path) was played from the launcher.
    pub playtime: BTreeMap<PathBuf, u64>,
    /// The picture behind each instance's box (by recipe path), where one
    /// was chosen in its Picture window; no entry: picked automatically.
    pub card_art: BTreeMap<PathBuf, crate::instances::art::Choice>,
    /// Other games on the home screen (`crate::other_games`): any program,
    /// started as it is, beside the instances.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other_games: Vec<crate::other_games::OtherGame>,
    /// Instances (by recipe path) that have had the DHC OS terminal
    /// recommended (`app/dhc_hint.rs`): it is asked once each.
    pub dhc_recommended: std::collections::BTreeSet<PathBuf>,
    /// The warning for "Animals per hunt" above 256 was acknowledged
    /// (`app/animals.rs`): it is shown once.
    pub animals_warned: bool,
    /// Look for a newer release on launch (Settings; off by default).
    pub check_updates: bool,
    /// The update notices already shown (`app/update_notice.rs`), by ID:
    /// each is shown once.
    pub notices_seen: std::collections::BTreeSet<String>,
    /// The base games' remembered paths (`crate::sources`).
    pub sources: crate::sources::Sources,
}

/// Platform output choices last used for one saved instance.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct InstanceBuilds {
    pub windows_out: Option<PathBuf>,
    pub android_out: Option<PathBuf>,
    pub android_name: String,
    pub three_ds: ThreeDs,
    pub wiiu: WiiU,
}

/// A recipe and the folder given for each of its entries; while `on`, play
/// and the builds go by it instead of the add-on and standalone lists.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct RecipeUse {
    pub path: PathBuf,
    /// Its own game folder (a standalone game, or one built from an APK);
    /// `None`: the Game tab's, with its overlays.
    pub game: Option<PathBuf>,
    /// Base overlays resolved for this instance; None for older configs.
    /// Recipe-pinned overlays are still loaded from their own entries.
    pub overlays: Option<Vec<PathBuf>>,
    /// Entry id -> its folder.
    pub folders: BTreeMap<String, PathBuf>,
    pub on: bool,
    /// The player removed the APK-built game from this instance: nothing
    /// looks for it or asks for it until a game is chosen again.
    pub base_removed: bool,
}

impl RecipeUse {
    /// `--mods ID=FOLDER` for each entry (`c2_mods::recipe::mods_arg`).
    pub fn mods_args(&self) -> Vec<String> {
        self.folders
            .iter()
            .flat_map(|(id, dir)| ["--mods".to_string(), format!("{id}={}", dir.display())])
            .collect()
    }

    /// The recipe's id (its pack's name), or the file's name.
    pub fn id(&self) -> String {
        c2_mods::recipe::Recipe::load(&self.path)
            .ok()
            .map(|r| r.recipe.id)
            .filter(|id| !id.is_empty())
            .or_else(|| {
                self.path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "recipe".into())
    }
}

fn path() -> PathBuf {
    data_dir().join("launcher.toml")
}

/// Games built from the player's APKs (`apk-base/<apk>/` from the Game
/// tab, `builds/apk-base/<id>/` from a recipe), which have the phone's
/// interface art (`HUNTDAT/MOBILE`).
pub fn phone_games() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = [
        data_dir().join("apk-base"),
        data_dir().join("builds/apk-base"),
    ]
    .iter()
    .filter_map(|d| std::fs::read_dir(d).ok())
    .flat_map(|rd| rd.flatten().map(|e| e.path()))
    .filter(|p| is_phone_game(p))
    .collect();
    v.sort();
    v
}

/// A game folder built from an APK. A PC game with the UI-only overlay
/// over it (`c2-pc mobile-ui`) has the phone's kit too, but is still that
/// PC game: only a folder built from the APK itself (it keeps `from-apk.txt`)
/// counts.
pub fn is_phone_game(dir: &Path) -> bool {
    find_ci(dir, "HUNTDAT").is_some_and(|h| find_ci(&h, "MOBILE").is_some())
        && (find_ci(dir, c2_mods::mobile_base::SOURCE_APK).is_some()
            || !c2_mods::mobile_base::is_ui_overlay(dir))
}

/// The recipes folder (instances, any folder deep): beside the launcher,
/// or (working from the source tree) the tree's `recipes/`; a new one is
/// made beside the launcher. On Android: `recipes/` in the app's data folder.
pub fn recipes_dir() -> PathBuf {
    // The app's own folder on a phone is read-only (os error 30 on creating
    // an instance): recipes live in the app's data folder instead.
    if cfg!(target_os = "android") {
        return data_dir().join("recipes");
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    // pc-ver/target/release -> the tree's top folder
    let tree = exe_dir.ancestors().nth(3).map(|r| r.join("recipes"));
    std::iter::once(exe_dir.join("recipes"))
        .chain(tree)
        .find(|d| d.is_dir())
        .unwrap_or_else(|| exe_dir.join("recipes"))
}

/// The folders looked in when none are set: `top`'s source, add-on and mod
/// folders, and on a phone (`files`: the app's files folder) the folders its
/// player copies into over USB. Only those that exist.
fn default_search_dirs(top: &Path, files: Option<&Path>) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = ["source", "source/mods", "addons", "mods"]
        .iter()
        .map(|d| top.join(d))
        .collect();
    if let Some(f) = files {
        v.extend(["c2rs/import", "game", "addons"].iter().map(|d| f.join(d)));
    }
    v.retain(|d| d.is_dir());
    v
}

impl Config {
    /// The add-ons to load, in order: a folder of add-ons (dropped as one)
    /// is its add-ons (`c2_mods::expand_addons`).
    /// `--skip N=...` for the standalones that are on (`N` counts those).
    pub fn standalone_skips(&self) -> Vec<String> {
        self.standalones
            .iter()
            .filter(|a| a.enabled)
            .enumerate()
            .filter(|(_, a)| !a.skip.is_empty())
            .flat_map(|(i, a)| {
                [
                    "--skip".to_string(),
                    format!("{}={}", i + 1, a.skip.to_arg()),
                ]
            })
            .collect()
    }

    /// The standalone games that are on.
    pub fn enabled_standalones(&self) -> Vec<PathBuf> {
        self.standalones
            .iter()
            .filter(|a| a.enabled)
            .map(|a| a.path.clone())
            .collect()
    }

    /// The folders an instance's downloads are looked for in.
    pub fn search_dirs(&self) -> Vec<PathBuf> {
        if !self.mod_dirs.is_empty() {
            return self.mod_dirs.clone();
        }
        let top = recipes_dir()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let files = cfg!(target_os = "android").then(crate::chooser::files_dir);
        default_search_dirs(&top, files.as_deref())
    }

    /// The folders last given for the recipe at `path`.
    pub fn remembered(&self, path: &Path) -> Option<&RecipeUse> {
        self.recipe
            .iter()
            .chain(&self.remembered)
            .find(|u| u.path == path)
    }

    /// Remembers a recipe's folders (the newest kept).
    pub fn remember(&mut self, u: &RecipeUse) {
        self.remembered.retain(|r| r.path != u.path);
        self.remembered.push(u.clone());
    }

    pub fn remember_builds(&mut self) {
        if let Some(r) = self.recipe.as_ref().filter(|r| r.on) {
            self.instance_builds.insert(
                r.path.clone(),
                InstanceBuilds {
                    windows_out: self.windows_out.clone(),
                    android_out: self.android_out.clone(),
                    android_name: self.android_name.clone(),
                    three_ds: self.three_ds.clone(),
                    wiiu: self.wiiu.clone(),
                },
            );
        }
    }

    /// Restore this instance's outputs; first builds get their own install
    /// name and only the recipe pack, using the last chosen destination.
    pub fn restore_builds(&mut self, path: &Path, id: &str) {
        let saved = self
            .instance_builds
            .get(path)
            .cloned()
            .unwrap_or_else(|| InstanceBuilds {
                windows_out: self.windows_out.clone(),
                android_out: self.android_out.clone(),
                // The shared app until a name is given.
                android_name: String::new(),
                three_ds: ThreeDs {
                    name: install_name(id),
                    out: self.three_ds.out.clone(),
                    target: self.three_ds.target,
                    cia: self.three_ds.cia,
                    ice_age_title: self.three_ds.ice_age_title,
                    vanilla_pack: false,
                    addons_pack: true,
                    standalone_packs: false,
                    ..Default::default()
                },
                wiiu: WiiU {
                    out: self.wiiu.out.clone(),
                    format: self.wiiu.format,
                    original: false,
                    addons: true,
                    standalones: false,
                    ..Default::default()
                },
            });
        self.windows_out = saved.windows_out;
        self.android_out = saved.android_out;
        self.android_name = saved.android_name;
        self.three_ds = saved.three_ds;
        self.wiiu = saved.wiiu;
    }

    /// Takes in a recipe's choices: those it leaves unset stay as they are.
    pub fn apply(&mut self, s: &Settings) {
        if let Some(g) = s.menu.strip_prefix("game:") {
            self.menu_style = MenuStyle::Game;
            self.menu_game = Some(g.to_string());
        } else if let Some(m) = MenuStyle::from_name(&s.menu) {
            self.menu_style = m;
        }
        match s.three_ds_target.as_str() {
            "o3ds" => self.three_ds.target = Target::Old,
            "n3ds" => self.three_ds.target = Target::New,
            _ => {}
        }
        // Always taken, so one instance's survival never carries to another.
        self.survival = s.offer_survival;
        self.multiplayer = s.enable_multiplayer;
        self.survival_setup = s.rules.survival;
        self.survival_budget = s.rules.locks.survival_budget.unwrap_or(0);
        self.advanced_dhc_ui = s.rules.advanced_dhc_ui;
        if let Some(t) = s.ice_age_title {
            self.three_ds.ice_age_title = t;
        }
        if !s.pictures.is_auto() {
            self.pictures = s.pictures;
        }
        if !s.tuning.is_auto() {
            self.tuning = s.tuning;
        }
    }

    /// The choices to save in a recipe: the launcher's, over `old` (a
    /// recipe's own, which keep what the launcher has no control for).
    pub fn settings(&self, old: &Settings) -> Settings {
        Settings {
            menu: match (self.menu_style, &self.menu_game) {
                (MenuStyle::Game, Some(g)) => format!("game:{g}"),
                (MenuStyle::Game, None) => MenuStyle::Mod.name().into(),
                (m, _) => m.name().into(),
            },
            three_ds_target: self.three_ds.target.arg().into(),
            ice_age_title: Some(self.three_ds.ice_age_title),
            offer_survival: self.survival,
            enable_multiplayer: self.multiplayer,
            rules: c2_mods::rules::Rules {
                advanced_dhc_ui: self.advanced_dhc_ui,
                survival: self.survival_setup,
                locks: c2_mods::rules::Locks {
                    survival_budget: (self.survival_budget > 0).then_some(self.survival_budget),
                    ..old.rules.locks.clone()
                },
                ..old.rules.clone()
            },
            pictures: self.pictures,
            tuning: self.tuning,
            ..old.clone()
        }
    }

    /// The add-ons that are on, folders of several expanded. A game that is
    /// also an enabled standalone is left out (owner's test 2026-11-05: JPHL
    /// both a standalone, with parts picked, and an add-on, directly or
    /// inside a folder of add-ons, brought all of JPHL back).
    pub fn enabled_addons(&self) -> Vec<PathBuf> {
        let games = self.standalone_games();
        self.addons
            .iter()
            .filter(|a| a.enabled)
            .flat_map(|a| c2_mods::expand_addons(&a.path))
            .filter(|m| !games.contains(&same_game(m)))
            .collect()
    }

    /// The enabled standalones, as [`same_game`] keys.
    fn standalone_games(&self) -> Vec<PathBuf> {
        self.enabled_standalones()
            .iter()
            .map(|p| same_game(p))
            .collect()
    }
}

/// `name` in `dir`, any case.
pub(crate) fn find_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
        })
}

/// The UI-only overlay alone (`c2-pc mobile-ui`): its marker and no rules.
pub fn is_ui_overlay_only(dir: &Path) -> bool {
    c2_mods::mobile_base::is_ui_overlay(dir)
        && find_ci(dir, "HUNTDAT").is_some_and(|h| find_ci(&h, "_RES.TXT").is_none())
}

/// What a dropped game folder is, for the user: `None` if it has no
/// `HUNTDAT`.
pub fn describe_game(dir: &Path) -> Option<&'static str> {
    let huntdat = find_ci(dir, "HUNTDAT")?;
    Some(if is_ui_overlay_only(dir) {
        "the phone's menus and touch art from your APK (an overlay, not a game)"
    } else if is_phone_game(dir) {
        "the mobile game, built from your APK"
    } else if c2_mods::ice_age::is_ice_age_dir(dir) {
        "Carnivores: Ice Age"
    } else if find_ci(&huntdat, "_MENU.TXT").is_some() {
        "Modder's Edition style game"
    } else {
        "Carnivores 2"
    })
}

/// The Wii U install of a base game: (folder, title). Ice Age and the
/// games built from an APK get their own, so they sit beside Carnivores 2
/// instead of over it.
pub fn base_install(dir: &Path) -> (&'static str, &'static str) {
    match (c2_mods::ice_age::is_ice_age_dir(dir), is_phone_game(dir)) {
        (true, true) => ("carnivores-ice-age-mobile", "Carnivores: Ice Age (phone)"),
        (true, false) => ("carnivores-ice-age", "Carnivores: Ice Age"),
        (false, true) => ("carnivores-dinosaur-hunter", "Carnivores: Dinosaur Hunter"),
        (false, false) => ("carnivores2", "Carnivores 2"),
    }
}

/// A folder name for the 3DS install: letters, digits, `-` and `_`.
pub fn install_name(s: &str) -> String {
    let n: String = s
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if n.is_empty() {
        "c2rs".into()
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survival_is_per_instance_and_off_by_default() {
        let mut c = Config::default();
        assert!(!c.survival);
        let on = Settings {
            offer_survival: true,
            ..Default::default()
        };
        c.apply(&on);
        assert!(c.survival);
        assert!(c.settings(&Settings::default()).offer_survival);
        // Another instance without it does not inherit it.
        c.apply(&Settings::default());
        assert!(!c.survival);
        assert!(!c.settings(&on).offer_survival);
        let text = toml::to_string(&on).unwrap();
        assert!(text.contains("offer_survival = true"));
        assert!(!toml::to_string(&Settings::default())
            .unwrap()
            .contains("offer_survival"));
    }

    #[test]
    fn multiplayer_is_per_instance_and_off_by_default() {
        let mut c = Config::default();
        assert!(!c.multiplayer);
        let on = Settings {
            enable_multiplayer: true,
            ..Default::default()
        };
        c.apply(&on);
        assert!(c.multiplayer);
        assert!(c.settings(&Settings::default()).enable_multiplayer);
        c.apply(&Settings::default());
        assert!(!c.multiplayer);
        assert!(!c.settings(&on).enable_multiplayer);
        let text = toml::to_string(&on).unwrap();
        assert!(text.contains("enable_multiplayer = true"));
        assert!(!toml::to_string(&Settings::default())
            .unwrap()
            .contains("enable_multiplayer"));
    }

    #[test]
    fn the_waves_file_sits_in_the_instances_saves_folder_and_starts_as_the_builtin_list() {
        let f = survival_waves_file("a/b");
        assert!(f.ends_with("instances/612f62/survival-waves.txt"));
        assert_ne!(instance_data_dir("a/b"), instance_data_dir("a-b"));
        let t = crate::publish::tests::Temp::new();
        let file = t.0.join("instances/6f6e65/survival-waves.txt");
        ensure_waves_file(&file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text, c2_formats::survival_waves::DEFAULT);
        // An edited file is never overwritten.
        std::fs::write(&file, "Allosaurus x2\n").unwrap();
        ensure_waves_file(&file).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "Allosaurus x2\n");
    }

    /// The survival setup is the instance's own, like its survival switch:
    /// off by default (the game as it was), taken from each recipe and
    /// written back into its rules beside the other locks.
    #[test]
    fn the_survival_setup_is_per_instance_and_off_by_default() {
        use c2_formats::rules::{SurvivalAnimals, SurvivalWaves};
        let mut c = Config::default();
        assert_eq!(c.survival_setup, c2_mods::rules::Survival::default());
        assert_eq!(c.survival_budget, 0);
        assert!(!c.survival_setup.hardcore);
        let mut on = Settings {
            offer_survival: true,
            ..Default::default()
        };
        on.rules.survival = c2_mods::rules::Survival {
            waves: SurvivalWaves::Scripted,
            animals: SurvivalAnimals::Vanilla,
            hardcore: true,
        };
        on.rules.locks.survival_budget = Some(400);
        on.rules.locks.teleport = Some(true);
        c.apply(&on);
        assert_eq!(c.survival_setup, on.rules.survival);
        assert_eq!(c.survival_budget, 400);
        let back = c.settings(&on);
        assert_eq!(back.rules, on.rules, "written back, other locks kept");
        // 0 is automatic: no lock.
        c.survival_budget = 0;
        assert_eq!(c.settings(&on).rules.locks.survival_budget, None);
        assert_eq!(c.settings(&on).rules.locks.teleport, Some(true));
        // Another instance without it does not inherit it.
        c.apply(&Settings::default());
        assert_eq!(c.survival_setup, c2_mods::rules::Survival::default());
        assert_eq!(c.survival_budget, 0);
        let plain = c.settings(&Settings::default());
        assert!(plain.rules.is_empty());
        assert!(!toml::to_string(&plain).unwrap().contains("survival"));
        // An older launcher.toml without the fields loads as before.
        let old: Config = toml::from_str("survival = true\n").unwrap();
        assert!(old.survival && old.survival_budget == 0);
        assert_eq!(old.survival_setup, c2_mods::rules::Survival::default());
    }

    /// Always On is the instance's own, like survival, and is written
    /// into the recipe's rules beside the rest of them.
    #[test]
    fn the_advanced_ui_lock_is_per_instance_and_kept_with_the_rules() {
        let mut c = Config::default();
        assert!(!c.advanced_dhc_ui, "off by default");
        let mut on = Settings::default();
        on.rules.advanced_dhc_ui = true;
        on.rules.scuba_gear = true;
        c.apply(&on);
        assert!(c.advanced_dhc_ui);
        let back = c.settings(&on);
        assert!(back.rules.advanced_dhc_ui && back.rules.scuba_gear);
        assert!(!back.offer_survival, "it turns on nothing else");
        c.apply(&Settings::default());
        assert!(!c.advanced_dhc_ui, "another instance does not inherit it");
        assert!(!c.settings(&on).rules.advanced_dhc_ui);
        assert!(c.settings(&on).rules.scuba_gear, "the other rules are kept");
    }

    #[test]
    fn a_standalone_that_is_on_is_not_also_an_add_on() {
        let t = crate::publish::tests::Temp::new();
        let mk = |rel: &str| {
            let d = t.0.join(rel);
            std::fs::create_dir_all(d.join("HUNTDAT")).unwrap();
            std::fs::write(d.join("HUNTDAT/_RES.TXT"), "characters {\n}\n.\n").unwrap();
            d
        };
        let (game, other) = (mk("mods/jphl"), mk("mods/other"));
        let on = |path: &Path| AddOn {
            path: path.to_path_buf(),
            enabled: true,
            skip: Default::default(),
        };
        let mut c = Config {
            addons: vec![on(&game), on(&t.0.join("mods"))],
            standalones: vec![on(&game)],
            ..Default::default()
        };
        // Directly, and inside the folder of add-ons: only the other one.
        assert_eq!(c.enabled_addons(), [other]);
        c.standalones[0].enabled = false;
        assert_eq!(c.enabled_addons().len(), 3);
    }

    #[test]
    fn instance_outputs_survive_switching_and_reload() {
        let mut c = Config::default();
        let first = PathBuf::from("recipes/first.toml");
        let second = PathBuf::from("recipes/second.toml");
        c.restore_builds(&first, "First Pack");
        assert_eq!(c.three_ds.name, "First-Pack");
        c.recipe = Some(RecipeUse {
            path: first.clone(),
            on: true,
            ..Default::default()
        });
        c.three_ds.out = Some("first sd".into());
        c.three_ds.cia = true;
        c.wiiu.out = Some("wii u sd".into());
        c.wiiu.names.insert("first".into(), "My Mod Pack".into());
        c.windows_out = Some("windows output".into());
        c.android_out = Some("android output".into());
        c.android_name = "Vanilla".into();
        c.remember_builds();
        let expected = c.instance_builds[&first].clone();
        c.restore_builds(&second, "second");
        c.recipe = Some(RecipeUse {
            path: second.clone(),
            on: true,
            ..Default::default()
        });
        c.three_ds.out = Some("second sd".into());
        assert_eq!(
            c.android_name, "",
            "a new instance starts as the shared app"
        );
        c.remember_builds();
        let text = toml::to_string(&c).expect("serialize preferences");
        let mut back: Config = toml::from_str(&text).expect("reload preferences");
        back.restore_builds(&first, "First Pack");
        assert_eq!(back.three_ds, expected.three_ds);
        assert_eq!(back.wiiu, expected.wiiu);
        assert_eq!(back.windows_out, expected.windows_out);
        assert_eq!(back.android_name, "Vanilla");
        assert_eq!(back.android_out, expected.android_out);
        back.restore_builds(&second, "second");
        assert_eq!(back.three_ds.out, Some("second sd".into()));
        let legacy: Config = toml::from_str("show_wiiu = false").expect("legacy config");
        assert!(legacy.instance_builds.is_empty());
    }

    #[test]
    fn a_game_built_from_an_apk_is_named_so() {
        let dir = std::env::temp_dir().join(format!("c2rs-apk-game-{}", std::process::id()));
        let mobile = dir.join("HUNTDAT").join("MOBILE");
        std::fs::create_dir_all(&mobile).unwrap_or_else(|e| panic!("{e}"));
        let kind = describe_game(&dir);
        std::fs::remove_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(kind, Some("the mobile game, built from your APK"));
    }

    #[test]
    fn install_names_are_folder_safe() {
        assert_eq!(install_name("Ice Age + C2"), "Ice-Age---C2");
        assert_eq!(install_name("  "), "c2rs");
        assert_eq!(install_name("c2_ice-age"), "c2_ice-age");
    }

    #[test]
    fn recipe_folders_become_mods_args() {
        let u = RecipeUse {
            folders: [
                ("b".to_string(), PathBuf::from("/d/b")),
                ("a".into(), "/d/a".into()),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        assert_eq!(u.mods_args(), ["--mods", "a=/d/a", "--mods", "b=/d/b"]);
    }

    #[test]
    fn a_standalones_menu_round_trips_through_a_recipe() {
        let mut c = Config::default();
        c.apply(&Settings {
            menu: "game:ice-age-ultimate".into(),
            ..Default::default()
        });
        assert_eq!(c.menu_style, MenuStyle::Game);
        assert_eq!(c.menu_game.as_deref(), Some("ice-age-ultimate"));
        assert_eq!(
            c.settings(&Settings::default()).menu,
            "game:ice-age-ultimate"
        );
    }

    #[test]
    fn recipe_settings_in_and_out() {
        let mut c = Config::default();
        let s = Settings {
            menu: "mobile".into(),
            mobile_card_layout: true,
            three_ds_target: "n3ds".into(),
            pictures: c2_mods::recipe::Pictures {
                scope: c2_mods::recipe::Source::Mobile,
                ..Default::default()
            },
            ..Default::default()
        };
        c.apply(&s);
        assert_eq!(c.menu_style, MenuStyle::Mobile);
        assert_eq!(c.three_ds.target, Target::New);
        // What the launcher has no control for is kept from the recipe.
        let back = c.settings(&s);
        assert_eq!(back.pictures, s.pictures);
        assert!(back.mobile_card_layout);
        assert_eq!(back.menu, "mobile");
        // Unset leaves the launcher's choice alone.
        c.apply(&Settings::default());
        assert_eq!(c.menu_style, MenuStyle::Mobile);
    }

    #[test]
    fn config_round_trips() {
        let c = Config {
            base: Some("/games/c2".into()),
            addons: vec![AddOn {
                path: "/mods/a".into(),
                enabled: false,
                skip: Default::default(),
            }],
            show_3ds: Some(true),
            show_wiiu: Some(false),
            show_advanced: true,
            look: crate::theme::Look::Legacy,
            ..Default::default()
        };
        let t = toml::to_string_pretty(&c).unwrap_or_default();
        let back: Config = toml::from_str(&t).unwrap_or_default();
        assert_eq!(back, c);
    }

    #[test]
    fn look_defaults_to_clean_and_keeps_the_others() {
        use crate::theme::Look;
        let old: Config = toml::from_str("show_advanced = true").expect("config before the look");
        assert_eq!(old.look, Look::Clean);
        let dhc: Config = toml::from_str("look = \"dhc\"").expect("dhc look");
        assert_eq!(dhc.look, Look::Dhc);
        let legacy: Config = toml::from_str("look = \"legacy\"").expect("legacy look");
        assert_eq!(legacy.look, Look::Legacy);
    }

    #[test]
    fn search_dirs_add_the_phone_folders_that_exist() {
        let t = std::env::temp_dir().join(format!("c2-searchdirs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let (top, files) = (t.join("c2rs"), t.join("files"));
        std::fs::create_dir_all(top.join("mods")).unwrap();
        std::fs::create_dir_all(files.join("c2rs/import")).unwrap();
        std::fs::create_dir_all(files.join("addons")).unwrap();
        assert_eq!(default_search_dirs(&top, None), [top.join("mods")]);
        assert_eq!(
            default_search_dirs(&top, Some(&files)),
            [
                top.join("mods"),
                files.join("c2rs/import"),
                files.join("addons")
            ]
        );
        let _ = std::fs::remove_dir_all(&t);
    }
}

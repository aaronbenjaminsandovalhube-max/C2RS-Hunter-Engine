//! The private configuration: where this computer keeps games, tools and
//! emulators. It lives in the user's configuration folder (or the file
//! `--config` names), never in the repository.
//!
//! Every path may start with `{repo}`; a relative one is relative to the
//! configuration file's folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::platform::Platform;
use crate::{read, Error};

/// A file or folder a test reads, other than a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataKey {
    /// Installs made for the Wii U (one folder or a list).
    WiiuInstalls,
    /// A folder of extracted games.
    GamesDir,
    FallenKingsRes,
    BilewatersRes,
    TextureCompact,
    TextureExhaustive,
    TextureOriginal,
    #[serde(rename = "pack_3ds")]
    Pack3ds,
    AndroidApk,
}

impl DataKey {
    pub const ALL: [Self; 9] = [
        Self::WiiuInstalls,
        Self::GamesDir,
        Self::FallenKingsRes,
        Self::BilewatersRes,
        Self::TextureCompact,
        Self::TextureExhaustive,
        Self::TextureOriginal,
        Self::Pack3ds,
        Self::AndroidApk,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::WiiuInstalls => "wiiu_installs",
            Self::GamesDir => "games_dir",
            Self::FallenKingsRes => "fallen_kings_res",
            Self::BilewatersRes => "bilewaters_res",
            Self::TextureCompact => "texture_compact",
            Self::TextureExhaustive => "texture_exhaustive",
            Self::TextureOriginal => "texture_original",
            Self::Pack3ds => "pack_3ds",
            Self::AndroidApk => "android_apk",
        }
    }

    pub fn is_folder(self) -> bool {
        matches!(self, Self::WiiuInstalls | Self::GamesDir)
    }
}

/// One path or several.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Paths {
    One(String),
    Many(Vec<String>),
}

impl Paths {
    pub fn list(&self) -> Vec<&str> {
        match self {
            Self::One(p) => vec![p.as_str()],
            Self::Many(p) => p.iter().map(String::as_str).collect(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Pc {
    /// Cargo's target folder, when not `pc-ver/target`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub build_dir: Option<String>,
    /// The Wine and Python to use instead of those on `PATH`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wine: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub python: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wine_prefixes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_dir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub captures: Option<String>,
    /// How often a scenario runs, to show it repeats (default 5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<u32>,
    /// The same in the original engine, when it should differ.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_repeat: Option<u32>,
    /// The render pass's pictures, as `WxH` (default 960x540).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Model {
    O3ds,
    N3ds,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ThreeDs {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub azahar: Option<String>,
    /// The test build of the app (`.3dsx`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack: Option<String>,
    /// A folder laid out as the SD card, in place of `pack`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sd_dir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_template: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub captures: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<Model>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct WiiU {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cemu: Option<String>,
    /// The `.rpx` or `.wuhb`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_template: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub captures: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Store {
    /// Where runs are kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// `gc` keeps this many of the latest runs of each test and platform
    /// (default 10).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_per_test: Option<u32>,
    /// `gc` keeps failed and partial sessions this many days (default 30).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_failure_days: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Config {
    /// Game folders (each holds `HUNTDAT/`), by the catalog's game ids.
    pub games: BTreeMap<String, String>,
    pub data: BTreeMap<DataKey, Paths>,
    pub pc: Pc,
    #[serde(rename = "3ds")]
    pub three_ds: ThreeDs,
    pub wiiu: WiiU,
    pub store: Store,
    /// Capture test id to the run it is compared with: `published`, or the
    /// folder of an earlier run.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub baselines: BTreeMap<String, String>,
    /// Variables a platform's tests also get, such as the switch that keeps
    /// a graphics overlay out of the headless session.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<Platform, BTreeMap<String, String>>,
    /// The folder relative paths start from.
    #[serde(skip)]
    pub base: PathBuf,
}

impl Config {
    pub fn parse(file: &str, text: &str) -> Result<Self, Error> {
        toml::from_str(text).map_err(|e| Error::Parse {
            file: file.to_string(),
            message: e.to_string(),
        })
    }

    pub fn load(path: &Path) -> Result<Self, Error> {
        let mut config = Self::parse(&path.display().to_string(), &read(path)?)?;
        config.base = path.parent().map(Path::to_path_buf).unwrap_or_default();
        Ok(config)
    }

    /// A configured path as it is on disk.
    pub fn resolve(&self, path: &str, repo: &Path) -> PathBuf {
        if let Some(rest) = path.strip_prefix("{repo}") {
            return repo.join(rest.trim_start_matches(['/', '\\']));
        }
        self.base.join(path)
    }
}

/// `c2test/config.toml` in the user's configuration folder: `%APPDATA%` on
/// Windows, `~/Library/Application Support` on macOS, else
/// `$XDG_CONFIG_HOME` or `~/.config`.
pub fn default_path(os: &str, env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let var = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = match os {
        "windows" => var("APPDATA"),
        "macos" => var("HOME").map(|h| h.join("Library/Application Support")),
        _ => var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config"))),
    }?;
    Some(base.join("c2test").join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_reads_and_writes_back() {
        let text = r#"
[games]
c2 = "{repo}/source/c2-original"
[data]
wiiu_installs = ["a", "b"]
games_dir = "games"
pack_3ds = "p.c2pk"
[pc]
wine = "/opt/wine/bin/wine"
repeat = 3
original_repeat = 2
size = "1280x720"
[3ds]
azahar = "azahar"
models = ["o3ds", "n3ds"]
[wiiu]
cemu = "Cemu"
[store]
path = "runs"
keep_per_test = 3
keep_failure_days = 7
[baselines]
"scenario/behaviours/c2" = "published"
[env.original-wine]
DISABLE_LAYER = "1"
"#;
        let c = Config::parse("config.toml", text).unwrap();
        assert_eq!(c.data[&DataKey::WiiuInstalls].list(), ["a", "b"]);
        assert_eq!(c.three_ds.models, [Model::O3ds, Model::N3ds]);
        assert_eq!(c.env[&Platform::OriginalWine]["DISABLE_LAYER"], "1");
        assert_eq!(c.baselines["scenario/behaviours/c2"], "published");
        let written = toml::to_string(&c).unwrap();
        assert_eq!(Config::parse("again", &written).unwrap(), c);
    }

    #[test]
    fn unknown_keys_and_data_names_are_refused() {
        for (text, named) in [
            ("[game]\nc2 = \"x\"\n", "game"),
            ("[pc]\nwien = \"x\"\n", "wien"),
            ("[data]\npack3ds = \"x\"\n", "pack3ds"),
            ("[3ds]\nmodels = [\"2ds\"]\n", "2ds"),
        ] {
            let e = Config::parse("config.toml", text).unwrap_err().to_string();
            assert!(e.contains(named), "{text:?}: {e}");
        }
    }

    #[test]
    fn data_names_match_their_spelling_in_files() {
        for k in DataKey::ALL {
            let c = Config::parse("c", &format!("[data]\n{} = \"x\"\n", k.key())).unwrap();
            assert!(c.data.contains_key(&k), "{}", k.key());
        }
    }

    #[test]
    fn paths_start_from_the_repository_or_the_file() {
        let c = Config {
            base: PathBuf::from("/cfg"),
            ..Default::default()
        };
        let repo = Path::new("/repo");
        assert_eq!(c.resolve("{repo}/source/c2", repo), repo.join("source/c2"));
        assert_eq!(c.resolve("games/c2", repo), Path::new("/cfg/games/c2"));
    }

    #[test]
    fn the_default_file_is_in_the_users_configuration_folder() {
        let env = |k: &str| match k {
            "HOME" => Some("/home/x".to_string()),
            "APPDATA" => Some("/appdata".to_string()),
            _ => None,
        };
        assert_eq!(
            default_path("linux", env).unwrap(),
            Path::new("/home/x/.config/c2test/config.toml")
        );
        assert_eq!(
            default_path("windows", env).unwrap(),
            Path::new("/appdata/c2test/config.toml")
        );
        assert_eq!(default_path("linux", |_| None), None);
    }
}

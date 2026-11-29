//! A private configuration from a `regression-audit.toml`: its game folders,
//! texture manifests and the data its test steps point at. What has no place
//! in the configuration is listed, not dropped quietly.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::config::{Config, DataKey, Paths};
use crate::Error;

#[derive(Debug, Deserialize)]
struct Audit {
    repeat: Option<u32>,
    #[serde(default)]
    game: Vec<Game>,
    #[serde(default)]
    original_texture: Vec<Game>,
    #[serde(default)]
    textures: BTreeMap<String, String>,
    #[serde(default)]
    test: Vec<Step>,
    #[serde(flatten)]
    other: BTreeMap<String, toml::Value>,
}

#[derive(Debug, Deserialize)]
struct Game {
    id: String,
    path: String,
    /// A texture entry's game id, when not its own.
    game: Option<String>,
    baseline: Option<String>,
    #[serde(default)]
    scenarios: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Step {
    name: String,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

#[derive(Debug)]
pub struct Imported {
    pub config: Config,
    /// What was left out, one line each.
    pub left_out: Vec<String>,
}

/// The audit runs from the repository root, so its relative paths start
/// there; the configuration's start from its own folder.
fn anchored(path: &str) -> String {
    let rooted = path.starts_with(['/', '\\']) || path.get(1..2) == Some(":");
    if rooted || path.starts_with("{repo}") {
        path.to_string()
    } else {
        format!("{{repo}}/{path}")
    }
}

impl Imported {
    fn game(&mut self, id: &str, path: &str) {
        let path = anchored(path);
        match self.config.games.get(id) {
            None => {
                self.config.games.insert(id.into(), path);
            }
            Some(kept) if *kept == path => {}
            Some(kept) => self
                .left_out
                .push(format!("game {id}: a second folder, {path} (kept {kept})")),
        }
    }

    fn data(&mut self, key: DataKey, paths: &[&str]) {
        let mut paths: Vec<String> = paths.iter().map(|p| anchored(p)).collect();
        let paths = match paths.pop() {
            Some(one) if paths.is_empty() => Paths::One(one),
            Some(last) => {
                paths.push(last);
                Paths::Many(paths)
            }
            None => return,
        };
        if self.config.data.entry(key).or_insert_with(|| paths.clone()) != &paths {
            self.left_out
                .push(format!("data.{}: a second value", key.key()));
        }
    }
}

/// `file` names the audit configuration in errors.
pub fn audit(file: &str, text: &str) -> Result<Imported, Error> {
    let audit: Audit = toml::from_str(text).map_err(|e| Error::Parse {
        file: file.to_string(),
        message: e.to_string(),
    })?;
    let mut out = Imported {
        config: Config::default(),
        left_out: Vec::new(),
    };
    out.config.pc.repeat = audit.repeat;
    for g in &audit.game {
        out.game(&g.id, &g.path);
        if let Some(b) = &g.baseline {
            // The audit compares each of the game's scenarios with it.
            let kept = if b == "published" {
                b.clone()
            } else {
                anchored(b)
            };
            for scenario in &g.scenarios {
                out.config
                    .baselines
                    .insert(format!("scenario/{scenario}/{}", g.id), kept.clone());
            }
            if g.scenarios.is_empty() {
                out.left_out.push(format!("game {}: baseline {b}", g.id));
            }
        }
    }
    for g in &audit.original_texture {
        out.game(g.game.as_deref().unwrap_or(&g.id), &g.path);
    }
    for (name, path) in &audit.textures {
        let key = match name.as_str() {
            "compact" => DataKey::TextureCompact,
            "exhaustive" => DataKey::TextureExhaustive,
            "original_input" => DataKey::TextureOriginal,
            other => {
                out.left_out.push(format!("textures.{other}"));
                continue;
            }
        };
        out.data(key, &[path]);
    }
    for step in &audit.test {
        for (name, value) in &step.env {
            match name.as_str() {
                "C2_ORIGINAL_DIR" => out.game("c2", value),
                "C2_ORIGINAL_HUNTDAT" => match value.rsplit_once(['/', '\\']) {
                    Some((root, leaf)) if leaf.eq_ignore_ascii_case("huntdat") => {
                        out.game("c2", root);
                    }
                    _ => out
                        .left_out
                        .push(format!("{name}={value}: not a HUNTDAT folder")),
                },
                "C2_WIIU_INSTALLS" => {
                    out.data(DataKey::WiiuInstalls, &value.split(':').collect::<Vec<_>>())
                }
                "C2_GAMES_DIR" => out.data(DataKey::GamesDir, &[value]),
                "C2_FALLEN_KINGS_RES" => out.data(DataKey::FallenKingsRes, &[value]),
                "C2_BILEWATERS_RES" => out.data(DataKey::BilewatersRes, &[value]),
                _ => out
                    .left_out
                    .push(format!("test {}: variable {name}", step.name)),
            }
        }
    }
    if !audit.test.is_empty() {
        out.left_out.push(format!(
            "{} test commands (the catalog defines the tests)",
            audit.test.len()
        ));
    }
    out.left_out.extend(
        audit
            .other
            .keys()
            .map(|k| format!("{k} (no counterpart in the configuration)")),
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUDIT: &str = r#"
repeat = 5
[[test]]
name = "workspace"
argv = ["cargo", "test"]
env = { C2_ORIGINAL_DIR = "{repo}/source/c2", C2_ORIGINAL_HUNTDAT = "{repo}/source/c2/HUNTDAT", OTHER = "1" }
[[test]]
name = "wiiu"
argv = ["x"]
env = { C2_WIIU_INSTALLS = "a:/b" }
[[build]]
name = "engines"
argv = ["cargo", "build"]
[[game]]
id = "c2"
path = "{repo}/source/c2"
baseline = "published"
scenarios = ["behaviours"]
[[game]]
id = "genesis-redux"
path = "games/genesis"
[textures]
compact = "t.toml"
original_input = "o.toml"
[[original_texture]]
id = "genesis"
game = "genesis-redux"
path = "games/genesis"
[[original_texture]]
id = "ice-age"
path = "games/ice"
"#;

    #[test]
    fn games_textures_and_variables_come_across() {
        let i = audit("audit.toml", AUDIT).unwrap();
        let games: Vec<_> = i.config.games.keys().map(String::as_str).collect();
        assert_eq!(games, ["c2", "genesis-redux", "ice-age"]);
        assert_eq!(i.config.games["c2"], "{repo}/source/c2");
        // Relative paths keep meaning the repository's.
        assert_eq!(i.config.games["ice-age"], "{repo}/games/ice");
        assert_eq!(
            i.config.data[&DataKey::WiiuInstalls].list(),
            ["{repo}/a", "/b"]
        );
        assert_eq!(
            i.config.data[&DataKey::TextureOriginal].list(),
            ["{repo}/o.toml"]
        );
        assert_eq!(i.config.pc.repeat, Some(5));
        assert_eq!(i.config.baselines["scenario/behaviours/c2"], "published");
        let left = i.left_out.join("\n");
        for named in ["variable OTHER", "2 test commands", "build ("] {
            assert!(left.contains(named), "{named}: {left}");
        }
        assert!(!left.contains("second"), "{left}");
        // What it writes reads back.
        let text = toml::to_string(&i.config).unwrap();
        assert_eq!(Config::parse("c", &text).unwrap(), i.config);
    }

    #[test]
    fn two_folders_for_one_game_are_reported() {
        let text = "[[game]]\nid='c2'\npath='a'\n[[original_texture]]\nid='c2'\npath='b'\n";
        let i = audit("audit.toml", text).unwrap();
        assert_eq!(i.config.games["c2"], "{repo}/a");
        assert!(i.left_out[0].contains("second folder, {repo}/b"));
        assert!(audit("audit.toml", "[[game]]\nid = 1\n").is_err());
    }
}

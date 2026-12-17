//! Other games (owner request 2026-12-17): any program on the computer
//! kept on the home screen beside the instances, like Steam's "Add a
//! Non-Steam Game", so every Carnivores version plays from one launcher.
//! An `.exe` on Windows, an executable file on Linux. A Windows program on
//! Linux runs through a launch prefix (`wine`, `umu-run`, a Proton path):
//! the launcher has no Wine code of its own. Kept in `launcher.toml`, not
//! as a recipe: a path to a program only means something on this computer,
//! and nothing in it is checked, combined or built.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OtherGame {
    /// Unique among the other games (from the name when added).
    pub id: String,
    pub name: String,
    /// The program started by Play.
    pub program: PathBuf,
    /// Launch with: words put before the program, like Steam's launch
    /// options (`wine`, `WINEPREFIX=~/.wine-c2 wine`, `umu-run`). Leading
    /// `NAME=value` words are set in its environment. Empty: the program
    /// runs by itself.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub prefix: String,
    /// Words put after the program.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub args: String,
    /// Where it runs; `None`: the program's own folder, where the old games
    /// look for their data (`HUNTDAT`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// Seconds played from the launcher.
    #[serde(skip_serializing_if = "is_zero")]
    pub played: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// What Play runs: the program, its arguments, environment and folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub dir: PathBuf,
}

impl OtherGame {
    /// The folder it runs in.
    pub fn work_dir(&self) -> PathBuf {
        self.folder
            .clone()
            .or_else(|| self.program.parent().map(Path::to_path_buf))
            .unwrap_or_default()
    }

    /// Whether the program is a Windows program (`.exe`, `.bat`, `.cmd`).
    pub fn is_windows_program(&self) -> bool {
        self.program.extension().is_some_and(|x| {
            ["exe", "bat", "cmd"]
                .iter()
                .any(|w| x.eq_ignore_ascii_case(w))
        })
    }

    /// What Play runs, or why it can't: the prefix's words, then the
    /// program, then its arguments.
    pub fn command(&self) -> Result<Command, String> {
        if self.program.as_os_str().is_empty() {
            return Err("No program chosen: Edit it and choose one.".into());
        }
        if !self.program.is_file() {
            return Err(format!(
                "{} is not there: Edit it and choose the program again.",
                self.program.display()
            ));
        }
        let mut prefix = split_words(&self.prefix)?;
        let mut env = Vec::new();
        while let Some((k, v)) = prefix.first().and_then(|w| env_word(w)) {
            env.push((k, expand_home(&v)));
            prefix.remove(0);
        }
        let mut args: Vec<String> = prefix.iter().skip(1).map(|w| expand_home(w)).collect();
        let program = match prefix.first() {
            Some(first) => {
                args.push(self.program.display().to_string());
                PathBuf::from(expand_home(first))
            }
            None => self.program.clone(),
        };
        args.extend(split_words(&self.args)?);
        Ok(Command {
            program,
            args,
            env,
            dir: self.work_dir(),
        })
    }

    /// A word for the player before they press Play, if one is due: the
    /// program gone, or one this computer can't start by itself.
    pub fn warning(&self) -> Option<String> {
        if !self.program.is_file() {
            return Some("Program not found".into());
        }
        if cfg!(windows) || !self.prefix.trim().is_empty() {
            return None;
        }
        if self.is_windows_program() {
            return Some("A Windows program: set Launch with (for example wine) in Edit".into());
        }
        (!is_executable(&self.program)).then(|| "Not marked as executable (chmod +x)".into())
    }
}

/// Whether `path` may be run (Linux: an execute bit; Windows: always).
pub fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// An id for `name` not used by any of `games` (except `keep`'s own).
pub fn free_id(name: &str, games: &[OtherGame], keep: Option<&str>) -> String {
    let stem = crate::instances::id_from(name);
    (1..)
        .map(|n| match n {
            1 => stem.clone(),
            n => format!("{stem}-{n}"),
        })
        .find(|id| Some(id.as_str()) == keep || !games.iter().any(|g| &g.id == id))
        .unwrap_or(stem)
}

/// `NAME=value` as a pair, for a word that sets an environment variable.
fn env_word(word: &str) -> Option<(String, String)> {
    let (k, v) = word.split_once('=')?;
    let ok = !k.is_empty()
        && !k.starts_with(|c: char| c.is_ascii_digit())
        && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    ok.then(|| (k.to_string(), v.to_string()))
}

/// `~/...` (and `~` alone) with the home folder.
fn expand_home(word: &str) -> String {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    match (word.strip_prefix('~'), home) {
        (Some(rest), Some(h)) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            format!("{}{rest}", Path::new(&h).display())
        }
        _ => word.to_string(),
    }
}

/// Words as a shell splits them, for paths with spaces: whitespace between
/// words, and "double" or 'single' quotes around one.
pub fn split_words(text: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote = None;
    for c in text.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                in_word = true;
            }
            None if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            None => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if quote.is_some() {
        return Err(format!("A quote is not closed in: {text}"));
    }
    if in_word {
        words.push(word);
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("c2rs-other-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("dir");
            Temp(dir)
        }
        fn file(&self, name: &str) -> PathBuf {
            let p = self.0.join(name);
            std::fs::write(&p, b"x").expect("file");
            p
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn words_split_like_a_shell() {
        assert_eq!(
            split_words(r#"  -fullscreen "C:\My Games\c2" 'a b'c  "#).expect("split"),
            ["-fullscreen", r"C:\My Games\c2", "a bc"]
        );
        assert_eq!(split_words(r#""""#).expect("empty quotes"), [""]);
        assert!(split_words("").expect("nothing").is_empty());
        assert!(split_words("\"open").is_err());
    }

    #[test]
    fn a_program_runs_by_itself_in_its_own_folder() {
        let t = Temp::new("plain");
        let g = OtherGame {
            program: t.file("Carnivores2.exe"),
            args: "-window".into(),
            ..Default::default()
        };
        let c = g.command().expect("command");
        assert_eq!(c.program, g.program);
        assert_eq!(c.args, ["-window"]);
        assert!(c.env.is_empty());
        assert_eq!(c.dir, t.0);
    }

    #[test]
    fn the_prefix_comes_first_with_its_environment() {
        let t = Temp::new("prefix");
        let g = OtherGame {
            program: t.file("Carnivores Ice Age.exe"),
            prefix: "WINEPREFIX=/games/wine DXVK_HUD=1 wine start /unix".into(),
            args: "-x".into(),
            folder: Some("/elsewhere".into()),
            ..Default::default()
        };
        let c = g.command().expect("command");
        assert_eq!(c.program, PathBuf::from("wine"));
        assert_eq!(
            c.args,
            [
                "start".to_string(),
                "/unix".into(),
                g.program.display().to_string(),
                "-x".into()
            ]
        );
        assert_eq!(
            c.env,
            [
                ("WINEPREFIX".to_string(), "/games/wine".to_string()),
                ("DXVK_HUD".into(), "1".into())
            ]
        );
        // The game's folder, not Wine's.
        assert_eq!(c.dir, PathBuf::from("/elsewhere"));
    }

    #[test]
    fn a_missing_program_is_said_before_play() {
        let g = OtherGame {
            program: "/no/such/game.exe".into(),
            ..Default::default()
        };
        assert!(g.command().is_err());
        assert_eq!(g.warning().as_deref(), Some("Program not found"));
        assert!(OtherGame::default().command().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn linux_warns_about_a_windows_program_and_a_file_it_cant_run() {
        use std::os::unix::fs::PermissionsExt;
        let t = Temp::new("warn");
        let exe = OtherGame {
            program: t.file("c2.exe"),
            ..Default::default()
        };
        assert!(exe.warning().is_some_and(|w| w.contains("Launch with")));
        let with_wine = OtherGame {
            prefix: "wine".into(),
            ..exe.clone()
        };
        assert_eq!(with_wine.warning(), None);
        let bin = t.file("c2-linux");
        let g = OtherGame {
            program: bin.clone(),
            ..Default::default()
        };
        assert!(g.warning().is_some_and(|w| w.contains("chmod")));
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        assert_eq!(g.warning(), None);
    }

    #[test]
    fn env_words_need_a_name() {
        assert_eq!(env_word("A_1=x=y"), Some(("A_1".into(), "x=y".into())));
        assert_eq!(env_word("=x"), None);
        assert_eq!(env_word("1A=x"), None);
        assert_eq!(env_word("--opt=x"), None);
        assert_eq!(env_word("wine"), None);
    }

    #[test]
    fn ids_stay_unique() {
        let games = vec![
            OtherGame {
                id: "carnivores-3".into(),
                ..Default::default()
            },
            OtherGame {
                id: "carnivores-3-2".into(),
                ..Default::default()
            },
        ];
        assert_eq!(free_id("Carnivores 3", &games, None), "carnivores-3-3");
        assert_eq!(
            free_id("Carnivores 3", &games, Some("carnivores-3")),
            "carnivores-3"
        );
        assert_eq!(free_id("Cityscape", &games, None), "cityscape");
    }

    #[test]
    fn saved_and_read_back() {
        let g = OtherGame {
            id: "ice-age".into(),
            name: "Ice Age".into(),
            program: "/games/IceAge/IceAge.exe".into(),
            prefix: "wine".into(),
            played: 61,
            ..Default::default()
        };
        let text = toml::to_string(&g).expect("toml");
        assert!(!text.contains("args") && !text.contains("folder"), "{text}");
        assert_eq!(toml::from_str::<OtherGame>(&text).expect("back"), g);
    }
}

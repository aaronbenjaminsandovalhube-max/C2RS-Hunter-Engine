//! The benchmark installs: the original game only, in its own folder, with
//! the marker that makes the app offer its fixed test run. The 3DS's
//! (docs/3DS.md, Benchmark) is shared by the launcher and
//! `c2-3ds-builder --benchmark`; the Wii U's (wiiu-ver/perf-probe/README.md)
//! is `c2-wiiu-builder --benchmark`.

use std::path::{Path, PathBuf};

use crate::config::Target;
use crate::jobs::Step;

/// The install's name, so a benchmark never touches a played install's
/// packs or saves.
pub const NAME: &str = "benchmark";
/// The file beside the packs that the app looks for.
const MARKER: &str = "benchmark.txt";

/// Where the install goes on the card `sd`.
pub fn folder(sd: &Path) -> PathBuf {
    sd.join("3ds").join(NAME)
}

/// Cooks `game` (the original, with nothing added), copies the app and
/// writes the marker.
pub fn steps(cook: PathBuf, app: PathBuf, game: &Path, sd: &Path, target: Target) -> Vec<Step> {
    let dir = folder(sd);
    let marker = dir.join(MARKER);
    vec![
        Step::Run {
            program: cook,
            args: vec![
                "--game".into(),
                game.display().to_string(),
                "--target".into(),
                target.arg().into(),
                "--out".into(),
                dir.join("c2rs.c2pk").display().to_string(),
            ],
        },
        Step::Copy {
            from: app,
            to: dir.join(format!("{NAME}.3dsx")),
        },
        write_marker(marker),
    ]
}

fn write_marker(marker: PathBuf) -> Step {
    Step::Task(Box::new(move |_| {
        std::fs::write(&marker, "c2rs benchmark install\n")
            .map_err(|e| format!("writing {}: {e}", marker.display()))
    }))
}

/// The step that makes the Wii U install in `dir` a benchmark.
pub fn wiiu_marker(dir: &Path) -> Step {
    write_marker(dir.join(MARKER))
}

/// A benchmark cooks the original game with nothing added, so `cook_args`
/// may only name the game.
pub fn only_the_game(cook_args: &[String]) -> Result<(), String> {
    match cook_args {
        [flag, _] if flag == "--game" => Ok(()),
        _ => Err("--benchmark takes only `-- --game DIR` (the original game)".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_added_to_the_game() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(only_the_game(&args(&["--game", "g"])).is_ok());
        assert!(only_the_game(&args(&[])).is_err());
        assert!(only_the_game(&args(&["--game", "g", "--recipe", "r"])).is_err());
    }

    #[test]
    fn cooks_only_the_game_into_its_own_folder() {
        let s = steps(
            "c2-cook".into(),
            "c2-3ds.3dsx".into(),
            Path::new("game"),
            Path::new("sd"),
            Target::New,
        );
        let Some(Step::Run { args, .. }) = s.first() else {
            panic!("the first step cooks");
        };
        let pack = folder(Path::new("sd")).join("c2rs.c2pk");
        assert_eq!(
            args,
            &[
                "--game",
                "game",
                "--target",
                "n3ds",
                "--out",
                &pack.display().to_string()
            ]
        );
        assert!(
            matches!(s.get(1), Some(Step::Copy { to, .. }) if to.ends_with("3ds/benchmark/benchmark.3dsx"))
        );
        assert!(matches!(s.get(2), Some(Step::Task(_))));
    }
}

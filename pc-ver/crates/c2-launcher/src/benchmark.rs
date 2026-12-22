//! The benchmark installs: one pack in its own folder, with the marker that
//! makes the app offer its fixed test run. The 3DS's (docs/3DS.md,
//! Benchmark) is shared by the launcher and `c2-3ds-builder --benchmark`,
//! and takes the original game or a pack already cooked (with mods or a
//! recipe); the Wii U's (wiiu-ver/perf-probe/README.md) is
//! `c2-wiiu-builder --benchmark`, of the original game only.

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

/// What the 3DS benchmark runs.
pub enum Source<'a> {
    /// The original game, with nothing added, cooked here.
    Game(&'a Path),
    /// A pack `c2-cook` already made, copied as it is; `cook` is not run.
    Pack(&'a Path),
}

/// Cooks or copies the source's pack, copies the app and writes the marker.
pub fn steps(cook: PathBuf, app: PathBuf, source: Source, sd: &Path, target: Target) -> Vec<Step> {
    let dir = folder(sd);
    let pack = dir.join("c2rs.c2pk");
    let (make, marker) = match source {
        Source::Game(game) => (
            Step::Run {
                program: cook,
                args: vec![
                    "--game".into(),
                    game.display().to_string(),
                    "--target".into(),
                    target.arg().into(),
                    "--out".into(),
                    pack.display().to_string(),
                ],
            },
            "source = vanilla\n".into(),
        ),
        Source::Pack(from) => {
            // The name alone: the results must not carry the PC's folders.
            let name = from.file_stem().unwrap_or_default().to_string_lossy();
            let marker = format!("source = pack\nname = {name}\n");
            let copy = Step::Copy {
                from: from.to_path_buf(),
                to: pack,
            };
            (copy, marker)
        }
    };
    vec![
        make,
        Step::Copy {
            from: app,
            to: dir.join(format!("{NAME}.3dsx")),
        },
        write_marker(dir.join(MARKER), marker),
    ]
}

fn write_marker(marker: PathBuf, source: String) -> Step {
    Step::Task(Box::new(move |_| {
        std::fs::write(&marker, format!("c2rs benchmark install\n{source}"))
            .map_err(|e| format!("writing {}: {e}", marker.display()))
    }))
}

/// The step that makes the Wii U install in `dir` a benchmark.
pub fn wiiu_marker(dir: &Path) -> Step {
    write_marker(dir.join(MARKER), String::new())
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
            Source::Game(Path::new("game")),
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

    #[test]
    fn a_cooked_pack_is_copied_not_cooked() {
        let s = steps(
            PathBuf::new(),
            "c2-3ds.3dsx".into(),
            Source::Pack(Path::new("packs/modded.c2pk")),
            Path::new("sd"),
            Target::Old,
        );
        let pack = folder(Path::new("sd")).join("c2rs.c2pk");
        assert!(matches!(s.first(), Some(Step::Copy { to, .. }) if *to == pack));
        assert_eq!(s.len(), 3);
    }
}

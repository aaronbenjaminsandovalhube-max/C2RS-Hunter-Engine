//! The 3DS benchmark install: the original game only, in its own folder,
//! with the marker that makes the app offer its fixed test run
//! (docs/3DS.md, Benchmark). Shared by the launcher and
//! `c2-3ds-builder --benchmark`.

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
        Step::Task(Box::new(move |_| {
            std::fs::write(&marker, "c2rs benchmark install\n")
                .map_err(|e| format!("writing {}: {e}", marker.display()))
        })),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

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

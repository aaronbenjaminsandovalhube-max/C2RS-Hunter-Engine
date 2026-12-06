//! `c2-pc regress` and the player's saves.

use std::path::Path;
use std::process::Command;

use crate::test_support::{original_game, Scratch};

/// Names the scratch folder in the child process of the tests below.
const CHILD: &str = "C2_TEST_REGRESS_PROFILE";

/// Runs the test `name` again in a child process whose user data folder (on
/// every platform) is `root/user`, with `root` named in [`CHILD`]. The data
/// folder is process-wide and set once, and the child's code runs the real
/// paths, not the per-thread test seam.
fn in_child_process(name: &str, root: &Path) {
    let (_, module) = module_path!().split_once("::").unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg(format!("{module}::{name}"))
        .env(CHILD, root)
        // Every platform's base of the user data folder.
        .env("XDG_DATA_HOME", root.join("user"))
        .env("APPDATA", root.join("user"))
        .env("HOME", root.join("user"))
        .status()
        .unwrap();
    assert!(status.success());
    assert!(
        root.join("child-ran").exists(),
        "the child test did not run"
    );
}

/// `root/game` with a hunter's save in it.
fn game_with_a_save(root: &Path) {
    std::fs::create_dir_all(root.join("game")).unwrap();
    let save = c2_core::profile::new_player("resident", 0, 1234);
    std::fs::write(
        root.join("game/trophy00.sav"),
        c2_formats::sav::write(&save),
    )
    .unwrap();
}

#[test]
fn a_regression_run_neither_imports_nor_writes_the_users_saves() {
    if let Some(root) = std::env::var_os(CHILD) {
        child(Path::new(&root));
        return;
    }
    let root = Scratch::new("regress-profile");
    game_with_a_save(root.path());
    in_child_process(
        "a_regression_run_neither_imports_nor_writes_the_users_saves",
        root.path(),
    );
    assert!(
        !root.path().join("user").exists(),
        "the user data folder was written"
    );
}

/// The other way round, so the test above is not passing for want of an
/// import: a direct launch copies the game's saves into the user's data
/// folder the first time.
#[test]
fn a_first_run_imports_the_games_saves_into_the_users_data_folder() {
    if let Some(root) = std::env::var_os(CHILD) {
        let root = Path::new(&root);
        let game = root.join("game");
        let players = crate::save::players(&game);
        assert_eq!(players.len(), 1);
        assert_eq!(players[0].score, 1234);
        let kept = crate::save::slot_path(0);
        assert!(kept.starts_with(root.join("user")), "{}", kept.display());
        assert!(kept.is_file(), "the save was copied");
        std::fs::write(root.join("child-ran"), "").unwrap();
        return;
    }
    let root = Scratch::new("first-run-import");
    game_with_a_save(root.path());
    in_child_process(
        "a_first_run_imports_the_games_saves_into_the_users_data_folder",
        root.path(),
    );
}

fn child(root: &Path) {
    let out = root.join("run");
    // The scenario does not exist: the run stops there, already isolated.
    let result = super::run(&super::Args {
        scenario: "/nonexistent/scenario.toml",
        game_id: "c2",
        game: "/nonexistent",
        out: out.to_str().unwrap(),
        size: "960x540",
        inject: None,
    });
    assert!(result.is_err());
    let game = root.join("game");
    assert!(crate::save::players(&game).is_empty());
    assert_eq!(crate::save::load(&game, 0).score, 0);
    assert_eq!(crate::save::data_dir(), out.join("data"));
    // Nothing of the run's goes to the folders a player's own would.
    assert!(crate::save::recovery::places()
        .iter()
        .all(|p| p.starts_with(out.join("data"))));
    std::fs::write(root.join("child-ran"), "").unwrap();
}

/// Names the output folder in the child processes of the test below.
const REPEAT: &str = "C2_TEST_REGRESS_REPEAT";

/// Two render passes of one scenario draw the same pictures. Animation time
/// taken from the wall clock made water, sky and scenery differ every run.
#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR; set up as data/render-repeat"]
fn render_passes_repeat_picture_for_picture() {
    let Some(game) = original_game("render_passes_repeat_picture_for_picture") else {
        return;
    };
    if let Some(out) = std::env::var_os(REPEAT) {
        super::run(&super::Args {
            scenario: concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../c2-regress/scenarios/vanilla_map2_four_dinos.toml"
            ),
            game_id: "c2",
            game: game.to_str().unwrap(),
            out: out.to_str().unwrap(),
            size: "320x180",
            inject: None,
        })
        .unwrap();
        return;
    }
    let scratch = Scratch::new("regress-repeat");
    let root = scratch.path().to_path_buf();
    let (_, module) = module_path!().split_once("::").unwrap();
    let pictures = ["first", "second"].map(|name| {
        let out = root.join(name);
        // A process each: the data folder is set once per process.
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--ignored"])
            .arg(format!(
                "{module}::render_passes_repeat_picture_for_picture"
            ))
            .env(REPEAT, &out)
            .status()
            .unwrap();
        assert!(status.success());
        let mut shots: Vec<_> = std::fs::read_dir(out.join("screenshots"))
            .unwrap()
            .map(|e| {
                let path = e.unwrap().path();
                (
                    path.file_name().unwrap().to_owned(),
                    std::fs::read(path).unwrap(),
                )
            })
            .collect();
        shots.sort();
        shots
    });
    assert!(pictures[0].len() > 20, "too few pictures");
    assert_eq!(pictures[0].len(), pictures[1].len());
    let differing: Vec<_> = pictures[0]
        .iter()
        .zip(&pictures[1])
        .filter(|(a, b)| a != b)
        .map(|(a, _)| a.0.clone())
        .collect();
    assert!(differing.is_empty(), "pictures differ: {differing:?}");
}

//! `c2-pc regress` and the player's saves.

use std::path::Path;
use std::process::Command;

/// Names the scratch folder in the child process of the test below.
const CHILD: &str = "C2_TEST_REGRESS_PROFILE";

/// The data folder is process-wide and set once, so the run is made in a
/// child process whose user data folder is an empty scratch one.
#[test]
fn a_regression_run_neither_imports_nor_writes_the_users_saves() {
    if let Some(root) = std::env::var_os(CHILD) {
        child(Path::new(&root));
        return;
    }
    let root = std::env::temp_dir().join(format!("c2-regress-profile-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("game")).unwrap();
    let save = c2_core::profile::new_player("resident", 0, 1234);
    std::fs::write(
        root.join("game/trophy00.sav"),
        c2_formats::sav::write(&save),
    )
    .unwrap();
    let (_, module) = module_path!().split_once("::").unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg(format!(
            "{module}::a_regression_run_neither_imports_nor_writes_the_users_saves"
        ))
        .env(CHILD, &root)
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
    assert!(
        !root.join("user").exists(),
        "the user data folder was written"
    );
    std::fs::remove_dir_all(&root).unwrap();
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
    std::fs::write(root.join("child-ran"), "").unwrap();
}

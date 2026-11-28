//! The `c2-regress` command line: exit codes and failure handling without
//! game data, and (when `C2_ORIGINAL_DIR` names a Carnivores 2 install,
//! the folder holding `HUNTDAT/`) a headless run of the canonical scenario.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_c2-regress"))
}

fn scenario() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/vanilla_map2_four_dinos.toml")
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("c2-regress-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    // Checked by the tests that use it.
    let _ = std::fs::create_dir_all(&d);
    d
}

#[test]
fn lists_games_and_their_status() {
    let o = bin()
        .args(["list", "--scenario"])
        .arg(scenario())
        .output()
        .unwrap();
    assert!(o.status.success());
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(text.contains("vanilla_map2_four_dinos v3"));
    assert!(text.contains("c1") && text.contains("Unsupported"));
    assert!(text.contains("fallen-kings") && text.contains("Planned"));
}

/// A binary run from another checkout (an older build, kept while the tree
/// moves on) still records the commit it was built from.
#[test]
fn build_info_names_the_binarys_commit_not_the_checkouts() {
    let repo = tmp("other-checkout");
    let git = |args: &[&str]| {
        let o = Command::new("git")
            .current_dir(&repo)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .args([
                "-c",
                "user.name=test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/nonexistent",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "git {args:?}");
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "unrelated"]);
    let head = git(&["rev-parse", "--short=12", "HEAD"]);

    let o = bin()
        .arg("build-info")
        .current_dir(&repo)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["checkout"]["commit"], head.as_str());
    assert_eq!(v["checkout"]["dirty"], false);
    let built = c2_regress::output::ENGINE_COMMIT;
    if built == "unknown" {
        assert!(v["build"]["commit"].is_null());
    } else {
        assert_eq!(v["build"]["commit"], built[..12]);
        assert_ne!(v["build"]["commit"], head.as_str());
    }
    let binary = std::fs::read(env!("CARGO_BIN_EXE_c2-regress")).unwrap();
    let hash = c2_mods::recipe::hex_lower(&<sha2::Sha256 as sha2::Digest>::digest(binary));
    assert_eq!(v["build"]["binary_sha256"], hash.as_str());
    std::fs::remove_dir_all(&repo).unwrap();
}

#[test]
fn unsupported_games_are_reported_not_run() {
    for game in ["c1", "fallen-kings"] {
        let o = bin()
            .args(["run", "--scenario"])
            .arg(scenario())
            .args(["--game-id", game, "--game", "/nonexistent", "--no-render"])
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(3), "{game}");
    }
}

#[test]
fn missing_assets_and_bad_input_are_errors() {
    let out = tmp("missing");
    let empty = tmp("empty-game");
    let o = bin()
        .args(["run", "--scenario"])
        .arg(scenario())
        .args(["--game-id", "c2", "--no-render", "--game"])
        .arg(&empty)
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("no HUNTDAT folder found"));

    // A folder with HUNTDAT but no _RES.TXT gets the _RES.TXT diagnostic.
    let partial = out.join("partial-game");
    std::fs::create_dir_all(partial.join("HUNTDAT")).unwrap();
    let o = bin()
        .args(["run", "--scenario"])
        .arg(scenario())
        .args(["--game-id", "c2", "--no-render", "--game"])
        .arg(&partial)
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("_RES.TXT"));

    let bad = out.join("bad.toml");
    std::fs::write(&bad, "[scenario]\nid = 1\n").unwrap();
    let o = bin()
        .args(["run", "--scenario"])
        .arg(&bad)
        .args(["--game-id", "c2", "--game", "/x", "--no-render"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));

    let o = bin()
        .args(["compare", "/nope/a", "/nope/b"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let o = bin().arg("frobnicate").output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    std::fs::remove_dir_all(&out).unwrap();
    std::fs::remove_dir_all(&empty).unwrap();
}

/// Needs a local Carnivores 2 install; skipped (passes) without one.
#[test]
fn canonical_scenario_runs_headless_on_carnivores_2() {
    let Ok(game) = std::env::var("C2_ORIGINAL_DIR") else {
        return;
    };
    let out = tmp("c2");
    let o = bin()
        .args(["run", "--scenario"])
        .arg(scenario())
        .args([
            "--game-id",
            "c2",
            "--no-render",
            "--repeat",
            "2",
            "--game",
            &game,
        ])
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    let runs: Vec<_> = std::fs::read_dir(out.join("vanilla_map2_four_dinos/c2"))
        .unwrap()
        .flatten()
        .flat_map(|p| std::fs::read_dir(p.path()).unwrap().flatten())
        .collect();
    assert_eq!(runs.len(), 1);
    let dir = runs[0].path();
    let m: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("metrics.json")).unwrap()).unwrap();
    assert_eq!(m["result"], "passed");
    assert_eq!(m["functional"]["weapons_fired_once"], 6);
    assert_eq!(m["functional"]["animals_end"], 4);
    assert_eq!(m["determinism"]["identical"], true);
    for f in [
        "manifest.json",
        "events.jsonl",
        "tick_times.csv",
        "engine.log",
        "report.html",
    ] {
        assert!(dir.join(f).exists(), "{f}");
    }
    std::fs::remove_dir_all(&out).unwrap();
}

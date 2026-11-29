//! The `c2test` command line on the checkout's catalog, without game files.
// Helpers outside the test functions may panic as the tests do.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// `c2test` with a home folder of its own, so no real configuration is read.
fn run(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_c2test"))
        .args(args)
        .current_dir(repo())
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("APPDATA", home.join("appdata"))
        .output()
        .unwrap()
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("c2test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn text(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)
}

#[test]
fn list_filters_and_refuses_unknown_filters() {
    let home = tmp("list");
    let o = run(&home, &["list"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("scenario/vanilla_map2_four_dinos/c2/original"));
    let o = run(&home, &["list", "--platform", "original-wine", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(v
        .as_array()
        .is_some_and(|a| !a.is_empty() && a.iter().all(|t| t["platforms"][0] == "original-wine")));
    for bad in [
        &["list", "--platform", "ps2"][..],
        &["list", "--category", "units"],
        &["list", "--catagory", "unit"],
        &["list", "--platform"],
        &["list", "extra"],
        &["doctor", "--category", "unit"],
        &["run"],
        &[],
    ] {
        assert_eq!(run(&home, bad).status.code(), Some(2), "{bad:?}");
    }
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn doctor_without_a_configuration_blocks_the_asset_tests() {
    let home = tmp("doctor");
    let o = run(&home, &["doctor", "--json"]);
    assert_eq!(o.status.code(), Some(0), "{}", text(&o));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let parity = v["tests"]
        .as_array()
        .and_then(|a| a.iter().find(|t| t["id"] == "data/format-parity"))
        .unwrap();
    assert_eq!(parity["state"], "blocked");
    // Looking writes nothing, not even a configuration folder.
    assert_eq!(std::fs::read_dir(&home).unwrap().count(), 0);
    let o = run(&home, &["doctor", "--config", "/nonexistent/config.toml"]);
    assert_eq!(o.status.code(), Some(2));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn an_imported_configuration_is_checked_and_never_overwritten() {
    let home = tmp("import");
    let audit = home.join("audit.toml");
    std::fs::write(&audit, "[[game]]\nid = \"c2\"\npath = \"no/such/game\"\n").unwrap();
    let out = home.join("config.toml");
    let import = [
        "import-audit",
        audit.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ];
    let o = run(&home, &import);
    assert!(o.status.success(), "{}", text(&o));
    let written = std::fs::read_to_string(&out).unwrap();
    assert!(written.contains("{repo}/no/such/game"), "{written}");
    let o = run(&home, &import);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    assert_eq!(std::fs::read_to_string(&out).unwrap(), written);
    // The configured folder is not there: doctor says so and exits 1.
    let o = run(&home, &["doctor", "--config", out.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1), "{}", text(&o));
    assert!(text(&o).contains("game c2"));
    std::fs::remove_dir_all(&home).unwrap();
}

/// A checkout with two tests that run a shell: one passes, one fails.
#[cfg(target_os = "linux")]
#[test]
fn run_show_history_and_gc_work_from_the_command_line() {
    let home = tmp("run");
    let checkout = home.join("checkout");
    let catalog = checkout.join("pc-ver/crates/c2-testkit/catalog");
    std::fs::create_dir_all(&catalog).unwrap();
    std::fs::create_dir_all(checkout.join("pc-ver/crates/c2-regress/scenarios")).unwrap();
    let entry = |id: &str, script: &str| {
        format!(
            "[[test]]\nid = \"{id}\"\nname = \"{id}\"\ndescription = \"d\"\ncategory = \"unit\"\n\
             adapter = \"command\"\nplatforms = [\"pc-linux\"]\n[test.run]\n\
             args = [\"sh\", \"-c\", \"{script}\"]\n"
        )
    };
    let later = entry("later", "true").replace("[test.run]", "planned = \"later\"\n[test.run]");
    let text_catalog = format!(
        "schema = 1\n{}{}{later}",
        entry("good", "echo fine"),
        entry("bad", "exit 4"),
    );
    std::fs::write(catalog.join("t.toml"), text_catalog).unwrap();
    let store = home.join("store");
    let with = |args: &[&str]| {
        let mut all = args.to_vec();
        all.extend([
            "--repo",
            checkout.to_str().unwrap(),
            "--store",
            store.to_str().unwrap(),
        ]);
        run(&home, &all)
    };
    let code = |args: &[&str], expected: i32| {
        let o = with(args);
        assert_eq!(o.status.code(), Some(expected), "{args:?}: {}", text(&o));
        text(&o)
    };
    assert!(code(&["run", "--all", "--dry-run"], 0).contains("3 tests would run"));
    assert!(!store.exists());
    code(&["show"], 2);
    code(&["run", "good", "--all", "--catagory", "unit"], 2);
    assert!(code(&["run", "good"], 0).contains("1 pass"));
    // A failure is 1; nothing run, though nothing failed, is 3.
    assert!(code(&["run", "--all"], 1).contains("exit code 4"));
    code(&["run", "later"], 3);
    let shown = code(&["show", "latest"], 0);
    assert!(
        shown.contains("planned: later") && shown.contains("finished"),
        "{shown}"
    );
    let history = code(&["history", "--test", "bad"], 0);
    assert_eq!(history.lines().count(), 1, "{history}");
    assert!(code(&["cancel"], 2).contains("has finished"));
    // A record left partial by a run that is gone cannot be cancelled.
    let latest = std::fs::read_dir(store.join("sessions"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .max()
        .unwrap()
        .join("session.json");
    let record = std::fs::read_to_string(&latest).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&record).unwrap();
    value["finished_utc"] = serde_json::Value::Null;
    std::fs::write(&latest, value.to_string()).unwrap();
    assert!(code(&["cancel"], 2).contains("no run is in progress"));
    std::fs::write(&latest, record).unwrap();
    code(&["pin", "latest"], 0);
    assert!(code(&["history", "--limit", "1"], 0).contains("pinned"));
    assert!(code(&["gc"], 0).contains("Nothing was changed"));
    code(&["gc", "--apply"], 0);
    std::fs::remove_dir_all(&home).unwrap();
}

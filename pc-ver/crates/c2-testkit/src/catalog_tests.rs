//! Synthetic catalogs in a made-up checkout.

use std::path::PathBuf;

use super::*;

struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("c2-catalog-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(DIR)).unwrap();
        std::fs::create_dir_all(root.join(scenarios::DIR)).unwrap();
        Self(root)
    }

    fn file(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(DIR).join(name), text).unwrap();
    }

    fn refused(&self) -> String {
        Catalog::load(&self.0).unwrap_err().to_string()
    }
}

const GOOD: &str = r#"
schema = 1
[[test]]
id = "a"
name = "A"
description = "d"
category = "unit"
adapter = "cargo"
platforms = ["pc-linux"]
"#;

#[test]
fn a_catalog_loads_every_file() {
    let repo = Repo::new("load");
    repo.file("one.toml", GOOD);
    repo.file("two.toml", &GOOD.replace("\"a\"", "\"b\""));
    repo.file("notes.txt", "not a catalog");
    let c = Catalog::load(&repo.0).unwrap();
    let ids: Vec<&str> = c.tests.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
    assert!(c.get("b").is_some() && c.get("c").is_none());
}

#[test]
fn an_id_is_used_once() {
    let repo = Repo::new("twice");
    repo.file("one.toml", GOOD);
    repo.file("two.toml", GOOD);
    let e = repo.refused();
    assert!(e.contains("two.toml") && e.contains("one.toml"), "{e}");
}

#[test]
fn unknown_keys_names_and_versions_are_refused() {
    let repo = Repo::new("unknown");
    for (text, named) in [
        (format!("{GOOD}timeout = 5\n"), "timeout"),
        (format!("{GOOD}[test.requires]\ngame = [\"c2\"]\n"), "game"),
        (format!("{GOOD}[test.run]\nargv = []\n"), "argv"),
        (
            format!("{GOOD}[test.requires]\ntools = [\"wien\"]\n"),
            "wien",
        ),
        (
            format!("{GOOD}[test.requires]\ndata = [\"pack\"]\n"),
            "pack",
        ),
        (GOOD.replace("pc-linux", "pc-linus"), "pc-linus"),
        (GOOD.replace("schema = 1", "schema = 2"), "schema 2"),
        (GOOD.replace("schema = 1", "schema = 1\nextra = 1"), "extra"),
    ] {
        repo.file("one.toml", &text);
        let e = repo.refused();
        assert!(e.contains(named), "{named}: {e}");
    }
}

#[test]
fn entries_that_cannot_work_are_refused() {
    let repo = Repo::new("invalid");
    let with = |extra: &str| format!("{GOOD}{extra}");
    for (text, why) in [
        (GOOD.replace("\"a\"", "\"A b\""), "id"),
        (GOOD.replace("\"d\"", "\" \""), "description"),
        (GOOD.replace("[\"pc-linux\"]", "[]"), "no platform"),
        (
            GOOD.replace("[\"pc-linux\"]", "[\"pc-linux\", \"pc-linux\"]"),
            "twice",
        ),
        (with("planned = \"x\"\nunsupported = \"y\"\n"), "both"),
        (with("timeout_seconds = 0\n"), "0 seconds"),
        (with("[test.requires]\nhardware = true\n"), "hardware"),
        (with("[test.run]\ndir = \"nowhere\"\n"), "nowhere"),
        (with("[test.run]\ndir = \"../x\"\n"), "../x"),
        (with("[test.requires]\nrepo = [\"/etc\"]\n"), "/etc"),
        // A placeholder whose requirement is not declared would run without it.
        (
            with("[test.run]\nenv = { X = \"{game:c2}/HUNTDAT\" }\n"),
            "game:c2",
        ),
        (
            with("[test.run]\nargs = [\"{data:games_dir}\"]\n"),
            "data:games_dir",
        ),
        (with("[test.run]\nargs = [\"{home}\"]\n"), "home"),
        (with("[test.run]\nargs = [\"{repo\"]\n"), "brace"),
        (with("[test.run]\nargs = [\"a}b\"]\n"), "brace"),
    ] {
        repo.file("one.toml", &text);
        let e = repo.refused();
        assert!(e.contains(why), "{why}: {e}");
    }
}

#[test]
fn declared_placeholders_are_accepted() {
    let repo = Repo::new("placeholders");
    repo.file(
        "one.toml",
        &format!(
            "{GOOD}[test.run]\nargs = [\"{{repo}}/a\", \"{{run}}\", \"{{game:c2}}\", \
             \"{{bin}}\", \"{{repeat}}\", \"{{size}}\", \"{{shared:c2}}\", \
             \"{{data:games_dir}}\"]\n[test.requires]\ngames = [\"c2\"]\ndata = [\"games_dir\"]\n"
        ),
    );
    Catalog::load(&repo.0).unwrap();
}

const SCENARIO: &str = r#"
[scenario]
id = "walk"
version = 2
seed = 1
warmup_ticks = 1
settle_ticks = 1
timeout_ticks = 1
[view]
yaw_deg = 0.0
pitch_deg = 0.0
[anchor]
distance = 1.0
bearing_deg = 0.0
fire_clearance_deg = 0.0
offsets = [[0.0, 0.0]]
[[game]]
id = "c2"
name = "Two"
status = "supported"
area = "AREA1"
species = ["ai:10"]
[[game]]
id = "c1"
name = "One"
status = "unsupported"
reason = "no loader"
[[game]]
id = "fk"
name = "FK"
status = "planned"
"#;

#[test]
fn scenario_files_make_one_entry_per_game() {
    let repo = Repo::new("scenarios");
    std::fs::write(repo.0.join(scenarios::DIR).join("walk.toml"), SCENARIO).unwrap();
    // Scenario entries need the builds, which are entries too.
    let build = |id: &str| {
        GOOD.replace("schema = 1", "")
            .replace("\"a\"", &format!("\"{id}\""))
    };
    let builds = format!("{}{}", build("build/engines"), build("build/original-hook"));
    repo.file("s.toml", "schema = 1\n[original]\nwalk = [\"c2\"]\n");
    let missing = repo.refused();
    assert!(missing.contains("build/engines"), "{missing}");
    repo.file(
        "s.toml",
        &format!("schema = 1\n[original]\nwalk = [\"c2\"]\n{builds}"),
    );
    let c = Catalog::load(&repo.0).unwrap();
    let ids: Vec<&str> = c.tests.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "build/engines",
            "build/original-hook",
            "scenario/walk/c2",
            "scenario/walk/c2/original",
            "scenario/walk/c1",
            "scenario/walk/fk"
        ]
    );
    let ours = c.get("scenario/walk/c2").unwrap();
    assert_eq!(ours.requires.games, ["c2"]);
    assert!(ours.requires.gpu);
    assert_eq!(ours.needs, ["build/engines"]);
    assert!(ours.run.args.iter().any(|a| a == "{bin}/c2-pc"));
    let original = c.get("scenario/walk/c2/original").unwrap();
    assert!(original.requires.tools.contains(&Tool::Wine));
    assert_eq!(original.needs, ["build/engines", "build/original-hook"]);
    let after = |flag: &str| {
        let args = &original.run.args;
        args.windows(2)
            .find(|w| w[0] == flag)
            .map(|w| w[1].as_str())
    };
    assert_eq!(after("--engine"), Some("original"));
    assert_eq!(after("--work"), Some("{shared:c2}"));
    assert_eq!(after("--hook-dir"), Some("{dep:build/original-hook}"));
    assert_eq!(after("--out"), Some("{run}"));
    let c1 = c.get("scenario/walk/c1").unwrap();
    assert_eq!(c1.unsupported.as_deref(), Some("no loader"));
    assert!(c.get("scenario/walk/fk").unwrap().planned.is_some());

    for (original, why) in [
        ("walk = [\"c1\"]", "not supported"),
        ("walk = [\"ice-age\"]", "ice-age"),
        ("run = [\"c2\"]", "no such scenario"),
    ] {
        repo.file(
            "s.toml",
            &format!("schema = 1\n[original]\n{original}\n{builds}"),
        );
        let e = repo.refused();
        assert!(e.contains(why), "{why}: {e}");
    }
}

//! The checkout's own catalog. These keep it truthful as tests are added: a
//! test that reads game files or is ignored needs an entry that says so.
// Helpers outside the test functions may panic as the tests do.
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use c2_testkit::catalog::{Adapter, Catalog};
use c2_testkit::config::Config;
use c2_testkit::doctor::{Availability, Doctor};
use c2_testkit::host::System;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn catalog() -> Catalog {
    Catalog::load(&repo()).unwrap_or_else(|e| panic!("{e}"))
}

/// The Rust sources of the workspaces' crates, from the repository root.
fn sources() -> Vec<(String, String)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for path in entries.flatten().map(|e| e.path()) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if path.is_dir() {
                // Not this crate: its tests write such code as examples.
                if !["target", "c2-testkit"].contains(&name.as_ref()) && !name.starts_with('(') {
                    walk(root, &path, out);
                }
            } else if name.ends_with(".rs") {
                let relative = path.strip_prefix(root).unwrap();
                let relative = relative.to_string_lossy().replace('\\', "/");
                out.push((relative, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let root = repo();
    let mut out = Vec::new();
    for dir in ["pc-ver/crates", "3ds-ver", "android-ver"] {
        walk(&root, &root.join(dir), &mut out);
    }
    assert!(out.len() > 100, "the sources were not found");
    out
}

fn test_code(path: &str) -> bool {
    path.contains("/tests/") || path.ends_with("_tests.rs")
}

/// Variables a test reads that decide nothing about whether it runs: extra
/// output, report-only switches and options.
const OPTIONS: [&str; 23] = [
    "C2_3DS_SHOTS",
    "C2_COOK_BIN",
    "C2_COOK_BIN_BEFORE",
    "C2_CTX_BASELINE",
    "C2_CTX_DUMP",
    // Rewrites the pinned model-texture table from the local files.
    "C2_BLESS_MODEL_TEXTURES",
    // A local Fallen Kings HUNTDAT copy, and folders the menu tests dump art into.
    "C2_FK_HUNTDAT",
    "C2_INCOMPATIBLE_DUMP",
    "C2_MORE_DUMP",
    // Makes a missing game a failure instead of a skip.
    "C2_REQUIRE_GAME",
    "C2_KEEP_BUILT",
    "C2_MENU_FONT",
    "C2_MENU_SHOTS",
    "C2_PARITY_ONLY",
    "C2_PARITY_GAMES",
    "C2_PARITY_TARGETS",
    "C2_PROBE_DUMP",
    "C2_PROBE_REPORT_ONLY",
    // Set by a test for its own child process.
    "C2_TEST_MENU_LISTING",
    "C2_TEST_REGRESS_PROFILE",
    "C2_TEST_REGRESS_REPEAT",
    // Set by a test for its own child process.
    "C2_TEST_MENU_WIDE_WEAPONS",
    // Set by the real-data report (`--require`).
    "C2_REQUIRE_REAL_DATA",
];

#[test]
fn every_variable_a_test_needs_has_a_catalog_entry() {
    let declared: BTreeSet<String> = catalog()
        .tests
        .iter()
        .flat_map(|t| t.run.env.keys().cloned())
        .collect();
    let mut unknown = BTreeMap::new();
    for (path, text) in sources().iter().filter(|(p, _)| test_code(p)) {
        // String literals that are such a name and nothing else.
        for literal in text.split('"').skip(1) {
            let named = (literal.starts_with("C2_") || literal.starts_with("C2RS_"))
                && literal
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
            // Build-time variables are cargo's, not a computer's.
            if named
                && !declared.contains(literal)
                && !OPTIONS.contains(&literal)
                && !["C2_ENGINE_COMMIT", "C2RS_ICON"].contains(&literal)
            {
                unknown.insert(literal.to_string(), path.clone());
            }
        }
    }
    assert!(
        unknown.is_empty(),
        "tests read variables no catalog entry sets (add an entry in catalog/data.toml, \
         or list an option here): {unknown:?}"
    );
}

#[test]
fn every_crate_with_ignored_tests_has_an_entry_that_runs_them() {
    let catalog = catalog();
    let run: Vec<&Vec<String>> = catalog
        .tests
        .iter()
        .map(|t| &t.run.args)
        .filter(|a| a.iter().any(|x| x == "--ignored"))
        .collect();
    let mut missing = BTreeSet::new();
    for (path, text) in sources() {
        if !text.lines().any(|l| l.trim_start().starts_with("#[ignore")) {
            continue;
        }
        let parts: Vec<&str> = path.split('/').collect();
        let package = if parts[0] == "pc-ver" {
            parts[2]
        } else {
            parts[1]
        };
        // An integration test file must be named; a unit test is in the
        // library.
        let file = path
            .split_once("/tests/")
            .filter(|(before, rest)| !before.contains("/src") && !rest.contains('/'))
            .map(|(_, rest)| rest.trim_end_matches(".rs"));
        let covered = run.iter().any(|a| {
            let after = |flag: &str| -> Vec<&str> {
                a.windows(2)
                    .filter(|w| w[0] == flag)
                    .map(|w| w[1].as_str())
                    .collect()
            };
            let targets = after("--test");
            after("-p").contains(&package)
                && match file {
                    Some(f) => targets.is_empty() || targets.contains(&f),
                    None => targets.is_empty(),
                }
        });
        if !covered {
            missing.insert(path);
        }
    }
    assert!(
        missing.is_empty(),
        "no entry runs the ignored tests of {missing:?}"
    );
}

/// `--test NAME` of a cargo entry must be a file of that package.
#[test]
fn cargo_entries_name_test_files_that_exist() {
    let root = repo();
    for t in catalog()
        .tests
        .iter()
        .filter(|t| t.adapter == Adapter::Cargo)
    {
        let args = &t.run.args;
        let Some(package) = args.windows(2).find(|w| w[0] == "-p").map(|w| &w[1]) else {
            continue;
        };
        let dir = match t.run.dir.as_deref() {
            Some("3ds-ver") => root.join("3ds-ver").join(package),
            _ => root.join("pc-ver/crates").join(package),
        };
        assert!(dir.is_dir(), "{}: no package {package}", t.id);
        for w in args.windows(2).filter(|w| w[0] == "--test") {
            let file = dir.join("tests").join(format!("{}.rs", w[1]));
            assert!(file.is_file(), "{}: no test file {}", t.id, w[1]);
        }
    }
}

#[test]
fn the_scripts_entries_name_exist() {
    let root = repo();
    for t in &catalog().tests {
        for a in &t.run.args {
            if a.starts_with("tools/") || a.starts_with("android-ver/") {
                assert!(root.join(a).is_file(), "{}: no {a}", t.id);
            }
        }
    }
}

/// On a computer with no configuration, nothing that reads your files may
/// show as ready: most of those tests would pass without running.
#[test]
fn without_a_configuration_no_asset_test_is_ready() {
    let catalog = catalog();
    let root = repo();
    let report = Doctor {
        config: &Config::default(),
        repo: &root,
        host: &System,
        visible: false,
    }
    .check(&catalog);
    assert_eq!(report.tests.len(), catalog.tests.len());
    assert!(report.problems.is_empty());
    for (t, checked) in catalog.tests.iter().zip(&report.tests) {
        assert_eq!(t.id, checked.id);
        if !t.requires.games.is_empty() || !t.requires.data.is_empty() || t.requires.hardware {
            assert_ne!(checked.availability, Availability::Ready, "{}", t.id);
        }
        if !t.run.env.is_empty() {
            assert!(
                !t.requires.games.is_empty()
                    || !t.requires.data.is_empty()
                    || !t.requires.repo.is_empty(),
                "{} sets a variable and requires nothing behind it",
                t.id
            );
        }
    }
}

//! The runner on made-up tests that run a shell: no game files, GPU or Wine.
//! Mirrors the cases of the Python audit's tests.
#![cfg(target_os = "linux")]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use super::*;
use crate::catalog::{Adapter, Catalog, Category, Requires, Run, Test};
use crate::config::Config;
use crate::host::System;
use crate::platform::Platform;
use crate::record::{ArtifactKind, Outcome, Session, TestResult, Verdict};
use crate::store::Store;

/// A made-up checkout with its store.
struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("c2-run-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn store(&self) -> Store {
        Store::new(self.0.join("store"))
    }

    fn run_with(
        &self,
        tests: Vec<Test>,
        config: &Config,
        observe: &mut dyn FnMut(Event),
    ) -> Result<Session, crate::Error> {
        let catalog = Catalog { tests };
        let selection = Selection {
            all: true,
            ..Default::default()
        };
        let queue = select(&catalog, &selection, "linux").unwrap();
        let store = self.store();
        Runner {
            repo: &self.0,
            config,
            host: &System,
            catalog: &catalog,
            store: &store,
            lock: &self.0.join("run.lock"),
            cancel: &AtomicBool::new(false),
            visible: false,
            keep_work: false,
        }
        .run(&queue, Some("synthetic"), observe)
    }

    /// Runs every test and returns the record read back from the store.
    fn run(&self, tests: Vec<Test>) -> Session {
        let session = self
            .run_with(tests, &Config::default(), &mut |_| {})
            .unwrap();
        let read = self.store().load(&session.id).unwrap();
        assert_eq!(read, session);
        read
    }

    fn log(&self, session: &Session, result: &TestResult) -> String {
        let dir = self.store().dir(&session.id).unwrap();
        let log = result
            .artifacts
            .iter()
            .find(|a| a.path.ends_with("/log.txt"))
            .unwrap();
        fs::read_to_string(dir.join(&log.path)).unwrap()
    }
}

/// A test running `script`, whose arguments are `{run}` and `{work}`.
fn sh(id: &str, script: &str) -> Test {
    Test {
        id: id.into(),
        name: id.into(),
        description: "d".into(),
        category: Category::Unit,
        adapter: Adapter::Command,
        platforms: vec![Platform::PcLinux],
        planned: None,
        unsupported: None,
        timeout_seconds: Some(60),
        needs: Vec::new(),
        outputs: Vec::new(),
        run: Run {
            args: ["sh", "-c", script, "sh", "{run}", "{work}"]
                .map(String::from)
                .to_vec(),
            ..Default::default()
        },
        requires: Requires::default(),
    }
}

fn needing(mut t: Test, needs: &[&str]) -> Test {
    t.needs = needs.iter().map(ToString::to_string).collect();
    t
}

fn ends(s: &Session) -> Vec<(&str, Outcome, Verdict)> {
    s.results
        .iter()
        .map(|r| (r.test.as_str(), r.outcome, r.verdict))
        .collect()
}

use Outcome::{Blocked, Cancelled, Completed, Crashed, InfrastructureError, TimedOut};
use Verdict::{Fail, Pass, Skipped, Unsupported};

#[test]
fn a_failure_does_not_stop_the_others_and_blocks_what_needs_it() {
    let dir = Dir::new("failure");
    let s = dir.run(vec![
        sh("build", "echo evidence; exit 7"),
        sh("later", "echo later"),
        needing(sh("capture", "true"), &["build"]),
        needing(sh("compare", "true"), &["capture"]),
    ]);
    assert_eq!(
        ends(&s),
        [
            ("build", Completed, Fail),
            ("later", Completed, Pass),
            ("capture", Blocked, Skipped),
            ("compare", Blocked, Skipped),
        ]
    );
    assert!(s.finished_utc.is_some() && s.running.is_none());
    assert_eq!(s.label.as_deref(), Some("synthetic"));
    assert_eq!(s.results[0].reason.as_deref(), Some("exit code 7"));
    assert!(dir.log(&s, &s.results[0]).contains("evidence"));
    assert!(s.results[2].reason.as_deref().unwrap().contains("build"));
    // What did not run left nothing.
    assert!(s.results[2].artifacts.is_empty());
    assert_eq!(s.results[0].definition_sha256.len(), 64);
}

#[test]
fn a_needed_test_runs_first_and_hands_over_its_folder() {
    let dir = Dir::new("needs");
    let mut reader = needing(sh("a-reader", "cat \"$3/value\""), &["z-writer"]);
    reader.run.args.push("{dep:z-writer}".into());
    let s = dir.run(vec![
        reader,
        sh("z-writer", "echo handed over > \"$1/value\""),
    ]);
    assert_eq!(
        ends(&s),
        [("z-writer", Completed, Pass), ("a-reader", Completed, Pass)]
    );
    assert!(dir.log(&s, &s.results[1]).contains("handed over"));
}

#[test]
fn a_timeout_and_a_crash_are_recorded_and_the_queue_goes_on() {
    let dir = Dir::new("timeout");
    let mut slow = sh("slow", "sleep 60");
    slow.timeout_seconds = Some(1);
    let s = dir.run(vec![
        slow,
        sh("crash", "kill -s KILL $$"),
        sh("next", "true"),
    ]);
    assert_eq!(
        ends(&s),
        [
            ("slow", TimedOut, Fail),
            ("crash", Crashed, Fail),
            ("next", Completed, Pass),
        ]
    );
    assert!(s.results[0].seconds < 30.0);
}

#[test]
fn a_cancel_request_stops_the_running_test_and_the_rest() {
    let dir = Dir::new("cancel");
    // What `c2test cancel` writes: a file in the session's folder.
    let s = dir.run(vec![
        sh("asked", "touch \"$1/../../../cancel\"; sleep 60"),
        sh("after", "true"),
    ]);
    assert_eq!(
        ends(&s),
        [("asked", Cancelled, Skipped), ("after", Cancelled, Skipped)]
    );
    assert!(s.results[0].seconds < 30.0);
}

#[test]
fn a_run_without_its_outputs_has_not_passed() {
    let dir = Dir::new("outputs");
    let mut made = sh("made", "echo '<html>' > \"$1/report.html\"");
    made.outputs = vec!["report.html".into()];
    let mut missing = sh("missing", "true");
    missing.outputs = vec!["report.html".into()];
    let s = dir.run(vec![made, missing]);
    assert_eq!(
        ends(&s),
        [("made", Completed, Pass), ("missing", Completed, Fail)]
    );
    assert_eq!(
        s.results[1].reason.as_deref(),
        Some("did not leave report.html")
    );
    let report = &s.results[0].artifacts[1];
    assert_eq!(report.kind, ArtifactKind::Report);
    assert_eq!(report.path, "runs/001-made/out/report.html");
    assert_eq!(report.sha256.len(), 64);
}

#[test]
fn only_an_infrastructure_error_is_tried_again_and_once() {
    let dir = Dir::new("retry");
    let mut absent = sh("absent", "");
    absent.run.args = vec!["no/such/program".into()];
    let s = dir.run(vec![absent, sh("failing", "exit 1")]);
    assert_eq!(
        ends(&s),
        [
            ("absent", InfrastructureError, Skipped),
            ("failing", Completed, Fail)
        ]
    );
    assert!(s.results[0]
        .retried
        .as_deref()
        .unwrap()
        .contains("no/such/program"));
    let logs: Vec<&str> = s.results[0]
        .artifacts
        .iter()
        .map(|a| a.path.as_str())
        .collect();
    assert_eq!(
        logs,
        [
            "runs/001-absent/log.txt",
            "runs/001-absent/log.attempt1.txt"
        ]
    );
    assert_eq!(s.results[1].retried, None);
}

#[test]
fn working_copies_are_removed_and_what_they_link_to_is_not() {
    let dir = Dir::new("work");
    let kept = dir.0.join("players-folder");
    fs::create_dir_all(&kept).unwrap();
    fs::write(kept.join("save"), "own").unwrap();
    let script = format!(
        "echo big > \"$2/copy\"; ln -s '{}' \"$2/link\"; echo kept > \"$1/result\"; exit 3",
        kept.display()
    );
    let s = dir.run(vec![sh("copies", &script)]);
    let run = dir.store().dir(&s.id).unwrap().join("runs/001-copies");
    assert!(!run.join("work").exists());
    assert!(run.join("out/result").is_file());
    assert_eq!(fs::read_to_string(kept.join("save")).unwrap(), "own");
}

#[test]
fn the_record_names_the_test_that_is_running() {
    let dir = Dir::new("partial");
    let store = dir.store();
    let mut seen = Vec::new();
    dir.run_with(vec![sh("only", "true")], &Config::default(), &mut |e| {
        if let Event::Starting { .. } = e {
            let id = store.resolve("latest").unwrap();
            seen.push(store.load(&id).unwrap());
        }
    })
    .unwrap();
    assert_eq!(seen[0].running.as_deref(), Some("only"));
    assert!(seen[0].finished_utc.is_none() && seen[0].results.is_empty());
}

#[test]
fn what_cannot_run_here_is_blocked_or_unsupported_never_passed() {
    let dir = Dir::new("blocked");
    let mut game = sh("game", "true");
    game.requires.games = vec!["c2".into()];
    let mut planned = sh("planned", "true");
    planned.planned = Some("later".into());
    let mut capture = sh("capture", "true");
    capture.adapter = Adapter::SceneReview;
    let s = dir.run(vec![game, planned, capture]);
    assert_eq!(
        ends(&s),
        [
            ("game", Blocked, Skipped),
            ("planned", Blocked, Unsupported),
            ("capture", Blocked, Unsupported),
        ]
    );
    assert!(s.results[0]
        .reason
        .as_deref()
        .unwrap()
        .contains("game c2 is not configured"));
}

#[test]
fn a_game_test_records_the_content_it_read() {
    let dir = Dir::new("content");
    let huntdat = dir.0.join("game/HUNTDAT");
    fs::create_dir_all(&huntdat).unwrap();
    fs::write(huntdat.join("_RES.TXT"), "one").unwrap();
    let mut config = Config::default();
    config
        .games
        .insert("c2".into(), dir.0.join("game").display().to_string());
    let mut test = sh("game", "true");
    test.requires.games = vec!["c2".into()];
    let hash = || {
        dir.run_with(vec![test.clone()], &config, &mut |_| {})
            .unwrap()
            .results[0]
            .content_sha256
            .clone()
            .unwrap()
    };
    let first = hash();
    assert_eq!(hash(), first);
    fs::write(huntdat.join("_RES.TXT"), "two").unwrap();
    assert_ne!(hash(), first);
}

#[test]
fn a_test_inherits_none_of_the_catalogs_variables() {
    let dir = Dir::new("variables");
    // Any entry setting a variable keeps it out of every other's environment.
    let mut sets = sh("sets", "printenv HOME || echo unset");
    sets.run.env.insert("HOME".into(), "mine".into());
    let s = dir.run(vec![sets, sh("other", "printenv HOME || echo unset")]);
    assert!(dir.log(&s, &s.results[0]).ends_with("mine\n"));
    assert!(dir.log(&s, &s.results[1]).ends_with("unset\n"));
    assert_eq!(s.results[0].settings["env.HOME"], "mine");
}

#[test]
fn two_sessions_do_not_run_at_once_and_none_writes_into_a_game() {
    let dir = Dir::new("lock");
    let held = lock(&dir.0.join("run.lock")).unwrap();
    let e = dir
        .run_with(vec![sh("a", "true")], &Config::default(), &mut |_| {})
        .unwrap_err();
    assert!(e.to_string().contains("in progress"), "{e}");
    assert!(dir.store().ids().unwrap().is_empty());
    drop(held);
    let mut config = Config::default();
    fs::create_dir_all(dir.0.join("game")).unwrap();
    config
        .games
        .insert("c2".into(), dir.0.display().to_string());
    let e = dir
        .run_with(vec![sh("a", "true")], &config, &mut |_| {})
        .unwrap_err();
    assert!(e.to_string().contains("inside game c2"), "{e}");
    assert!(!dir.store().root().exists());
}

#[test]
fn a_selection_orders_needs_first_and_refuses_mistakes() {
    let catalog = Catalog {
        tests: vec![
            needing(sh("data/capture", "true"), &["build/x"]),
            sh("data/other", "true"),
            sh("build/x", "true"),
            sh("unit", "true"),
        ],
    };
    let pick = |s: Selection| -> Result<Vec<String>, String> {
        select(&catalog, &s, "linux")
            .map(|q| q.iter().map(|p| p.test.id.clone()).collect())
            .map_err(|e| e.to_string())
    };
    let group = Selection {
        groups: vec!["data".into()],
        ..Default::default()
    };
    assert_eq!(
        pick(group).unwrap(),
        ["build/x", "data/capture", "data/other"]
    );
    let named = Selection {
        ids: vec!["unit".into()],
        ..Default::default()
    };
    assert_eq!(pick(named).unwrap(), ["unit"]);
    for (selection, said) in [
        (Selection::default(), "nothing selected"),
        (
            Selection {
                ids: vec!["unit".into()],
                all: true,
                ..Default::default()
            },
            "--all already",
        ),
        (
            Selection {
                ids: vec!["gone".into()],
                ..Default::default()
            },
            "no test \"gone\"",
        ),
        (
            Selection {
                groups: vec!["dat".into()],
                ..Default::default()
            },
            "group \"dat\"",
        ),
        (
            Selection {
                platform: Some(Platform::Cemu),
                ..Default::default()
            },
            "matches no test",
        ),
    ] {
        let e = pick(selection).unwrap_err();
        assert!(e.contains(said), "{e}");
    }
}

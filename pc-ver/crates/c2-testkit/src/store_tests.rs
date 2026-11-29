//! Records, history, retention and imports, on made-up sessions.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use super::gc::Retention;
use super::*;
use crate::platform::Platform;
use crate::record::{Build, Environment, Outcome, TestResult, Verdict, SCHEMA};

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("c2-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn store(&self) -> Store {
        Store::new(self.0.join("store"))
    }
}

/// `2026-01-01` plus `day` days.
fn day(day: i64) -> String {
    crate::time::stamp(crate::time::seconds("20260101T000000Z").unwrap() + day * 86_400)
}

fn result(test: &str, outcome: Outcome, verdict: Verdict) -> TestResult {
    TestResult {
        test: test.into(),
        definition_sha256: String::new(),
        platform: Platform::PcLinux,
        target: Platform::PcLinux.target(),
        outcome,
        verdict,
        reason: Some("said".into()),
        started_utc: day(0),
        seconds: 1.0,
        retried: None,
        build: Build::default(),
        content_sha256: None,
        seed: None,
        resolution: None,
        renderer: None,
        tool_versions: BTreeMap::new(),
        settings: BTreeMap::new(),
        artifacts: Vec::new(),
    }
}

fn passing(test: &str) -> TestResult {
    result(test, Outcome::Completed, Verdict::Pass)
}

fn save(store: &Store, started: i64, finished: bool, results: Vec<TestResult>) -> String {
    let started = day(started);
    let (id, _) = store.create_session(&started).unwrap();
    store
        .save(&Session {
            schema: SCHEMA,
            id: id.clone(),
            finished_utc: finished.then(|| started.clone()),
            started_utc: started,
            running: None,
            label: None,
            source: None,
            environment: Environment::default(),
            results,
        })
        .unwrap();
    id
}

#[test]
fn only_session_names_are_read() {
    let id = "20261128T000000Z-0123abcd";
    assert!(valid_id(id));
    for bad in [
        "",
        "latest",
        "..",
        "20261128T000000Z",
        "20261128T000000Z-0123ABCD",
        "20261128T000000Z-0123abcd/..",
        "20261128T000000Z-../../ab",
    ] {
        assert!(!valid_id(bad), "{bad}");
    }
    let dir = Dir::new("names");
    assert!(dir.store().dir("../x").is_err());
    assert!(dir.store().ids().unwrap().is_empty());
    assert!(dir.store().resolve("latest").is_err());
}

#[test]
fn sessions_are_saved_found_and_kept_out_of_git() {
    let dir = Dir::new("save");
    let store = dir.store();
    let first = save(&store, 1, true, vec![passing("a")]);
    let second = save(&store, 2, true, vec![]);
    assert_eq!(store.ids().unwrap(), [first.clone(), second.clone()]);
    assert_eq!(store.resolve("latest").unwrap(), second);
    assert_eq!(store.resolve(&first[..17]).unwrap(), first);
    assert!(store
        .resolve("2026")
        .unwrap_err()
        .to_string()
        .contains("any of 2"));
    assert!(store.resolve("1999").is_err());
    assert_eq!(
        fs::read_to_string(store.root().join(".gitignore")).unwrap(),
        "*\n"
    );
    // No temporary file is left behind.
    assert_eq!(fs::read_dir(store.dir(&first).unwrap()).unwrap().count(), 1);
}

#[test]
fn sessions_of_one_second_keep_the_order_they_were_made_in() {
    let dir = Dir::new("order");
    let store = dir.store();
    let made: Vec<String> = (0..20).map(|_| save(&store, 1, true, vec![])).collect();
    assert_eq!(store.ids().unwrap(), made);
    assert_eq!(&store.resolve("latest").unwrap(), made.last().unwrap());
    // Removing one does not give its place to a newer session.
    fs::remove_dir_all(store.dir(&made[3]).unwrap()).unwrap();
    let next = save(&store, 1, true, vec![]);
    assert_eq!(store.resolve("latest").unwrap(), next);
}

#[test]
fn a_record_that_breaks_the_rules_is_neither_saved_nor_read() {
    let dir = Dir::new("corrupt");
    let store = dir.store();
    let good = save(&store, 1, true, vec![passing("a")]);
    let mut session = store.load(&good).unwrap();
    session.results[0].outcome = Outcome::Crashed;
    assert!(store.save(&session).is_err());
    assert_eq!(
        store.load(&good).unwrap().results[0].outcome,
        Outcome::Completed
    );
    let other = save(&store, 2, true, vec![]);
    let from = store.dir(&good).unwrap().join(SESSION_FILE);
    let to = store.dir(&other).unwrap().join(SESSION_FILE);
    // Another session's record, then half a record.
    fs::copy(&from, &to).unwrap();
    assert!(store.load(&other).unwrap_err().to_string().contains(&good));
    fs::write(&to, "{\"schema\": 1,").unwrap();
    assert!(store.load(&other).is_err());
    let index = store.index().unwrap();
    assert!(index.sessions[&other].error.is_some());
    assert!(index.sessions[&good].error.is_none());
}

#[test]
fn the_index_follows_the_folders_and_can_be_rebuilt() {
    let dir = Dir::new("index");
    let store = dir.store();
    let done = save(&store, 1, true, vec![passing("a")]);
    let going = save(&store, 2, false, vec![]);
    let index = store.index().unwrap();
    assert_eq!(index.sessions[&done].results[0].test, "a");
    assert!(!index.sessions[&going].finished);
    // The partial one went on; the finished one is removed by hand.
    let mut session = store.load(&going).unwrap();
    session.results.push(passing("b"));
    store.save(&session).unwrap();
    fs::remove_dir_all(store.dir(&done).unwrap()).unwrap();
    let index = store.index().unwrap();
    assert_eq!(index.sessions.len(), 1);
    assert_eq!(index.sessions[&going].results.len(), 1);
    fs::write(store.root().join("index.json"), "not json").unwrap();
    assert_eq!(store.index().unwrap(), index);
    assert_eq!(store.rebuild_index().unwrap(), index);
}

const KEEP_TWO: Retention = Retention {
    keep_per_test: 2,
    failure_days: 30,
};

#[test]
fn gc_removes_only_what_nothing_protects() {
    let dir = Dir::new("gc");
    let store = dir.store();
    let failing = |t: &str| result(t, Outcome::Completed, Verdict::Fail);
    let old_pass = save(&store, 1, true, vec![passing("a")]);
    let old_fail = save(&store, 2, true, vec![failing("a")]);
    let pinned = save(&store, 3, true, vec![failing("a")]);
    store.set_pinned(&pinned, true).unwrap();
    let corrupt = save(&store, 4, true, vec![]);
    fs::write(store.dir(&corrupt).unwrap().join(SESSION_FILE), "x").unwrap();
    // The only run of `b`, long ago.
    let only_b = save(&store, 5, true, vec![passing("b")]);
    let recent_fail = save(&store, 90, true, vec![failing("a")]);
    let recent_partial = save(&store, 91, false, vec![]);
    let blocked = save(
        &store,
        92,
        true,
        vec![result("a", Outcome::Blocked, Verdict::Skipped)],
    );
    let newer = save(&store, 93, true, vec![passing("a"), passing("a")]);
    let newest = save(&store, 94, true, vec![passing("a")]);
    // Not sessions: never touched.
    for other in ["baselines", "references", "sessions/notes"] {
        fs::create_dir_all(store.root().join(other)).unwrap();
    }
    let now = crate::time::seconds(&day(100)).unwrap();
    let plan = store.gc_plan(KEEP_TWO, now).unwrap();
    let removed: Vec<&str> = plan.remove.iter().map(|r| r.id.as_str()).collect();
    // `a` has two newer runs than these; a blocked one is not a run.
    let mut expected = [old_pass.as_str(), old_fail.as_str(), blocked.as_str()];
    expected.sort_unstable();
    let mut got = removed.clone();
    got.sort_unstable();
    assert_eq!(got, expected);
    let why = |id: &str| {
        plan.keep
            .iter()
            .find(|k| k.id == id)
            .map(|k| k.why.as_str())
            .unwrap_or_default()
    };
    assert_eq!(why(&pinned), "pinned");
    assert!(why(&corrupt).contains("cannot be read"));
    assert_eq!(why(&recent_fail), "a recent failure");
    assert_eq!(why(&recent_partial), "recent, and partial");
    assert!(why(&only_b).contains("latest run of b"));
    assert!(why(&newest).contains("latest run of a"));
    assert!(why(&newer).contains("latest run of a"));
    // Planning changed nothing.
    assert_eq!(store.ids().unwrap().len(), 10);
    // Pinned between the plan and the removal: kept.
    store.set_pinned(&old_fail, true).unwrap();
    assert_eq!(store.gc_apply(&plan).unwrap().len(), 2);
    assert_eq!(store.ids().unwrap().len(), 8);
    assert!(store.load(&old_fail).is_ok());
    for other in ["baselines", "references", "sessions/notes"] {
        assert!(store.root().join(other).is_dir(), "{other}");
    }
}

#[cfg(unix)]
#[test]
fn gc_does_not_follow_links() {
    let dir = Dir::new("links");
    let store = dir.store();
    let old = save(&store, 1, true, vec![]);
    let outside = dir.0.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("kept"), "x").unwrap();
    std::os::unix::fs::symlink(&outside, store.dir(&old).unwrap().join("link")).unwrap();
    // A link named like a session is not one.
    std::os::unix::fs::symlink(
        &outside,
        store.root().join("sessions/20250101T000000Z-00000000"),
    )
    .unwrap();
    let plan = store.gc_plan(KEEP_TWO, i64::from(u32::MAX)).unwrap();
    assert_eq!(plan.remove.len(), 1);
    store.gc_apply(&plan).unwrap();
    assert!(outside.join("kept").is_file());
    assert!(store.ids().unwrap().is_empty());
}

const AUDIT: &str = r#"{"schema": 1, "interrupted": false, "steps": [
 {"name": "workspace", "argv": ["cargo", "test"], "status": "failed", "exit_code": 101, "seconds": 3.5},
 {"name": "crashed", "argv": ["x"], "status": "failed", "exit_code": -11, "seconds": 1},
 {"name": "slow", "argv": ["x"], "status": "timeout", "exit_code": null, "seconds": 9},
 {"name": "capture", "argv": ["x"], "status": "blocked", "exit_code": null, "reason": "prerequisite did not pass: workspace"},
 {"name": "k-c2-original", "argv": ["r", "run", "--scenario", "/s/kill_animations.toml", "--game-id", "c2", "--engine", "original"], "status": "passed", "exit_code": 0, "seconds": 130}
]}"#;

#[test]
fn an_audit_is_imported_once_and_only_read() {
    let dir = Dir::new("audit");
    let source = dir.0.join("audit-20261123T044201Z-41c0a27e");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("audit.json"), AUDIT).unwrap();
    let store = dir.store();
    let id = store.import(&source).unwrap();
    assert!(id.starts_with("20261123T044201Z-"));
    let s = store.load(&id).unwrap();
    let got: Vec<(&str, Outcome, Verdict)> = s
        .results
        .iter()
        .map(|r| (r.test.as_str(), r.outcome, r.verdict))
        .collect();
    assert_eq!(
        got,
        [
            ("audit/workspace", Outcome::Completed, Verdict::Fail),
            ("audit/crashed", Outcome::Crashed, Verdict::Fail),
            ("audit/slow", Outcome::TimedOut, Verdict::Fail),
            ("audit/capture", Outcome::Blocked, Verdict::Skipped),
            (
                "scenario/kill_animations/c2/original",
                Outcome::Completed,
                Verdict::Pass
            ),
        ]
    );
    assert_eq!(s.results[4].platform, Platform::OriginalWine);
    assert_eq!(s.source.as_deref(), Some(source.to_str().unwrap()));
    assert!(s.finished_utc.is_some());
    assert!(store.import(&source).unwrap_err().to_string().contains(&id));
    assert_eq!(
        fs::read_to_string(source.join("audit.json")).unwrap(),
        AUDIT
    );
    assert_eq!(fs::read_dir(&source).unwrap().count(), 1);
}

#[test]
fn a_regress_run_is_imported_with_what_it_tested() {
    let dir = Dir::new("regress");
    let source = dir.0.join("20261128T215109Z_0585b786_audit");
    fs::create_dir_all(&source).unwrap();
    let manifest = r#"{"scenario": {"id": "behaviours", "file_sha256": "ab"},
        "game": {"id": "c2"}, "platform": "pc", "hardware": {"os": "linux"},
        "build": {"commit": "abc", "dirty": true, "binary_sha256": "cd"},
        "content": {"sha256": "ef"}, "seed": 7,
        "renderer": {"adapter": "synthetic", "resolution": [960, 540]}}"#;
    fs::write(source.join("manifest.json"), manifest).unwrap();
    let store = dir.store();
    let id = store.import(&source).unwrap();
    // Without metrics the run did not finish.
    let s = store.load(&id).unwrap();
    assert!(s.finished_utc.is_none());
    assert_eq!(s.results[0].outcome, Outcome::Cancelled);
    store.set_pinned(&id, false).unwrap();
    fs::remove_dir_all(store.dir(&id).unwrap()).unwrap();
    fs::write(source.join("metrics.json"), r#"{"result": "failed"}"#).unwrap();
    let s = store.load(&store.import(&source).unwrap()).unwrap();
    let r = &s.results[0];
    assert_eq!(r.test, "scenario/behaviours/c2");
    assert_eq!((r.verdict, r.seed), (Verdict::Fail, Some(7)));
    assert_eq!(r.build.commit.as_deref(), Some("abc"));
    assert_eq!(r.build.sha256["c2-regress"], "cd");
    assert_eq!(r.resolution, Some([960, 540]));
    assert_eq!(r.content_sha256.as_deref(), Some("ef"));
}

#[test]
fn what_is_not_a_known_record_is_refused() {
    let dir = Dir::new("unknown");
    let store = dir.store();
    assert!(store
        .import(&dir.0)
        .unwrap_err()
        .to_string()
        .contains("neither"));
    for text in [
        r#"{"schema": 2, "steps": []}"#,
        r#"{"schema": 1, "steps": [{"name": "a", "argv": [], "status": "odd"}]}"#,
    ] {
        fs::write(dir.0.join("audit.json"), text).unwrap();
        assert!(store.import(&dir.0).is_err(), "{text}");
    }
    assert!(store.ids().unwrap().is_empty());
}

//! The headless path end to end, with shell scripts standing in for
//! gamescope, xrdb, unshare and the capture runner: no Wine, no game.
#![cfg(target_os = "linux")]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::catalog::{Adapter, Catalog, Category, Requires, Run, Test};
use crate::config::Config;
use crate::host::Host;
use crate::platform::Platform;
use crate::record::{Outcome, Session, Verdict};
use crate::run::{select, Runner, Selection};
use crate::store::Store;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("c2-headless-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for folder in ["tools", "build/release", "game/HUNTDAT", "runtime", "own"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join("own/file"), "the player's").unwrap();
        let dir = Self(root);
        // The compositor ends with a status that says nothing.
        dir.script(
            "tools/gamescope",
            r#"while [ "$1" != -- ]; do shift; done; shift; "$@"; exit 139"#,
        );
        dir.script("tools/xrdb", "exit 0");
        dir.script("tools/unshare", r#"shift; exec "$@""#);
        dir
    }

    fn script(&self, path: &str, body: &str) {
        let path = self.0.join(path);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Runs one original-engine test whose runner is `body`: `$1` is the
    /// run's output folder and `$2` the game's shared folder.
    fn run(&self, body: &str, keep_work: bool, seconds: u32) -> Session {
        self.script("build/release/c2-regress", body);
        let test = Test {
            id: "scenario/x/c2/original".into(),
            name: "x".into(),
            description: "d".into(),
            category: Category::Gameplay,
            adapter: Adapter::Regress,
            platforms: vec![Platform::OriginalWine],
            planned: None,
            unsupported: None,
            timeout_seconds: Some(seconds),
            needs: Vec::new(),
            outputs: Vec::new(),
            run: Run {
                args: vec!["{run}".into(), "{shared:c2}".into()],
                ..Default::default()
            },
            requires: Requires {
                games: vec!["c2".into()],
                ..Default::default()
            },
        };
        let catalog = Catalog { tests: vec![test] };
        let mut config = Config::default();
        config
            .games
            .insert("c2".into(), self.0.join("game").display().to_string());
        config.pc.build_dir = Some(self.0.join("build").display().to_string());
        // The stand-ins come first, for this platform's commands only.
        let path = format!(
            "{}:{}",
            self.0.join("tools").display(),
            std::env::var("PATH").unwrap()
        );
        config.env.insert(
            Platform::OriginalWine,
            BTreeMap::from([("PATH".to_string(), path)]),
        );
        let store = Store::new(self.0.join("store"));
        let queue = select(
            &catalog,
            &Selection {
                all: true,
                ..Default::default()
            },
            "linux",
        )
        .unwrap();
        Runner {
            repo: &self.0,
            config: &config,
            host: &Installed(self.0.join("runtime")),
            catalog: &catalog,
            store: &store,
            lock: &self.0.join("run.lock"),
            cancel: &AtomicBool::new(false),
            visible: false,
            keep_work,
        }
        .run(&queue, None, &mut |_| {})
        .unwrap()
    }

    fn session(&self, s: &Session) -> PathBuf {
        Store::new(self.0.join("store")).dir(&s.id).unwrap()
    }
}

/// A computer with the headless tools installed.
struct Installed(PathBuf);

impl Host for Installed {
    fn os(&self) -> &str {
        "linux"
    }
    fn env(&self, key: &str) -> Option<String> {
        (key == "XDG_RUNTIME_DIR").then(|| self.0.display().to_string())
    }
    fn find(&self, program: &str) -> Option<PathBuf> {
        ["gamescope", "xrdb", "unshare"]
            .contains(&program)
            .then(|| program.into())
    }
    fn output(&self, _: &Path, _: &[&str]) -> Option<String> {
        Some("1.0".into())
    }
    fn gpu(&self) -> Option<bool> {
        Some(true)
    }
}

/// A run's record, as the real runner leaves it.
const RECORD: &str = r#"mkdir -p "$1/x/c2/wine/run/screenshots" "$1/x/c2/wine/run/data"
echo '{"result": "passed"}' > "$1/x/c2/wine/run/metrics.json"
echo '{"seed": 4, "renderer": {"backend": "soft", "resolution": [800, 600]}}' > "$1/x/c2/wine/run/manifest.json"
echo png > "$1/x/c2/wine/run/screenshots/a.png"
echo save > "$1/x/c2/wine/run/data/hunter""#;

#[test]
fn a_capture_runs_in_a_private_session_and_keeps_its_evidence() {
    let dir = Dir::new("pass");
    let own = dir.0.join("own");
    let body = format!(
        "{RECORD}\necho \"$HOME|$XDG_RUNTIME_DIR|${{DISPLAY:-none}}\"\n\
         mkdir -p \"$2/prefix\"; ln -s '{}' \"$2/prefix/documents\"",
        own.display()
    );
    let s = dir.run(&body, false, 60);
    let r = &s.results[0];
    assert_eq!((r.outcome, r.verdict), (Outcome::Completed, Verdict::Pass));
    assert_eq!((r.seed, r.resolution), (Some(4), Some([800, 600])));
    assert_eq!(r.tool_versions["gamescope"], "1.0");
    let kept: Vec<&str> = r.artifacts.iter().map(|a| a.path.as_str()).collect();
    let run = "runs/001-scenario-x-c2-original";
    assert_eq!(
        kept,
        [
            format!("{run}/log.txt"),
            format!("{run}/out/x/c2/wine/run/manifest.json"),
            format!("{run}/out/x/c2/wine/run/metrics.json"),
            format!("{run}/out/x/c2/wine/run/screenshots/a.png"),
        ]
    );
    let folder = dir.session(&s);
    let log = fs::read_to_string(folder.join(run).join("log.txt")).unwrap();
    let home = folder.join("shared/_home");
    assert!(
        log.contains(&format!("{}|", home.join("").display())),
        "{log}"
    );
    assert!(
        log.contains("/runtime/c2t-") && log.contains("|none"),
        "{log}"
    );
    // The prefix and the runtime folder are gone; what a link led to is not.
    assert!(!folder.join("shared").exists());
    assert_eq!(fs::read_dir(dir.0.join("runtime")).unwrap().count(), 0);
    assert!(own.join("file").is_file());
}

#[test]
fn work_folders_are_kept_when_asked() {
    let dir = Dir::new("keep");
    let s = dir.run(&format!("{RECORD}\necho copy > \"$2/copy\""), true, 60);
    assert!(dir.session(&s).join("shared/c2/copy").is_file());
}

#[test]
fn a_session_that_gives_no_status_is_an_infrastructure_error() {
    let dir = Dir::new("status");
    dir.script("tools/xrdb", "exit 1");
    let s = dir.run(RECORD, false, 60);
    let r = &s.results[0];
    assert_eq!(r.outcome, Outcome::InfrastructureError);
    assert!(r
        .reason
        .as_deref()
        .unwrap()
        .contains("without the program's status"));
    assert!(r.retried.is_some());
}

#[test]
fn a_run_stopped_at_its_limit_keeps_what_it_had_captured() {
    let dir = Dir::new("partial");
    let body = "mkdir -p \"$2/game\"; echo bmp > \"$2/game/warmup.bmp\"
        echo hooked > \"$2/game/c2hook.log\"; echo exe > \"$2/game/v_soft.ren\"
        sleep 60";
    let s = dir.run(body, false, 2);
    let r = &s.results[0];
    assert_eq!((r.outcome, r.verdict), (Outcome::TimedOut, Verdict::Fail));
    let kept: Vec<&str> = r
        .artifacts
        .iter()
        .filter_map(|a| a.path.split_once("/out/").map(|p| p.1))
        .collect();
    // The pictures and the log, not the game.
    assert_eq!(kept, ["partial/c2/c2hook.log", "partial/c2/warmup.bmp"]);
}

//! A made-up computer: what is installed is what the test says.

use std::collections::BTreeSet;

use super::*;
use crate::catalog::{Category, Requires, Run};
use crate::config::Paths;

struct Fake {
    os: &'static str,
    programs: BTreeSet<&'static str>,
    modules: BTreeSet<&'static str>,
    python: &'static str,
    gpu: Option<bool>,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            os: "linux",
            programs: ["cargo", "python3", "wine"].into(),
            modules: ["numpy"].into(),
            python: "Python 3.12.1",
            gpu: Some(true),
        }
    }
}

impl Host for Fake {
    fn os(&self) -> &str {
        self.os
    }
    fn env(&self, _: &str) -> Option<String> {
        None
    }
    fn find(&self, program: &str) -> Option<PathBuf> {
        self.programs.get(program).map(PathBuf::from)
    }
    fn output(&self, program: &Path, args: &[&str]) -> Option<String> {
        let name = program.to_string_lossy();
        match args {
            ["--version"] if name == "python3" => Some(self.python.into()),
            ["--version"] => Some(format!("{name} 1.0\nmore")),
            ["-c", import] => {
                let module = import.trim_start_matches("import ");
                self.modules.contains(module).then(String::new)
            }
            _ => None,
        }
    }
    fn is_dir(&self, _: &Path) -> bool {
        false
    }
    fn gpu(&self) -> Option<bool> {
        self.gpu
    }
}

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("c2-doctor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }
}

fn test(id: &str, requires: Requires) -> Test {
    Test {
        id: id.into(),
        name: id.into(),
        description: "d".into(),
        category: Category::Unit,
        adapter: Adapter::Cargo,
        platforms: vec![Platform::PcLinux],
        planned: None,
        unsupported: None,
        timeout_seconds: None,
        needs: Vec::new(),
        outputs: Vec::new(),
        run: Run::default(),
        requires,
    }
}

fn on_game() -> Test {
    let mut t = test(
        "game",
        Requires {
            games: vec!["c2".into()],
            tools: vec![Tool::Cargo],
            ..Default::default()
        },
    );
    t.run.env.insert("DIR".into(), "{game:c2}/HUNTDAT".into());
    t
}

fn config(repo: &Path, text: &str) -> Config {
    let mut c = Config::parse("config.toml", text).unwrap();
    c.base = repo.to_path_buf();
    c
}

fn check(repo: &Path, config: &Config, host: &Fake, tests: Vec<Test>) -> Report {
    Doctor { config, repo, host }.check(&Catalog { tests })
}

fn only(repo: &Path, config: &Config, host: &Fake, t: Test) -> Availability {
    check(repo, config, host, vec![t])
        .tests
        .remove(0)
        .availability
}

fn blocked_for(a: &Availability, why: &str) {
    let Availability::Blocked(reasons) = a else {
        panic!("not blocked: {a:?}");
    };
    assert!(
        reasons.iter().any(|r| r.contains(why)),
        "{why}: {reasons:?}"
    );
}

#[test]
fn a_game_test_is_ready_only_with_the_games_files() {
    let dir = Dir::new("assets");
    let repo = &dir.0;
    let host = Fake::default();
    // Nothing configured.
    let none = Config::default();
    blocked_for(&only(repo, &none, &host, on_game()), "not configured");
    // Configured but missing, then a folder without the game.
    let c = config(repo, "[games]\nc2 = \"c2\"\n");
    blocked_for(&only(repo, &c, &host, on_game()), "not a folder");
    std::fs::create_dir_all(repo.join("c2")).unwrap();
    blocked_for(&only(repo, &c, &host, on_game()), "no HUNTDAT");
    // The test opens `HUNTDAT` as written: another spelling is not there.
    std::fs::create_dir_all(repo.join("c2/huntdat")).unwrap();
    if !repo.join("c2/HUNTDAT").exists() {
        blocked_for(&only(repo, &c, &host, on_game()), "does not exist");
        std::fs::rename(repo.join("c2/huntdat"), repo.join("c2/HUNTDAT")).unwrap();
    }
    assert_eq!(only(repo, &c, &host, on_game()), Availability::Ready);
}

#[test]
fn every_missing_thing_is_named() {
    let dir = Dir::new("missing");
    let repo = &dir.0;
    let t = test(
        "all",
        Requires {
            games: vec!["c2".into()],
            data: vec![DataKey::GamesDir, DataKey::Pack3ds],
            repo: vec!["source/x".into()],
            tools: vec![Tool::Python, Tool::Clang, Tool::WineHeaders],
            python: vec!["numpy".into(), "PIL".into()],
            gpu: true,
            emulator: Some(Emulator::Azahar),
            hardware: false,
        },
    );
    let host = Fake {
        gpu: Some(false),
        ..Default::default()
    };
    let a = only(repo, &Config::default(), &host, t);
    for why in [
        "clang is not installed",
        "Wine's headers",
        "no module PIL",
        "game c2",
        "data.games_dir",
        "data.pack_3ds",
        "source/x",
        "3ds.azahar",
        "graphics adapter",
    ] {
        blocked_for(&a, why);
    }
    assert!(!a.reasons().iter().any(|r| r.contains("numpy")));
}

#[test]
fn data_must_be_the_right_kind_of_path() {
    let dir = Dir::new("kind");
    let repo = &dir.0;
    std::fs::write(repo.join("file"), "x").unwrap();
    let t = |key| {
        test(
            "d",
            Requires {
                data: vec![key],
                ..Default::default()
            },
        )
    };
    let c = config(
        repo,
        "[data]\ngames_dir = \"file\"\nwiiu_installs = [\".\", \"gone\"]\npack_3ds = \"file\"\n",
    );
    let host = Fake::default();
    blocked_for(&only(repo, &c, &host, t(DataKey::GamesDir)), "not a folder");
    blocked_for(&only(repo, &c, &host, t(DataKey::WiiuInstalls)), "gone");
    assert_eq!(
        only(repo, &c, &host, t(DataKey::Pack3ds)),
        Availability::Ready
    );
    assert_eq!(c.data[&DataKey::Pack3ds], Paths::One("file".into()));
}

#[test]
fn an_old_python_does_not_count() {
    let dir = Dir::new("python");
    let t = test(
        "p",
        Requires {
            tools: vec![Tool::Python],
            ..Default::default()
        },
    );
    let host = Fake {
        python: "Python 3.10.12",
        ..Default::default()
    };
    blocked_for(
        &only(&dir.0, &Config::default(), &host, t),
        "older than Python 3.11",
    );
}

#[test]
fn what_cannot_run_or_be_checked_is_not_ready() {
    let dir = Dir::new("states");
    let repo = &dir.0;
    let none = Config::default();
    let gpu = test(
        "gpu",
        Requires {
            gpu: true,
            ..Default::default()
        },
    );
    let windows = Fake {
        os: "windows",
        gpu: None,
        ..Default::default()
    };
    assert!(matches!(
        only(repo, &none, &windows, gpu.clone()),
        Availability::Unsupported(_)
    ));
    let mut on_windows = gpu;
    on_windows.platforms = vec![Platform::PcWindows];
    assert!(matches!(
        only(repo, &none, &windows, on_windows),
        Availability::Unchecked(_)
    ));

    let host = Fake::default();
    let mut planned = test("p", Requires::default());
    planned.planned = Some("later".into());
    assert_eq!(
        only(repo, &none, &host, planned),
        Availability::Planned("later".into())
    );
    let mut manual = test("m", Requires::default());
    manual.adapter = Adapter::Manual;
    assert_eq!(only(repo, &none, &host, manual), Availability::Manual);
    let console = test(
        "h",
        Requires {
            hardware: true,
            ..Default::default()
        },
    );
    assert_eq!(
        only(repo, &none, &host, console),
        Availability::HardwareOnly
    );
}

#[test]
fn wrong_configured_paths_are_reported_even_when_unused() {
    let dir = Dir::new("problems");
    let repo = &dir.0;
    std::fs::create_dir_all(repo.join("c2/HUNTDAT")).unwrap();
    std::fs::write(repo.join("file"), "x").unwrap();
    let c = config(
        repo,
        r#"
[games]
c2 = "c2"
gone = "gone"
[pc]
wine = "no-wine"
work_dir = "c2/work"
captures = "file"
[3ds]
captures = "c2/../captures"
[store]
path = "new/runs"
"#,
    );
    let p = check(repo, &c, &Fake::default(), Vec::new()).problems;
    let all = p.join("\n");
    for why in [
        "game gone",
        "pc.wine",
        "pc.work_dir",
        "inside game c2",
        "pc.captures",
    ] {
        assert!(all.contains(why), "{why}: {all}");
    }
    // `..` out of the game folder, and a folder not made yet, are fine.
    assert!(
        !all.contains("3ds.captures") && !all.contains("store.path"),
        "{all}"
    );
    // Nothing was created by looking.
    assert!(!repo.join("new").exists() && !repo.join("c2/work").exists());
}

#[cfg(unix)]
#[test]
fn a_link_into_a_game_is_still_inside_it() {
    let dir = Dir::new("link");
    let repo = &dir.0;
    std::fs::create_dir_all(repo.join("c2/HUNTDAT")).unwrap();
    std::os::unix::fs::symlink(repo.join("c2"), repo.join("elsewhere")).unwrap();
    let c = config(
        repo,
        "[games]\nc2 = \"c2\"\n[store]\npath = \"elsewhere/runs\"\n",
    );
    let p = check(repo, &c, &Fake::default(), Vec::new()).problems;
    assert!(p.iter().any(|p| p.contains("inside game c2")), "{p:?}");
}

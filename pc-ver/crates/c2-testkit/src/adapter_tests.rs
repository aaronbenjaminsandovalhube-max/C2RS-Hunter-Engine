//! Planning, with a made-up context.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::*;
use crate::catalog::{Category, Requires, Run};
use crate::platform::Platform;

pub(super) fn test(adapter: Adapter) -> Test {
    Test {
        id: "t".into(),
        name: "t".into(),
        description: "d".into(),
        category: Category::Unit,
        adapter,
        platforms: vec![Platform::PcLinux],
        planned: None,
        unsupported: None,
        timeout_seconds: None,
        needs: Vec::new(),
        outputs: Vec::new(),
        run: Run::default(),
        requires: Requires::default(),
    }
}

fn context() -> Context {
    Context {
        repo: "/repo".into(),
        out: "/run/out".into(),
        work: "/run/work".into(),
        games: [("c2".to_string(), PathBuf::from("/games/{run}"))].into(),
        data: [(
            DataKey::WiiuInstalls,
            vec![PathBuf::from("/a"), "/b".into()],
        )]
        .into(),
        deps: [("other".to_string(), PathBuf::from("/other/out"))].into(),
        python: Some("/py".into()),
        build_dir: Some("/build".into()),
        unset: vec!["CARGO".into()],
        platform: Platform::PcLinux,
        bin: "/bin-dir".into(),
        shared: "/session/shared".into(),
        repeat: 3,
        size: "640x480".into(),
        baseline: None,
        env: BTreeMap::new(),
        headless: None,
        python_user_base: Some("/home/x/.local".into()),
    }
}

#[test]
fn placeholders_are_replaced_once() {
    let c = context();
    // A folder named like a placeholder stays as it is.
    assert_eq!(
        c.expand("{game:c2}/HUNTDAT:{work}").unwrap(),
        "/games/{run}/HUNTDAT:/run/work"
    );
    assert_eq!(c.expand("{dep:other}/x").unwrap(), "/other/out/x");
    let list = c.expand("{data:wiiu_installs}").unwrap();
    assert_eq!(
        std::env::split_paths(&list).collect::<Vec<_>>(),
        [PathBuf::from("/a"), "/b".into()]
    );
    assert!(matches!(c.expand("{game:nope}"), Err(NoPlan::Broken(_))));
}

#[test]
fn a_cargo_test_runs_in_its_folder_with_the_configured_build_folder() {
    let mut t = test(Adapter::Cargo);
    t.run.dir = Some("pc-ver".into());
    t.run.args = vec!["test".into()];
    t.run.env.insert("DIR".into(), "{repo}/x".into());
    let steps = plan(&t, &context()).unwrap();
    let spec = &steps[0].spec;
    assert_eq!(spec.program, PathBuf::from("cargo"));
    assert_eq!(spec.dir, PathBuf::from("/repo/pc-ver"));
    assert_eq!(spec.env["DIR"], "/repo/x");
    assert_eq!(spec.env["CARGO_TARGET_DIR"], "/build");
    assert_eq!(spec.env["CARGO_TERM_COLOR"], "never");
    assert_eq!(spec.unset, ["CARGO"]);
    // Another workspace keeps its own target folder.
    t.run.dir = Some("3ds-ver".into());
    let steps = plan(&t, &context()).unwrap();
    assert!(!steps[0].spec.env.contains_key("CARGO_TARGET_DIR"));
}

#[test]
fn commands_and_python_take_their_program() {
    let mut t = test(Adapter::Command);
    t.run.args = vec!["tools/x.sh".into(), "{work}".into()];
    let spec = &plan(&t, &context()).unwrap()[0].spec;
    assert_eq!(spec.program, PathBuf::from("/repo/tools/x.sh"));
    assert_eq!(spec.args, ["/run/work"]);
    t.run.args = vec!["sh".into()];
    assert_eq!(
        plan(&t, &context()).unwrap()[0].spec.program,
        PathBuf::from("sh")
    );
    let mut t = test(Adapter::PythonUnittest);
    t.run.args = vec!["-m".into(), "unittest".into()];
    assert_eq!(
        plan(&t, &context()).unwrap()[0].spec.program,
        PathBuf::from("/py")
    );
}

#[test]
fn captures_start_the_built_binaries_with_the_configured_baseline() {
    let mut c = context();
    c.env.insert("LAYER_OFF".into(), "1".into());
    let mut t = test(Adapter::Regress);
    t.run.args = [
        "run",
        "--repeat",
        "{repeat}",
        "--size",
        "{size}",
        "--work",
        "{shared:c2}",
    ]
    .map(String::from)
    .to_vec();
    let spec = &plan(&t, &c).unwrap()[0].spec;
    assert_eq!(spec.program, PathBuf::from("/bin-dir").join("c2-regress"));
    let shared = PathBuf::from("/session/shared").join("c2");
    assert_eq!(
        spec.args,
        [
            "run",
            "--repeat",
            "3",
            "--size",
            "640x480",
            "--work",
            shared.to_str().unwrap()
        ]
    );
    assert_eq!(spec.env["LAYER_OFF"], "1");
    c.baseline = Some("published".into());
    let steps = plan(&t, &c).unwrap();
    assert_eq!(steps[0].spec.args[7..], ["--baseline", "published"]);
    let review = test(Adapter::TextureReview);
    let spec = &plan(&review, &c).unwrap()[0].spec;
    assert_eq!(spec.program, PathBuf::from("/bin-dir").join("c2-pc"));
    assert_eq!(spec.args, ["--baseline", "published"]);
    // The original's captures are Python's, and take no baseline.
    c.platform = Platform::OriginalWine;
    let step = &plan(&review, &c).unwrap()[0];
    assert_eq!(step.spec.program, PathBuf::from("/py"));
    assert!(step.spec.args.is_empty() && step.status.is_none());
}

#[test]
fn the_original_engine_is_put_inside_the_headless_session() {
    let mut c = context();
    c.platform = Platform::OriginalWine;
    c.headless = Some(headless::Headless {
        home: "/session/shared/_home".into(),
        runtime: "/run/user/c2t".into(),
    });
    let mut t = test(Adapter::Regress);
    t.run.args = vec!["run".into()];
    let step = &plan(&t, &c).unwrap()[0];
    let spec = &step.spec;
    assert_eq!(spec.program, PathBuf::from("gamescope"));
    assert_eq!(spec.args[..3], ["--backend", "headless", "-W"]);
    let program = PathBuf::from("/bin-dir").join("c2-regress");
    assert_eq!(
        spec.args[spec.args.len() - 2..],
        [program.to_str().unwrap(), "run"]
    );
    assert!(spec.args.iter().any(|a| a.contains("unshare -cn")));
    assert!(spec.env["HOME"].starts_with("/session/shared/_home"));
    assert_eq!(spec.env["XDG_RUNTIME_DIR"], "/run/user/c2t");
    assert_eq!(spec.env["PYTHONUSERBASE"], "/home/x/.local");
    for gone in ["DISPLAY", "WAYLAND_DISPLAY", "CARGO"] {
        assert!(spec.unset.iter().any(|u| u == gone), "{gone}");
    }
    assert!(step.status.is_some());
    // Our own engine is never wrapped.
    c.platform = Platform::PcLinux;
    assert!(plan(&t, &c).unwrap()[0].status.is_none());
}

#[test]
fn the_sessions_status_file_says_how_the_program_ended() {
    use crate::run::process::End;
    let file = std::env::temp_dir().join(format!("c2-status-{}", std::process::id()));
    for (written, expected) in [
        ("0\n", End::Exited(0)),
        ("3\n", End::Exited(3)),
        ("139\n", End::Signalled(11)),
    ] {
        std::fs::write(&file, written).unwrap();
        // Whatever the compositor itself ended with.
        for session in [End::Exited(139), End::Signalled(6), End::Exited(0)] {
            assert_eq!(headless::inner_end(session, &file), expected);
        }
    }
    assert_eq!(headless::inner_end(End::TimedOut, &file), End::TimedOut);
    std::fs::remove_file(&file).unwrap();
    assert!(matches!(
        headless::inner_end(End::Exited(0), &file),
        End::NotStarted(_)
    ));
}

#[test]
fn runners_that_do_not_exist_yet_say_so() {
    for adapter in [
        Adapter::SceneReview,
        Adapter::Azahar,
        Adapter::Cemu,
        Adapter::Manual,
    ] {
        let e = plan(&test(adapter), &context()).unwrap_err();
        assert!(matches!(e, NoPlan::Unsupported(_)), "{adapter:?}");
    }
}

#[test]
fn c_tests_are_compiled_then_run_with_their_variants() {
    let root = std::env::temp_dir().join(format!("c2-ctests-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("tests")).unwrap();
    for name in ["b_test.c", "a_test.c", "helper.c"] {
        std::fs::write(root.join("tests").join(name), "").unwrap();
    }
    let mut c = context();
    c.repo = root.clone();
    let mut t = test(Adapter::CTests);
    t.run.dir = Some("tests".into());
    t.run
        .variants
        .insert("b_old_test".into(), vec!["b_test".into(), "-DOLD".into()]);
    let steps = plan(&t, &c).unwrap();
    let names: Vec<&str> = steps.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "compile a_test",
            "a_test",
            "compile b_test",
            "b_test",
            "compile b_old_test",
            "b_old_test"
        ]
    );
    assert!(steps[1].needs_previous && !steps[2].needs_previous);
    assert!(steps[4].spec.args.contains(&"-DOLD".to_string()));
    assert!(steps[4].spec.args.contains(&"b_test.c".to_string()));
    t.run
        .variants
        .insert("c_test".into(), vec!["gone_test".into()]);
    assert!(matches!(plan(&t, &c), Err(NoPlan::Broken(_))));
    std::fs::remove_dir_all(root).unwrap();
}

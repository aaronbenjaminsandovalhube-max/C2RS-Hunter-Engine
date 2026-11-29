//! Planning, with a made-up context.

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
fn runners_that_do_not_exist_yet_say_so() {
    for adapter in [
        Adapter::Regress,
        Adapter::TextureReview,
        Adapter::SceneReview,
        Adapter::MenuParity,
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

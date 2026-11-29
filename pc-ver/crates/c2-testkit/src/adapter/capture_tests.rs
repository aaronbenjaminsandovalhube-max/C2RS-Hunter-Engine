//! Records as the capture runners write them.

use std::fs;

use super::*;
use crate::adapter::tests::test;
use crate::catalog::Adapter;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("c2-capture-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn file(&self, path: &str, text: &str) {
        let full = self.0.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }
}

fn why(j: &Judgement) -> &str {
    j.reason.as_deref().unwrap_or_default()
}

#[test]
fn a_scenario_run_is_judged_by_its_code_and_its_metrics() {
    let dir = Dir::new("regress");
    // No record: nothing passes.
    for code in [0, 1, 4, 5] {
        let j = regress(code, "", &dir.0);
        assert_eq!(j.verdict, Verdict::Fail, "{code}");
        assert!(why(&j).contains("no metrics.json"), "{}", why(&j));
    }
    let run = "scenario/c2/pc/stamp/metrics.json";
    dir.file(run, r#"{"result": "passed"}"#);
    // A saved hunter's copy is working data, not a second record.
    dir.file("scenario/c2/pc/stamp/data/metrics.json", "{}");
    for (code, verdict) in [
        (0, Verdict::Pass),
        (4, Verdict::Warn),
        (5, Verdict::NotCompared),
    ] {
        assert_eq!(regress(code, "", &dir.0).verdict, verdict, "{code}");
    }
    // Performance warnings are in the comparison, not the exit code.
    let comparison = "scenario/c2/pc/stamp/comparison.json";
    dir.file(comparison, r#"{"performance_warnings": 0}"#);
    assert_eq!(regress(0, "", &dir.0).verdict, Verdict::Pass);
    dir.file(comparison, r#"{"performance_warnings": 2}"#);
    let j = regress(0, "", &dir.0);
    assert_eq!(j.verdict, Verdict::Warn);
    assert!(why(&j).contains("(2)"));
    dir.file(
        run,
        r#"{"result": "failed", "functional": {"stages": {"failed": 2}},
            "determinism": {"identical": false}}"#,
    );
    let j = regress(1, "", &dir.0);
    assert_eq!(why(&j), "2 stages failed, repeats differ");
    // Exit code 0 over a record of failure is not a pass.
    assert_eq!(regress(0, "", &dir.0).verdict, Verdict::Fail);
    dir.file("another/metrics.json", r#"{"result": "passed"}"#);
    assert!(why(&regress(0, "", &dir.0)).contains("2 files"));
}

#[test]
fn wine_failing_to_start_is_not_the_engine_failing() {
    let none = Path::new("/nonexistent");
    let j = regress(2, "error: wineboot failed: exit status: 1\n", none);
    assert_eq!(j.outcome, Outcome::InfrastructureError);
    assert!(why(&j).contains("wineboot"));
    let j = regress(2, "error: no _RES.TXT\n", none);
    assert_eq!((j.outcome, j.verdict), (Outcome::Completed, Verdict::Fail));
    assert_eq!(regress(3, "", none).verdict, Verdict::Unsupported);
    let panic = "thread 'main' panicked at src/x.rs:1:1:\nboom\n";
    assert_eq!(regress(101, panic, none).outcome, Outcome::Crashed);
}

fn review(failures: u32, parity: Option<u32>, changed: &str) -> String {
    let parity = parity.map_or(String::new(), |n| format!("\"parity_failures\": {n},"));
    format!(
        r#"{{"failures": {failures}, {parity} "errors": ["a.png: broken"],
            "captures": [{{"changed_fraction": {changed}}}]}}"#
    )
}

#[test]
fn a_texture_review_passes_only_when_something_was_compared() {
    let dir = Dir::new("texture");
    let ours = test(Adapter::TextureReview);
    let judged = |t: &Test, code| texture(t, code, "", &dir.0);
    assert!(why(&judged(&ours, 0)).contains("no review.json"));
    dir.file("review/review.json", &review(0, None, "null"));
    let j = judged(&ours, 0);
    assert_eq!(j.verdict, Verdict::NotCompared);
    assert_eq!(j.notes["captures"], "1");
    dir.file("review/review.json", &review(0, None, "0.001"));
    assert_eq!(judged(&ours, 0).verdict, Verdict::Pass);
    assert_eq!(judged(&ours, 1).verdict, Verdict::Fail);
    dir.file("review/review.json", &review(1, None, "null"));
    assert!(why(&judged(&ours, 0)).contains("a.png: broken"));
    dir.file("review/review.json", r#"{"failures": 0, "captures": []}"#);
    assert_eq!(judged(&ours, 0).verdict, Verdict::Fail);

    let mut original = test(Adapter::TextureReview);
    original.platforms = vec![Platform::OriginalWine];
    dir.file("review/review.json", &review(0, Some(0), "null"));
    assert_eq!(judged(&original, 0).verdict, Verdict::Pass);
    dir.file("review/review.json", &review(0, Some(3), "null"));
    let j = judged(&original, 0);
    assert_eq!(j.verdict, Verdict::NeedsReview);
    assert!(why(&j).contains("3 of 1"));
    dir.file("review/review.json", &review(0, None, "null"));
    assert_eq!(judged(&original, 0).verdict, Verdict::Fail);
}

#[test]
fn menu_parity_needs_its_cases() {
    let dir = Dir::new("menu");
    assert_eq!(menu_parity(0, "", &dir.0).verdict, Verdict::Fail);
    dir.file("menu_parity/c2/pc/stamp/menu_parity.json", "{}");
    assert_eq!(menu_parity(0, "", &dir.0).verdict, Verdict::Pass);
    assert!(why(&menu_parity(1, "", &dir.0)).contains("different hunts"));
    assert_eq!(menu_parity(2, "", &dir.0).verdict, Verdict::Fail);
}

//! Output as the runners print it.

use super::*;
use crate::adapter::tests::test;

/// Judging with no files to read: what a runner printed is all there is.
fn judged(t: &Test, steps: &[StepEnd]) -> Judgement {
    judge(t, steps, Path::new("/nonexistent"))
}

fn run(adapter: Adapter, code: i32, output: &str) -> Judgement {
    judged(
        &test(adapter),
        &[StepEnd {
            name: "t".into(),
            end: End::Exited(code),
            output: output.into(),
        }],
    )
}

fn why(j: &Judgement) -> &str {
    j.reason.as_deref().unwrap_or_default()
}

const OK: &str = "\
     Running unittests src/lib.rs
running 3 tests
test a ... ok
test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.01s
   Doc-tests x
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
";

#[test]
fn cargo_summaries_are_added_up() {
    let j = run(Adapter::Cargo, 0, OK);
    assert_eq!((j.outcome, j.verdict), (Outcome::Completed, Verdict::Pass));
    assert_eq!(j.notes["tests_passed"], "5");
    assert_eq!(j.notes["tests_ignored"], "1");
}

#[test]
fn failed_cargo_tests_are_named() {
    let output = "\
test a::b ... FAILED
test c ... ok
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
error: test failed, to rerun pass `--lib`
";
    let j = run(Adapter::Cargo, 101, output);
    assert_eq!((j.outcome, j.verdict), (Outcome::Completed, Verdict::Fail));
    assert_eq!(why(&j), "1 failed: a::b");
}

#[test]
fn a_build_error_is_a_failure_that_quotes_it() {
    let j = run(Adapter::Cargo, 101, "error[E0425]: cannot find value `x`\n");
    assert_eq!((j.outcome, j.verdict), (Outcome::Completed, Verdict::Fail));
    assert!(why(&j).contains("E0425"));
}

#[test]
fn a_dying_test_binary_is_a_crash() {
    let output = "\
error: test failed, to rerun pass `--lib`

Caused by:
  process didn't exit successfully: `/t/x` (signal: 11, SIGSEGV: invalid memory reference)
";
    let j = run(Adapter::Cargo, 101, output);
    assert_eq!(j.outcome, Outcome::Crashed);
    assert!(why(&j).contains("SIGSEGV"));
}

#[test]
fn output_that_cannot_be_read_never_passes() {
    for (output, named) in [
        ("", "no libtest summary"),
        ("Finished\n", "no libtest summary"),
        ("test result: fine, 3 passed\n", "unknown libtest output"),
        (
            "test result: ok. 3 succeeded; 0 failed; 0 ignored\n",
            "unknown libtest output",
        ),
        (
            "test result: ok. 0 passed; 0 failed; 2 ignored; 0 measured; 9 filtered out\n",
            "no test ran",
        ),
    ] {
        let j = run(Adapter::Cargo, 0, output);
        assert_eq!(j.verdict, Verdict::Fail, "{output:?}");
        assert!(why(&j).contains(named), "{output:?}: {}", why(&j));
    }
}

#[test]
fn unittest_needs_its_summary() {
    let ok = "....s\n----\nRan 5 tests in 0.1s\n\nOK (skipped=1)\n";
    let j = run(Adapter::PythonUnittest, 0, ok);
    assert_eq!(j.verdict, Verdict::Pass);
    assert_eq!(j.notes["tests_ran"], "5");
    assert_eq!(j.notes["summary"], "OK (skipped=1)");
    let bad = "Ran 5 tests in 0.1s\n\nFAILED (failures=2)\n";
    assert_eq!(
        why(&run(Adapter::PythonUnittest, 1, bad)),
        "FAILED (failures=2)"
    );
    for output in ["", "Ran 0 tests in 0.0s\n\nOK\n", "Ran 1 test in 0.0s\n"] {
        let j = run(Adapter::PythonUnittest, 0, output);
        assert_eq!(j.verdict, Verdict::Fail, "{output:?}");
    }
}

#[test]
fn real_data_that_did_not_all_run_is_a_warning() {
    let totals = |p: u32, s: u32, f: u32| {
        format!(
            "real-data tests: 9 total: 6 executed in full, {p} partial, {s} skipped, {f} failed\n"
        )
    };
    assert_eq!(
        run(Adapter::RealData, 0, &totals(0, 0, 0)).verdict,
        Verdict::Pass
    );
    let partial = run(Adapter::RealData, 0, &totals(2, 1, 0));
    assert_eq!(partial.verdict, Verdict::Warn);
    assert!(why(&partial).contains("2 partial"));
    // `--require` turns the same into an exit code.
    assert_eq!(
        run(Adapter::RealData, 1, &totals(2, 1, 0)).verdict,
        Verdict::Fail
    );
    assert_eq!(
        run(Adapter::RealData, 1, &totals(0, 0, 1)).verdict,
        Verdict::Fail
    );
    assert_eq!(
        run(Adapter::RealData, 0, "nothing\n").verdict,
        Verdict::Fail
    );
}

#[test]
fn a_panicking_program_crashed() {
    let panic = "thread 'main' panicked at src/main.rs:1:1:\nboom\n";
    assert_eq!(run(Adapter::Parity, 101, panic).outcome, Outcome::Crashed);
    let j = run(Adapter::Cooker, 1, "3 ok, 1 failed\n");
    assert_eq!((j.outcome, j.verdict), (Outcome::Completed, Verdict::Fail));
    assert_eq!(run(Adapter::Command, 0, "").verdict, Verdict::Pass);
}

#[test]
fn each_ending_has_its_outcome() {
    for (end, outcome, verdict) in [
        (End::TimedOut, Outcome::TimedOut, Verdict::Fail),
        (End::Cancelled, Outcome::Cancelled, Verdict::Skipped),
        (End::Signalled(6), Outcome::Crashed, Verdict::Fail),
        (End::Exited(-1073741819), Outcome::Crashed, Verdict::Fail),
        (
            End::NotStarted("no such file".into()),
            Outcome::InfrastructureError,
            Verdict::Skipped,
        ),
    ] {
        let j = judged(
            &test(Adapter::Cargo),
            &[StepEnd {
                name: "t".into(),
                end: end.clone(),
                // A summary printed before it ended changes nothing.
                output: OK.into(),
            }],
        );
        assert_eq!((j.outcome, j.verdict), (outcome, verdict), "{end:?}");
        assert!(j.reason.is_some(), "{end:?}");
    }
}

#[test]
fn several_steps_give_the_worst_and_name_what_did_not_pass() {
    let step = |name: &str, end: End| StepEnd {
        name: name.into(),
        end,
        output: String::new(),
    };
    let t = test(Adapter::CTests);
    let j = judged(
        &t,
        &[
            step("compile a", End::Exited(0)),
            step("a", End::Signalled(6)),
            step("compile b", End::Exited(1)),
        ],
    );
    assert_eq!(j.outcome, Outcome::Crashed);
    assert_eq!(why(&j), "a: ended by signal 6; compile b: exit code 1");
    let j = judged(
        &t,
        &[step("compile a", End::Exited(0)), step("a", End::Exited(0))],
    );
    assert_eq!((j.verdict, j.reason), (Verdict::Pass, None));
    assert_eq!(judged(&t, &[]).verdict, Verdict::Fail);
}

#[test]
fn a_measurement_is_not_a_pass() {
    let mut t = test(Adapter::Parity);
    t.category = Category::Performance;
    let j = judged(
        &t,
        &[StepEnd {
            name: "t".into(),
            end: End::Exited(0),
            output: String::new(),
        }],
    );
    assert_eq!(j.verdict, Verdict::NotCompared);
}

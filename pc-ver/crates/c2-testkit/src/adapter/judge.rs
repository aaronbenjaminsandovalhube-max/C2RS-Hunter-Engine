//! Reading how a command ended and what it printed. Where a runner prints a
//! summary, exit code 0 without one is a failure: output this build cannot
//! read must never count as a pass.

use std::collections::BTreeMap;
use std::path::Path;

use super::capture;
use crate::catalog::{Adapter, Category, Test};
use crate::record::{Outcome, Verdict};
use crate::run::process::End;

/// A step that ran: how it ended and what it printed.
#[derive(Debug)]
pub struct StepEnd {
    pub name: String,
    pub end: End,
    pub output: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judgement {
    pub outcome: Outcome,
    pub verdict: Verdict,
    pub reason: Option<String>,
    /// Counts and the like, kept in the result's settings.
    pub notes: BTreeMap<String, String>,
}

impl Judgement {
    pub(super) fn new(outcome: Outcome, verdict: Verdict, reason: impl Into<String>) -> Self {
        let reason = reason.into();
        Self {
            outcome,
            verdict,
            reason: (!reason.is_empty()).then_some(reason),
            notes: BTreeMap::new(),
        }
    }

    pub(super) fn pass() -> Self {
        Self::new(Outcome::Completed, Verdict::Pass, "")
    }

    pub(super) fn fail(reason: impl Into<String>) -> Self {
        Self::new(Outcome::Completed, Verdict::Fail, reason)
    }

    fn crashed(reason: impl Into<String>) -> Self {
        Self::new(Outcome::Crashed, Verdict::Fail, reason)
    }

    /// How bad it is, for a test of several steps.
    fn rank(&self) -> u8 {
        match (self.outcome, self.verdict) {
            (Outcome::Cancelled, _) => 8,
            (Outcome::TimedOut, _) => 7,
            (Outcome::Crashed, _) => 6,
            (Outcome::InfrastructureError, _) => 5,
            (_, Verdict::Fail) => 4,
            (_, Verdict::Warn) => 3,
            (_, Verdict::Pass) => 0,
            _ => 1,
        }
    }
}

/// Test names quoted in a reason, at most this many.
const NAMED: usize = 5;

#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    summaries: usize,
    passed: u64,
    failed: u64,
    ignored: u64,
}

/// Adds up libtest's `test result:` lines.
fn libtest_counts(output: &str) -> Result<Counts, String> {
    let mut c = Counts::default();
    for line in output.lines() {
        let Some(rest) = line.strip_prefix("test result: ") else {
            continue;
        };
        let unknown = || format!("unknown libtest output: {line:?}");
        let (state, counts) = rest.split_once(". ").ok_or_else(unknown)?;
        if !matches!(state, "ok" | "FAILED") {
            return Err(unknown());
        }
        let mut parts = counts.split("; ");
        let mut next = |what: &str| -> Result<u64, String> {
            parts
                .next()
                .and_then(|p| p.strip_suffix(what))
                .and_then(|n| n.trim().parse().ok())
                .ok_or_else(unknown)
        };
        c.passed += next(" passed")?;
        c.failed += next(" failed")?;
        c.ignored += next(" ignored")?;
        c.summaries += 1;
    }
    Ok(c)
}

fn cargo_test(code: i32, output: &str) -> Judgement {
    // Cargo says so when a test binary dies instead of reporting.
    if code != 0 {
        if let Some(line) = output.lines().map(str::trim).find(|l| {
            l.starts_with("process didn't exit successfully:")
                && (l.contains("(signal: ") || l.contains("exit code: 0xc"))
        }) {
            let how = line.rsplit_once('(').map_or(line, |x| x.1);
            return Judgement::crashed(format!(
                "a test binary crashed: {}",
                how.trim_end_matches(')')
            ));
        }
    }
    let counts = match libtest_counts(output) {
        Ok(c) => c,
        Err(why) => return Judgement::fail(why),
    };
    let mut judged = if code != 0 {
        let failed: Vec<&str> = output
            .lines()
            .filter_map(|l| l.strip_prefix("test ")?.strip_suffix(" ... FAILED"))
            .collect();
        if !failed.is_empty() {
            let mut why = format!(
                "{} failed: {}",
                failed.len(),
                failed[..failed.len().min(NAMED)].join(", ")
            );
            if failed.len() > NAMED {
                why.push_str(", ...");
            }
            Judgement::fail(why)
        } else {
            let error = output.lines().find(|l| l.starts_with("error"));
            Judgement::fail(match error {
                Some(e) => format!("exit code {code}: {e}"),
                None => format!("exit code {code}"),
            })
        }
    } else if counts.summaries == 0 {
        Judgement::fail("no libtest summary in the output")
    } else if counts.failed > 0 {
        Judgement::fail(format!(
            "exit code 0 although {} tests failed",
            counts.failed
        ))
    } else if counts.passed == 0 {
        Judgement::fail("no test ran")
    } else {
        Judgement::pass()
    };
    if counts.summaries > 0 {
        for (name, n) in [
            ("tests_passed", counts.passed),
            ("tests_failed", counts.failed),
            ("tests_ignored", counts.ignored),
        ] {
            judged.notes.insert(name.into(), n.to_string());
        }
    }
    judged
}

fn unittest(code: i32, output: &str) -> Judgement {
    let lines: Vec<&str> = output.lines().collect();
    let ran = lines.iter().enumerate().rev().find_map(|(i, l)| {
        let (n, rest) = l.strip_prefix("Ran ")?.split_once(' ')?;
        rest.starts_with("test")
            .then(|| Some((i, n.parse::<u64>().ok()?)))?
    });
    let Some((at, ran)) = ran else {
        return Judgement::fail(if code == 0 {
            "no unittest summary in the output".to_string()
        } else {
            format!("exit code {code}")
        });
    };
    let summary = lines[at + 1..]
        .iter()
        .find(|l| !l.trim().is_empty())
        .copied()
        .unwrap_or_default();
    let mut judged = if code != 0 || summary.starts_with("FAILED") {
        Judgement::fail(if summary.is_empty() {
            format!("exit code {code}")
        } else {
            summary.to_string()
        })
    } else if !summary.starts_with("OK") && !summary.starts_with("NO TESTS RAN") {
        Judgement::fail(format!("unknown unittest summary: {summary:?}"))
    } else if ran == 0 {
        Judgement::fail("no test ran")
    } else {
        Judgement::pass()
    };
    judged.notes.insert("tests_ran".into(), ran.to_string());
    if summary.contains("skipped=") {
        judged.notes.insert("summary".into(), summary.to_string());
    }
    judged
}

/// `tools/real_data_report.py`'s totals line.
fn real_data(code: i32, output: &str) -> Judgement {
    let totals = output.lines().find_map(|l| {
        let (total, rest) = l
            .strip_prefix("real-data tests: ")?
            .split_once(" total: ")?;
        let mut parts = rest.split(", ");
        let mut next =
            |what: &str| -> Option<u64> { parts.next()?.strip_suffix(what)?.parse().ok() };
        Some((
            total.parse::<u64>().ok()?,
            next(" executed in full")?,
            next(" partial")?,
            next(" skipped")?,
            next(" failed")?,
        ))
    });
    let Some((total, full, partial, skipped, failed)) = totals else {
        return Judgement::fail(if code == 0 {
            "no real-data totals in the output".to_string()
        } else {
            format!("exit code {code}")
        });
    };
    let said = format!(
        "{total} tests: {full} in full, {partial} partial, {skipped} skipped, {failed} failed"
    );
    let mut judged = if code != 0 || failed > 0 {
        Judgement::fail(said.clone())
    } else if total == 0 {
        Judgement::fail("no test ran")
    } else if partial + skipped > 0 {
        Judgement::new(Outcome::Completed, Verdict::Warn, said.clone())
    } else {
        Judgement::pass()
    };
    judged.notes.insert("real_data".into(), said);
    judged
}

/// A program that reports with its exit code.
pub(super) fn program(code: i32, output: &str) -> Judgement {
    if code == 0 {
        return Judgement::pass();
    }
    let panic = output
        .lines()
        .find(|l| l.starts_with("thread '") && l.contains("panicked at"));
    match panic {
        Some(line) => Judgement::crashed(format!("exit code {code}: {line}")),
        None => Judgement::fail(format!("exit code {code}")),
    }
}

fn step(t: &Test, s: &StepEnd, out: &Path) -> Judgement {
    match &s.end {
        End::Cancelled => Judgement::new(Outcome::Cancelled, Verdict::Skipped, "cancelled"),
        End::TimedOut => Judgement::new(Outcome::TimedOut, Verdict::Fail, "timed out"),
        End::NotStarted(why) => Judgement::new(
            Outcome::InfrastructureError,
            Verdict::Skipped,
            format!("could not run: {why}"),
        ),
        End::Signalled(signal) => Judgement::crashed(format!("ended by signal {signal}")),
        // Windows reports a crash as a negative status.
        End::Exited(code) if *code < 0 => Judgement::crashed(format!("exit status {code:#x}")),
        End::Exited(code) => match t.adapter {
            Adapter::Cargo => cargo_test(*code, &s.output),
            Adapter::PythonUnittest => unittest(*code, &s.output),
            Adapter::RealData => real_data(*code, &s.output),
            Adapter::Regress => capture::regress(*code, &s.output, out),
            Adapter::TextureReview => capture::texture(t, *code, &s.output, out),
            Adapter::MenuParity => capture::menu_parity(*code, &s.output, out),
            _ => program(*code, &s.output),
        },
    }
}

/// The result of a test from the steps that ran: the worst of them, naming
/// the ones that did not pass. `out` is its `{run}` folder.
pub fn judge(t: &Test, steps: &[StepEnd], out: &Path) -> Judgement {
    let judged: Vec<(&str, Judgement)> = steps
        .iter()
        .map(|s| (s.name.as_str(), step(t, s, out)))
        .collect();
    let Some(worst) = judged.iter().map(|(_, j)| j).max_by_key(|j| j.rank()) else {
        return Judgement::fail("nothing ran");
    };
    let mut result = worst.clone();
    if steps.len() > 1 {
        let why: Vec<String> = judged
            .iter()
            .filter(|(_, j)| j.rank() > 0)
            .map(|(name, j)| format!("{name}: {}", j.reason.as_deref().unwrap_or_default()))
            .collect();
        result.reason = (!why.is_empty()).then(|| why.join("; "));
    }
    // A time or a speed that nothing compares is a measurement, not a pass.
    if t.category == Category::Performance && result.verdict == Verdict::Pass {
        result.verdict = Verdict::NotCompared;
        result.reason = Some("measured; nothing compares the figures yet".into());
    }
    result
}

#[cfg(test)]
#[path = "judge_tests.rs"]
mod tests;

//! Judging the capture runners, from their exit codes and from the records
//! they leave: a run that left no record has not passed, whatever it exited
//! with.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::judge::{program, Judgement};
use crate::catalog::Test;
use crate::platform::Platform;
use crate::record::{Outcome, Verdict};

/// Folders of a capture run that hold working data rather than evidence.
pub const WORKING: [&str; 4] = ["data", "models", "poses", ".bmp"];

/// Every file named `name` under `dir`, not in [`WORKING`] folders.
pub fn find(dir: &Path, name: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let file = entry.file_name();
        let file = file.to_string_lossy();
        match entry.file_type() {
            Ok(t) if t.is_dir() && !WORKING.contains(&file.as_ref()) => {
                out.extend(find(&entry.path(), name));
            }
            Ok(t) if t.is_file() && file == name => out.push(entry.path()),
            _ => {}
        }
    }
    out.sort();
    out
}

fn json(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// The one record named `name` the run left.
fn record(out: &Path, name: &str) -> Result<Value, String> {
    match find(out, name).as_slice() {
        [one] => json(one).ok_or_else(|| format!("{name} cannot be read")),
        [] => Err(format!("the run left no {name}")),
        more => Err(format!("the run left {} files named {name}", more.len())),
    }
}

/// What a failed scenario run says went wrong.
fn scenario_failures(metrics: &Value) -> String {
    let f = &metrics["functional"];
    let mut why = Vec::new();
    if let Some(n) = f["stages"]["failed"].as_u64().filter(|n| *n > 0) {
        why.push(format!("{n} stages failed"));
    }
    if metrics["determinism"]["identical"] == false {
        why.push("repeats differ".into());
    }
    if metrics["render_state"]["identical"] == false {
        why.push("the render pass reached another state".into());
    }
    if let Some(e) = f["setup_error"].as_str() {
        why.push(e.to_string());
    }
    if why.is_empty() {
        "the run failed: see its report".into()
    } else {
        why.join(", ")
    }
}

/// Failures of Wine itself, around the engine (c2-regress's own words).
const WINE_ERRORS: [&str; 3] = [
    "wineboot failed",
    "configuring Wine desktop failed",
    "winepath failed",
];

/// `c2-regress run`, by its exit codes (docs/REGRESSION.md).
pub(super) fn regress(code: i32, output: &str, out: &Path) -> Judgement {
    let said = || {
        output
            .lines()
            .rev()
            .find(|l| l.starts_with("error:"))
            .map_or_else(|| format!("exit code {code}"), str::to_string)
    };
    if code == 3 {
        let mut j = Judgement::new(Outcome::Completed, Verdict::Unsupported, said());
        j.reason
            .get_or_insert_with(|| "the scenario does not cover this game".into());
        return j;
    }
    if code == 2 {
        return if WINE_ERRORS.iter().any(|e| output.contains(e)) {
            Judgement::new(Outcome::InfrastructureError, Verdict::Skipped, said())
        } else {
            Judgement::fail(format!("usage or set-up error: {}", said()))
        };
    }
    if !matches!(code, 0 | 1 | 4 | 5) {
        return program(code, output);
    }
    let metrics = match record(out, "metrics.json") {
        Ok(m) => m,
        Err(why) => return Judgement::fail(format!("exit code {code}, and {why}")),
    };
    if code == 1 {
        return Judgement::fail(scenario_failures(&metrics));
    }
    if metrics["result"] != "passed" {
        return Judgement::fail(format!(
            "exit code {code}, but the run records {}",
            metrics["result"]
        ));
    }
    // `run` exits 0 with performance warnings: only the comparison says so.
    let warnings = record(out, "comparison.json")
        .ok()
        .and_then(|c| c["performance_warnings"].as_u64())
        .unwrap_or(0);
    match code {
        0 | 4 if code == 4 || warnings > 0 => Judgement::new(
            Outcome::Completed,
            Verdict::Warn,
            format!("passed with performance warnings ({warnings})"),
        ),
        5 => Judgement::new(
            Outcome::Completed,
            Verdict::NotCompared,
            "passed, but the visual comparison did not run",
        ),
        _ => Judgement::pass(),
    }
}

/// `c2-pc texture-review` and its original-engine counterpart. A capture that
/// succeeded establishes that the picture is valid, not that it is right:
/// without something compared it is no pass.
pub(super) fn texture(t: &Test, code: i32, output: &str, out: &Path) -> Judgement {
    let review = match record(out, "review.json") {
        Ok(r) => r,
        Err(why) if code == 0 => return Judgement::fail(why),
        Err(_) => return program(code, output),
    };
    let captures = review["captures"].as_array().map_or(&[][..], Vec::as_slice);
    let failures = review["failures"].as_u64();
    let first = review["errors"][0].as_str().unwrap_or_default();
    let counted = |j: Judgement| {
        let mut j = j;
        j.notes
            .insert("captures".into(), captures.len().to_string());
        j
    };
    if code != 0 || failures != Some(0) || captures.is_empty() {
        return counted(Judgement::fail(format!(
            "{} capture failures in {} captures (exit code {code}) {first}",
            failures.map_or_else(|| "unknown".into(), |n| n.to_string()),
            captures.len()
        )));
    }
    if t.platforms == [Platform::OriginalWine] {
        let Some(different) = review["parity_failures"].as_u64() else {
            return counted(Judgement::fail("review.json has no parity count"));
        };
        let mut j = if different == 0 {
            Judgement::pass()
        } else {
            Judgement::new(
                Outcome::Completed,
                Verdict::NeedsReview,
                format!(
                    "{different} of {} captures differ from the original beyond the tolerance",
                    captures.len()
                ),
            )
        };
        j.notes
            .insert("parity_failures".into(), different.to_string());
        return counted(j);
    }
    // A Rust review measures changes only against a baseline.
    if captures.iter().any(|c| !c["changed_fraction"].is_null()) {
        counted(Judgement::pass())
    } else {
        counted(Judgement::new(
            Outcome::Completed,
            Verdict::NotCompared,
            "the captures are valid; there is no baseline to compare them with",
        ))
    }
}

/// `c2-regress menu-parity`: 0 the menus agree, 1 they do not.
pub(super) fn menu_parity(code: i32, output: &str, out: &Path) -> Judgement {
    match (code, record(out, "menu_parity.json")) {
        (0, Ok(_)) => Judgement::pass(),
        (0, Err(why)) => Judgement::fail(why),
        (1, Ok(_)) => Judgement::fail("the two menus start different hunts"),
        _ => program(code, output),
    }
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;

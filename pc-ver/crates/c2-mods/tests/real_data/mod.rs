//! Shared skip handling of the `real_*` tests, which read local game
//! installs under `source/` that are not in the repository.
//!
//! A test that finds its assets missing calls [`skip`] and returns. That is
//! a skip, not a pass: it prints a `C2-REAL-SKIP` line. A test that checks
//! several cases, some needing assets of their own, counts them in [`Cases`]:
//! a missing one is printed as `C2-REAL-PARTIAL`, and a test none of whose
//! cases ran is a skip. `tools/real_data_report.py` counts both. With
//! `C2_REQUIRE_REAL_DATA` set either fails the test, so a machine that is
//! meant to have the assets cannot silently lose coverage.
#![allow(dead_code)]

fn test_name() -> String {
    std::thread::current()
        .name()
        .unwrap_or("unnamed")
        .to_string()
}

/// Fails the test when real-data validation is required. The marker lines are
/// printed before this, so the report can say what was missing.
fn gate(what: &str) {
    assert!(
        std::env::var_os("C2_REQUIRE_REAL_DATA").is_none(),
        "C2-REAL-REQUIRED {}: real-data validation is required (C2_REQUIRE_REAL_DATA) but unavailable: {what}",
        test_name()
    );
}

/// Nothing of the test can run.
pub fn skip(reason: &str) {
    eprintln!("C2-REAL-SKIP {}: {reason}", test_name());
    gate(reason);
}

/// The cases of one test: which ran, and which lacked their assets.
#[must_use = "call finish() once every case has been tried"]
#[derive(Default)]
pub struct Cases {
    ran: usize,
    missing: Vec<(String, String)>,
}

impl Cases {
    /// A case ran its checks.
    pub fn ran(&mut self) {
        self.ran += 1;
    }

    /// `case` could not run.
    pub fn missing(&mut self, case: &str, reason: &str) {
        self.missing.push((case.to_string(), reason.to_string()));
    }

    /// Reports the test as complete, partial or skipped. Call it last, so the
    /// cases that could run have been checked before a required one fails.
    pub fn finish(self) {
        let list: Vec<String> = self
            .missing
            .iter()
            .map(|(case, reason)| format!("{case}: {reason}"))
            .collect();
        if self.ran == 0 {
            if list.is_empty() {
                skip("no case found to check");
            } else {
                skip(&list.join("; "));
            }
        } else if !list.is_empty() {
            for (case, reason) in &self.missing {
                eprintln!("C2-REAL-PARTIAL {} [{case}]: {reason}", test_name());
            }
            gate(&list.join("; "));
        }
    }
}

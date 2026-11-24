//! Shared skip handling of the `real_*` tests, which read local game
//! installs under `source/` that are not in the repository.
//!
//! A test that finds its assets missing calls [`skip`] and returns. That is
//! a skip, not a pass: it prints a `C2-REAL-SKIP` line that
//! `tools/real_data_report.py` counts, and with `C2_REQUIRE_REAL_DATA` set
//! it fails the test instead, so a machine that is meant to have the assets
//! cannot silently lose coverage.

pub fn skip(reason: &str) {
    let test = std::thread::current()
        .name()
        .unwrap_or("unnamed")
        .to_string();
    assert!(
        std::env::var_os("C2_REQUIRE_REAL_DATA").is_none(),
        "{test}: real-data validation is required (C2_REQUIRE_REAL_DATA) but unavailable: {reason}"
    );
    eprintln!("C2-REAL-SKIP {test}: {reason}");
}

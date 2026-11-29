//! Which sessions may go. Only folders under `sessions/` are ever
//! candidates; baselines and references live elsewhere in the store.
//!
//! A session stays when it is pinned, when its record cannot be read, when it
//! failed or is partial and is recent, or when it holds one of the latest runs
//! of some test on some platform.

use std::collections::BTreeMap;
use std::path::Path;

use super::Store;
use crate::platform::Platform;
use crate::record::{Outcome, Session, TestResult, Verdict};
use crate::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retention {
    pub keep_per_test: u32,
    pub failure_days: u32,
}

impl Default for Retention {
    fn default() -> Self {
        Self {
            keep_per_test: 10,
            failure_days: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub id: String,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    pub id: String,
    pub bytes: u64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub keep: Vec<Kept>,
    pub remove: Vec<Removal>,
}

fn failed(r: &TestResult) -> bool {
    matches!(r.verdict, Verdict::Fail | Verdict::ManualFail)
        || matches!(
            r.outcome,
            Outcome::Crashed | Outcome::TimedOut | Outcome::InfrastructureError
        )
}

/// A result of something that ran, so it counts as one of a test's runs.
fn ran(r: &TestResult) -> bool {
    !matches!(r.outcome, Outcome::Blocked | Outcome::Cancelled)
}

/// The size of a folder, not following links.
fn bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => bytes(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

impl Store {
    /// What `gc` would do at `now` (seconds since 1970). Changes nothing.
    pub fn gc_plan(&self, retention: Retention, now: i64) -> Result<Plan, Error> {
        let mut plan = Plan::default();
        // How many newer runs each test and platform has.
        let mut newer: BTreeMap<(String, Platform), u32> = BTreeMap::new();
        let mut ids = self.ids()?;
        ids.reverse();
        for id in ids {
            let session = self.load(&id);
            let why = match &session {
                Err(_) => Some("its record cannot be read".to_string()),
                Ok(s) => self.why_keep(s, retention, now, &newer),
            };
            if let Ok(s) = &session {
                // Once per session, however often it ran the test.
                let mut seen: Vec<(String, Platform)> = s
                    .results
                    .iter()
                    .filter(|r| ran(r))
                    .map(|r| (r.test.clone(), r.platform))
                    .collect();
                seen.sort();
                seen.dedup();
                for key in seen {
                    *newer.entry(key).or_default() += 1;
                }
            }
            match why {
                Some(why) => plan.keep.push(Kept { id, why }),
                None => plan.remove.push(Removal {
                    bytes: bytes(&self.dir(&id)?),
                    id,
                }),
            }
        }
        Ok(plan)
    }

    fn why_keep(
        &self,
        s: &Session,
        retention: Retention,
        now: i64,
        newer: &BTreeMap<(String, Platform), u32>,
    ) -> Option<String> {
        if self.pinned(&s.id) {
            return Some("pinned".into());
        }
        let Some(started) = crate::time::seconds(&s.started_utc) else {
            return Some("its date cannot be read".into());
        };
        let recent = now - started < i64::from(retention.failure_days) * 86_400;
        if recent && s.finished_utc.is_none() {
            return Some("recent, and partial".into());
        }
        if recent && s.results.iter().any(failed) {
            return Some("a recent failure".into());
        }
        s.results
            .iter()
            .filter(|r| ran(r))
            .find(|r| {
                newer
                    .get(&(r.test.clone(), r.platform))
                    .copied()
                    .unwrap_or(0)
                    < retention.keep_per_test
            })
            .map(|r| format!("a latest run of {} on {}", r.test, r.platform.key()))
    }

    /// Removes what `plan` lists, except what was pinned since. Returns the
    /// ids removed.
    pub fn gc_apply(&self, plan: &Plan) -> Result<Vec<String>, Error> {
        let mut removed = Vec::new();
        for r in &plan.remove {
            let dir = self.dir(&r.id)?;
            let real = std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir());
            if !real || self.pinned(&r.id) {
                continue;
            }
            // Links inside it are removed, never what they point to.
            std::fs::remove_dir_all(&dir).map_err(|source| Error::Io {
                path: dir.clone(),
                source,
            })?;
            removed.push(r.id.clone());
        }
        Ok(removed)
    }
}

//! How a run is recorded: a session holds results; each says what happened
//! to the run (its [`Outcome`]) and, separately, what that says about the
//! thing tested (its [`Verdict`]). Only a completed run can pass.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::platform::{Platform, Target};
use crate::Error;

/// The version of these records. A reader refuses any other.
pub const SCHEMA: u32 = 1;

/// What happened to the run itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Completed,
    Crashed,
    TimedOut,
    Cancelled,
    /// A prerequisite was missing or failed; nothing ran.
    Blocked,
    /// The system around the test failed (display, emulator, disk).
    InfrastructureError,
}

/// What the run says about the thing tested.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    Pass,
    Warn,
    Fail,
    NeedsReview,
    NotCompared,
    Skipped,
    Unsupported,
    HardwareOnly,
    ManualPass,
    ManualFail,
}

impl Verdict {
    /// A verdict reached by reading a run's own output.
    fn needs_a_completed_run(self) -> bool {
        matches!(
            self,
            Self::Pass | Self::Warn | Self::NeedsReview | Self::NotCompared
        )
    }

    /// A verdict that means nothing without saying why.
    fn needs_a_reason(self) -> bool {
        matches!(
            self,
            Self::Skipped
                | Self::Unsupported
                | Self::HardwareOnly
                | Self::ManualPass
                | Self::ManualFail
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtifactKind {
    Log,
    Screenshot,
    Metrics,
    Report,
    Other,
}

/// A file a run left, inside its session folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub kind: ArtifactKind,
    /// Relative to the session folder, with `/`.
    pub path: String,
    pub sha256: String,
}

/// The code that was tested.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Build {
    pub commit: Option<String>,
    pub dirty: Option<bool>,
    /// The binary or pack that ran, by name.
    #[serde(default)]
    pub sha256: BTreeMap<String, String>,
}

/// One test on one platform.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestResult {
    /// The catalog id.
    pub test: String,
    /// SHA-256 of the definition that ran (and of its script, if it has one).
    pub definition_sha256: String,
    pub platform: Platform,
    pub target: Target,
    pub outcome: Outcome,
    pub verdict: Verdict,
    pub reason: Option<String>,
    pub started_utc: String,
    pub seconds: f64,
    /// Why the test was run a second time: its first attempt ended in an
    /// infrastructure error. At most once.
    #[serde(default)]
    pub retried: Option<String>,
    #[serde(default)]
    pub build: Build,
    /// Hash of the game files the run read.
    pub content_sha256: Option<String>,
    pub seed: Option<u64>,
    pub resolution: Option<[u32; 2]>,
    pub renderer: Option<String>,
    /// Tools and emulators, by name.
    #[serde(default)]
    pub tool_versions: BTreeMap<String, String>,
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
}

/// The checkout and computer a session ran on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    pub os: String,
    pub arch: String,
    pub checkout_commit: Option<String>,
    pub checkout_dirty: Option<bool>,
}

/// One queue of tests, run together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub schema: u32,
    pub id: String,
    pub started_utc: String,
    /// `None`: the session is partial (still running, or it was killed).
    pub finished_utc: Option<String>,
    /// The test that was running when this was written.
    #[serde(default)]
    pub running: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    /// For an imported session, the folder it was read from. Its files stay
    /// there: this record refers to them and owns none.
    #[serde(default)]
    pub source: Option<String>,
    pub environment: Environment,
    #[serde(default)]
    pub results: Vec<TestResult>,
}

/// A path that stays inside the folder it is relative to, on any system.
fn inside(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':'])
        && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

impl TestResult {
    pub fn validate(&self) -> Result<(), String> {
        let (v, o) = (self.verdict, self.outcome);
        if v.needs_a_completed_run() && o != Outcome::Completed {
            return Err(format!("verdict {v:?} on a run that ended {o:?}"));
        }
        if v.needs_a_reason() && self.reason.as_deref().is_none_or(|r| r.trim().is_empty()) {
            return Err(format!("verdict {v:?} without a reason"));
        }
        if self.target != self.platform.target() {
            return Err(format!(
                "{} results are {:?} results, not {:?}",
                self.platform.key(),
                self.platform.target(),
                self.target
            ));
        }
        if let Some(a) = self.artifacts.iter().find(|a| !inside(&a.path)) {
            return Err(format!(
                "artifact {:?} is not inside the session folder",
                a.path
            ));
        }
        Ok(())
    }
}

impl Session {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA {
            return Err(format!(
                "record schema {}, this build reads {SCHEMA}",
                self.schema
            ));
        }
        for r in &self.results {
            r.validate().map_err(|e| format!("{}: {e}", r.test))?;
        }
        Ok(())
    }

    /// Reads a session record, refusing one that breaks the rules above.
    pub fn parse(file: &str, text: &str) -> Result<Self, Error> {
        let parse = |e: serde_json::Error| Error::Parse {
            file: file.to_string(),
            message: e.to_string(),
        };
        // The version first: another one need not have these fields.
        let value: serde_json::Value = serde_json::from_str(text).map_err(parse)?;
        if value["schema"] != SCHEMA {
            return Err(Error::invalid(
                file,
                format!(
                    "record schema {}, this build reads {SCHEMA}",
                    value["schema"]
                ),
            ));
        }
        let session: Self = serde_json::from_value(value).map_err(parse)?;
        session.validate().map_err(|e| Error::invalid(file, e))?;
        Ok(session)
    }
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;

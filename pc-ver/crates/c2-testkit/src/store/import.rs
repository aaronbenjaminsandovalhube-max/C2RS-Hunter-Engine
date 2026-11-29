//! Records of runs made elsewhere: a Python audit (`audit.json`) or one
//! `c2-regress` run (`manifest.json`). The source is only read, and its files
//! stay there: the session holds results, not copies.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::Store;
use crate::platform::Platform;
use crate::record::{Build, Environment, Outcome, Session, TestResult, Verdict, SCHEMA};
use crate::{read, Error};

#[derive(Deserialize)]
struct Audit {
    schema: u32,
    steps: Vec<Step>,
    #[serde(default)]
    interrupted: bool,
}

#[derive(Deserialize)]
struct Step {
    name: String,
    argv: Vec<String>,
    status: String,
    exit_code: Option<i64>,
    #[serde(default)]
    seconds: f64,
    reason: Option<String>,
}

fn parse<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, Error> {
    serde_json::from_str(&read(path)?).map_err(|e| Error::Parse {
        file: path.display().to_string(),
        message: e.to_string(),
    })
}

fn hash(bytes: &[u8]) -> String {
    c2_mods::recipe::hex_lower(&Sha256::digest(bytes))
}

/// The time a run started: a stamp in its folder's name, else when `file`
/// was last written.
fn started(dir: &Path, file: &Path) -> Result<String, Error> {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    if let Some(stamp) = name
        .split(['-', '_'])
        .find(|p| crate::time::seconds(p).is_some())
    {
        return Ok(stamp.to_string());
    }
    let modified = std::fs::metadata(file)
        .and_then(|m| m.modified())
        .map_err(|source| Error::Io {
            path: file.to_path_buf(),
            source,
        })?;
    let seconds = modified
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    Ok(crate::time::stamp(seconds))
}

fn result(test: String, platform: Platform, started_utc: &str) -> TestResult {
    TestResult {
        test,
        definition_sha256: String::new(),
        platform,
        target: platform.target(),
        outcome: Outcome::Completed,
        verdict: Verdict::Pass,
        reason: None,
        started_utc: started_utc.to_string(),
        seconds: 0.0,
        retried: None,
        build: Build::default(),
        content_sha256: None,
        seed: None,
        resolution: None,
        renderer: None,
        tool_versions: BTreeMap::new(),
        settings: BTreeMap::new(),
        artifacts: Vec::new(),
    }
}

fn after<'a>(argv: &'a [String], flag: &str) -> Option<&'a str> {
    argv.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].as_str())
}

/// The catalog's id for a scenario capture; else a name of the audit's own.
fn step_test(step: &Step) -> (String, Platform) {
    let argv = &step.argv;
    let scenario = after(argv, "--scenario")
        .and_then(|p| Path::new(p).file_stem())
        .map(|s| s.to_string_lossy().into_owned());
    if let (Some(s), Some(game), Some(engine)) =
        (scenario, after(argv, "--game-id"), after(argv, "--engine"))
    {
        return if engine == "original" {
            (
                format!("scenario/{s}/{game}/original"),
                Platform::OriginalWine,
            )
        } else {
            (format!("scenario/{s}/{game}"), Platform::PcLinux)
        };
    }
    let name: String = step.name.chars().map(|c| c.to_ascii_lowercase()).collect();
    // The Python audit runs on Linux.
    (format!("audit/{name}"), Platform::PcLinux)
}

fn audit_step(file: &str, step: &Step, started_utc: &str) -> Result<TestResult, Error> {
    let (test, platform) = step_test(step);
    let mut r = result(test, platform, started_utc);
    let why = |otherwise: &str| step.reason.clone().unwrap_or_else(|| otherwise.to_string());
    let (outcome, verdict, reason) = match step.status.as_str() {
        "passed" => (Outcome::Completed, Verdict::Pass, None),
        "failed" => {
            let code = step.exit_code.unwrap_or(-1);
            // Python writes a signal as a negative exit code.
            let (outcome, said) = if code < 0 {
                (Outcome::Crashed, format!("ended by signal {}", -code))
            } else {
                (Outcome::Completed, format!("exit code {code}"))
            };
            (outcome, Verdict::Fail, Some(said))
        }
        "timeout" => (Outcome::TimedOut, Verdict::Fail, Some(why("timed out"))),
        "interrupted" => (
            Outcome::Cancelled,
            Verdict::Skipped,
            Some(why("interrupted")),
        ),
        "running" => (
            Outcome::Cancelled,
            Verdict::Skipped,
            Some(why("the audit ended while it ran")),
        ),
        "blocked" => (Outcome::Blocked, Verdict::Skipped, Some(why("blocked"))),
        "error" => (
            Outcome::InfrastructureError,
            Verdict::Skipped,
            Some(why("could not run")),
        ),
        other => {
            return Err(Error::invalid(
                file,
                format!("step {}: unknown status {other:?}", step.name),
            ))
        }
    };
    (r.outcome, r.verdict, r.reason) = (outcome, verdict, reason);
    r.seconds = step.seconds;
    r.definition_sha256 = hash(step.argv.join("\0").as_bytes());
    r.settings.insert("audit_step".into(), step.name.clone());
    r.settings.insert("command".into(), step.argv.join(" "));
    Ok(r)
}

fn session(
    dir: &Path,
    started_utc: String,
    finished: bool,
    label: &str,
    results: Vec<TestResult>,
) -> Session {
    Session {
        schema: SCHEMA,
        id: String::new(),
        finished_utc: finished.then(|| started_utc.clone()),
        started_utc,
        running: None,
        label: Some(label.to_string()),
        source: Some(dir.to_string_lossy().into_owned()),
        // Not recorded by either source.
        environment: Environment::default(),
        results,
    }
}

fn audit(dir: &Path) -> Result<Session, Error> {
    let path = dir.join("audit.json");
    let file = path.display().to_string();
    let audit: Audit = parse(&path)?;
    if audit.schema != 1 {
        return Err(Error::invalid(
            file,
            format!("audit schema {}, this build reads 1", audit.schema),
        ));
    }
    let when = started(dir, &path)?;
    let finished = !audit.interrupted && audit.steps.iter().all(|s| s.status != "running");
    let results = audit
        .steps
        .iter()
        .map(|s| audit_step(&file, s, &when))
        .collect::<Result<_, _>>()?;
    Ok(session(dir, when, finished, "imported audit", results))
}

fn regress(dir: &Path) -> Result<Session, Error> {
    let path = dir.join("manifest.json");
    let file = path.display().to_string();
    let manifest: Value = parse(&path)?;
    let text = |v: &Value| v.as_str().map(str::to_string);
    let (Some(scenario), Some(game)) = (
        text(&manifest["scenario"]["id"]),
        text(&manifest["game"]["id"]),
    ) else {
        return Err(Error::invalid(
            file,
            "not a c2-regress manifest: no scenario and game",
        ));
    };
    let original = manifest["platform"] == "original-wine";
    let (test, platform) = if original {
        (
            format!("scenario/{scenario}/{game}/original"),
            Platform::OriginalWine,
        )
    } else if manifest["hardware"]["os"] == "windows" {
        (format!("scenario/{scenario}/{game}"), Platform::PcWindows)
    } else {
        (format!("scenario/{scenario}/{game}"), Platform::PcLinux)
    };
    let when = started(dir, &path)?;
    let mut r = result(test, platform, &when);
    r.definition_sha256 = text(&manifest["scenario"]["file_sha256"]).unwrap_or_default();
    r.build.commit = text(&manifest["build"]["commit"]);
    r.build.dirty = manifest["build"]["dirty"].as_bool();
    if let Some(sha) = text(&manifest["build"]["binary_sha256"]) {
        r.build.sha256.insert("c2-regress".into(), sha);
    }
    if let Some(sha) = text(&manifest["render_build"]["binary_sha256"]) {
        r.build.sha256.insert("c2-pc".into(), sha);
    }
    r.content_sha256 = text(&manifest["content"]["sha256"]);
    r.seed = manifest["seed"].as_u64();
    r.renderer =
        text(&manifest["renderer"]["adapter"]).or_else(|| text(&manifest["renderer"]["backend"]));
    if let Some([w, h]) = manifest["renderer"]["resolution"]
        .as_array()
        .map(Vec::as_slice)
    {
        let side = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
        r.resolution = side(w).zip(side(h)).map(|(w, h)| [w, h]);
    }
    // Without metrics the run did not finish.
    let metrics = dir.join("metrics.json");
    let finished = metrics.exists();
    if finished {
        let metrics: Value = parse(&metrics)?;
        match metrics["result"].as_str() {
            Some("passed") => {}
            Some("failed") => {
                r.verdict = Verdict::Fail;
                r.reason = Some("the run failed: see its report".into());
            }
            other => {
                return Err(Error::invalid(
                    file,
                    format!("metrics.json: unknown result {other:?}"),
                ))
            }
        }
    } else {
        r.outcome = Outcome::Cancelled;
        r.verdict = Verdict::Skipped;
        r.reason = Some("no metrics.json: the run did not finish".into());
    }
    Ok(session(dir, when, finished, "imported run", vec![r]))
}

impl Store {
    /// Records the audit or run in `dir` as a session; returns its id. The
    /// same folder is imported once.
    pub fn import(&self, dir: &Path) -> Result<String, Error> {
        let dir = std::path::absolute(dir).map_err(|source| Error::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let mut session = if dir.join("audit.json").is_file() {
            audit(&dir)?
        } else if dir.join("manifest.json").is_file() {
            regress(&dir)?
        } else {
            return Err(Error::invalid(
                dir.display().to_string(),
                "neither an audit (audit.json) nor a c2-regress run (manifest.json)",
            ));
        };
        let index = self.index()?;
        if let Some((id, _)) = index
            .sessions
            .iter()
            .find(|(_, e)| e.source == session.source)
        {
            return Err(Error::invalid(
                dir.display().to_string(),
                format!("already imported as session {id}"),
            ));
        }
        let (id, _) = self.create_session(&session.started_utc)?;
        session.id = id.clone();
        self.save(&session)?;
        Ok(id)
    }
}

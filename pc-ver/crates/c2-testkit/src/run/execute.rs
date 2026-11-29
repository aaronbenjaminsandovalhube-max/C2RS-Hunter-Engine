//! One test of a session: whether it can run, its commands, its judgement and
//! what is kept of it.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use super::process::{self, End};
use super::{captures, hashes, passed, Planned};
use crate::adapter::headless::{self, Headless};
use crate::adapter::{self, Context, Judgement, NoPlan, Step, StepEnd};
use crate::catalog::{Adapter, Test};
use crate::config::DataKey;
use crate::doctor::{Availability, Doctor, Tools};
use crate::platform::Platform;
use crate::record::{Artifact, ArtifactKind, Build, Outcome, Session, TestResult, Verdict};
use crate::Error;

/// For a test whose entry names no limit.
const TIMEOUT: u32 = 7200;
/// Scenario repeats and picture size when the configuration says nothing.
const REPEAT: u32 = 5;
const SIZE: &str = "960x540";
const LOG: &str = "log.txt";
const FIRST_LOG: &str = "log.attempt1.txt";

pub(super) struct Job<'a> {
    pub doctor: &'a Doctor<'a>,
    pub planned: &'a Planned<'a>,
    pub tools: &'a Tools,
    /// The record so far, with the results of earlier tests.
    pub session: &'a Session,
    /// The session's folder, and this run's folder inside it.
    pub folder: &'a Path,
    pub run: &'a str,
    pub unset: &'a [String],
    /// The test's place in the queue, from 1.
    pub number: usize,
    /// The session's shared working folders.
    pub shared: &'a Path,
    /// `{run}` of each test that passed.
    pub outputs: &'a BTreeMap<String, PathBuf>,
    /// Content hashes already made, by the games they cover.
    pub hashes: &'a mut BTreeMap<Vec<String>, String>,
    pub cancelled: &'a dyn Fn() -> bool,
}

/// Why a test did not start.
struct Not {
    outcome: Outcome,
    verdict: Verdict,
    reason: String,
}

fn blocked(reason: impl Into<String>) -> Not {
    Not {
        outcome: Outcome::Blocked,
        verdict: Verdict::Skipped,
        reason: reason.into(),
    }
}

fn broken(reason: impl Into<String>) -> Not {
    Not {
        outcome: Outcome::InfrastructureError,
        verdict: Verdict::Skipped,
        reason: reason.into(),
    }
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

impl Job<'_> {
    fn test(&self) -> &Test {
        self.planned.test
    }

    /// What stops the test before anything of it starts.
    fn obstacle(&self) -> Option<Not> {
        if (self.cancelled)() {
            return Some(Not {
                outcome: Outcome::Cancelled,
                verdict: Verdict::Skipped,
                reason: "cancelled before it started".into(),
            });
        }
        let platform = self.planned.platform;
        match self.doctor.availability(self.test(), self.tools) {
            Availability::Ready | Availability::Unchecked(_) => {}
            Availability::Blocked(why) => return Some(blocked(why.join("; "))),
            // Not the computer's fault, and nothing here would change it.
            Availability::Manual => {
                return Some(Not {
                    verdict: Verdict::Unsupported,
                    ..blocked("a person runs it")
                })
            }
            Availability::HardwareOnly => {
                return Some(Not {
                    verdict: Verdict::HardwareOnly,
                    ..blocked("needs hardware and a person")
                })
            }
            Availability::Planned(why) => {
                return Some(Not {
                    verdict: Verdict::Unsupported,
                    ..blocked(format!("planned: {why}"))
                })
            }
            Availability::Unsupported(why) => {
                return Some(Not {
                    verdict: Verdict::Unsupported,
                    ..blocked(why)
                })
            }
        }
        if !self.doctor.runs_here(platform) {
            return Some(Not {
                verdict: Verdict::Unsupported,
                ..blocked(format!("{} does not run on this system", platform.key()))
            });
        }
        self.test()
            .needs
            .iter()
            .find(|need| {
                !self
                    .session
                    .results
                    .iter()
                    .any(|r| &r.test == *need && passed(r))
            })
            .map(|need| blocked(format!("needs {need}, which did not pass")))
    }

    fn context(&self, run: &Path) -> Result<Context, Not> {
        let t = self.test();
        let mut games = BTreeMap::new();
        for id in &t.requires.games {
            games.insert(id.clone(), self.doctor.game(id).map_err(blocked)?);
        }
        let mut data = BTreeMap::new();
        for key in &t.requires.data {
            data.insert(*key, self.doctor.data(*key).map_err(blocked)?);
        }
        let platform = self.planned.platform;
        let original = platform == Platform::OriginalWine;
        let python = match t.adapter {
            Adapter::PythonUnittest | Adapter::RealData => true,
            Adapter::TextureReview => original,
            _ => false,
        };
        let python = python
            .then(|| self.doctor.python().map_err(blocked))
            .transpose()?;
        let deps = t
            .needs
            .iter()
            .filter_map(|n| Some((n.clone(), self.outputs.get(n)?.clone())))
            .collect();
        let (config, repo, host) = (self.doctor.config, self.doctor.repo, self.doctor.host);
        let build_dir = config
            .pc
            .build_dir
            .as_ref()
            .map(|d| config.resolve(d, repo));
        let bin = build_dir
            .clone()
            .unwrap_or_else(|| repo.join("pc-ver/target"))
            .join("release");
        let repeat = original
            .then_some(config.pc.original_repeat)
            .flatten()
            .or(config.pc.repeat)
            .unwrap_or(REPEAT);
        let baseline = config.baselines.get(&t.id).map(|b| {
            if b == "published" {
                b.clone()
            } else {
                config.resolve(b, repo).display().to_string()
            }
        });
        let mut env = config.env.get(&platform).cloned().unwrap_or_default();
        // A configured Wine is also the one its own tools come from.
        if let Some(folder) = config
            .pc
            .wine
            .as_ref()
            .filter(|_| original)
            .and_then(|w| config.resolve(w, repo).parent().map(Path::to_path_buf))
        {
            let mut search = vec![folder];
            if let Some(path) = host.env("PATH") {
                search.extend(std::env::split_paths(&path));
            }
            let joined =
                std::env::join_paths(search).map_err(|e| blocked(format!("pc.wine: {e}")))?;
            env.entry("PATH".into())
                .or_insert_with(|| joined.to_string_lossy().into_owned());
        }
        let headless = if original && !self.doctor.visible {
            let runtime = host
                .env("XDG_RUNTIME_DIR")
                .ok_or_else(|| blocked("the headless session needs XDG_RUNTIME_DIR"))?;
            // Short, as socket paths are limited; the session's own.
            let name = self.session.id.rsplit('-').next().unwrap_or_default();
            Some(Headless {
                home: self.shared.join("_home"),
                runtime: Path::new(&runtime).join(format!("c2t-{name}-{}", self.number)),
            })
        } else {
            None
        };
        Ok(Context {
            repo: repo.to_path_buf(),
            out: run.join("out"),
            work: run.join("work"),
            games,
            data,
            deps,
            python,
            build_dir,
            unset: self.unset.to_vec(),
            platform,
            bin,
            shared: self.shared.to_path_buf(),
            repeat,
            size: config.pc.size.clone().unwrap_or_else(|| SIZE.into()),
            baseline,
            env,
            headless,
            python_user_base: host
                .env("PYTHONUSERBASE")
                .map(PathBuf::from)
                .or_else(|| host.env("HOME").map(|h| Path::new(&h).join(".local"))),
        })
    }

    /// What the record says about the code and files tested.
    fn provenance(&mut self, context: &Context, result: &mut TestResult) -> Result<(), Not> {
        let t = self.planned.test;
        for tool in &self.doctor.needed_tools(t) {
            if let Some(Ok(version)) = self.tools.get(tool) {
                let name = serde_json::to_value(tool)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string))
                    .unwrap_or_default();
                result.tool_versions.insert(name, version.clone());
            }
        }
        if !context.games.is_empty() {
            let key: Vec<String> = context.games.keys().cloned().collect();
            let hash = match self.hashes.get(&key) {
                Some(h) => h.clone(),
                None => {
                    let games: Vec<(&str, PathBuf)> = context
                        .games
                        .iter()
                        .map(|(id, p)| (id.as_str(), p.clone()))
                        .collect();
                    let h = hashes::games(&games)
                        .map_err(|e| broken(format!("reading the game files: {e}")))?;
                    self.hashes.insert(key, h.clone());
                    h
                }
            };
            result.content_sha256 = Some(hash);
        }
        // Files a test runs, as opposed to reads.
        for key in [DataKey::Pack3ds, DataKey::AndroidApk] {
            if let Some(path) = context.data.get(&key).and_then(|p| p.first()) {
                let hash = hashes::file(path)
                    .map_err(|e| broken(format!("reading {}: {e}", path.display())))?;
                result.build.sha256.insert(key.key().into(), hash);
            }
        }
        Ok(())
    }

    /// Runs the steps once, into `log`.
    fn attempt(&self, steps: &[Step], log: &Path) -> Result<(Vec<StepEnd>, usize), Error> {
        let mut file = File::create(log).map_err(io(log))?;
        let limit = Duration::from_secs(self.test().timeout_seconds.unwrap_or(TIMEOUT).into());
        let started = Instant::now();
        let mut ends: Vec<StepEnd> = Vec::new();
        let mut leftovers = 0;
        let mut last_passed = true;
        for (i, step) in steps.iter().enumerate() {
            if step.needs_previous && !last_passed {
                writeln!(file, "== {}: not run, the step before it failed", step.name)
                    .map_err(io(log))?;
                continue;
            }
            writeln!(
                file,
                "== {}: {} {}",
                step.name,
                step.spec.program.display(),
                step.spec.args.join(" ")
            )
            .map_err(io(log))?;
            // The command writes through the same file position.
            let from = file.stream_position().map_err(io(log))?;
            let job = format!("{}_{}_{i}", self.session.id, self.run);
            let mut finished = process::run(
                &step.spec,
                &file,
                &job,
                limit.saturating_sub(started.elapsed()),
                self.cancelled,
            );
            leftovers += finished.leftovers;
            // What surrounds the command does not say how it ended.
            if let Some(status) = &step.status {
                finished.end = headless::inner_end(finished.end, status);
            }
            let all = std::fs::read(log).map_err(io(log))?;
            let output = all.get(from as usize..).unwrap_or_default();
            let stop = matches!(
                finished.end,
                End::TimedOut | End::Cancelled | End::NotStarted(_)
            );
            if let End::NotStarted(why) = &finished.end {
                writeln!(file, "could not start: {why}").map_err(io(log))?;
            }
            last_passed = finished.end == End::Exited(0);
            ends.push(StepEnd {
                name: step.name.clone(),
                output: String::from_utf8_lossy(output).into_owned(),
                end: finished.end,
            });
            if stop {
                break;
            }
        }
        Ok((ends, leftovers))
    }

    fn artifact(&self, path: &str) -> Option<Artifact> {
        let full = self.folder.join(path);
        let kind = match full.extension().and_then(|e| e.to_str()) {
            _ if path.ends_with(LOG) || path.ends_with(FIRST_LOG) => ArtifactKind::Log,
            Some("png" | "bmp" | "jpg") => ArtifactKind::Screenshot,
            Some("html" | "pdf") => ArtifactKind::Report,
            Some("json" | "csv" | "jsonl") => ArtifactKind::Metrics,
            _ => ArtifactKind::Other,
        };
        Some(Artifact {
            kind,
            path: path.to_string(),
            sha256: hashes::file(&full).ok()?,
        })
    }

    /// Runs the commands, again once if the system around them failed.
    fn commands(
        &mut self,
        context: &Context,
        steps: &[Step],
        result: &mut TestResult,
    ) -> Result<(), Error> {
        let run = self.folder.join(self.run);
        let log = run.join(LOG);
        let mut leftovers = 0;
        let judged: Judgement = loop {
            for dir in [&context.out, &context.work] {
                std::fs::create_dir_all(dir).map_err(io(dir))?;
            }
            captures::prepare(context)?;
            let since = SystemTime::now();
            let attempted = self.attempt(steps, &log);
            captures::finish(context);
            let (ends, left) = attempted?;
            leftovers += left;
            let judged = adapter::judge(self.test(), &ends, &context.out);
            if context.platform == Platform::OriginalWine && judged.outcome != Outcome::Completed {
                captures::salvage(context, since);
            }
            if judged.outcome != Outcome::InfrastructureError
                || result.retried.is_some()
                || (self.cancelled)()
            {
                break judged;
            }
            result.retried = Some(judged.reason.unwrap_or_default());
            let first = run.join(FIRST_LOG);
            std::fs::rename(&log, &first).map_err(io(&first))?;
            // The second attempt starts as the first did.
            for dir in [&context.out, &context.work] {
                std::fs::remove_dir_all(dir).map_err(io(dir))?;
            }
        };
        (result.outcome, result.verdict, result.reason) =
            (judged.outcome, judged.verdict, judged.reason);
        result.settings.extend(judged.notes);
        if leftovers > 0 {
            result
                .settings
                .insert("leftover_processes_ended".into(), leftovers.to_string());
        }
        let missing: Vec<&str> = self
            .test()
            .outputs
            .iter()
            .filter(|o| !context.out.join(o).is_file())
            .map(String::as_str)
            .collect();
        if passed(result) && !missing.is_empty() {
            result.verdict = Verdict::Fail;
            result.reason = Some(format!("did not leave {}", missing.join(", ")));
        }
        let mut kept = vec![LOG.to_string(), FIRST_LOG.to_string()];
        let adapter = self.test().adapter;
        let files = if captures::is_capture(adapter) {
            captures::describe(adapter, &context.out, result);
            captures::evidence(&context.out)
        } else {
            self.test().outputs.clone()
        };
        kept.extend(files.iter().map(|o| format!("out/{o}")));
        result.artifacts = kept
            .iter()
            .filter_map(|p| self.artifact(&format!("{}/{p}", self.run)))
            .collect();
        // Working copies go; a link in them goes, never what it points to.
        if let Err(e) = std::fs::remove_dir_all(&context.work) {
            result
                .settings
                .insert("work_folder_left".into(), e.to_string());
        }
        Ok(())
    }
}

/// Runs one test. An error is the store's: whatever happens to the test is
/// said in its result.
pub(super) fn execute(mut job: Job) -> Result<TestResult, Error> {
    let t = job.planned.test;
    let platform = job.planned.platform;
    let definition = serde_json::to_vec(t).map_err(|e| Error::Parse {
        file: t.id.clone(),
        message: e.to_string(),
    })?;
    let environment = &job.session.environment;
    let mut result = TestResult {
        test: t.id.clone(),
        definition_sha256: hashes::bytes(&definition),
        platform,
        target: platform.target(),
        outcome: Outcome::Completed,
        verdict: Verdict::Pass,
        reason: None,
        started_utc: crate::time::now(),
        seconds: 0.0,
        retried: None,
        build: Build {
            commit: environment.checkout_commit.clone(),
            dirty: environment.checkout_dirty,
            sha256: BTreeMap::new(),
        },
        content_sha256: None,
        seed: None,
        resolution: None,
        renderer: None,
        tool_versions: BTreeMap::new(),
        settings: BTreeMap::new(),
        artifacts: Vec::new(),
    };
    let started = Instant::now();
    let run = job.folder.join(job.run);
    let planned = match job.obstacle() {
        Some(not) => Err(not),
        None => job.context(&run).and_then(|context| {
            let steps = adapter::plan(t, &context).map_err(|e| match e {
                NoPlan::Unsupported(why) => Not {
                    verdict: Verdict::Unsupported,
                    ..blocked(why)
                },
                NoPlan::Broken(why) => broken(why),
            })?;
            job.provenance(&context, &mut result)?;
            Ok((context, steps))
        }),
    };
    match planned {
        Err(not) => {
            (result.outcome, result.verdict) = (not.outcome, not.verdict);
            result.reason = Some(not.reason);
        }
        Ok((context, steps)) => {
            if let Some(step) = steps.first() {
                for (name, value) in &step.spec.env {
                    result.settings.insert(format!("env.{name}"), value.clone());
                }
            }
            job.commands(&context, &steps, &mut result)?;
        }
    }
    result.seconds = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
    Ok(result)
}

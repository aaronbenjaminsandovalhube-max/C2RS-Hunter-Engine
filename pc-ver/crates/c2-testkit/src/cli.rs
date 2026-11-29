//! The commands that run tests and read their history.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use anyhow::{bail, Context, Result};
use c2_testkit::catalog::{Catalog, Category};
use c2_testkit::config::{default_path, Config};
use c2_testkit::doctor::Doctor;
use c2_testkit::host::{Host, System};
use c2_testkit::record::{Outcome, Session, TestResult, Verdict};
use c2_testkit::run::{select, Event, Runner, Selection};
use c2_testkit::store::gc::Retention;
use c2_testkit::store::Store;

use super::{configuration, Args, USAGE};

/// The store, relative to the checkout, when nothing else names one.
const DEFAULT_STORE: &str = "regression-sim-recordings/lab";

struct Setup {
    repo: PathBuf,
    config: Config,
    store: Store,
    /// One per user, so two stores do not run at once either.
    lock: PathBuf,
}

fn setup(a: &Args) -> Result<Setup> {
    let repo = a.repo()?;
    let host = System;
    let (config, _) = configuration(a, &host)?;
    let root = match (a.get("--store"), &config.store.path) {
        (Some(dir), _) => std::path::absolute(dir)?,
        (None, Some(path)) => config.resolve(path, &repo),
        (None, None) => repo.join(DEFAULT_STORE),
    };
    let lock = default_path(host.os(), |k| host.env(k))
        .and_then(|p| Some(p.parent()?.to_path_buf()))
        .unwrap_or_else(|| root.clone())
        .join("run.lock");
    Ok(Setup {
        repo,
        config,
        store: Store::new(root),
        lock,
    })
}

/// `pass`, `not-compared`, ...: the records' own spelling.
fn word(value: impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn line(r: &TestResult) -> String {
    let outcome = if r.outcome == Outcome::Completed {
        String::new()
    } else {
        format!(" ({})", word(r.outcome))
    };
    let reason = r.reason.as_deref().unwrap_or_default();
    let again = if r.retried.is_some() {
        " [second attempt]"
    } else {
        ""
    };
    format!(
        "{:<13} {:>8.1} s{outcome}{again}  {reason}",
        word(r.verdict),
        r.seconds
    )
}

fn failed(r: &TestResult) -> bool {
    matches!(r.verdict, Verdict::Fail | Verdict::ManualFail)
        || matches!(
            r.outcome,
            Outcome::Crashed
                | Outcome::TimedOut
                | Outcome::Cancelled
                | Outcome::InfrastructureError
        )
}

/// 1 when something failed; 3 when a test was blocked or nothing ran.
fn exit_code(results: &[TestResult]) -> u8 {
    let blocked = |r: &TestResult| r.outcome == Outcome::Blocked && r.verdict == Verdict::Skipped;
    if results.iter().any(failed) {
        1
    } else if results.iter().any(blocked)
        || !results.iter().any(|r| r.outcome == Outcome::Completed)
    {
        3
    } else {
        0
    }
}

fn counts<'a>(verdicts: impl Iterator<Item = &'a Verdict>) -> String {
    let mut n = BTreeMap::new();
    for v in verdicts {
        *n.entry(word(v)).or_insert(0) += 1;
    }
    if n.is_empty() {
        return "no results".into();
    }
    let parts: Vec<String> = n.iter().map(|(k, n)| format!("{n} {k}")).collect();
    parts.join(", ")
}

fn selection(a: &Args, catalog: &Catalog) -> Result<Selection> {
    let category = a
        .get("--category")
        .map(|name| {
            catalog
                .tests
                .iter()
                .map(|t| t.category)
                .find(|c| Category::key(*c) == name)
                .with_context(|| format!("no test has category {name:?}"))
        })
        .transpose()?;
    Ok(Selection {
        ids: a.words.clone(),
        groups: a.all_of("--group"),
        category,
        platform: a.platform()?,
        all: a.has("--all"),
    })
}

fn run(a: &Args, out: &mut dyn Write) -> Result<ExitCode> {
    let s = setup(a)?;
    let catalog = Catalog::load(&s.repo)?;
    let host = System;
    let queue = select(&catalog, &selection(a, &catalog)?, host.os())?;
    if a.has("--dry-run") {
        let doctor = Doctor {
            config: &s.config,
            repo: &s.repo,
            host: &host,
            visible: a.has("--visible"),
        };
        let tools = doctor.tools(queue.iter().map(|p| p.test));
        for p in &queue {
            let state = doctor.availability(p.test, &tools);
            writeln!(
                out,
                "{}  {}  {}  {}",
                p.test.id,
                p.platform.key(),
                state.key(),
                state.reasons().join("; ")
            )?;
        }
        writeln!(
            out,
            "{} tests would run into {}",
            queue.len(),
            s.store.root().display()
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    let cancel = AtomicBool::new(false);
    let runner = Runner {
        repo: &s.repo,
        config: &s.config,
        host: &host,
        catalog: &catalog,
        store: &s.store,
        lock: &s.lock,
        cancel: &cancel,
        visible: a.has("--visible"),
        keep_work: a.has("--keep-work"),
    };
    // A reader that goes away must not stop the tests.
    let mut show = |event: Event| {
        let _ = match event {
            Event::Session { id, dir, total } => {
                writeln!(out, "Session {id}: {total} tests\n{}", dir.display())
            }
            Event::Starting {
                number,
                total,
                test,
            } => writeln!(out, "[{number}/{total}] {test}").and_then(|()| out.flush()),
            Event::Finished(r) => writeln!(out, "      {}", line(r)),
        };
    };
    let session = runner.run(&queue, a.get("--label"), &mut show)?;
    writeln!(
        out,
        "{}\nc2test show {}",
        counts(session.results.iter().map(|r| &r.verdict)),
        session.id
    )?;
    Ok(ExitCode::from(exit_code(&session.results)))
}

fn state(session: &Session) -> String {
    match (&session.finished_utc, &session.running) {
        (Some(at), _) => format!("finished {at}"),
        (None, Some(test)) => format!("partial: running {test}, or stopped while it ran"),
        (None, None) => "partial".into(),
    }
}

/// The session a command names, or the latest.
fn named(a: &Args, store: &Store) -> Result<String> {
    match a.words.as_slice() {
        [] => Ok(store.resolve("latest")?),
        [name] => Ok(store.resolve(name)?),
        _ => bail!("one SESSION at a time\n\n{USAGE}"),
    }
}

fn show(a: &Args, out: &mut dyn Write) -> Result<ExitCode> {
    let s = setup(a)?;
    let id = named(a, &s.store)?;
    let session = s.store.load(&id)?;
    if a.has("--json") {
        writeln!(out, "{}", serde_json::to_string_pretty(&session)?)?;
        return Ok(ExitCode::SUCCESS);
    }
    let dir = s.store.dir(&id)?;
    writeln!(out, "Session {id}, started {}", session.started_utc)?;
    writeln!(out, "{}", state(&session))?;
    if let Some(label) = &session.label {
        writeln!(out, "Label: {label}")?;
    }
    match &session.source {
        Some(from) => writeln!(out, "Imported from {from}")?,
        None => writeln!(out, "Folder: {}", dir.display())?,
    }
    if let Some(commit) = &session.environment.checkout_commit {
        let dirty = match session.environment.checkout_dirty {
            Some(true) => " with changes",
            _ => "",
        };
        writeln!(out, "Checkout: {commit}{dirty}")?;
    }
    if s.store.pinned(&id) {
        writeln!(out, "Pinned")?;
    }
    writeln!(out)?;
    let width = session
        .results
        .iter()
        .map(|r| r.test.len())
        .max()
        .unwrap_or(0);
    for r in &session.results {
        writeln!(out, "{:width$}  {}", r.test, line(r))?;
        if failed(r) {
            for artifact in &r.artifacts {
                writeln!(
                    out,
                    "{:width$}    {}",
                    "",
                    dir.join(&artifact.path).display()
                )?;
            }
        }
    }
    writeln!(
        out,
        "{}",
        counts(session.results.iter().map(|r| &r.verdict))
    )?;
    Ok(ExitCode::SUCCESS)
}

fn history(a: &Args, out: &mut dyn Write) -> Result<ExitCode> {
    if !a.words.is_empty() {
        bail!("history takes no {:?}\n\n{USAGE}", a.words);
    }
    let s = setup(a)?;
    let limit: usize = match a.get("--limit") {
        Some(n) => n.parse().context("--limit needs a number")?,
        None => 20,
    };
    let index = if a.has("--rebuild") {
        s.store.rebuild_index()?
    } else {
        s.store.index()?
    };
    let newest = index.sessions.iter().rev();
    let mut shown = 0;
    match a.get("--test") {
        Some(test) => {
            let rows = newest.flat_map(|(id, e)| {
                e.results
                    .iter()
                    .filter(move |r| r.test == test)
                    .map(move |r| (id, r))
            });
            for (id, r) in rows.take(limit) {
                writeln!(
                    out,
                    "{id}  {:<13}  {:<13} {:>8.1} s  {}",
                    r.platform.key(),
                    word(r.verdict),
                    r.seconds,
                    r.reason.as_deref().unwrap_or_default()
                )?;
                shown += 1;
            }
        }
        None => {
            for (id, e) in newest.take(limit) {
                shown += 1;
                if let Some(why) = &e.error {
                    writeln!(out, "{id}  UNREADABLE  {why}")?;
                    continue;
                }
                let mut notes = Vec::new();
                if !e.finished {
                    notes.push("partial".to_string());
                }
                if s.store.pinned(id) {
                    notes.push("pinned".to_string());
                }
                notes.extend(e.label.clone());
                writeln!(
                    out,
                    "{id}  {}  {}",
                    counts(e.results.iter().map(|r| &r.verdict)),
                    notes.join(", ")
                )?;
            }
        }
    }
    if shown == 0 {
        writeln!(out, "Nothing recorded in {}", s.store.root().display())?;
    }
    Ok(ExitCode::SUCCESS)
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

fn gc(a: &Args, out: &mut dyn Write) -> Result<ExitCode> {
    if !a.words.is_empty() {
        bail!("gc takes no {:?}\n\n{USAGE}", a.words);
    }
    let s = setup(a)?;
    let default = Retention::default();
    let retention = Retention {
        keep_per_test: s
            .config
            .store
            .keep_per_test
            .unwrap_or(default.keep_per_test),
        failure_days: s
            .config
            .store
            .keep_failure_days
            .unwrap_or(default.failure_days),
    };
    let apply = a.has("--apply");
    // Nothing is removed while a session is being written.
    let _held = apply.then(|| c2_testkit::run::lock(&s.lock)).transpose()?;
    let now = c2_testkit::time::seconds(&c2_testkit::time::now()).context("the clock")?;
    let plan = s.store.gc_plan(retention, now)?;
    writeln!(
        out,
        "Keeping the last {} runs of each test and platform, failures and partial runs for {} days, \
         and pinned sessions.",
        retention.keep_per_test, retention.failure_days
    )?;
    for r in &plan.remove {
        writeln!(out, "  {}  {}", r.id, megabytes(r.bytes))?;
    }
    let total: u64 = plan.remove.iter().map(|r| r.bytes).sum();
    if apply {
        let removed = s.store.gc_apply(&plan)?;
        s.store.index()?;
        writeln!(
            out,
            "Removed {} sessions ({}); {} kept.",
            removed.len(),
            megabytes(total),
            plan.keep.len()
        )?;
    } else {
        writeln!(
            out,
            "Would remove {} sessions ({}); {} kept. Nothing was changed (--apply removes them).",
            plan.remove.len(),
            megabytes(total),
            plan.keep.len()
        )?;
    }
    Ok(ExitCode::SUCCESS)
}

fn pin(a: &Args, pinned: bool, out: &mut dyn Write) -> Result<ExitCode> {
    if a.words.len() != 1 {
        bail!("name one SESSION\n\n{USAGE}");
    }
    let s = setup(a)?;
    let id = named(a, &s.store)?;
    s.store.set_pinned(&id, pinned)?;
    writeln!(
        out,
        "{id} is {}",
        if pinned { "pinned" } else { "not pinned" }
    )?;
    Ok(ExitCode::SUCCESS)
}

fn cancel(a: &Args, out: &mut dyn Write) -> Result<ExitCode> {
    let s = setup(a)?;
    let id = named(a, &s.store)?;
    if s.store.load(&id)?.finished_utc.is_some() {
        bail!("session {id} has finished");
    }
    // A free lock means the run ended without finishing its record.
    if c2_testkit::run::lock(&s.lock).is_ok() {
        bail!("no run is in progress: session {id} was stopped earlier");
    }
    s.store.request_cancel(&id)?;
    writeln!(out, "Asked session {id} to stop")?;
    Ok(ExitCode::SUCCESS)
}

fn import(a: &Args, out: &mut dyn Write) -> Result<ExitCode> {
    if a.words.is_empty() {
        bail!("name at least one folder\n\n{USAGE}");
    }
    let s = setup(a)?;
    let doctor = Doctor {
        config: &s.config,
        repo: &s.repo,
        host: &System,
        visible: false,
    };
    if let Some(why) = doctor.inside_a_game(s.store.root()) {
        bail!("store: {why}");
    }
    for dir in &a.words {
        let id = s.store.import(Path::new(dir))?;
        let session = s.store.load(&id)?;
        writeln!(
            out,
            "{id}  {}",
            counts(session.results.iter().map(|r| &r.verdict))
        )?;
    }
    Ok(ExitCode::SUCCESS)
}

pub(crate) fn command(name: &str, rest: &[String], out: &mut dyn Write) -> Result<ExitCode> {
    let mut allowed = vec!["--repo", "--config", "--store"];
    allowed.extend::<&[&str]>(match name {
        "run" => &[
            "--group",
            "--category",
            "--platform",
            "--all",
            "--label",
            "--dry-run",
            "--visible",
            "--keep-work",
        ],
        "show" => &["--json"],
        "history" => &["--test", "--limit", "--rebuild"],
        "gc" => &["--apply"],
        _ => &[],
    });
    let a = Args::parse(rest, &allowed)?;
    match name {
        "run" => run(&a, out),
        "show" => show(&a, out),
        "history" => history(&a, out),
        "gc" => gc(&a, out),
        "pin" => pin(&a, true, out),
        "unpin" => pin(&a, false, out),
        "cancel" => cancel(&a, out),
        "import" => import(&a, out),
        _ => bail!("unknown command {name:?}\n\n{USAGE}"),
    }
}

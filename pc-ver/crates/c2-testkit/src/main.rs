//! `c2test`: the regression system's command line (docs/REGRESSION.md,
//! "Test catalog" and "Running tests").

mod cli;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use c2_testkit::catalog::{Catalog, Category, Test, DIR};
use c2_testkit::config::{default_path, Config};
use c2_testkit::doctor::{Doctor, Report};
use c2_testkit::host::{Host, System};
use c2_testkit::import;
use c2_testkit::platform::Platform;

const USAGE: &str = "\
usage:
  c2test list         [--category NAME] [--platform NAME] [--json]
                      every test: id, category, platforms, name
  c2test doctor       [--config FILE] [--platform NAME] [--visible] [--json]
                      tools, configured paths, and whether each test can run
                      here; runs no test and writes nothing
  c2test import-audit AUDIT.toml [--out FILE]
                      a configuration from a regression-audit.toml; never
                      overwrites one

  c2test run          [ID...] [--group NAME] [--category NAME]
                      [--platform NAME] [--all] [--label TEXT] [--dry-run]
                      [--visible] [--keep-work]
                      runs the selected tests, one at a time, into a new
                      session; --group data selects every data/ test. The
                      original engine runs headless; --visible lets it open
                      on this desktop instead. --keep-work keeps its game
                      copies and Wine prefixes
  c2test show         [SESSION] [--json]     one session (default: latest)
  c2test history      [--test ID] [--limit N] [--rebuild]
  c2test gc           [--apply]
                      what retention would remove; removes only with --apply
  c2test pin | unpin  SESSION                a pinned session is kept
  c2test cancel       [SESSION]              stops a running session
  c2test import       DIR...
                      records an audit folder or c2-regress run folder as a
                      session; reads them only

  --repo DIR          the checkout (default: the one holding the current folder)
  --config FILE       default: c2test/config.toml in your configuration folder
  --store DIR         where sessions are kept (default: store.path, else
                      regression-sim-recordings/lab in the checkout)
  SESSION             latest, a session id, or the start of one

Exit codes: 0 done; 1 doctor found configured paths that are wrong, or a test
failed, crashed, timed out or was cancelled; 2 usage, catalog, configuration
or store error; 3 nothing failed, but a selected test was blocked, or none ran.";

const VALUE_FLAGS: [&str; 10] = [
    "--repo",
    "--config",
    "--category",
    "--platform",
    "--out",
    "--store",
    "--group",
    "--label",
    "--test",
    "--limit",
];
const SWITCHES: [&str; 7] = [
    "--json",
    "--all",
    "--apply",
    "--rebuild",
    "--dry-run",
    "--visible",
    "--keep-work",
];

#[derive(Debug, Default)]
struct Args {
    words: Vec<String>,
    values: Vec<(String, String)>,
    switches: Vec<String>,
}

impl Args {
    /// Unknown flags, flags without a value and flags a command does not take
    /// are errors: a mistyped filter must not list everything.
    fn parse(raw: &[String], allowed: &[&str]) -> Result<Self> {
        let mut a = Self::default();
        let mut it = raw.iter();
        while let Some(word) = it.next() {
            if !word.starts_with("--") {
                a.words.push(word.clone());
                continue;
            }
            if !allowed.contains(&word.as_str()) {
                bail!("this command takes no {word}\n\n{USAGE}");
            }
            if SWITCHES.contains(&word.as_str()) {
                a.switches.push(word.clone());
            } else if VALUE_FLAGS.contains(&word.as_str()) {
                match it.next() {
                    Some(v) if !v.starts_with("--") => a.values.push((word.clone(), v.clone())),
                    _ => bail!("{word} needs a value\n\n{USAGE}"),
                }
            }
        }
        Ok(a)
    }

    fn get(&self, flag: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(k, _)| k == flag)
            .map(|(_, v)| v.as_str())
    }

    /// Every value of a flag that may be repeated.
    fn all_of(&self, flag: &str) -> Vec<String> {
        self.values
            .iter()
            .filter(|(k, _)| k == flag)
            .map(|(_, v)| v.clone())
            .collect()
    }

    fn has(&self, switch: &str) -> bool {
        self.switches.iter().any(|s| s == switch)
    }

    fn platform(&self) -> Result<Option<Platform>> {
        self.get("--platform")
            .map(|key| {
                Platform::from_key(key).with_context(|| {
                    let all: Vec<&str> = Platform::ALL.iter().map(|p| p.key()).collect();
                    format!("no platform {key:?} (one of {})", all.join(", "))
                })
            })
            .transpose()
    }

    fn repo(&self) -> Result<PathBuf> {
        if let Some(dir) = self.get("--repo") {
            return Ok(std::path::absolute(dir)?);
        }
        let here = std::env::current_dir()?;
        here.ancestors()
            .find(|d| d.join(DIR).is_dir())
            .map(Path::to_path_buf)
            .context("not inside a checkout: give --repo DIR")
    }
}

fn matches(t: &Test, platform: Option<Platform>) -> bool {
    platform.is_none_or(|p| t.platforms.contains(&p))
}

fn list(a: &Args, out: &mut dyn std::io::Write) -> Result<ExitCode> {
    let catalog = Catalog::load(&a.repo()?)?;
    let platform = a.platform()?;
    let category = a.get("--category");
    if let Some(c) = category {
        if !catalog.tests.iter().any(|t| t.category.key() == c) {
            let mut all: Vec<&str> = catalog
                .tests
                .iter()
                .map(|t| Category::key(t.category))
                .collect();
            all.sort_unstable();
            all.dedup();
            bail!("no test has category {c:?} (in use: {})", all.join(", "));
        }
    }
    let tests: Vec<&Test> = catalog
        .tests
        .iter()
        .filter(|t| matches(t, platform) && category.is_none_or(|c| t.category.key() == c))
        .collect();
    if a.has("--json") {
        writeln!(out, "{}", serde_json::to_string_pretty(&tests)?)?;
    } else {
        let width = tests.iter().map(|t| t.id.len()).max().unwrap_or(0);
        for t in &tests {
            let on: Vec<&str> = t.platforms.iter().map(|p| p.key()).collect();
            writeln!(
                out,
                "{:width$}  {:<11}  {:<24}  {}",
                t.id,
                t.category.key(),
                on.join(","),
                t.name
            )?;
        }
        writeln!(out, "{} tests", tests.len())?;
    }
    Ok(ExitCode::SUCCESS)
}

/// The configuration to check against, and where it came from.
fn configuration(a: &Args, host: &dyn Host) -> Result<(Config, Option<PathBuf>)> {
    if let Some(path) = a.get("--config") {
        let path = std::path::absolute(path)?;
        return Ok((Config::load(&path)?, Some(path)));
    }
    match default_path(host.os(), |k| host.env(k)).filter(|p| p.exists()) {
        Some(path) => Ok((Config::load(&path)?, Some(path))),
        None => Ok((Config::default(), None)),
    }
}

fn print_report(report: &Report, from: Option<&Path>, out: &mut dyn std::io::Write) -> Result<()> {
    match from {
        Some(p) => writeln!(out, "Configuration: {}", p.display())?,
        None => writeln!(
            out,
            "No configuration: every test that needs your files is blocked \
             (see `c2test import-audit`)."
        )?,
    }
    writeln!(out, "\nTools:")?;
    for (tool, found) in &report.tools {
        let name = serde_json::to_value(tool)?;
        let name = name.as_str().unwrap_or_default();
        match found {
            Ok(v) => writeln!(out, "  {name:<13} {v}")?,
            Err(why) => writeln!(out, "  {name:<13} MISSING: {why}")?,
        }
    }
    if !report.problems.is_empty() {
        writeln!(out, "\nWrong in the configuration:")?;
        for p in &report.problems {
            writeln!(out, "  {p}")?;
        }
    }
    writeln!(out, "\nTests:")?;
    let width = report.tests.iter().map(|t| t.id.len()).max().unwrap_or(0);
    for t in &report.tests {
        writeln!(
            out,
            "  {:width$}  {:<13}  {}",
            t.id,
            t.availability.key(),
            t.availability.reasons().join("; ")
        )?;
    }
    let mut counts = std::collections::BTreeMap::new();
    for t in &report.tests {
        *counts.entry(t.availability.key()).or_insert(0) += 1;
    }
    let counts: Vec<String> = counts.iter().map(|(k, n)| format!("{n} {k}")).collect();
    writeln!(out, "{} tests: {}", report.tests.len(), counts.join(", "))?;
    Ok(())
}

fn doctor(a: &Args, out: &mut dyn std::io::Write) -> Result<ExitCode> {
    let repo = a.repo()?;
    let catalog = Catalog::load(&repo)?;
    let platform = a.platform()?;
    let host = System;
    let (config, from) = configuration(a, &host)?;
    let mut report = Doctor {
        config: &config,
        repo: &repo,
        host: &host,
        visible: a.has("--visible"),
    }
    .check(&catalog);
    // The whole catalog is checked, so a baseline of a test on another
    // platform is not taken for unknown; only the listing is narrowed.
    report
        .tests
        .retain(|t| catalog.get(&t.id).is_some_and(|t| matches(t, platform)));
    if a.has("--json") {
        writeln!(out, "{}", serde_json::to_string_pretty(&report)?)?;
    } else {
        print_report(&report, from.as_deref(), out)?;
    }
    Ok(ExitCode::from(u8::from(!report.problems.is_empty())))
}

fn import_audit(a: &Args, out: &mut dyn std::io::Write) -> Result<ExitCode> {
    let [source] = a.words.as_slice() else {
        bail!("import-audit takes one AUDIT.toml\n\n{USAGE}");
    };
    let text = std::fs::read_to_string(source).with_context(|| format!("reading {source}"))?;
    let imported = import::audit(source, &text)?;
    let host = System;
    let target = match a.get("--out") {
        Some(p) => PathBuf::from(p),
        None => default_path(host.os(), |k| host.env(k))
            .context("no configuration folder: give --out FILE")?,
    };
    if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let body = format!(
        "# Private c2test configuration: paths on this computer. Do not commit it.\n\n{}",
        toml::to_string(&imported.config)?
    );
    std::fs::File::options()
        .write(true)
        .create_new(true)
        .open(&target)
        .and_then(|mut f| f.write_all(body.as_bytes()))
        .with_context(|| format!("writing {} (it is never overwritten)", target.display()))?;
    writeln!(
        out,
        "Wrote {}: {} games, {} data entries",
        target.display(),
        imported.config.games.len(),
        imported.config.data.len()
    )?;
    if !imported.left_out.is_empty() {
        writeln!(out, "Not imported:")?;
        for line in &imported.left_out {
            writeln!(out, "  {line}")?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn run(raw: &[String], out: &mut dyn std::io::Write) -> Result<ExitCode> {
    let Some((command, rest)) = raw.split_first() else {
        bail!("{USAGE}");
    };
    match command.as_str() {
        "list" => {
            let a = Args::parse(rest, &["--repo", "--category", "--platform", "--json"])?;
            if !a.words.is_empty() {
                bail!("list takes no {:?}\n\n{USAGE}", a.words);
            }
            list(&a, out)
        }
        "doctor" => {
            let flags = ["--repo", "--config", "--platform", "--visible", "--json"];
            let a = Args::parse(rest, &flags)?;
            if !a.words.is_empty() {
                bail!("doctor takes no {:?}\n\n{USAGE}", a.words);
            }
            doctor(&a, out)
        }
        "import-audit" => import_audit(&Args::parse(rest, &["--repo", "--out"])?, out),
        "run" | "show" | "history" | "gc" | "pin" | "unpin" | "cancel" | "import" => {
            cli::command(command, rest, out)
        }
        "--help" | "-h" | "help" => {
            writeln!(out, "{USAGE}")?;
            Ok(ExitCode::SUCCESS)
        }
        other => bail!("unknown command {other:?}\n\n{USAGE}"),
    }
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut out = std::io::stdout().lock();
    match run(&raw, &mut out) {
        Ok(code) => code,
        // A reader that stopped early (`c2test list | head`) is not an error.
        Err(e) if is_broken_pipe(&e) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn is_broken_pipe(e: &anyhow::Error) -> bool {
    e.downcast_ref::<std::io::Error>()
        .is_some_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe)
}

//! One session: a lock, a folder, and the queue run into it. The record is
//! saved before and after every test, so a session that is killed stays
//! readable, says it is partial and names the test it was running.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::captures;
use super::execute::{self, Job};
use super::Planned;
use crate::catalog::Catalog;
use crate::config::Config;
use crate::doctor::{Doctor, Tools};
use crate::host::Host;
use crate::record::{Environment, Outcome, Session, TestResult, Verdict, SCHEMA};
use crate::store::Store;
use crate::Error;

/// Progress, for whoever shows it.
#[derive(Debug)]
pub enum Event<'a> {
    Session {
        id: &'a str,
        dir: &'a Path,
        total: usize,
    },
    Starting {
        number: usize,
        total: usize,
        test: &'a str,
    },
    Finished(&'a TestResult),
}

/// Whether a result lets the tests that need it run.
pub fn passed(r: &TestResult) -> bool {
    r.outcome == Outcome::Completed
        && matches!(
            r.verdict,
            Verdict::Pass | Verdict::Warn | Verdict::NeedsReview | Verdict::NotCompared
        )
}

pub struct Runner<'a> {
    pub repo: &'a Path,
    pub config: &'a Config,
    pub host: &'a dyn Host,
    pub catalog: &'a Catalog,
    pub store: &'a Store,
    /// Held while a session runs, so two never share the computer.
    pub lock: &'a Path,
    /// Set from another thread to stop the session.
    pub cancel: &'a AtomicBool,
    /// Run the original engine in a window on this desktop instead of the
    /// headless session.
    pub visible: bool,
    /// Keep the session's shared working folders.
    pub keep_work: bool,
}

/// The run lock, held until dropped.
#[derive(Debug)]
pub struct RunLock(File);

impl Drop for RunLock {
    /// Released outright, not by closing: a process another thread is just
    /// starting still holds a copy of the file, and would keep the lock.
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// Takes the run lock. The system frees it when the process is killed.
pub fn lock(path: &Path) -> Result<RunLock, Error> {
    let io = |source| Error::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(io)?;
    match file.try_lock() {
        Ok(()) => Ok(RunLock(file)),
        Err(std::fs::TryLockError::WouldBlock) => Err(Error::invalid(
            path.display().to_string(),
            "another c2test run is in progress",
        )),
        Err(std::fs::TryLockError::Error(source)) => Err(io(source)),
    }
}

/// Variables `cargo run` sets for the program it starts. Left in place they
/// would reach the builds that program starts, and `RUSTUP_TOOLCHAIN` would
/// override a workspace's own toolchain.
fn from_cargo_run(name: &str) -> bool {
    name.starts_with("CARGO_PKG_")
        || matches!(
            name,
            "CARGO"
                | "CARGO_MANIFEST_DIR"
                | "CARGO_MANIFEST_PATH"
                | "CARGO_BIN_NAME"
                | "CARGO_CRATE_NAME"
                | "CARGO_PRIMARY_PACKAGE"
                | "OUT_DIR"
                | "RUSTUP_TOOLCHAIN"
        )
}

impl Runner<'_> {
    fn doctor(&self) -> Doctor<'_> {
        Doctor {
            config: self.config,
            repo: self.repo,
            host: self.host,
            visible: self.visible,
        }
    }

    fn git(&self, args: &[&str]) -> Option<String> {
        let git = self.host.find("git")?;
        let repo = self.repo.to_string_lossy();
        let mut all = vec!["-C", repo.as_ref()];
        all.extend(args);
        self.host.output(&git, &all)
    }

    fn environment(&self) -> Environment {
        Environment {
            os: self.host.os().to_string(),
            arch: std::env::consts::ARCH.to_string(),
            checkout_commit: self.git(&["rev-parse", "HEAD"]),
            checkout_dirty: self.git(&["status", "--porcelain"]).map(|s| !s.is_empty()),
        }
    }

    /// Variables no test inherits: the ones the catalog's tests set (so a
    /// test reads only what its entry says) and, under `cargo run`, cargo's.
    fn unset(&self) -> Vec<String> {
        let mut names: BTreeSet<String> = self
            .catalog
            .tests
            .iter()
            .flat_map(|t| t.run.env.keys().cloned())
            .collect();
        if self.host.env("CARGO_MANIFEST_DIR").is_some() {
            names.extend(
                std::env::vars_os()
                    .filter_map(|(k, _)| k.into_string().ok())
                    .filter(|k| from_cargo_run(k)),
            );
        }
        names.into_iter().collect()
    }

    /// Runs `queue` into a new session and returns its record.
    pub fn run(
        &self,
        queue: &[Planned],
        label: Option<&str>,
        observe: &mut dyn FnMut(Event),
    ) -> Result<Session, Error> {
        let doctor = self.doctor();
        if let Some(why) = doctor.inside_a_game(self.store.root()) {
            return Err(Error::invalid("store", why));
        }
        let _held = lock(self.lock)?;
        let started = crate::time::now();
        let (id, dir) = self.store.create_session(&started)?;
        let mut session = Session {
            schema: SCHEMA,
            id: id.clone(),
            started_utc: started,
            finished_utc: None,
            running: None,
            label: label.map(str::to_string),
            source: None,
            environment: self.environment(),
            results: Vec::new(),
        };
        self.store.save(&session)?;
        observe(Event::Session {
            id: &id,
            dir: &dir,
            total: queue.len(),
        });
        let tools: Tools = doctor.tools(queue.iter().map(|p| p.test));
        let unset = self.unset();
        let cancelled = || self.cancel.load(Ordering::Relaxed) || self.store.cancel_requested(&id);
        let mut outputs: BTreeMap<String, PathBuf> = BTreeMap::new();
        let mut hashes = BTreeMap::new();
        let shared = captures::Shared {
            path: dir.join("shared"),
            keep: self.keep_work,
        };
        for (i, planned) in queue.iter().enumerate() {
            session.running = Some(planned.test.id.clone());
            self.store.save(&session)?;
            observe(Event::Starting {
                number: i + 1,
                total: queue.len(),
                test: &planned.test.id,
            });
            let run = format!("runs/{:03}-{}", i + 1, planned.test.id.replace('/', "-"));
            let result = execute::execute(Job {
                doctor: &doctor,
                planned,
                tools: &tools,
                session: &session,
                folder: &dir,
                run: &run,
                unset: &unset,
                number: i + 1,
                shared: &shared.path,
                outputs: &outputs,
                hashes: &mut hashes,
                cancelled: &cancelled,
            })?;
            if passed(&result) {
                outputs.insert(result.test.clone(), dir.join(&run).join("out"));
            }
            session.results.push(result);
            session.running = None;
            self.store.save(&session)?;
            if let Some(r) = session.results.last() {
                observe(Event::Finished(r));
            }
        }
        // Before the record says the session is over.
        drop(shared);
        session.finished_utc = Some(crate::time::now());
        self.store.save(&session)?;
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_cargo_runs_own_variables_are_taken_for_cargos() {
        for name in ["CARGO", "CARGO_PKG_NAME", "RUSTUP_TOOLCHAIN", "OUT_DIR"] {
            assert!(from_cargo_run(name), "{name}");
        }
        for name in ["CARGO_HOME", "CARGO_TARGET_DIR", "RUSTUP_HOME", "PATH"] {
            assert!(!from_cargo_run(name), "{name}");
        }
    }
}

//! Starting one command, watching it, and leaving nothing of it behind.
//!
//! On Linux a command's processes are found two ways: as its descendants,
//! and by an environment variable only this job sets, which a process keeps
//! after its parent is gone or it starts a session of its own (a daemon, a
//! `wineserver`). On Windows `taskkill /T` ends the tree under the command.
//! Elsewhere only the command itself is ended.
//!
//! The command stays in this process's group, so Ctrl-C in a terminal
//! reaches it too.

use std::collections::BTreeMap;
use std::fs::File;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(50);
/// How long a process may take to leave after being asked.
const GRACE: Duration = Duration::from_secs(5);

/// A command as it will run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub dir: PathBuf,
    /// Set on top of this process's environment, after `unset`.
    pub env: BTreeMap<String, String>,
    pub unset: Vec<String>,
}

/// How a command ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    Exited(i32),
    /// Ended by a signal: it crashed or something else ended it.
    Signalled(i32),
    TimedOut,
    Cancelled,
    NotStarted(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub end: End,
    /// Processes it left running, which were ended.
    pub leftovers: usize,
}

fn ended(status: ExitStatus) -> End {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        if let Some(signal) = status.signal() {
            return End::Signalled(signal);
        }
    }
    End::Exited(status.code().unwrap_or(-1))
}

/// Runs `spec`, writing what it prints to `log`, until it ends, `timeout`
/// passes or `cancelled` says so. `job` must differ from every other job
/// running on this computer.
pub fn run(
    spec: &Spec,
    log: &File,
    job: &str,
    timeout: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Finished {
    let not_started = |why: std::io::Error| Finished {
        end: End::NotStarted(format!("{}: {why}", spec.program.display())),
        leftovers: 0,
    };
    let mark = format!(
        "C2TEST_JOB_{}",
        job.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
    );
    let mut command = Command::new(&spec.program);
    command.args(&spec.args).current_dir(&spec.dir);
    for name in &spec.unset {
        command.env_remove(name);
    }
    command.envs(&spec.env).env(&mark, "1").stdin(Stdio::null());
    let streams = log.try_clone().and_then(|a| Ok((a, log.try_clone()?)));
    match streams {
        Ok((out, err)) => command.stdout(out).stderr(err),
        Err(e) => return not_started(e),
    };
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => return not_started(e),
    };
    let started = Instant::now();
    let end = loop {
        match child.try_wait() {
            Ok(Some(status)) => break ended(status),
            Ok(None) => {}
            Err(e) => {
                stop(Some(&mut child), &mark);
                return not_started(e);
            }
        }
        if cancelled() {
            break End::Cancelled;
        }
        if started.elapsed() >= timeout {
            break End::TimedOut;
        }
        std::thread::sleep(POLL);
    };
    let leftovers = match end {
        End::TimedOut | End::Cancelled => {
            stop(Some(&mut child), &mark);
            0
        }
        _ => stop(None, &mark),
    };
    Finished { end, leftovers }
}

/// Ends the job's processes: asked first, then killed. Returns how many
/// there were besides `child`.
fn stop(mut child: Option<&mut Child>, mark: &str) -> usize {
    let root = child.as_ref().map(|c| c.id());
    #[cfg(target_os = "linux")]
    {
        let found = linux::family(root, mark);
        let others = found.iter().filter(|p| Some(**p) != root).count();
        if !found.is_empty() {
            linux::signal("TERM", &found);
            let asked = Instant::now();
            loop {
                // Reap the command, or it stays as a zombie.
                if let Some(c) = child.as_mut() {
                    let _ = c.try_wait();
                }
                let left = linux::alive(&found, &linux::family(None, mark));
                if left.is_empty() {
                    break;
                }
                if asked.elapsed() >= GRACE {
                    linux::signal("KILL", &left);
                    break;
                }
                std::thread::sleep(POLL);
            }
        }
        if let Some(c) = child {
            let _ = c.kill();
            let _ = c.wait();
        }
        others
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (mark, GRACE);
        if let Some(c) = child.take() {
            if let (true, Some(pid)) = (cfg!(windows), root) {
                let _ = Command::new("taskkill")
                    .args(["/T", "/F", "/PID", &pid.to_string()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            let _ = c.kill();
            let _ = c.wait();
        }
        0
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::{BTreeMap, BTreeSet};
    use std::process::{Command, Stdio};

    /// A running process's parent; `None` for one that has ended.
    fn parent(pid: u32) -> Option<u32> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // The name, in brackets, may hold spaces and brackets.
        let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
        let state = fields.next()?;
        if matches!(state, "Z" | "X") {
            return None;
        }
        fields.next()?.parse().ok()
    }

    fn marked(pid: u32, mark: &str) -> bool {
        let Ok(environment) = std::fs::read(format!("/proc/{pid}/environ")) else {
            return false;
        };
        let wanted = format!("{mark}=1");
        environment
            .split(|b| *b == 0)
            .any(|v| v == wanted.as_bytes())
    }

    /// Every live process carrying `mark`, and `root` with its descendants.
    pub(super) fn family(root: Option<u32>, mark: &str) -> Vec<u32> {
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        let parents: BTreeMap<u32, u32> = entries
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.parse().ok())
            .filter_map(|pid| Some((pid, parent(pid)?)))
            .collect();
        let me = std::process::id();
        let mut found: BTreeSet<u32> = parents
            .keys()
            .copied()
            .filter(|p| Some(*p) == root || marked(*p, mark))
            .collect();
        loop {
            let more: Vec<u32> = parents
                .iter()
                .filter(|(pid, up)| !found.contains(pid) && found.contains(up))
                .map(|(pid, _)| *pid)
                .collect();
            if more.is_empty() {
                break;
            }
            found.extend(more);
        }
        found.remove(&me);
        found.into_iter().collect()
    }

    /// Those of `first` still running, and everything in `now`.
    pub(super) fn alive(first: &[u32], now: &[u32]) -> Vec<u32> {
        let mut out: BTreeSet<u32> = now.iter().copied().collect();
        out.extend(first.iter().copied().filter(|p| parent(*p).is_some()));
        out.into_iter().collect()
    }

    /// Sends a signal with `kill`, which needs no unsafe code here.
    pub(super) fn signal(name: &str, pids: &[u32]) {
        // One that ended meanwhile makes `kill` fail for itself only.
        let _ = Command::new("kill")
            .args(["-s", name])
            .args(pids.iter().map(u32::to_string))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(test)]
#[path = "process_tests.rs"]
mod tests;

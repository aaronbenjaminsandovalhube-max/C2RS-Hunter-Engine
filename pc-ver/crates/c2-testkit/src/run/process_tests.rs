//! Real processes, from a shell: no game files needed.

use super::*;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("c2-process-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    /// Runs a shell script here; returns how it ended and what it printed.
    #[cfg(unix)]
    fn sh(
        &self,
        script: &str,
        timeout: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> (Finished, String) {
        let log = self.0.join("log");
        let spec = Spec {
            program: "sh".into(),
            args: vec!["-c".into(), script.into()],
            dir: self.0.clone(),
            ..Spec::default()
        };
        let file = File::create(&log).unwrap();
        let job = self.0.file_name().unwrap().to_string_lossy().into_owned();
        let finished = run(&spec, &file, &job, timeout, cancelled);
        (finished, std::fs::read_to_string(log).unwrap())
    }

    /// The process a script wrote the number of is gone, or a zombie.
    #[cfg(target_os = "linux")]
    fn gone(&self, file: &str) -> bool {
        let pid = std::fs::read_to_string(self.0.join(file)).unwrap();
        let pid = pid.trim();
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
                Err(_) => return true,
                Ok(s) if s.rsplit_once(')').is_some_and(|x| x.1.starts_with(" Z")) => return true,
                Ok(_) if Instant::now() > until => return false,
                Ok(_) => std::thread::sleep(POLL),
            }
        }
    }
}

const LONG: Duration = Duration::from_secs(60);

fn never() -> bool {
    false
}

#[cfg(unix)]
#[test]
fn output_and_exit_code_are_kept() {
    let dir = Dir::new("exit");
    let (f, log) = dir.sh("echo out; echo err >&2; exit 7", LONG, &never);
    assert_eq!(f.end, End::Exited(7));
    assert_eq!(f.leftovers, 0);
    assert_eq!(log, "out\nerr\n");
}

#[cfg(unix)]
#[test]
fn a_crash_is_told_from_an_exit() {
    let dir = Dir::new("signal");
    let (f, _) = dir.sh("kill -s KILL $$", LONG, &never);
    assert_eq!(f.end, End::Signalled(9));
}

#[test]
fn a_program_that_is_not_there_did_not_start() {
    let dir = Dir::new("absent");
    let file = File::create(dir.0.join("log")).unwrap();
    let spec = Spec {
        program: dir.0.join("no-such-program"),
        dir: dir.0.clone(),
        ..Spec::default()
    };
    let f = run(&spec, &file, "absent", LONG, &never);
    assert!(matches!(f.end, End::NotStarted(why) if why.contains("no-such-program")));
}

#[cfg(unix)]
#[test]
fn the_environment_is_changed_for_the_command_only() {
    let dir = Dir::new("env");
    let log = dir.0.join("log");
    let spec = Spec {
        program: "sh".into(),
        args: vec!["-c".into(), "echo \"$C2_SET:${HOME:-unset}\"".into()],
        dir: dir.0.clone(),
        env: [("C2_SET".to_string(), "yes".to_string())].into(),
        unset: vec!["HOME".into()],
    };
    run(&spec, &File::create(&log).unwrap(), "env", LONG, &never);
    assert_eq!(std::fs::read_to_string(log).unwrap(), "yes:unset\n");
}

#[cfg(target_os = "linux")]
#[test]
fn a_timeout_ends_the_whole_tree() {
    let dir = Dir::new("timeout");
    // A child, and a grandchild that left for a session of its own.
    let script = "sleep 60 & echo $! > child
        setsid sh -c 'echo $$ > daemon; exec sleep 60' &
        wait";
    let (f, _) = dir.sh(script, Duration::from_millis(600), &never);
    assert_eq!(f.end, End::TimedOut);
    assert!(dir.gone("child") && dir.gone("daemon"));
}

#[cfg(target_os = "linux")]
#[test]
fn a_process_that_ignores_the_request_is_killed() {
    let dir = Dir::new("stubborn");
    let script = "trap '' TERM; echo $$ > shell; while :; do sleep 1; done";
    let (f, _) = dir.sh(script, Duration::from_millis(300), &never);
    assert_eq!(f.end, End::TimedOut);
    assert!(dir.gone("shell"));
}

#[cfg(target_os = "linux")]
#[test]
fn what_a_finished_command_leaves_running_is_ended_and_counted() {
    let dir = Dir::new("leftover");
    let script = "setsid sh -c 'echo $$ > daemon; exec sleep 60' &
        while [ ! -s daemon ]; do sleep 0.05; done";
    let (f, _) = dir.sh(script, LONG, &never);
    assert_eq!(f.end, End::Exited(0));
    assert_eq!(f.leftovers, 1);
    assert!(dir.gone("daemon"));
}

#[cfg(unix)]
#[test]
fn cancelling_stops_the_command() {
    let dir = Dir::new("cancel");
    let started = Instant::now();
    let soon = || started.elapsed() > Duration::from_millis(200);
    let (f, _) = dir.sh("sleep 60", LONG, &soon);
    assert_eq!(f.end, End::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(30));
}

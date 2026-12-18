//! Process logging: stderr plus a rotating file in the per-user data folder.

use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

const DEFAULT_FILTER: &str = "info,wgpu_core=warn,wgpu_hal=warn,naga=warn";

fn filter() -> tracing_subscriber::EnvFilter {
    tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| DEFAULT_FILTER.into())
}

/// Writes every log line to stderr and to a file.
struct Tee(Mutex<std::fs::File>);

impl Write for &Tee {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        // A failing log file must not take the game down; stderr is the record then.
        if let Ok(mut f) = self.0.lock() {
            let _ = f.write_all(buf);
        }
        std::io::stderr().write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if let Ok(mut f) = self.0.lock() {
            let _ = f.flush();
        }
        std::io::stderr().flush()
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Tee {
    type Writer = &'a Tee;

    fn make_writer(&'a self) -> Self::Writer {
        self
    }
}

/// Opens `<dir>/c2rs.log`, keeping the previous run's log as `c2rs.prev.log`.
fn open_log(dir: &Path) -> std::io::Result<std::fs::File> {
    std::fs::create_dir_all(dir)?;
    let log = dir.join("c2rs.log");
    if log.exists() {
        // Best effort: a failed rename only loses the previous log.
        let _ = std::fs::rename(&log, dir.join("c2rs.prev.log"));
    }
    std::fs::File::create(log)
}

/// Logs to stderr and to `<data dir>/logs/c2rs.log` (the previous run's is
/// `c2rs.prev.log`), `RUST_LOG` or the default filter. Without a writable
/// log folder it logs to stderr only. Also logs panics.
pub fn init_logging() {
    let file = open_log(&crate::save::data_dir().join("logs")).ok();
    match file {
        Some(f) => tracing_subscriber::fmt()
            .with_env_filter(filter())
            .with_ansi(false)
            .with_writer(Tee(Mutex::new(f)))
            .init(),
        None => tracing_subscriber::fmt().with_env_filter(filter()).init(),
    }
    std::panic::set_hook(Box::new(|info| tracing::error!("panic: {info}")));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_log_keeps_one_previous_log() {
        let dir = std::env::temp_dir().join(format!("c2-log-test-{}", std::process::id()));
        let logs = dir.join("logs");
        for run in ["first", "second", "third"] {
            let mut f = open_log(&logs).unwrap();
            f.write_all(run.as_bytes()).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(logs.join("c2rs.log")).unwrap(),
            "third"
        );
        assert_eq!(
            std::fs::read_to_string(logs.join("c2rs.prev.log")).unwrap(),
            "second"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn open_log_fails_when_the_folder_is_a_file() {
        let file = std::env::temp_dir().join(format!("c2-log-file-{}", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        assert!(open_log(&file.join("logs")).is_err());
        std::fs::remove_file(&file).unwrap();
    }
}

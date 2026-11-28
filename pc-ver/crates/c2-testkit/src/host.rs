//! The questions `doctor` asks the computer, behind a trait so tests can
//! answer them for a made-up one.

use std::path::{Path, PathBuf};
use std::process::Command;

pub trait Host {
    /// `linux`, `windows` or `macos`.
    fn os(&self) -> &str;
    fn env(&self, key: &str) -> Option<String>;
    /// A program on `PATH`.
    fn find(&self, program: &str) -> Option<PathBuf>;
    /// What a program prints when it succeeds.
    fn output(&self, program: &Path, args: &[&str]) -> Option<String>;
    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }
    /// Whether there is a graphics adapter; `None` when it cannot be told.
    fn gpu(&self) -> Option<bool>;
}

/// This computer.
pub struct System;

impl Host for System {
    fn os(&self) -> &str {
        std::env::consts::OS
    }

    fn env(&self, key: &str) -> Option<String> {
        std::env::var(key).ok().filter(|v| !v.is_empty())
    }

    fn find(&self, program: &str) -> Option<PathBuf> {
        let name = if cfg!(windows) {
            format!("{program}.exe")
        } else {
            program.to_string()
        };
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|dir| dir.join(&name))
            .find(|p| p.is_file())
    }

    fn output(&self, program: &Path, args: &[&str]) -> Option<String> {
        let o = Command::new(program).args(args).output().ok()?;
        let text = if o.stdout.is_empty() {
            o.stderr
        } else {
            o.stdout
        };
        o.status
            .success()
            .then(|| String::from_utf8_lossy(&text).trim().to_string())
    }

    /// Linux lists its adapters as render nodes. Elsewhere it takes a
    /// graphics API to tell, which this crate does not carry.
    fn gpu(&self) -> Option<bool> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        Some(std::fs::read_dir("/dev/dri").is_ok_and(|d| {
            d.flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with("renderD"))
        }))
    }
}

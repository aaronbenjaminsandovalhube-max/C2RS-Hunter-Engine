//! Reading and writing `launcher.toml`. A save replaces the file whole, so a
//! crash leaves the old settings or the new, and a file that can't be used
//! is set aside rather than saved over.

use std::io::Write;
use std::path::{Path, PathBuf};

use super::{path, Config};

impl Config {
    /// The saved settings, and what to tell the player when there is a file
    /// that couldn't be used.
    pub fn load() -> (Self, Option<String>) {
        let (mut c, problem) = Self::load_from(&path());
        if c.fix_instance_games() {
            let _ = c.store();
        }
        (c, problem)
    }

    pub fn store(&self) -> Result<(), String> {
        self.store_to(&path())
    }

    fn load_from(file: &Path) -> (Self, Option<String>) {
        let error = match std::fs::read_to_string(file) {
            Ok(text) => match toml::from_str(&text) {
                Ok(c) => return (c, None),
                Err(e) => e.to_string(),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return (Self::default(), None);
            }
            Err(e) => e.to_string(),
        };
        let kept = unused_name(file);
        let kept = match std::fs::rename(file, &kept) {
            Ok(()) => format!("The file is kept as {}.", kept.display()),
            Err(e) => format!("It couldn't be moved aside: {e}."),
        };
        let problem = format!(
            "Settings not loaded, so the defaults are in use. {kept}\n{}: {}",
            file.display(),
            error.trim()
        );
        (Self::default(), Some(problem))
    }

    fn store_to(&self, file: &Path) -> Result<(), String> {
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        replace(file, text.as_bytes()).map_err(|e| e.to_string())
    }
}

/// `<file>.broken`, or with a number when that is taken.
fn unused_name(file: &Path) -> PathBuf {
    let named = |suffix: String| {
        let mut name = file.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    std::iter::once(named(".broken".into()))
        .chain((2..100).map(|n| named(format!(".broken-{n}"))))
        .find(|p| p.symlink_metadata().is_err())
        .unwrap_or_else(|| named(".broken-last".into()))
}

/// Writes `file` so that it holds its old content or all of `bytes`. A
/// linked file stays a link: what it points to is replaced.
fn replace(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let temporary = file.with_extension(format!("tmp-{}", std::process::id()));
    let write = || {
        let mut f = std::fs::File::create(&temporary)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&temporary, &file)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir()
                .join(format!("c2-launcher-persist-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).expect("mkdir");
            Self(d)
        }

        fn file(&self) -> PathBuf {
            self.0.join("launcher.toml")
        }

        fn names(&self) -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(&self.0)
                .expect("list")
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_first_run_has_defaults_and_nothing_to_report() {
        let t = Temp::new("first");
        let (c, problem) = Config::load_from(&t.file());
        assert!(c == Config::default() && problem.is_none());
        assert!(t.names().is_empty());
    }

    #[test]
    fn saved_settings_come_back_and_leave_no_temporary_file() {
        let t = Temp::new("round");
        let mut c = Config::default();
        c.three_ds.name = "mine".into();
        c.store_to(&t.file()).expect("store");
        c.store_to(&t.file()).expect("store again");
        let (back, problem) = Config::load_from(&t.file());
        assert!(back == c && problem.is_none(), "{problem:?}");
        assert_eq!(t.names(), ["launcher.toml"]);
    }

    #[test]
    fn a_file_that_does_not_parse_is_kept_through_the_next_save() {
        let t = Temp::new("broken");
        for text in ["first = [", "second = ["] {
            std::fs::write(t.file(), text).expect("write");
            let (c, problem) = Config::load_from(&t.file());
            assert!(c == Config::default());
            assert!(problem.is_some_and(|p| p.contains(".broken")));
            c.store_to(&t.file()).expect("store");
        }
        assert_eq!(
            t.names(),
            [
                "launcher.toml",
                "launcher.toml.broken",
                "launcher.toml.broken-2"
            ]
        );
        let kept = std::fs::read_to_string(t.0.join("launcher.toml.broken")).expect("read");
        assert_eq!(kept, "first = [");
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_settings_file_stays_a_link() {
        let t = Temp::new("link");
        let real = t.0.join("real.toml");
        std::fs::write(&real, "").expect("write");
        std::os::unix::fs::symlink(&real, t.file()).expect("link");
        let mut c = Config::default();
        c.three_ds.name = "mine".into();
        c.store_to(&t.file()).expect("store");
        assert!(t.file().symlink_metadata().expect("meta").is_symlink());
        assert!(std::fs::read_to_string(real)
            .expect("read")
            .contains("mine"));
    }
}

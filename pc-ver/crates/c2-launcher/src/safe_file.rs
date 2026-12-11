//! The launcher's own settings files (`launcher.toml`, `balance.toml`). A
//! file that can't be read or parsed is set aside, never saved over or
//! deleted, and a save replaces the file whole, so a crash leaves the old
//! content or the new.

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// A settings file: what to call it, and what is used without it.
pub(crate) struct Kind {
    pub name: &'static str,
    pub without: &'static str,
}

/// `file` as `parse` reads it; `None` when there is no file, or when it
/// can't be used. Then it is set aside and the second value tells the player.
pub(crate) fn load<T>(
    file: &Path,
    kind: &Kind,
    parse: impl Fn(&str) -> Result<T, String>,
) -> (Option<T>, Option<String>) {
    match read(file, parse) {
        Ok(value) => (value, None),
        Err(error) => {
            let (_, told) = set_aside(file, kind, &error);
            (None, Some(told))
        }
    }
}

/// Writes `bytes` to `file`, or removes it for `None`. A file there that
/// `parse` can't use is set aside first, and the returned message says so;
/// if it can't be moved, nothing is changed.
pub(crate) fn save<T>(
    file: &Path,
    kind: &Kind,
    bytes: Option<&[u8]>,
    parse: impl Fn(&str) -> Result<T, String>,
) -> Result<Option<String>, String> {
    let told = match read(file, parse) {
        Ok(_) => None,
        Err(error) => match set_aside(file, kind, &error) {
            (true, told) => Some(told),
            (false, told) => return Err(told),
        },
    };
    let done = match bytes {
        Some(bytes) => replace(file, bytes),
        None => match std::fs::remove_file(file) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    };
    done.map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(told)
}

fn read<T>(file: &Path, parse: impl Fn(&str) -> Result<T, String>) -> Result<Option<T>, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => parse(&text).map(Some),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Renames `file` out of the way: whether it moved, and what to say.
fn set_aside(file: &Path, kind: &Kind, error: &str) -> (bool, String) {
    let Kind { name, without } = kind;
    let kept = unused_name(file);
    let moved = std::fs::rename(file, &kept);
    let what_now = match &moved {
        Ok(()) => format!(
            "The file is kept as {}. To get it back, correct it, rename it to {} and restart \
             the launcher.",
            kept.display(),
            file.file_name().unwrap_or_default().to_string_lossy()
        ),
        Err(e) => format!("It couldn't be moved aside ({e}), so it will not be saved over."),
    };
    let told = format!(
        "{name} not loaded, so {without}. {what_now}\n{}: {}",
        file.display(),
        error.trim()
    );
    (moved.is_ok(), told)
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
pub(crate) fn replace(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_whole(file, bytes, false)
}

/// [`replace`] for a file holding secrets: only its owner can read it. On
/// Windows it has the folder's permissions, which are the user's own.
pub(crate) fn replace_private(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_whole(file, bytes, true)
}

fn write_whole(file: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let temporary = file.with_extension(format!("tmp-{}", std::process::id()));
    let write = || {
        let mut options = std::fs::File::options();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        #[cfg(not(unix))]
        let _ = private;
        let mut f = options.open(&temporary)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&temporary, &file)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&temporary);
    })
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::expect_used)]

    use super::*;

    /// A scratch folder, removed when dropped.
    pub(crate) struct Temp(pub PathBuf);

    impl Temp {
        pub(crate) fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("c2-launcher-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).expect("mkdir");
            Self(d)
        }

        pub(crate) fn file(&self) -> PathBuf {
            self.0.join("settings.toml")
        }

        pub(crate) fn names(&self) -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(&self.0)
                .expect("list")
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        }

        fn text(&self, name: &str) -> String {
            std::fs::read_to_string(self.0.join(name)).expect("read")
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const KIND: Kind = Kind {
        name: "Settings",
        without: "the defaults are in use",
    };

    /// A file is good when it starts with `ok`.
    fn parse(text: &str) -> Result<String, String> {
        text.starts_with("ok")
            .then(|| text.to_string())
            .ok_or_else(|| "not ok".into())
    }

    #[test]
    fn no_file_is_nothing_to_report() {
        let t = Temp::new("none");
        assert_eq!(load(&t.file(), &KIND, parse), (None, None));
        assert_eq!(save(&t.file(), &KIND, None, parse), Ok(None));
        assert!(t.names().is_empty());
    }

    #[test]
    fn a_save_replaces_the_file_and_leaves_no_temporary_one() {
        let t = Temp::new("save");
        for text in ["ok 1", "ok 2"] {
            assert_eq!(
                save(&t.file(), &KIND, Some(text.as_bytes()), parse),
                Ok(None)
            );
        }
        assert_eq!(load(&t.file(), &KIND, parse), (Some("ok 2".into()), None));
        assert_eq!(t.names(), ["settings.toml"]);
        assert_eq!(save(&t.file(), &KIND, None, parse), Ok(None));
        assert!(t.names().is_empty());
    }

    #[test]
    fn a_file_that_does_not_parse_is_kept() {
        let t = Temp::new("broken");
        std::fs::write(t.file(), "first").expect("write");
        let (value, told) = load(&t.file(), &KIND, parse);
        assert!(value.is_none());
        let told = told.expect("a message");
        assert!(told.contains("settings.toml.broken") && told.contains("rename it to"));
        assert_eq!(t.names(), ["settings.toml.broken"]);
        // Broken again while the launcher runs: a save keeps that one too,
        // whether it writes or removes.
        std::fs::write(t.file(), "second").expect("write");
        let told = save(&t.file(), &KIND, Some(b"ok"), parse);
        assert!(told.expect("saved").is_some());
        std::fs::write(t.file(), "third").expect("write");
        assert!(save(&t.file(), &KIND, None, parse)
            .expect("removed")
            .is_some());
        assert_eq!(
            t.names(),
            [
                "settings.toml.broken",
                "settings.toml.broken-2",
                "settings.toml.broken-3"
            ]
        );
        assert_eq!(t.text("settings.toml.broken"), "first");
        assert_eq!(t.text("settings.toml.broken-3"), "third");
    }

    /// A file that can't be moved (its folder is read-only) stays as it is.
    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_moved_is_not_saved_over() {
        use std::os::unix::fs::PermissionsExt;
        let t = Temp::new("stuck");
        std::fs::write(t.file(), "first").expect("write");
        let mode = |m| {
            std::fs::set_permissions(&t.0, std::fs::Permissions::from_mode(m)).expect("chmod");
        };
        mode(0o555);
        // Permissions don't hold back a privileged user.
        let privileged = std::fs::write(t.0.join("probe"), b"").is_ok();
        let saved = save(&t.file(), &KIND, Some(b"ok"), parse);
        mode(0o755);
        if !privileged {
            assert!(saved.is_err_and(|e| e.contains("will not be saved over")));
            assert_eq!(t.text("settings.toml"), "first");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_file_stays_a_link() {
        let t = Temp::new("link");
        let real = t.0.join("real.toml");
        std::fs::write(&real, "ok").expect("write");
        std::os::unix::fs::symlink(&real, t.file()).expect("link");
        save(&t.file(), &KIND, Some(b"ok new"), parse).expect("save");
        assert!(t.file().symlink_metadata().expect("meta").is_symlink());
        assert_eq!(t.text("real.toml"), "ok new");
    }
}

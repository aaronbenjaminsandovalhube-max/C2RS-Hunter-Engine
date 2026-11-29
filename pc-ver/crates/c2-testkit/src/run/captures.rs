//! What a capture needs around its commands: folders for the session's Wine
//! prefixes and the headless session, and what is kept afterwards.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use crate::adapter::capture::WORKING;
use crate::adapter::{headless, Context};
use crate::catalog::Adapter;
use crate::provenance;
use crate::record::TestResult;
use crate::Error;

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Whether a runner leaves a folder of evidence, all of which is kept.
pub(super) fn is_capture(adapter: Adapter) -> bool {
    matches!(
        adapter,
        Adapter::Regress | Adapter::TextureReview | Adapter::MenuParity
    )
}

/// The folders a session's tests share: Wine prefixes and game copies,
/// gigabytes that hold no results. Removed when the session ends, however it
/// ends, unless asked to be kept.
pub(super) struct Shared {
    pub path: PathBuf,
    pub keep: bool,
}

impl Drop for Shared {
    fn drop(&mut self) {
        let Ok(entries) = std::fs::read_dir(&self.path) else {
            return;
        };
        // A server a stopped test left behind holds its prefix.
        for entry in entries.flatten() {
            let prefix = entry.path().join("prefix");
            if prefix.is_dir() {
                let _ = Command::new("wineserver")
                    .arg("-k")
                    .env("WINEPREFIX", &prefix)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        }
        if !self.keep {
            // Links (a prefix's drives and user folders) are removed, never
            // what they point to.
            if let Err(e) = std::fs::remove_dir_all(&self.path) {
                eprintln!("could not remove {}: {e}", self.path.display());
            }
        }
    }
}

/// A private folder, readable by this user only.
fn private_folder(path: &Path) -> std::io::Result<()> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(path)
}

/// Makes what an attempt needs besides its output and work folders.
pub(super) fn prepare(context: &Context) -> Result<(), Error> {
    for id in context.games.keys() {
        let shared = context.shared.join(id);
        std::fs::create_dir_all(&shared).map_err(io(&shared))?;
    }
    let Some(session) = &context.headless else {
        return Ok(());
    };
    std::fs::create_dir_all(&session.home).map_err(io(&session.home))?;
    private_folder(&session.runtime).map_err(io(&session.runtime))?;
    let resources = context.work.join(headless::XRESOURCES_FILE);
    std::fs::write(&resources, headless::XRESOURCES).map_err(io(&resources))
}

/// Removes the headless session's runtime folder, which holds only sockets.
pub(super) fn finish(context: &Context) {
    if let Some(session) = &context.headless {
        let _ = std::fs::remove_dir_all(&session.runtime);
    }
}

/// Keeps what an original-engine run that did not finish had captured so far:
/// its pictures and hook log are still in the game copy, which will go.
pub(super) fn salvage(context: &Context, since: SystemTime) {
    for id in context.games.keys() {
        let game = context.shared.join(id).join("game");
        let Ok(entries) = std::fs::read_dir(&game) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let evidence = name.ends_with(".bmp") || name == "c2hook.log";
            // Not what an earlier test of the session left there.
            let new = entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t >= since);
            if evidence && new {
                let to = context.out.join("partial").join(id);
                if std::fs::create_dir_all(&to).is_ok() {
                    let _ = std::fs::copy(entry.path(), to.join(entry.file_name()));
                }
            }
        }
    }
}

/// Every evidence file under a capture's output folder, from that folder,
/// with `/`.
pub(super) fn evidence(out: &Path) -> Vec<String> {
    fn walk(dir: &Path, prefix: &str, found: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            match entry.file_type() {
                Ok(t) if t.is_dir() && !WORKING.contains(&name.as_str()) => {
                    walk(&entry.path(), &format!("{prefix}{name}/"), found);
                }
                // Links are not followed or kept.
                Ok(t) if t.is_file() && name != ".gitignore" => {
                    found.push(format!("{prefix}{name}"));
                }
                _ => {}
            }
        }
    }
    let mut found = Vec::new();
    walk(out, "", &mut found);
    found.sort();
    found
}

/// Copies what the capture's records say into the result.
pub(super) fn describe(adapter: Adapter, out: &Path, result: &mut TestResult) {
    let (name, fill): (&str, fn(&serde_json::Value, &mut TestResult)) = match adapter {
        Adapter::Regress => ("manifest.json", provenance::scenario),
        Adapter::TextureReview => ("review.json", provenance::review),
        _ => return,
    };
    if let [one] = crate::adapter::capture::find(out, name).as_slice() {
        if let Some(record) = std::fs::read_to_string(one)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
        {
            fill(&record, result);
        }
    }
}

#[cfg(test)]
#[path = "captures_tests.rs"]
mod tests;

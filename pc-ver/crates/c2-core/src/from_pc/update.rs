//! Replacing the running console app with the one the PC has, without ever
//! leaving the console with no app to start.
//!
//! The new file is downloaded into `c2rs-app/` beside the app and checked
//! there. A 3DS title is then installed by the system, which keeps the old
//! title until the new one is complete. A file app (`.3dsx`, `.wuhb`,
//! `.rpx`) is swapped by renaming:
//!
//! 1. `app.ext` becomes `app-previous.ext`, which still starts.
//! 2. The new file becomes `app.ext`.
//! 3. When the new app has started, it renames the previous one to
//!    `app.ext.old` ([`confirm`]). Until then both can be started.
//!
//! If a console refuses to rename the running app, nothing has changed and
//! the new file stays on the card for the player to move. [`recover`], called
//! at every start, finishes a swap the power cut short. Only the files named
//! here are touched: never a save, a pack or a game file.

use alloc::{format, string::String};

use c2_formats::net::app::{
    cia_tmd_offset, find_stamp, tmd_title_id, AppForm, CIA_HEADER_LEN, TMD_LEN,
};
use c2_formats::net::lan::PackageKind;

use super::pairing::{read_exact, read_small};
use super::remote::{Build, Fail, RemoteFile};
use super::target::{join, Target};
use super::{install, Card, Kind};

/// More than any console app.
const MAX_APP: u64 = 64 << 20;
/// The folder, beside the app, that a new one is prepared in.
const WORK: &str = "c2rs-app";
/// Which version a swap was putting in place.
const NOTE: &str = "UPDATE";
const PREVIOUS: &str = "-previous";

/// The app that is running, as far as updating it goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningApp {
    pub form: AppForm,
    /// Its own version.
    pub version: String,
    /// The install's name: only the PC's app for this install is taken, so
    /// its title ID, home-menu name and art stay its own.
    pub name: String,
    /// The folder the app file is in (for a title, the install's folder),
    /// from the card's root.
    pub folder: String,
    /// The app file's name in `folder`; empty for a title.
    pub file: String,
    /// A 3DS title's ID; 0 otherwise.
    pub title_id: u64,
    /// Started from the previous version's copy, after an update that did
    /// not start.
    pub previous: bool,
}

/// The version in the app's own stamp. Reading it at run time also keeps the
/// stamp in the app, where the launcher looks for it.
fn own_version(form: AppForm, stamp: &'static str) -> String {
    find_stamp(core::hint::black_box(stamp).as_bytes(), form.platform())
        .unwrap_or("unknown")
        .into()
}

/// `name.ext` as its two parts.
fn split(file: &str) -> (&str, &str) {
    file.rsplit_once('.').unwrap_or((file, ""))
}

impl RunningApp {
    /// An app started from `file` in `folder`.
    pub fn from_file(
        form: AppForm,
        stamp: &'static str,
        name: &str,
        folder: &str,
        file: &str,
    ) -> Self {
        let (stem, extension) = split(file);
        let current = stem.strip_suffix(PREVIOUS).filter(|s| !s.is_empty());
        Self {
            form,
            version: own_version(form, stamp),
            name: name.into(),
            folder: folder.into(),
            file: match current {
                Some(stem) => format!("{stem}.{extension}"),
                None => file.into(),
            },
            title_id: 0,
            previous: current.is_some(),
        }
    }

    /// A 3DS title.
    pub fn title(stamp: &'static str, name: &str, folder: &str, title_id: u64) -> Self {
        Self {
            form: AppForm::Cia,
            version: own_version(AppForm::Cia, stamp),
            name: name.into(),
            folder: folder.into(),
            file: String::new(),
            title_id,
            previous: false,
        }
    }

    pub(crate) fn work(&self) -> String {
        join(&self.folder, WORK)
    }

    /// The downloaded app's name in [`work`](Self::work). A file app's does
    /// not end in its extension, so no menu offers it before it is in place.
    pub(crate) fn staged_name(&self) -> String {
        match self.form {
            AppForm::Cia => format!("{}.cia", self.name),
            _ => format!("{}.new", self.file),
        }
    }

    pub(crate) fn staged(&self) -> String {
        join(&self.work(), &self.staged_name())
    }

    /// The app file.
    pub(crate) fn path(&self) -> String {
        join(&self.folder, &self.file)
    }

    pub(crate) fn previous_path(&self) -> String {
        let (stem, extension) = split(&self.file);
        join(&self.folder, &format!("{stem}{PREVIOUS}.{extension}"))
    }

    fn old_path(&self) -> String {
        format!("{}.old", self.path())
    }

    fn note(&self) -> String {
        join(&self.work(), NOTE)
    }

    /// Whether `build` is the PC's app for this install.
    pub(crate) fn offered(&self, build: &Build) -> bool {
        build.kind == PackageKind::ConsoleApp
            && build.target == self.form.extension()
            && build.folder.eq_ignore_ascii_case(&self.name)
            && !build.version.is_empty()
    }

    /// Turns the launcher's file list, one file named for the install, into
    /// the file to prepare. Anything else is refused.
    pub(crate) fn rename_listed(
        &self,
        build: &Build,
        files: &mut [RemoteFile],
    ) -> Result<(), Fail> {
        let expected = format!("{}.{}", build.folder, self.form.extension());
        match files {
            [file]
                if self.offered(build)
                    && file.path.eq_ignore_ascii_case(&expected)
                    && file.size <= MAX_APP =>
            {
                file.path = self.staged_name();
                Ok(())
            }
            _ => Err(Fail::Unusable("it is not this install's app".into())),
        }
    }

    /// Whether the file at `path` is an app of this form, and for a title,
    /// this one.
    pub(crate) fn check(&self, card: &mut dyn Card, path: &str) -> Result<(), String> {
        let bad = || String::from("it is not an app this console can use");
        let Kind::File(size) = card.kind(path)? else {
            return Err(bad());
        };
        if size > MAX_APP {
            return Err(bad());
        }
        let magic = self.form.magic();
        let mut head = [0; CIA_HEADER_LEN];
        read_exact(card, path, 0, &mut head).map_err(|_| bad())?;
        if !head.starts_with(magic) {
            return Err(bad());
        }
        if self.form == AppForm::Cia {
            let at = cia_tmd_offset(&head).ok_or_else(bad)?;
            let mut tmd = [0; TMD_LEN];
            let there = size.saturating_sub(at).min(TMD_LEN as u64) as usize;
            read_exact(card, path, at, &mut tmd[..there]).map_err(|_| bad())?;
            if tmd_title_id(&tmd[..there]).ok_or_else(bad)? != self.title_id {
                return Err("it is another title's app; build it under this install's name".into());
            }
        }
        Ok(())
    }

    /// Whether the app file is where it should be, so it can be replaced.
    pub(crate) fn found(&self, card: &mut dyn Card) -> bool {
        self.form == AppForm::Cia
            || [self.path(), self.previous_path()]
                .iter()
                .any(|p| is_file(card, p))
    }
}

fn is_file(card: &mut dyn Card, path: &str) -> bool {
    matches!(card.kind(path), Ok(Kind::File(_)))
}

fn write_note(card: &mut dyn Card, path: &str, version: &str) -> Result<(), String> {
    card.create(path, false)?;
    let written = card.write(version.as_bytes());
    card.close().and(written)
}

/// Puts the downloaded file app, of `version`, in place of the running one.
/// On an error the app that was there is still there, or its copy is.
pub(crate) fn swap(card: &mut dyn Card, app: &RunningApp, version: &str) -> Result<(), String> {
    let (new, path, previous) = (app.staged(), app.path(), app.previous_path());
    app.check(card, &new)?;
    write_note(card, &app.note(), version)?;
    let moved = replace(card, &new, &path, &previous);
    if moved.is_err() {
        let _ = card.remove(&app.note());
    }
    moved
}

fn replace(card: &mut dyn Card, new: &str, path: &str, previous: &str) -> Result<(), String> {
    if is_file(card, previous) {
        // An update that never started: the previous version is the one known
        // to work, so it stays, and the one that did not is dropped.
        card.remove(path)?;
    } else if is_file(card, path) {
        // A console that will not move a running app stops here.
        card.rename(path, previous)?;
    }
    card.rename(new, path).inspect_err(|_| {
        if !is_file(card, path) {
            let _ = card.rename(previous, path);
        }
    })
}

/// Finishes an update the power cut short. An app calls this when it starts.
pub fn recover(card: &mut dyn Card, app: &RunningApp) -> Result<(), String> {
    // The download's own move into `c2rs-app/`.
    install::recover(card, &Target::App(app.clone()))?;
    if app.form == AppForm::Cia || is_file(card, &app.path()) {
        return Ok(());
    }
    // The app was moved aside and the new one not yet moved in.
    let (note, new, previous) = (app.note(), app.staged(), app.previous_path());
    if is_file(card, &note) && is_file(card, &new) && app.check(card, &new).is_ok() {
        card.rename(&new, &app.path())
    } else if is_file(card, &previous) {
        card.rename(&previous, &app.path())
    } else {
        Ok(())
    }
}

/// Called once the app is up and running: if it is the version an update put
/// in place, the previous one no longer needs to be startable.
pub fn confirm(card: &mut dyn Card, app: &RunningApp) {
    if app.form == AppForm::Cia || app.previous {
        return;
    }
    let note = app.note();
    if read_small(card, &note, 64).as_deref() != Some(app.version.as_str()) {
        return;
    }
    let previous = app.previous_path();
    if is_file(card, &app.path()) && is_file(card, &previous) {
        let old = app.old_path();
        if card.remove(&old).is_err() || card.rename(&previous, &old).is_err() {
            return;
        }
    }
    let _ = card.remove(&note);
}

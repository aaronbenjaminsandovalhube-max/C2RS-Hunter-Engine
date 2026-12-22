//! File and folder pickers. Desktop builds use the system dialogs (`rfd`).
//! The Android build has no such dialog: its pickers, left on the old calls,
//! find nothing, and the pages that matter ask through [`ask`] instead, which
//! opens the in-app chooser (`chooser.rs`). The chooser offers the system
//! file picker (Storage Access Framework, `saf.rs`) for a file, and folders
//! are chosen in the chooser only. That chooser is drawn over a frame loop, so an
//! answer arrives frames later: a page asks with an [`Intent`] saying what
//! the answer is for, and the launcher hands the answer ([`take`]) to
//! whoever the intent names. Desktop builds answer at once through the
//! same calls.

use std::path::PathBuf;
use std::sync::Mutex;

pub use crate::browser::Want;
use crate::recipe_edit::Kind;

/// What a picked path is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    ImportRecipe,
    /// The editor's base game folder.
    BaseFolder,
    /// The player's APK, to build the base game from.
    BaseApk,
    /// The folder to build into, when the usual one has files.
    ApkBuildFolder,
    /// The base game folder of the instance Fix missing asked about.
    RepairFolder(PathBuf),
    /// The folder of the menu overlay with this id, for that instance.
    RepairOverlay(PathBuf, String),
    /// Folders to pin as entries of a list.
    Pins(Kind),
    /// The folder of the entry with this id.
    EntryFolder(String),
    /// A folder of downloads for Settings.
    Downloads,
    /// The path of a base game's tile on the first-run screen, or its new
    /// path from the repair prompt.
    Source(crate::sources::Title),
    /// The first-run screen's one source folder to scan.
    SourceFolder,
    /// A weapon hands rules file, to preview and import.
    #[cfg(feature = "hands-editor")]
    HandsFile,
}

/// What the picker shows.
#[derive(Debug, Clone)]
pub struct Spec {
    pub want: Want,
    /// The file extensions listed (none: all).
    pub exts: &'static [&'static str],
    pub filter_name: &'static str,
    pub start: Option<PathBuf>,
}

impl Spec {
    pub fn new(want: Want) -> Self {
        Self {
            want,
            exts: &[],
            filter_name: "",
            start: None,
        }
    }
    pub fn filter(mut self, name: &'static str, exts: &'static [&'static str]) -> Self {
        self.filter_name = name;
        self.exts = exts;
        self
    }
}

static CONTEXT: Mutex<Option<eframe::egui::Context>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

type Answer = (Intent, Vec<PathBuf>);

static ANSWERS: Mutex<Vec<Answer>> = Mutex::new(Vec::new());
#[cfg(target_os = "android")]
static REQUEST: Mutex<Option<(Intent, Spec)>> = Mutex::new(None);

/// Asks for a pick: the system dialog on desktop (answered at once, read
/// by [`take`] on this or the next frame), the chooser on the phone.
pub fn ask(intent: Intent, spec: Spec) {
    #[cfg(not(target_os = "android"))]
    {
        let mut d = rfd::FileDialog::new();
        if !spec.exts.is_empty() {
            d = d.add_filter(spec.filter_name, spec.exts);
        }
        if let Some(s) = &spec.start {
            d = d.set_directory(s);
        }
        let paths = match spec.want {
            Want::File => d.pick_file().map(|p| vec![p]),
            Want::Folder => d.pick_folder().map(|p| vec![p]),
            Want::Folders => d.pick_folders(),
        };
        if let Some(p) = paths {
            lock(&ANSWERS).push((intent, p));
        }
    }
    #[cfg(target_os = "android")]
    {
        *lock(&REQUEST) = Some((intent, spec));
    }
    if let Some(c) = lock(&CONTEXT).as_ref() {
        c.request_repaint();
    }
}

/// The window's context, to wake it when an answer is waiting.
pub fn set_context(ctx: &eframe::egui::Context) {
    *lock(&CONTEXT) = Some(ctx.clone());
}

/// The next answer waiting.
pub fn take() -> Option<(Intent, Vec<PathBuf>)> {
    let mut a = lock(&ANSWERS);
    (!a.is_empty()).then(|| a.remove(0))
}

/// The chooser's answer, from the launcher.
#[cfg(target_os = "android")]
pub fn give(intent: Intent, paths: Vec<PathBuf>) {
    lock(&ANSWERS).push((intent, paths));
}

/// The pick the system picker was opened for, until it answers.
#[cfg(target_os = "android")]
static SYSTEM: Mutex<Option<Intent>> = Mutex::new(None);

/// Picker errors waiting to be shown to the player.
static ERRORS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Opens the system file picker (Storage Access Framework) for one file.
/// What is picked is copied into the app's `picked` folder, and the answer
/// is handed out like the chooser's. The last pick's copy is cleared first:
/// its answer has been handed out by the time a new pick is asked for.
#[cfg(target_os = "android")]
pub fn system(intent: Intent, spec: Spec) {
    // One pick at a time: a second would share the folder and the answer.
    if lock(&SYSTEM).is_some() {
        lock(&ERRORS).push("Finish the file you are picking first.".into());
        return;
    }
    let folder = crate::chooser::files_dir().join("picked");
    let _ = std::fs::remove_dir_all(&folder);
    match saf::open(&folder, spec.exts) {
        Ok(()) => *lock(&SYSTEM) = Some(intent),
        Err(e) => lock(&ERRORS).push(e),
    }
}

/// The system picker's answer, from the app's native side (`c2-android`):
/// the files copied, or why they could not be.
#[cfg(target_os = "android")]
pub fn picked(paths: Vec<PathBuf>, error: Option<String>) {
    let Some(intent) = lock(&SYSTEM).take() else {
        return;
    };
    match error {
        Some(e) => lock(&ERRORS).push(e),
        None if paths.is_empty() => {}
        None => lock(&ANSWERS).push((intent, paths)),
    }
    if let Some(c) = lock(&CONTEXT).as_ref() {
        c.request_repaint();
    }
}

/// The next picker error, for the player.
pub fn take_error() -> Option<String> {
    let mut e = lock(&ERRORS);
    (!e.is_empty()).then(|| e.remove(0))
}

#[cfg(target_os = "android")]
mod saf;

/// A request waiting for the chooser.
#[cfg(target_os = "android")]
pub fn take_request() -> Option<(Intent, Spec)> {
    lock(&REQUEST).take()
}

#[cfg(not(target_os = "android"))]
pub use rfd::FileDialog;

#[cfg(target_os = "android")]
pub use phone::FileDialog;

#[cfg(target_os = "android")]
mod phone {
    use std::path::{Path, PathBuf};

    /// The picker's calls with nothing behind them.
    #[derive(Default)]
    pub struct FileDialog;

    impl FileDialog {
        pub fn new() -> Self {
            Self
        }
        pub fn add_filter(self, _name: impl Into<String>, _ext: &[impl ToString]) -> Self {
            self
        }
        pub fn set_directory(self, _dir: impl AsRef<Path>) -> Self {
            self
        }
        pub fn set_file_name(self, _name: impl Into<String>) -> Self {
            self
        }
        pub fn pick_file(self) -> Option<PathBuf> {
            None
        }
        pub fn pick_folder(self) -> Option<PathBuf> {
            None
        }
        pub fn save_file(self) -> Option<PathBuf> {
            None
        }
    }
}

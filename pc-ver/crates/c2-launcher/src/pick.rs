//! File and folder pickers. Desktop builds use the system dialogs (`rfd`).
//! The Android build has no such dialog (the Storage Access Framework needs
//! the Java side), so its pickers find nothing: the pages that offer them say
//! to put files in the app's folder instead, and the pickers become an import
//! by copy once the document picker is wired in.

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
        pub fn pick_folders(self) -> Option<Vec<PathBuf>> {
            None
        }
        pub fn save_file(self) -> Option<PathBuf> {
            None
        }
    }
}

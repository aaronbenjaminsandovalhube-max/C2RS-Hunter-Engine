//! The regression test system's shared types (docs/REGRESSION.md, "Test
//! catalog"): what the tests are ([`catalog`]), where this machine keeps
//! what they need ([`config`]), whether each can run here ([`doctor`]) and
//! how a run is recorded ([`record`]).
//!
//! Existing runners stay what they are; the catalog names them and later
//! adapters start them (DECISIONS.md, RT-D2).

pub mod catalog;
pub mod config;
pub mod doctor;
pub mod host;
pub mod import;
pub mod platform;
pub mod record;

/// Why a catalog, configuration or record was refused.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: std::path::PathBuf,
        source: std::io::Error,
    },
    /// The file is not the format it should be (also unknown keys).
    #[error("{file}: {message}")]
    Parse { file: String, message: String },
    /// The file reads, but what it says is not usable.
    #[error("{file}: {message}")]
    Invalid { file: String, message: String },
}

impl Error {
    fn invalid(file: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Invalid {
            file: file.into(),
            message: message.into(),
        }
    }
}

fn read(path: &std::path::Path) -> Result<String, Error> {
    std::fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.to_path_buf(),
        source,
    })
}

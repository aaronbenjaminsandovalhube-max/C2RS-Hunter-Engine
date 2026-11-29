//! The regression test system (docs/REGRESSION.md, "Test catalog" and
//! "Running tests"): what the tests are ([`catalog`]), where this machine
//! keeps what they need ([`config`]), whether each can run here
//! ([`doctor`]), running them ([`run`], [`adapter`]) and what is kept of
//! each run ([`record`], [`store`]).
//!
//! Existing runners stay what they are; the catalog names them and the
//! adapters start them (DECISIONS.md, RT-D2).

pub mod adapter;
pub mod catalog;
pub mod config;
pub mod doctor;
pub mod host;
pub mod import;
pub mod platform;
pub mod provenance;
pub mod record;
pub mod run;
pub mod store;
pub mod time;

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

//! A summary of every session, so listing the history does not read each
//! record again. It is a cache: [`Store::index`] brings it up to date and
//! [`Store::rebuild_index`] makes it anew from the session folders.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{write_atomic, Store};
use crate::platform::Platform;
use crate::record::{Outcome, Session, Verdict};
use crate::Error;

const SCHEMA: u32 = 1;
const FILE: &str = "index.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub test: String,
    pub platform: Platform,
    pub outcome: Outcome,
    pub verdict: Verdict,
    pub reason: Option<String>,
    pub seconds: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub started_utc: String,
    pub finished: bool,
    pub running: Option<String>,
    pub label: Option<String>,
    pub source: Option<String>,
    /// Why the record cannot be read. Its folder is kept as it is.
    pub error: Option<String>,
    pub results: Vec<Row>,
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Index {
    pub schema: u32,
    /// By session id, so oldest first.
    pub sessions: BTreeMap<String, Entry>,
}

impl Entry {
    fn of(session: &Session) -> Self {
        Self {
            started_utc: session.started_utc.clone(),
            finished: session.finished_utc.is_some(),
            running: session.running.clone(),
            label: session.label.clone(),
            source: session.source.clone(),
            error: None,
            results: session
                .results
                .iter()
                .map(|r| Row {
                    test: r.test.clone(),
                    platform: r.platform,
                    outcome: r.outcome,
                    verdict: r.verdict,
                    reason: r.reason.clone(),
                    seconds: r.seconds,
                })
                .collect(),
        }
    }
}

impl Store {
    fn entry(&self, id: &str) -> Entry {
        match self.load(id) {
            Ok(s) => Entry::of(&s),
            Err(e) => Entry {
                error: Some(e.to_string()),
                ..Entry::default()
            },
        }
    }

    /// The history. Only finished sessions are taken from the file: others
    /// may have changed since.
    pub fn index(&self) -> Result<Index, Error> {
        let cached = std::fs::read_to_string(self.root().join(FILE))
            .ok()
            .and_then(|t| serde_json::from_str::<Index>(&t).ok())
            .filter(|i| i.schema == SCHEMA);
        self.refresh(cached.unwrap_or_default())
    }

    pub fn rebuild_index(&self) -> Result<Index, Error> {
        self.refresh(Index::default())
    }

    fn refresh(&self, mut cached: Index) -> Result<Index, Error> {
        let mut index = Index {
            schema: SCHEMA,
            sessions: BTreeMap::new(),
        };
        for id in self.ids()? {
            let entry = match cached.sessions.remove(&id) {
                Some(e) if e.finished && e.error.is_none() => e,
                _ => self.entry(&id),
            };
            index.sessions.insert(id, entry);
        }
        if self.root().is_dir() {
            let text = serde_json::to_string(&index).map_err(|e| Error::Parse {
                file: FILE.into(),
                message: e.to_string(),
            })?;
            write_atomic(&self.root().join(FILE), text.as_bytes())?;
        }
        Ok(index)
    }
}

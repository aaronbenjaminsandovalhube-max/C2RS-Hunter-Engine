//! What a hunter has done on each mission: completed, tried and failed, and
//! the best time. Plain text, one mission per line, unknown lines and
//! fields skipped so a newer file still loads and a damaged one reads as
//! less, never as an error:
//!
//! ```text
//! mission rex-run done=1 failed=0 best=412
//! ```
//!
//! Records of missions the pack no longer has are kept and ignored.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// One mission's record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    pub id: String,
    /// Completed at least once; replay stays open.
    pub done: bool,
    /// Tried and failed at least once.
    pub failed: bool,
    /// Fastest completion, seconds; 0: none.
    pub best: u32,
}

/// A hunter's records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    records: Vec<Record>,
}

impl State {
    pub fn record(&self, id: &str) -> Option<&Record> {
        self.records.iter().find(|r| r.id.eq_ignore_ascii_case(id))
    }

    fn entry(&mut self, id: &str) -> &mut Record {
        let at = match self
            .records
            .iter()
            .position(|r| r.id.eq_ignore_ascii_case(id))
        {
            Some(i) => i,
            None => {
                self.records.push(Record {
                    id: id.into(),
                    ..Record::default()
                });
                self.records.len() - 1
            }
        };
        &mut self.records[at]
    }

    /// The hunter completed `id` in `seconds`; the best time keeps the
    /// lowest.
    pub fn complete(&mut self, id: &str, seconds: u32) {
        let r = self.entry(id);
        r.done = true;
        if r.best == 0 || seconds < r.best {
            r.best = seconds.max(1);
        }
    }

    /// The hunter tried `id` and failed.
    pub fn fail(&mut self, id: &str) {
        self.entry(id).failed = true;
    }

    pub fn parse(bytes: &[u8]) -> Self {
        let mut s = Self::default();
        for line in String::from_utf8_lossy(bytes).lines() {
            let mut words = line.split_whitespace();
            let (Some("mission"), Some(id)) = (words.next(), words.next()) else {
                continue;
            };
            let r = s.entry(id);
            for w in words {
                match w.split_once('=') {
                    Some(("done", v)) => r.done = v == "1",
                    Some(("failed", v)) => r.failed = v == "1",
                    Some(("best", v)) => r.best = v.parse().unwrap_or(0),
                    _ => {}
                }
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for r in &self.records {
            s.push_str(&format!(
                "mission {} done={} failed={} best={}\n",
                r.id, r.done as u8, r.failed as u8, r.best
            ));
        }
        s
    }
}

//! What a hunter has done on each mission: completed, tried and failed, and
//! the best time. Plain text, tab separated, one mission per line (the
//! hunter's record `trophy0N.rec` holds them: [`crate::record::Record`]);
//! unknown lines skipped so a newer file still loads and a damaged one reads as
//! less, never as an error:
//!
//! ```text
//! mission<TAB>rex-run<TAB>1<TAB>0<TAB>412<TAB>1
//! mission_warning<TAB>hide
//! ```
//!
//! The sixth field is 1 once the mission is unlocked (its price paid; a
//! mission with none is open without it). `mission_warning` is the hunter's
//! "Hide next time" for the unlock warning.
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
    /// The price is paid: the mission stays open for good.
    pub unlocked: bool,
}

/// A hunter's records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    records: Vec<Record>,
    /// The hunter chose to skip the unlock warning.
    pub hide_warning: bool,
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

    /// The hunter paid for `id`.
    pub fn unlock(&mut self, id: &str) {
        self.entry(id).unlocked = true;
    }

    /// The hunter tried `id` and failed.
    pub fn fail(&mut self, id: &str) {
        self.entry(id).failed = true;
    }

    /// Reads one record line, already split at its tabs; false: not one.
    pub fn line(&mut self, f: &[&str]) -> bool {
        if let ["mission_warning", v] = f {
            self.hide_warning = v.trim() == "hide";
            return true;
        }
        let (id, done, failed, best, unlocked) = match f {
            ["mission", id, done, failed, best] => (id, done, failed, best, &"0"),
            ["mission", id, done, failed, best, unlocked] => (id, done, failed, best, unlocked),
            _ => return false,
        };
        if id.trim().is_empty() {
            return true;
        }
        let r = self.entry(id.trim());
        r.done = *done == "1";
        r.failed = *failed == "1";
        r.best = best.trim().parse().unwrap_or(0);
        r.unlocked = *unlocked == "1";
        true
    }

    pub fn parse(bytes: &[u8]) -> Self {
        let mut s = Self::default();
        for line in String::from_utf8_lossy(bytes).lines() {
            s.line(&line.split('\t').collect::<Vec<_>>());
        }
        s
    }

    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for r in &self.records {
            s.push_str(&format!(
                "mission\t{}\t{}\t{}\t{}",
                r.id, r.done as u8, r.failed as u8, r.best
            ));
            if r.unlocked {
                s.push_str("\t1");
            }
            s.push('\n');
        }
        if self.hide_warning {
            s.push_str("mission_warning\thide\n");
        }
        s
    }
}

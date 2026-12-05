//! Reading and writing `launcher.toml` (`crate::safe_file`).

use std::path::Path;

use super::{path, Config};
use crate::safe_file::{self, Kind};

const KIND: Kind = Kind {
    name: "Settings",
    without: "the defaults are in use",
};

fn parse(text: &str) -> Result<Config, String> {
    toml::from_str(text).map_err(|e| e.to_string())
}

impl Config {
    /// The saved settings, and what to tell the player when there is a file
    /// that couldn't be used.
    pub fn load() -> (Self, Option<String>) {
        let (mut c, mut told) = Self::load_from(&path());
        if c.fix_instance_games() {
            if let Ok(Some(more)) = c.store() {
                told = Some(more);
            }
        }
        (c, told)
    }

    /// Saves; the message is for a file set aside to make room.
    pub fn store(&self) -> Result<Option<String>, String> {
        self.store_to(&path())
    }

    fn load_from(file: &Path) -> (Self, Option<String>) {
        let (c, told) = safe_file::load(file, &KIND, parse);
        (c.unwrap_or_default(), told)
    }

    fn store_to(&self, file: &Path) -> Result<Option<String>, String> {
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        safe_file::save(file, &KIND, Some(text.as_bytes()), parse)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;
    use crate::safe_file::tests::Temp;

    #[test]
    fn settings_come_back_and_a_broken_file_gives_the_defaults() {
        let t = Temp::new("config");
        let mut c = Config::default();
        c.three_ds.name = "mine".into();
        assert_eq!(c.store_to(&t.file()), Ok(None));
        let (back, told) = Config::load_from(&t.file());
        assert!(back == c && told.is_none(), "{told:?}");
        std::fs::write(t.file(), "x = [").expect("write");
        let (back, told) = Config::load_from(&t.file());
        assert!(back == Config::default());
        assert!(told.is_some_and(|m| m.starts_with("Settings not loaded")));
        assert_eq!(t.names(), ["settings.toml.broken"]);
    }
}

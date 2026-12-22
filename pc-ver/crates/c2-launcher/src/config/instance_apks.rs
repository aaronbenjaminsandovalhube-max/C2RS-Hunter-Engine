//! APKs the player chose for one instance only. They are kept beside the
//! instance's other choices, by its recipe's path; the APKs for every
//! instance are Settings' ([`crate::sources::Sources`]), and a shared recipe
//! holds neither.

use std::path::{Path, PathBuf};

use super::Config;
use crate::apk_repair::{apk_titles, assigned_paths};
use crate::sources::Title;

impl Config {
    /// `apk` is the APK of the game `t` for the instance `recipe` only.
    pub fn keep_instance_apk(&mut self, recipe: &Path, t: Title, apk: &Path) {
        let own = self.instance_apks.entry(recipe.to_path_buf()).or_default();
        own.insert(t, apk.to_path_buf());
    }

    /// The instance `recipe` goes by Settings for the game `t` again.
    pub fn forget_instance_apk(&mut self, recipe: &Path, t: Title) {
        if let Some(own) = self.instance_apks.get_mut(recipe) {
            own.remove(&t);
            if own.is_empty() {
                self.instance_apks.remove(recipe);
            }
        }
    }

    /// Whether `apk` was chosen for the instance `recipe` only.
    pub fn is_instance_apk(&self, recipe: &Path, apk: &Path) -> bool {
        let own = self.instance_apks.get(recipe);
        own.is_some_and(|own| own.values().any(|p| p == apk))
    }

    /// The APKs the instance `recipe` can be repaired from, for the base
    /// `base_id` ([`assigned_paths`]): its own, then those in Settings.
    pub fn apks_for(&self, recipe: &Path, base_id: &str) -> Vec<PathBuf> {
        let own = self.instance_apks.get(recipe);
        let mut paths: Vec<PathBuf> = apk_titles(base_id)
            .filter_map(|t| own?.get(&t).cloned())
            .collect();
        for path in assigned_paths(base_id, &self.sources) {
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
        paths
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instances_own_apk_comes_first_and_is_its_alone() {
        let mut c = Config::default();
        let (mine, other) = (Path::new("mine.toml"), Path::new("other.toml"));
        c.sources.remember(Title::DhcApk, Path::new("all.apk"));
        c.keep_instance_apk(mine, Title::DhcApk, Path::new("own.apk"));
        let id = Title::DhcApk.base_id();
        let paths = |c: &Config, r| c.apks_for(r, id);
        assert_eq!(paths(&c, mine), ["own.apk", "all.apk"].map(PathBuf::from));
        assert_eq!(paths(&c, other), ["all.apk"].map(PathBuf::from));
        assert!(c.apks_for(mine, Title::IceAgeApk.base_id()).is_empty());
        assert!(c.is_instance_apk(mine, Path::new("own.apk")));
        assert!(!c.is_instance_apk(other, Path::new("own.apk")));
        // It comes back from the settings file.
        let text = toml::to_string_pretty(&c).unwrap_or_default();
        assert!(toml::from_str::<Config>(&text).is_ok_and(|back| back == c));
        c.forget_instance_apk(mine, Title::DhcApk);
        assert!(c.instance_apks.is_empty());
    }
}

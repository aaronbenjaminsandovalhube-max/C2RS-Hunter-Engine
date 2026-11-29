//! Whether each test can run on this computer, and if not, why. A test
//! whose game files are missing is blocked, never shown as ready: many of
//! the underlying tests would pass without running.
//!
//! Nothing here starts a test or an emulator, and nothing is written.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use c2_regress::original::wine::find_ci;
use serde::Serialize;

use crate::catalog::{placeholders, Adapter, Catalog, Emulator, Test, Tool};
use crate::config::{Config, DataKey};
use crate::host::Host;
use crate::platform::Platform;

mod tools;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", content = "why", rename_all = "kebab-case")]
pub enum Availability {
    Ready,
    /// Something it needs is missing.
    Blocked(Vec<String>),
    /// Nothing known to be missing, but something could not be checked.
    Unchecked(Vec<String>),
    /// A person runs it.
    Manual,
    HardwareOnly,
    Planned(String),
    Unsupported(String),
}

impl Availability {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Blocked(_) => "blocked",
            Self::Unchecked(_) => "unchecked",
            Self::Manual => "manual",
            Self::HardwareOnly => "hardware-only",
            Self::Planned(_) => "planned",
            Self::Unsupported(_) => "unsupported",
        }
    }

    pub fn reasons(&self) -> Vec<String> {
        match self {
            Self::Blocked(r) | Self::Unchecked(r) => r.clone(),
            Self::Planned(r) | Self::Unsupported(r) => vec![r.clone()],
            Self::Ready | Self::Manual | Self::HardwareOnly => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Checked {
    pub id: String,
    #[serde(flatten)]
    pub availability: Availability,
}

/// Tools by name: each one's version, or why it is missing.
pub type Tools = BTreeMap<Tool, Result<String, String>>;

#[derive(Debug, Serialize)]
pub struct Report {
    /// Each tool some test needs.
    pub tools: Tools,
    /// Configured paths that cannot be used.
    pub problems: Vec<String>,
    pub tests: Vec<Checked>,
}

pub struct Doctor<'a> {
    pub config: &'a Config,
    pub repo: &'a Path,
    pub host: &'a dyn Host,
    /// The original engine may open on this desktop, so it needs no headless
    /// session.
    pub visible: bool,
}

impl Doctor<'_> {
    /// Each tool one of `tests` needs: its version, or why it is missing.
    pub fn tools<'t>(&self, tests: impl IntoIterator<Item = &'t Test>) -> Tools {
        let mut tools = Tools::new();
        for tool in tests.into_iter().flat_map(|t| self.needed_tools(t)) {
            tools
                .entry(tool)
                .or_insert_with(|| tools::check(tool, self.config, self.repo, self.host));
        }
        tools
    }

    /// The tools `t` needs here: its own and, unless it may open a window,
    /// the headless session for the original engine.
    pub fn needed_tools(&self, t: &Test) -> Vec<Tool> {
        let mut tools = t.requires.tools.clone();
        // Only the original engine's entries run under Wine alone.
        let original = t.platforms == [Platform::OriginalWine] && t.adapter != Adapter::Manual;
        if original && !self.visible {
            tools.extend([Tool::Gamescope, Tool::Xrdb, Tool::Unshare]);
        }
        tools
    }

    /// The Python the tool tests run with.
    pub fn python(&self) -> Result<PathBuf, String> {
        tools::python_path(self.config, self.repo, self.host)
    }

    pub fn check(&self, catalog: &Catalog) -> Report {
        let tools = self.tools(&catalog.tests);
        let tests = catalog
            .tests
            .iter()
            .map(|t| Checked {
                id: t.id.clone(),
                availability: self.availability(t, &tools),
            })
            .collect();
        let mut problems = self.problems();
        problems.extend(self.baseline_problems(catalog));
        Report {
            tools,
            problems,
            tests,
        }
    }

    /// Whether this computer can start a run on `p`.
    pub fn runs_here(&self, p: Platform) -> bool {
        match p {
            Platform::PcLinux | Platform::OriginalWine | Platform::Azahar | Platform::Cemu => {
                self.host.os() == "linux"
            }
            Platform::PcWindows => self.host.os() == "windows",
            Platform::ThreeDs | Platform::WiiU | Platform::Android | Platform::Headset => true,
        }
    }

    /// Whether `t` can run here, with the [`Doctor::tools`] it needs.
    pub fn availability(&self, t: &Test, tools: &Tools) -> Availability {
        if let Some(why) = &t.unsupported {
            return Availability::Unsupported(why.clone());
        }
        if let Some(why) = &t.planned {
            return Availability::Planned(why.clone());
        }
        if t.requires.hardware {
            return Availability::HardwareOnly;
        }
        if t.adapter == Adapter::Manual {
            return Availability::Manual;
        }
        if !t.platforms.iter().any(|p| self.runs_here(*p)) {
            let on: Vec<&str> = t.platforms.iter().map(|p| p.key()).collect();
            return Availability::Unsupported(format!("runs on {} only", on.join(", ")));
        }
        let r = &t.requires;
        let mut missing: Vec<String> = self
            .needed_tools(t)
            .iter()
            .filter_map(|tool| tools.get(tool)?.as_ref().err().cloned())
            .collect();
        if !r.python.is_empty() {
            missing.extend(tools::missing_python(
                &r.python,
                self.config,
                self.repo,
                self.host,
            ));
        }
        missing.extend(r.games.iter().filter_map(|id| self.game(id).err()));
        for key in &r.data {
            missing.extend(self.data(*key).err());
        }
        for p in &r.repo {
            if !self.repo.join(p).exists() {
                missing.push(format!("{p} is not in the checkout"));
            }
        }
        match r.emulator {
            Some(Emulator::Azahar) => {
                missing.extend(self.file("3ds.azahar", &self.config.three_ds.azahar).err());
            }
            Some(Emulator::Cemu) => {
                missing.extend(self.file("wiiu.cemu", &self.config.wiiu.cemu).err());
            }
            None => {}
        }
        // A game folder that is there but lacks what the test reads.
        if missing.is_empty() {
            missing.extend(self.missing_inputs(t));
        }
        let mut unknown = Vec::new();
        if r.gpu {
            match self.host.gpu() {
                Some(true) => {}
                Some(false) => missing.push("no graphics adapter".into()),
                None => unknown.push("a graphics adapter (not checked on this system)".into()),
            }
        }
        if !missing.is_empty() {
            Availability::Blocked(missing)
        } else if !unknown.is_empty() {
            Availability::Unchecked(unknown)
        } else {
            Availability::Ready
        }
    }

    /// A configured game folder.
    pub fn game(&self, id: &str) -> Result<PathBuf, String> {
        let configured = self
            .config
            .games
            .get(id)
            .ok_or_else(|| format!("game {id} is not configured"))?;
        let path = self.config.resolve(configured, self.repo);
        if !path.is_dir() {
            return Err(format!("game {id}: {} is not a folder", path.display()));
        }
        if find_ci(&path, "HUNTDAT").is_none_or(|h| !h.is_dir()) {
            return Err(format!("game {id}: no HUNTDAT in {}", path.display()));
        }
        Ok(path)
    }

    pub fn data(&self, key: DataKey) -> Result<Vec<PathBuf>, String> {
        let name = key.key();
        let configured = self
            .config
            .data
            .get(&key)
            .map(|p| p.list())
            .unwrap_or_default();
        if configured.is_empty() {
            return Err(format!("data.{name} is not configured"));
        }
        configured
            .into_iter()
            .map(|p| {
                let path = self.config.resolve(p, self.repo);
                let there = if key.is_folder() {
                    path.is_dir()
                } else {
                    path.is_file()
                };
                let what = if key.is_folder() { "folder" } else { "file" };
                there
                    .then_some(path.clone())
                    .ok_or_else(|| format!("data.{name}: {} is not a {what}", path.display()))
            })
            .collect()
    }

    fn file(&self, name: &str, configured: &Option<String>) -> Result<(), String> {
        let configured = configured
            .as_ref()
            .ok_or_else(|| format!("{name} is not configured"))?;
        let path = self.config.resolve(configured, self.repo);
        path.is_file()
            .then_some(())
            .ok_or_else(|| format!("{name}: {} is not a file", path.display()))
    }

    /// Paths built from a game or data folder (`{game:c2}/HUNTDAT`) that are
    /// not there.
    fn missing_inputs(&self, t: &Test) -> Vec<String> {
        let mut out = Vec::new();
        for value in t.run.args.iter().chain(t.run.env.values()) {
            let Ok(names) = placeholders(value) else {
                continue;
            };
            let [name] = names.as_slice() else {
                continue;
            };
            let Some(("game", id)) = name.split_once(':') else {
                continue;
            };
            let Some(rest) = value.strip_prefix(&format!("{{{name}}}/")) else {
                continue;
            };
            let Ok(mut path) = self.game(id) else {
                continue;
            };
            // The test opens this spelling, so it must exist as written.
            path.push(rest);
            if !path.exists() {
                out.push(format!("{} does not exist", path.display()));
            }
        }
        out
    }

    /// Every configured path that is wrong, whether or not a test needs it.
    fn problems(&self) -> Vec<String> {
        let c = self.config;
        let mut out: Vec<String> = c
            .games
            .keys()
            .filter_map(|id| self.game(id).err())
            .collect();
        out.extend(c.data.keys().filter_map(|k| self.data(*k).err()));
        let files = [
            ("pc.wine", &c.pc.wine),
            ("pc.python", &c.pc.python),
            ("3ds.azahar", &c.three_ds.azahar),
            ("3ds.app", &c.three_ds.app),
            ("3ds.pack", &c.three_ds.pack),
            ("wiiu.cemu", &c.wiiu.cemu),
            ("wiiu.app", &c.wiiu.app),
        ];
        for (name, path) in files {
            if path.is_some() {
                out.extend(self.file(name, path).err());
            }
        }
        let folders = [
            ("pc.build_dir", &c.pc.build_dir),
            ("3ds.sd_dir", &c.three_ds.sd_dir),
            ("3ds.profile_template", &c.three_ds.profile_template),
            ("wiiu.install", &c.wiiu.install),
            ("wiiu.profile_template", &c.wiiu.profile_template),
        ];
        for (name, path) in folders {
            if let Some(p) = path {
                let p = c.resolve(p, self.repo);
                if !p.is_dir() {
                    out.push(format!("{name}: {} is not a folder", p.display()));
                }
            }
        }
        out.extend(self.output_problems());
        out
    }

    /// Baselines that name no test, or a folder that is not there. The
    /// catalog must be whole, or other platforms' tests read as unknown.
    fn baseline_problems(&self, catalog: &Catalog) -> Vec<String> {
        let mut out = Vec::new();
        for (test, baseline) in &self.config.baselines {
            if catalog.get(test).is_none() {
                out.push(format!("baselines.{test:?}: there is no such test"));
            }
            if baseline != "published" {
                let path = self.config.resolve(baseline, self.repo);
                if !path.is_dir() {
                    out.push(format!(
                        "baselines.{test:?}: {} is not a folder",
                        path.display()
                    ));
                }
            }
        }
        out
    }

    /// Why runs must not write into `path`: it is inside a game's folder.
    pub fn inside_a_game(&self, path: &Path) -> Option<String> {
        let at = real(path);
        self.config
            .games
            .iter()
            .find(|(_, g)| at.starts_with(real(&self.config.resolve(g, self.repo))))
            .map(|(id, _)| {
                format!(
                    "{} is inside game {id}, which runs must not write to",
                    path.display()
                )
            })
    }

    /// Folders runs write into: they may not exist yet, but must never be
    /// inside a game's own folder.
    fn output_problems(&self) -> Vec<String> {
        let c = self.config;
        let outputs = [
            ("pc.wine_prefixes", &c.pc.wine_prefixes),
            ("pc.work_dir", &c.pc.work_dir),
            ("pc.captures", &c.pc.captures),
            ("3ds.captures", &c.three_ds.captures),
            ("wiiu.captures", &c.wiiu.captures),
            ("store.path", &c.store.path),
        ];
        let mut out = Vec::new();
        for (name, path) in outputs {
            let Some(p) = path else { continue };
            let p = c.resolve(p, self.repo);
            if p.exists() && !p.is_dir() {
                out.push(format!("{name}: {} is not a folder", p.display()));
            }
            if let Some(why) = self.inside_a_game(&p) {
                out.push(format!("{name}: {why}"));
            }
        }
        out
    }
}

/// `path` with links and `..` followed as far as it exists.
fn real(path: &Path) -> PathBuf {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    for existing in path.ancestors() {
        if let Ok(found) = existing.canonicalize() {
            return match path.strip_prefix(existing) {
                Ok(rest) if !rest.as_os_str().is_empty() => found.join(rest),
                _ => found,
            };
        }
    }
    path
}

#[cfg(test)]
#[path = "doctor_tests.rs"]
mod tests;

//! The test catalog: `catalog/*.toml` in this crate, plus the entries
//! generated from the scenario files ([`scenarios`]). A new test is a
//! catalog entry; unknown keys and names are refused, so a typo cannot
//! silently drop a requirement.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::DataKey;
use crate::platform::{Platform, Target};
use crate::{read, Error};

pub mod scenarios;

/// The version of the catalog files.
pub const SCHEMA: u32 = 1;

/// The catalog folder, from the repository root.
pub const DIR: &str = "pc-ver/crates/c2-testkit/catalog";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Unit,
    Integration,
    Functional,
    Gameplay,
    Boot,
    Render,
    Visual,
    Performance,
    Content,
    Hardware,
    /// A program other tests start.
    Build,
}

impl Category {
    pub fn key(self) -> &'static str {
        match self {
            Self::Unit => "unit",
            Self::Integration => "integration",
            Self::Functional => "functional",
            Self::Gameplay => "gameplay",
            Self::Boot => "boot",
            Self::Render => "render",
            Self::Visual => "visual",
            Self::Performance => "performance",
            Self::Content => "content",
            Self::Hardware => "hardware",
            Self::Build => "build",
        }
    }
}

/// The runner a test belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Adapter {
    Cargo,
    PythonUnittest,
    CTests,
    RealData,
    Parity,
    Cooker,
    Regress,
    TextureReview,
    SceneReview,
    MenuParity,
    Command,
    Azahar,
    Cemu,
    /// A person does it.
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tool {
    Cargo,
    /// A Rust nightly toolchain (the 3DS app).
    Nightly,
    Devkitpro,
    Cc,
    /// Python 3.11 or later.
    Python,
    Node,
    Wine,
    Clang,
    LldLink,
    WineHeaders,
    Adb,
    AndroidSdk,
    AndroidNdk,
    /// The headless session the original engine runs in.
    Gamescope,
    Xrdb,
    Unshare,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Emulator {
    Azahar,
    Cemu,
}

/// How the runner starts the test. Values may name `{repo}`, `{run}` (the
/// run's output folder), `{work}` (its folder for working copies, removed
/// after the run), `{bin}` (the release binaries), `{repeat}` and `{size}`
/// (capture settings), `{game:ID}` and `{data:KEY}` (both among the test's
/// requirements), `{shared:ID}` (a working folder for one of its games,
/// shared by the session's tests and removed when it ends) and `{dep:ID}`
/// (the output folder of a test it `needs`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Run {
    /// The folder to run in, from the repository root.
    pub dir: Option<String>,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    /// C tests only: further builds of a source, by the name of the build:
    /// the source's stem, then its extra compiler flags.
    pub variants: BTreeMap<String, Vec<String>>,
}

/// What a computer needs before the test can run.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Requires {
    /// Game folders, by the id the private configuration gives them.
    pub games: Vec<String>,
    /// Other files and folders from the private configuration.
    pub data: Vec<DataKey>,
    /// Local paths the test reads from fixed places in the checkout.
    pub repo: Vec<String>,
    pub tools: Vec<Tool>,
    /// Python modules.
    pub python: Vec<String>,
    pub gpu: bool,
    pub emulator: Option<Emulator>,
    /// A console or headset, and a person.
    pub hardware: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Test {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: Category,
    pub adapter: Adapter,
    pub platforms: Vec<Platform>,
    /// Why it cannot be run yet.
    pub planned: Option<String>,
    /// Why it will not be run.
    pub unsupported: Option<String>,
    pub timeout_seconds: Option<u32>,
    /// Tests that must pass earlier in the same session. Selecting this one
    /// selects them too.
    #[serde(default)]
    pub needs: Vec<String>,
    /// Files, relative to `{run}`, the test must leave: without them it has
    /// not passed.
    #[serde(default)]
    pub outputs: Vec<String>,
    #[serde(default)]
    pub run: Run,
    #[serde(default)]
    pub requires: Requires,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: u32,
    #[serde(default)]
    test: Vec<Test>,
    /// Scenario id to the games its original engine also runs.
    #[serde(default)]
    original: BTreeMap<String, Vec<String>>,
}

/// Every test, in the order of the files and then the scenarios.
#[derive(Debug, Default)]
pub struct Catalog {
    pub tests: Vec<Test>,
}

impl Catalog {
    /// The catalog of the checkout at `repo`.
    pub fn load(repo: &Path) -> Result<Self, Error> {
        let dir = repo.join(DIR);
        let mut paths = toml_files(&dir)?;
        paths.sort();
        let mut files = Vec::new();
        for path in paths {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            files.push((name.into_owned(), read(&path)?));
        }
        let mut catalog = Self::default();
        let mut original = BTreeMap::new();
        let mut seen = BTreeMap::new();
        for (name, text) in &files {
            let file = parse(name, text)?;
            for test in file.test {
                catalog.add(&mut seen, name, test, repo)?;
            }
            for (scenario, games) in file.original {
                if original.insert(scenario.clone(), games).is_some() {
                    return Err(Error::invalid(
                        name,
                        format!("original.{scenario} is declared twice"),
                    ));
                }
            }
        }
        for test in scenarios::tests(repo, &original)? {
            catalog.add(&mut seen, "scenario files", test, repo)?;
        }
        catalog.check_needs()?;
        Ok(catalog)
    }

    fn add(
        &mut self,
        seen: &mut BTreeMap<String, String>,
        file: &str,
        test: Test,
        repo: &Path,
    ) -> Result<(), Error> {
        validate(&test, repo)
            .map_err(|why| Error::invalid(file, format!("test {:?}: {why}", test.id)))?;
        if let Some(first) = seen.insert(test.id.clone(), file.to_string()) {
            return Err(Error::invalid(
                file,
                format!("test id {:?} is already used in {first}", test.id),
            ));
        }
        self.tests.push(test);
        Ok(())
    }

    /// Every `needs` names a test, and none leads back to itself.
    fn check_needs(&self) -> Result<(), Error> {
        fn visit<'a>(
            catalog: &'a Catalog,
            id: &'a str,
            path: &mut Vec<&'a str>,
        ) -> Result<(), String> {
            if path.contains(&id) {
                return Err(format!(
                    "needs go in a circle: {} -> {id}",
                    path.join(" -> ")
                ));
            }
            let test = catalog
                .get(id)
                .ok_or_else(|| format!("needs {id:?}, which is not a test"))?;
            path.push(id);
            for next in &test.needs {
                visit(catalog, next, path)?;
            }
            path.pop();
            Ok(())
        }
        for test in &self.tests {
            visit(self, &test.id, &mut Vec::new())
                .map_err(|why| Error::invalid("catalog", format!("test {:?}: {why}", test.id)))?;
        }
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&Test> {
        self.tests.iter().find(|t| t.id == id)
    }
}

fn toml_files(dir: &Path) -> Result<Vec<std::path::PathBuf>, Error> {
    let io = |source| Error::Io {
        path: dir.to_path_buf(),
        source,
    };
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(io)? {
        let path = entry.map_err(io)?.path();
        if path.extension().is_some_and(|e| e == "toml") {
            out.push(path);
        }
    }
    Ok(out)
}

fn parse(name: &str, text: &str) -> Result<File, Error> {
    let file: File = toml::from_str(text).map_err(|e| Error::Parse {
        file: name.to_string(),
        message: e.to_string(),
    })?;
    if file.schema != SCHEMA {
        return Err(Error::invalid(
            name,
            format!("catalog schema {}, this build reads {SCHEMA}", file.schema),
        ));
    }
    Ok(file)
}

/// A relative path that stays inside the folder it starts from.
fn in_repo(path: &str) -> bool {
    !path.contains(['\\', ':', '{']) && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
}

/// The `{...}` names in `value`.
pub(crate) fn placeholders(value: &str) -> Result<Vec<&str>, String> {
    let mut out = Vec::new();
    let mut rest = value;
    while let Some(open) = rest.find(['{', '}']) {
        let after = &rest[open + 1..];
        let close = after.find(['{', '}']);
        match close {
            Some(n) if rest[open..].starts_with('{') && after[n..].starts_with('}') => {
                out.push(&after[..n]);
                rest = &after[n + 1..];
            }
            _ => return Err(format!("unmatched brace in {value:?}")),
        }
    }
    Ok(out)
}

fn validate(t: &Test, repo: &Path) -> Result<(), String> {
    let id_char = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_/".contains(c);
    if t.id.is_empty() || !t.id.chars().all(id_char) {
        return Err("an id has lower-case letters, digits, -, _ and / only".into());
    }
    if t.name.trim().is_empty() || t.description.trim().is_empty() {
        return Err("it needs a name and a description".into());
    }
    if t.platforms.is_empty() {
        return Err("it names no platform".into());
    }
    if let Some(p) = t
        .platforms
        .iter()
        .enumerate()
        .find_map(|(i, p)| t.platforms[..i].contains(p).then_some(p))
    {
        return Err(format!("platform {} is listed twice", p.key()));
    }
    if t.planned.is_some() && t.unsupported.is_some() {
        return Err("it cannot be both planned and unsupported".into());
    }
    if t.timeout_seconds == Some(0) {
        return Err("a timeout of 0 seconds".into());
    }
    if t.requires.hardware && t.platforms.iter().any(|p| p.target() != Target::Hardware) {
        return Err("it needs hardware but names a platform that is not hardware".into());
    }
    if let Some(dir) = &t.run.dir {
        if !in_repo(dir) || !repo.join(dir).is_dir() {
            return Err(format!("run.dir {dir:?} is not a folder of the checkout"));
        }
    }
    if let Some(p) = t.requires.repo.iter().find(|p| !in_repo(p)) {
        return Err(format!("requires.repo {p:?} leaves the checkout"));
    }
    if let Some(p) = t.outputs.iter().find(|p| !in_repo(p)) {
        return Err(format!("output {p:?} leaves the run folder"));
    }
    if !t.run.variants.is_empty() && t.adapter != Adapter::CTests {
        return Err("run.variants are for C tests only".into());
    }
    for value in t.run.args.iter().chain(t.run.env.values()) {
        for name in placeholders(value)? {
            let declared = match name.split_once(':') {
                None => matches!(name, "repo" | "run" | "work" | "bin" | "repeat" | "size"),
                Some(("dep", id)) => t.needs.iter().any(|n| n == id),
                Some(("game" | "shared", id)) => t.requires.games.iter().any(|g| g == id),
                Some(("data", key)) => t.requires.data.iter().any(|k| k.key() == key),
                Some(_) => false,
            };
            if !declared {
                return Err(format!(
                    "{{{name}}} is unknown or not among its requirements"
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;

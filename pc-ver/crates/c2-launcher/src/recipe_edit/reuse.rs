//! Entries found in the player's other instances, to add to this one: the
//! folders those instances remember, grouped by what they hold. Pure model;
//! the dialog is `reuse_ui`. Only an entry whose folder still exists and
//! lists files is offered, and only once the folder has been checked against
//! those files this session.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use c2_mods::recipe::{self, Recipe, RecipeMod};

use super::Kind;

/// Another instance: its recipe and the folders the launcher remembers for it.
pub struct Other {
    pub name: String,
    pub recipe: Recipe,
    pub folders: BTreeMap<String, PathBuf>,
}

/// A file set: path (without common wrapper folders) and hash.
pub type Content = Vec<(String, String)>;

/// What one folder was checked against: folder, whole game, files.
pub type Key = (PathBuf, bool, Content);

/// The result of checking a folder against an entry's files.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Verified(usize),
    Problem(String),
}

/// One row: the same content, as listed by one or more instances.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub kind: Kind,
    /// The entry as it would be added (parts left out cleared).
    pub entry: RecipeMod,
    pub folder: PathBuf,
    pub used_by: Vec<String>,
    /// Other ids this content is listed under.
    pub other_ids: Vec<String>,
    /// "release n of m" when other content is listed under the same id.
    pub release: Option<(usize, usize)>,
    /// The first source's base game and overlays: add-on pins depend on them.
    pub base: String,
    pub overlays: Vec<String>,
    /// Sources disagree on the author or link.
    pub credit_differs: bool,
}

impl Candidate {
    pub fn key(&self) -> Key {
        key_of(&self.entry, &self.folder, self.kind != Kind::AddOn)
    }

    /// Add-on pins are read against the base game, so they are pinned again
    /// unless the other instance has the same base and overlays.
    pub fn needs_repin(&self, target: &Recipe) -> bool {
        self.kind == Kind::AddOn
            && (self.base.is_empty()
                || self.base != target.recipe.base
                || self.overlays != overlay_ids(target))
    }
}

pub fn key_of(m: &RecipeMod, folder: &std::path::Path, game: bool) -> Key {
    (folder.to_path_buf(), game, content(m))
}

fn overlay_ids(r: &Recipe) -> Vec<String> {
    r.overlays.iter().map(|m| m.id.clone()).collect()
}

/// Why a candidate can't be added to the instance being edited.
#[derive(Debug, Clone, PartialEq)]
pub enum Clash {
    None,
    Same,
    OtherRelease,
    /// Another entry here already uses the folder.
    Folder(String),
}

impl Clash {
    pub fn text(&self) -> Option<String> {
        match self {
            Clash::None => None,
            Clash::Same => Some("Already in this instance".into()),
            Clash::OtherRelease => {
                Some("Another release is here under this id: remove it first".into())
            }
            Clash::Folder(id) => Some(format!("Its folder is already used by '{id}'")),
        }
    }
}

/// The files with their hashes, any folders every path starts with removed
/// (so a download's wrapper folder does not make two copies differ).
pub fn content(m: &RecipeMod) -> Content {
    let paths: Vec<&str> = m.files.keys().map(String::as_str).collect();
    let skip = shared_prefix(&paths);
    let mut v: Vec<(String, String)> = m
        .files
        .iter()
        .map(|(p, h)| (p[skip..].to_string(), h.clone()))
        .collect();
    v.sort();
    v
}

/// Length of the leading folders shared by every path, each keeping a part
/// below them.
fn shared_prefix(paths: &[&str]) -> usize {
    let mut len = 0;
    while let Some(first) = paths.first() {
        let Some(i) = first[len..].find('/') else {
            break;
        };
        let prefix = &first[..len + i + 1];
        if !paths
            .iter()
            .all(|p| p.starts_with(prefix) && p[prefix.len()..].contains(|c| c != '/'))
        {
            break;
        }
        len = prefix.len();
    }
    len
}

fn lists(r: &Recipe) -> [(Kind, &Vec<RecipeMod>); 3] {
    [
        (Kind::Overlay, &r.overlays),
        (Kind::Standalone, &r.standalones),
        (Kind::AddOn, &r.mods),
    ]
}

/// The most frequent non-empty value (the smallest on a tie).
fn most_common<'a>(values: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut n: BTreeMap<&str, usize> = BTreeMap::new();
    for v in values.filter(|v| !v.is_empty()) {
        *n.entry(v).or_default() += 1;
    }
    n.into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
        .map(|(v, _)| v.to_string())
}

struct Source<'a> {
    other: &'a Other,
    entry: &'a RecipeMod,
    folder: &'a PathBuf,
}

/// The rows of `kind`, and how many entries have a folder that is gone.
pub fn gather(others: &[Other], kind: Kind) -> (Vec<Candidate>, usize) {
    let mut gone = 0;
    let mut groups: BTreeMap<(bool, Content), Vec<Source>> = BTreeMap::new();
    for other in others {
        for (k, list) in lists(&other.recipe) {
            if k != kind {
                continue;
            }
            for entry in list.iter().filter(|m| !m.files.is_empty()) {
                let Some(folder) = other.folders.get(&entry.id) else {
                    continue;
                };
                if !folder.is_dir() {
                    gone += 1;
                    continue;
                }
                groups
                    .entry((entry.loose, content(entry)))
                    .or_default()
                    .push(Source {
                        other,
                        entry,
                        folder,
                    });
            }
        }
    }
    let mut rows: Vec<Candidate> = groups
        .into_values()
        .map(|sources| candidate(kind, &sources))
        .collect();
    rows.sort_by(|a, b| a.entry.id.cmp(&b.entry.id));
    let mut total: BTreeMap<String, usize> = BTreeMap::new();
    for r in &rows {
        *total.entry(r.entry.id.clone()).or_default() += 1;
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for r in &mut rows {
        let n = total[&r.entry.id];
        let i = seen.entry(r.entry.id.clone()).or_default();
        *i += 1;
        if n > 1 {
            r.release = Some((*i, n));
        }
    }
    (rows, gone)
}

fn candidate(kind: Kind, sources: &[Source]) -> Candidate {
    let first = &sources[0];
    let id = most_common(sources.iter().map(|s| s.entry.id.as_str())).unwrap_or_default();
    let credit = most_common(sources.iter().map(|s| s.entry.credit.as_str()));
    let url = most_common(sources.iter().map(|s| s.entry.url.as_str()));
    let differs = |f: fn(&RecipeMod) -> &str| {
        sources
            .iter()
            .map(|s| f(s.entry))
            .filter(|v| !v.is_empty())
            .collect::<BTreeSet<_>>()
            .len()
            > 1
    };
    let used_by: BTreeSet<String> = sources.iter().map(|s| s.other.name.clone()).collect();
    let other_ids: BTreeSet<String> = sources
        .iter()
        .map(|s| s.entry.id.clone())
        .filter(|i| *i != id)
        .collect();
    let mut entry = first.entry.clone();
    entry.id = id;
    entry.credit = credit.unwrap_or_default();
    entry.url = url.unwrap_or_default();
    entry.skip = Default::default();
    Candidate {
        kind,
        entry,
        folder: first.folder.clone(),
        used_by: used_by.into_iter().collect(),
        other_ids: other_ids.into_iter().collect(),
        release: None,
        base: first.other.recipe.recipe.base.clone(),
        overlays: overlay_ids(&first.other.recipe),
        credit_differs: differs(|m| &m.credit) || differs(|m| &m.url),
    }
}

/// What stops `c` being added to `target`, whose entries use `folders`.
pub fn clash(c: &Candidate, target: &Recipe, folders: &BTreeMap<String, PathBuf>) -> Clash {
    let mine = content(&c.entry);
    let same = lists(target)
        .iter()
        .filter(|(k, _)| *k == c.kind)
        .flat_map(|(_, l)| l.iter())
        .any(|m| m.loose == c.entry.loose && content(m) == mine);
    if same {
        return Clash::Same;
    }
    if recipe::entries(target).any(|(_, m, _)| m.id == c.entry.id) {
        return Clash::OtherRelease;
    }
    for (id, f) in folders {
        if *f == c.folder && recipe::entries(target).any(|(_, m, _)| m.id == *id) {
            return Clash::Folder(id.clone());
        }
    }
    Clash::None
}

#[cfg(test)]
mod tests;

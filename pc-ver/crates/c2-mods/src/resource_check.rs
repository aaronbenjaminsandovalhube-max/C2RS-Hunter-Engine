//! Finds models a combined game's `_RES.TXT` names that its files lack.
//!
//! Run on the finished game (sources combined, add-ons and overlays
//! layered), it reads every `file` the character and weapon blocks name,
//! including those inside `overwrite` / `addition` blocks, against the final
//! file set, and checks that each kill animation (`hunterAnim`,
//! `hunterCarryAnim`) exists in the hunter model that hunt actually uses.
//! It reports and never repairs or substitutes: findings are advisory, as
//! the engine itself skips what it cannot load (a character without a model
//! is never placed, a weapon without one has no view model).
//!
//! Paths are the ones the engine reads: a character's `file` is under
//! `HUNTDAT/`, a weapon's under `HUNTDAT/WEAPONS/`, spelled with either
//! separator and any case, and may carry a source-local prefix (`MODS/x.CAR`).
//! Whether an animation exists is read from the model's own animation table,
//! never from names.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use c2_formats::bits::Bits;
use c2_formats::car::{self, Car};
use c2_formats::mee::{self, Hunt};
use c2_formats::res_txt::{c_atoi, Block, ResTxt};
use c2_vfs::Vfs;

/// How much a finding matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// A model the game needs in every hunt: the character is never placed
    /// or the weapon has no view model.
    Required,
    /// Missing only under an `overwrite` / `addition` condition, or only in
    /// some hunts.
    Conditional,
    /// A model of a character no menu slot picks and no table spawns, or one
    /// named only under conditions no hunt can meet because of the combine's
    /// inert words (the trophy room still applies those).
    Optional,
    /// Not checkable: an empty or escaping path, or a model that exists but
    /// cannot be read.
    Unverified,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Required => "required",
            Severity::Conditional => "conditional",
            Severity::Optional => "optional",
            Severity::Unverified => "unverified",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// The named model is not in the game.
    MissingModel,
    /// The hunter model has fewer animations than a kill asks for.
    MissingAnimation { index: i32, available: usize },
    /// The model exists but is not a readable `.CAR`.
    UnreadableModel,
    /// The reference cannot be checked as written.
    UnverifiedPath,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub severity: Severity,
    pub kind: Kind,
    /// `character 'Name' (#3)` or `weapon 'Name' (#1)`.
    pub owner: String,
    /// The `overwrite` / `addition` header it sits under, if any.
    pub condition: Option<String>,
    /// The file as the game's `_RES.TXT` writes it, or the full
    /// `HUNTDAT/...` path for a model read from the file set.
    pub path: String,
    pub detail: String,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.severity.label(), self.owner)?;
        if let Some(c) = &self.condition {
            write!(f, " under `{c}`")?;
        }
        write!(f, ": {} ({})", self.detail, self.path)
    }
}

/// Where the checks read the game's files.
pub trait Files {
    fn exists(&self, path: &str) -> bool;
    fn read(&self, path: &str) -> Option<Vec<u8>>;
}

impl Files for Vfs {
    fn exists(&self, path: &str) -> bool {
        self.resolve(path).is_some()
    }
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        Vfs::read(self, path).ok()
    }
}

/// Models read once, by lower-cased path.
struct Cars<'a> {
    files: &'a dyn Files,
    parsed: RefCell<HashMap<String, Option<Rc<Car>>>>,
}

impl Cars<'_> {
    fn get(&self, path: &str) -> Option<Rc<Car>> {
        self.parsed
            .borrow_mut()
            .entry(path.to_ascii_lowercase())
            .or_insert_with(|| {
                self.files
                    .read(path)
                    .and_then(|d| car::parse(&d).ok())
                    .map(Rc::new)
            })
            .clone()
    }
}

fn unquote(v: &str) -> &str {
    v.trim().trim_matches('\'').trim()
}

fn name_of(b: &Block) -> String {
    b.get(&["name"]).map(unquote).unwrap_or("?").to_string()
}

/// A `file` value as a game-relative path under `dir`, `None` when it is
/// empty or leaves the game folder.
fn model_path(dir: &str, file: &str) -> Option<String> {
    let f = file.replace('\\', "/");
    let ok =
        !f.is_empty() && !f.starts_with('/') && !f.split('/').any(|p| p == ".." || p.contains(':'));
    ok.then(|| format!("{dir}/{f}"))
}

/// Every `file` a block names, at any depth: `(condition headers around it,
/// outermost first; value)`.
fn file_refs<'a>(b: &'a Block, conds: &[&'a str], out: &mut Vec<(Vec<&'a str>, &'a str)>) {
    out.extend(b.all("file").map(|f| (conds.to_vec(), f)));
    for s in &b.subs {
        let lower = s.name.to_ascii_lowercase();
        if lower.contains("overwrite") || lower.contains("addition") {
            let mut inner = conds.to_vec();
            inner.push(&s.name);
            file_refs(&s.block, &inner, out);
        } else {
            file_refs(&s.block, conds, out);
        }
    }
}

/// Whether some hunt meets every one of `headers` at once, as the engine
/// reads them ([`mee::applies`]): any area they name, at any time of day,
/// with every menu slot picked. The trophy room, where every block applies,
/// is not a hunt.
fn some_hunt_meets(headers: &[&str]) -> bool {
    // The areas the headers name (`area0` is the tenth), and one more for
    // headers that name none.
    let named = headers.iter().flat_map(|h| {
        h.match_indices("area").filter_map(|(at, word)| {
            let digits: String = h[at + word.len()..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse().ok().map(|n| if n == 0 { 10 } else { n })
        })
    });
    named.chain([1]).any(|area| {
        (0..=2).any(|time| {
            let hunt = Hunt {
                area: Some(area),
                time,
                picked: Bits::ALL,
            };
            headers.iter().all(|h| mee::applies(h, &hunt))
        })
    })
}

fn check_refs(
    out: &mut Vec<Finding>,
    files: &dyn Files,
    dir: &str,
    owner: &str,
    block: &Block,
    top_severity: Severity,
) {
    let mut refs = Vec::new();
    file_refs(block, &[], &mut refs);
    for (conds, value) in refs {
        let file = unquote(value);
        let cond = conds.last().copied();
        // The combine's `_unmapped` words stand for areas or slots the
        // combined game has no counterpart for, and match no hunt. A header
        // naming a real one beside them still applies there.
        let inert = conds.iter().any(|c| c.contains("_unmapped")) && !some_hunt_meets(&conds);
        let severity = match cond {
            Some(_) if inert => Severity::Optional,
            Some(_) => Severity::Conditional,
            None => top_severity,
        };
        let finding = |severity, kind, detail: String, path: &str| Finding {
            severity,
            kind,
            owner: owner.to_string(),
            condition: cond.map(str::to_string),
            path: path.to_string(),
            detail,
        };
        match model_path(dir, file) {
            None => out.push(finding(
                Severity::Unverified,
                Kind::UnverifiedPath,
                "model path is empty or leaves the game folder".into(),
                file,
            )),
            Some(path) if !files.exists(&path) => out.push(finding(
                severity,
                Kind::MissingModel,
                "model file is not in the game".into(),
                &path,
            )),
            Some(_) => {}
        }
    }
}

/// The hunter an animal's kills play on in hunt `h`: the AI 0 character
/// whose resolved `file` its `hunterFile` names, else the first AI 0
/// character. `hunters` are the raw AI 0 blocks.
fn hunter_file(
    animal: &Block,
    hunters: &[&Block],
    resolve: &dyn Fn(&Block) -> Block,
) -> Option<String> {
    let resolved: Vec<Block> = hunters.iter().map(|b| resolve(b)).collect();
    let files = |b: &Block| b.get(&["file"]).map(|f| unquote(f).to_string());
    let own = animal.get(&["hunterFile"]).map(|f| unquote(f).to_string());
    own.and_then(|f| {
        resolved
            .iter()
            .filter_map(files)
            .find(|x| x.eq_ignore_ascii_case(&f))
    })
    .or_else(|| resolved.iter().find_map(files))
}

/// Checks `res` against `files`. `areas` is the number of hunt areas (the
/// hunt contexts walked are areas `1..=areas` at every time of day, with the
/// animal's own menu slot picked).
pub fn check(res: &ResTxt, files: &dyn Files, areas: u32) -> Vec<Finding> {
    let mut out = Vec::new();
    let empty = Vec::new();
    let characters = res.section("characters").map_or(&empty, |s| &s.blocks);
    let ai = |b: &Block| b.get(&["ai"]).map(c_atoi);

    for (i, b) in characters.iter().enumerate() {
        let owner = format!("character '{}' (#{i})", name_of(b));
        let placed = mee::has_spawns(b) || mee::menu_slot(Some(b), b).is_some() || ai(b) == Some(0);
        let top = if placed {
            Severity::Required
        } else {
            Severity::Optional
        };
        check_refs(&mut out, files, "HUNTDAT", &owner, b, top);
    }
    if let Some(s) = res.section("weapons") {
        for (i, b) in s.blocks.iter().enumerate() {
            let owner = format!("weapon '{}' (#{i})", name_of(b));
            check_refs(
                &mut out,
                files,
                "HUNTDAT/WEAPONS",
                &owner,
                b,
                Severity::Required,
            );
        }
    }

    check_kill_animations(&mut out, res, files, areas);
    out.sort_by(|a, b| {
        (a.severity, &a.owner, &a.condition, &a.path).cmp(&(
            b.severity,
            &b.owner,
            &b.condition,
            &b.path,
        ))
    });
    out.dedup();
    out
}

/// Every kill of every animal, in every hunt context, against the animation
/// table of the hunter model that hunt selects.
fn check_kill_animations(out: &mut Vec<Finding>, res: &ResTxt, files: &dyn Files, areas: u32) {
    let Some(section) = res.section("characters") else {
        return;
    };
    let hunters: Vec<&Block> = section
        .blocks
        .iter()
        .filter(|b| b.get(&["ai"]).map(c_atoi) == Some(0))
        .collect();
    if hunters.is_empty() {
        return;
    }
    // The hunter a kill falls back on with no condition: a model only a
    // condition selects makes its finding conditional.
    let default_file = |animal: &Block| hunter_file(animal, &hunters, &|b| b.clone());
    let cars = Cars {
        files,
        parsed: RefCell::default(),
    };
    let mut seen: HashSet<(usize, String, &'static str, i32)> = HashSet::new();
    for (i, raw) in section.blocks.iter().enumerate() {
        if raw.get(&["ai"]).map(c_atoi) == Some(0) {
            continue;
        }
        let owner = format!("character '{}' (#{i})", name_of(raw));
        let top_default = default_file(raw);
        let plain = mee::resolve(
            raw,
            &Hunt {
                area: Some(1),
                time: 1,
                picked: Bits::NONE,
            },
        );
        let slot = mee::menu_slot(Some(raw), &plain);
        let mut picked = Bits::NONE;
        if let Some(k) = slot.filter(|&k| k < Bits::LEN) {
            picked.set(k);
        }
        for area in 1..=areas.max(1) {
            for time in 0..=2u8 {
                let h = Hunt {
                    area: Some(area),
                    time,
                    picked,
                };
                let animal = mee::resolve(raw, &h);
                let Some(kt) = animal
                    .subs
                    .iter()
                    .find(|s| s.name.trim().eq_ignore_ascii_case("killtype"))
                else {
                    continue;
                };
                let Some(file) = hunter_file(&animal, &hunters, &|b| mee::resolve(b, &h)) else {
                    continue;
                };
                for which in ["hunterAnim", "hunterCarryAnim"] {
                    let Some(anim) = kt.block.get(&[which]).map(c_atoi).filter(|&a| a >= 0) else {
                        continue;
                    };
                    if !seen.insert((i, file.to_ascii_lowercase(), which, anim)) {
                        continue;
                    }
                    let Some(path) = model_path("HUNTDAT", &file) else {
                        continue;
                    };
                    if !files.exists(&path) {
                        continue; // reported as a missing model already
                    }
                    let selected_by_condition = top_default
                        .as_deref()
                        .is_none_or(|d| !d.eq_ignore_ascii_case(&file));
                    let severity = if selected_by_condition {
                        Severity::Conditional
                    } else {
                        Severity::Required
                    };
                    let (severity, kind, detail) = match cars.get(&path) {
                        None => (
                            Severity::Unverified,
                            Kind::UnreadableModel,
                            format!("hunter model cannot be read, so {which} {anim} is unchecked"),
                        ),
                        Some(c) if (anim as usize) >= c.animations.len() => (
                            severity,
                            Kind::MissingAnimation {
                                index: anim,
                                available: c.animations.len(),
                            },
                            format!(
                                "{which} {anim} but the hunter model has {} animations (area {area}, time {time})",
                                c.animations.len()
                            ),
                        ),
                        Some(_) => continue,
                    };
                    out.push(Finding {
                        severity,
                        kind,
                        owner: owner.clone(),
                        condition: None,
                        path,
                        detail,
                    });
                }
            }
        }
    }
}

/// [`check`] on a finished game's files: its `HUNTDAT/_RES.TXT`, with the
/// hunt areas counted from `_MENU.TXT` (or `_RES.TXT` in a game without one).
/// `None` when the game has no readable `_RES.TXT`.
pub fn check_vfs(vfs: &Vfs) -> Option<Vec<Finding>> {
    let read = |p: &str| {
        let d = vfs.read(p).ok()?;
        ResTxt::parse(&String::from_utf8_lossy(&d)).ok()
    };
    let res = read("HUNTDAT/_RES.TXT")?;
    let menu = read("HUNTDAT/_MENU.TXT").unwrap_or_else(|| res.clone());
    let areas = c2_formats::menu_txt::MenuData::from_res(&menu).areas.len();
    Some(check(&res, vfs, u32::try_from(areas).unwrap_or(u32::MAX)))
}

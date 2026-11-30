//! The Field Guide for the consoles (docs/SPECIES-VARIANTS.md D55): what it
//! lists and says, built from a cooked pack, with 2D pictures only (each
//! animal's menu picture, else a picture drawn from its model: on the 3DS
//! the one `c2-cook` renders, `C2RS/MENU/R/<model key>.TX`; on the Wii U
//! one drawn from the model file). A skin's picture is the one its mod
//! ships, else the menu picture drawn for its model, else one drawn from
//! its model ([`picture_files`], D56), so the skin viewer needs no 3D view.
//! The 3DS and Wii U draw it; the PC game has its own (`c2-pc`
//! `menu::specimens`), which this follows:
//! the catalog's animals, then the species found beyond them (secret,
//! aquatic and ambient, `guide::Find`), each with its facts, skins and the
//! hunter's figures, then the unidentified ones as `???` (their areas
//! only), and each area's survey.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use c2_formats::predation::Diet;
use c2_formats::res_txt::{CharacterDef, ResData, ResTxt};
use c2_formats::species_reg::Registry;

use super::filter::{Facts, Filter, Kind};
use super::guide::{Find, Guide, SkinSet, Unlisted, UNKNOWN_NAME};
use super::specimen::{native_areas, unknown_lines, Line, Specimen};
use super::wild::Animal;
use super::{survey, Catalog, Rules};
use crate::record::Record;

/// What the book is built from.
pub struct Sources<'a> {
    pub cat: &'a Catalog,
    /// The game's characters, resolved for a hunt with nothing picked.
    pub res: &'a ResData,
    /// A dialect game's raw `_RES.TXT` (its spawn tables).
    pub raw: Option<&'a ResTxt>,
    /// Each catalog area's map number, when it has one.
    pub areas: &'a [Option<u32>],
    /// Per catalog area, the instance's secret animals there (`_RULES.TXT`).
    pub secrets: &'a [Vec<String>],
    /// The pack's cooked species registry, if any.
    pub registry: Option<&'a Registry>,
    /// A species' diet: `(name, AI)`; none: unclassified.
    pub diet: &'a dyn Fn(&str, i32) -> Option<Diet>,
}

/// One animal's file: its facts and the model its picture comes from.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub facts: Specimen,
    /// Its model's key (`c2_formats::cooked::model_key`): the cooked
    /// portrait `C2RS/MENU/R/<key>.TX`, where it has no menu picture.
    pub model: Option<String>,
    /// Its model file (`_RES.TXT`'s `file`, under `HUNTDAT/`), for a
    /// platform that draws the picture itself.
    pub file: Option<String>,
}

/// One skin place of a species: a found skin's name and model, or `None`
/// for one not found yet (`???`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkinTile {
    pub name: String,
    /// Its model's key: the cooked portrait `C2RS/MENU/R/<key>.TX`.
    pub model: String,
    /// Its model file, under `HUNTDAT/`.
    pub file: String,
    /// The hunt menu slot whose picture was drawn for its model (D56).
    pub menu: Option<usize>,
}

impl SkinTile {
    /// Its picture files, best first ([`picture_files`]).
    pub fn pictures(&self) -> Vec<String> {
        picture_files(&self.file, self.menu)
    }
}

/// The picture files of the model `file` (under `HUNTDAT/`), best first
/// (D56): the picture a modder supplied for it, then the hunt menu picture
/// drawn for it (`menu`, a menu slot). With neither, a platform draws one
/// from the model. A menu picture goes only with the model it was drawn
/// for (its menu entry's default variant), never with the entry's other
/// skins.
pub fn picture_files(file: &str, menu: Option<usize>) -> Vec<String> {
    let mut v = alloc::vec![c2_formats::species_reg::picture_path(file)];
    if let Some(k) = menu {
        v.push(alloc::format!("HUNTDAT/MENU/PICS/DINO{}.TGA", k + 1));
    }
    v
}

/// One row of a console's animals list: what it shows, and the file it
/// opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Its place in [`Book::animals`] (for [`Book::animal_lines`]).
    pub item: usize,
    /// Its name, [`UNKNOWN_NAME`] while unidentified.
    pub name: String,
    /// Its kind's heading (`AQUATIC`, `AMBIENT WILDLIFE`); none for a
    /// dinosaur or an unidentified species.
    pub label: Option<&'static str>,
    /// Its entry in [`Book::entries`]; none while unidentified, so no
    /// picture or fact of it can be drawn.
    pub entry: Option<usize>,
    /// The hunter found it (ambient wildlife counts as found).
    pub found: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Book {
    /// The catalog's animals, then the species found beyond them.
    pub entries: Vec<Entry>,
    /// The species that may turn up beyond the catalog, with the entry of
    /// each.
    pub unlisted: Vec<(Unlisted, usize)>,
    pub sets: Vec<SkinSet>,
    /// Per catalog area, the names that may turn up there unpicked.
    pub appear: Vec<Vec<String>>,
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// `Raptor #2` is a Raptor.
fn base_name(n: &str) -> String {
    let n = n.trim();
    match n.rsplit_once(" #") {
        Some((name, k)) if k.parse::<usize>().is_ok() => name.trim().to_string(),
        _ => n.to_string(),
    }
}

impl Book {
    pub fn build(s: &Sources) -> Book {
        let chars = &s.res.characters;
        // A species' character: the registry's default for the name, else
        // the first with it.
        let def_of = |name: &str| -> Option<&CharacterDef> {
            s.registry
                .and_then(|r| r.characters.iter().find(|c| same(&c.animal, name)))
                .and_then(|c| chars.get(c.index))
                .or_else(|| {
                    chars
                        .iter()
                        .find(|d| d.name.as_deref().is_some_and(|n| same(n, name)))
                })
        };
        let entry = |name: &str, permit: i32| -> Entry {
            let d = def_of(name);
            let ai = d.and_then(|d| d.ai).unwrap_or(0);
            let scale0 = d.and_then(|d| d.scale0).unwrap_or(800) as f32 / 1000.0;
            let scale_a = d.and_then(|d| d.scale_a).unwrap_or(600).max(0) as f32 / 1000.0;
            Entry {
                facts: Specimen {
                    name: name.to_string(),
                    permit,
                    score: d.and_then(|d| d.basescore),
                    length: d.and_then(|d| d.length).unwrap_or(0.0),
                    mass: d.and_then(|d| d.mass).unwrap_or(0.0),
                    scales: (scale0, scale0 + scale_a),
                    diet: (s.diet)(name, ai),
                    ..Specimen::default()
                },
                model: d
                    .and_then(|d| d.file.as_deref())
                    .map(c2_formats::cooked::model_key),
                file: d.and_then(|d| d.file.clone()),
            }
        };
        let mut entries: Vec<Entry> = s
            .cat
            .animals
            .iter()
            .map(|a| entry(&a.name, a.price))
            .collect();
        let appear: Vec<Vec<String>> = (0..s.cat.areas.len())
            .map(|a| {
                s.secrets
                    .get(a)
                    .map(|v| v.iter().map(|n| base_name(n)).collect())
                    .unwrap_or_default()
            })
            .collect();
        let listed = |n: &str, unlisted: &[(Unlisted, usize)]| {
            s.cat.animals.iter().any(|a| same(&a.name, n))
                || unlisted.iter().any(|(u, _)| same(&u.name, n))
        };
        let mut unlisted: Vec<(Unlisted, usize)> = Vec::new();
        // The secret animals, with their areas.
        for (a, names) in appear.iter().enumerate() {
            for n in names.iter().filter(|n| !n.is_empty()) {
                if let Some((u, _)) = unlisted.iter_mut().find(|(u, _)| same(&u.name, n)) {
                    if !u.areas.contains(&a) {
                        u.areas.push(a);
                    }
                    continue;
                }
                if s.cat.animals.iter().any(|x| same(&x.name, n)) {
                    continue;
                }
                entries.push(entry(n, 0));
                let u = Unlisted {
                    name: n.clone(),
                    areas: alloc::vec![a],
                    kind: Find::Secret,
                };
                unlisted.push((u, entries.len() - 1));
            }
        }
        // Ambient wildlife and aquatic animals (P12), in the classes the
        // recipe set.
        let classes = s
            .registry
            .map(super::wild_class::classes)
            .unwrap_or_default();
        let wild = super::wild_class::listing(s.raw, s.res, s.areas, &classes);
        for w in wild {
            if listed(&w.name, &unlisted) {
                continue;
            }
            entries.push(entry(&w.name, 0));
            unlisted.push((w, entries.len() - 1));
        }
        // The registry's species with no file of their own (a secondary
        // roster): found like the secret animals.
        if let Some(r) = s.registry {
            for c in &r.characters {
                let name = c.animal.trim();
                if name.is_empty() || listed(name, &unlisted) {
                    continue;
                }
                let d = chars.get(c.index);
                let kind = d
                    .and_then(|d| Find::of_wild(d.ai.unwrap_or(0), d.basescore.unwrap_or(0) as f32))
                    .unwrap_or(Find::Secret);
                entries.push(entry(name, 0));
                let u = Unlisted {
                    name: name.to_string(),
                    areas: Vec::new(),
                    kind,
                };
                unlisted.push((u, entries.len() - 1));
            }
        }
        Book {
            entries,
            unlisted,
            sets: s.registry.map(super::guide::skin_sets).unwrap_or_default(),
            appear,
        }
    }

    /// What the hunter of `rec` has found.
    pub fn guide(&self, cat: &Catalog, rec: Option<&Record>) -> Guide {
        let u: Vec<Unlisted> = self.unlisted.iter().map(|(u, _)| u.clone()).collect();
        Guide::of(cat, &u, &self.sets, rec)
    }

    /// The guide's animals: the catalog's, then those found beyond it, then
    /// the unidentified ones, as `(name, kind label, entry)`. An
    /// unidentified one is [`UNKNOWN_NAME`] with no label and no entry, so
    /// nothing of it (picture, facts) can be drawn.
    pub fn animals(
        &self,
        cat: &Catalog,
        g: &Guide,
    ) -> Vec<(String, Option<&'static str>, Option<usize>)> {
        let mut out: Vec<(String, Option<&'static str>, Option<usize>)> = cat
            .animals
            .iter()
            .enumerate()
            .map(|(i, a)| (a.name.clone(), None, Some(i)))
            .collect();
        for f in &g.found {
            if let Some((_, e)) = self.unlisted.iter().find(|(u, _)| same(&u.name, &f.name)) {
                out.push((f.name.clone(), f.kind.label(), Some(*e)));
            }
        }
        out.extend(
            g.unknown
                .iter()
                .map(|_| (UNKNOWN_NAME.to_string(), None, None)),
        );
        out
    }

    /// Guide animal `i`'s file (`i` as [`Book::animals`] lists them).
    pub fn animal_lines(
        &self,
        cat: &Catalog,
        rules: &Rules,
        g: &Guide,
        i: usize,
        rec: Option<&Record>,
        us: bool,
    ) -> Vec<Line> {
        let areas: Vec<String> = cat.areas.iter().map(|a| a.name.to_uppercase()).collect();
        let list = self.animals(cat, g);
        let Some((name, _, e)) = list.get(i) else {
            return Vec::new();
        };
        let Some(entry) = e.and_then(|e| self.entries.get(e)) else {
            // An unidentified species: where it is reported, nothing more.
            let unknown = i.checked_sub(list.len() - g.unknown.len());
            return match unknown.and_then(|k| g.unknown.get(k)) {
                Some(u) => unknown_lines(&areas, &u.areas),
                None => Vec::new(),
            };
        };
        let found = (i >= cat.animals.len())
            .then(|| g.found.iter().find(|f| same(&f.name, name)))
            .flatten();
        let s = Specimen {
            unlisted: found.is_some(),
            find: found.map(|f| f.kind).unwrap_or_default(),
            appears: found.map(|f| f.areas.clone()).unwrap_or_default(),
            skins: g.skins_of(name).to_vec(),
            ..entry.facts.clone()
        };
        let native = found
            .is_none()
            .then(|| native_areas(cat, rules, i, None))
            .flatten();
        s.lines(&areas, native.as_deref(), rec, us)
    }

    /// Area `a`'s survey.
    pub fn area_lines(
        &self,
        cat: &Catalog,
        rules: &Rules,
        g: &Guide,
        a: usize,
        rec: Option<&Record>,
    ) -> Vec<Line> {
        let appear = self.appear.get(a).map_or(&[][..], |v| &v[..]);
        let unknown = survey::unknown_beside(cat, &g.found, appear);
        let identified: Vec<String> = g
            .found
            .iter()
            .filter(|f| f.areas.contains(&a))
            .map(|f| f.name.clone())
            .collect();
        survey::lines(cat, rules, a, unknown, g.aquatic_on(a), &identified, rec)
    }

    /// The skin places of the species called `name`, in its variant
    /// group's order: a found skin's tile, `None` for one not found
    /// (`???`). Empty: one skin.
    pub fn skins(&self, g: &Guide, name: &str) -> Vec<Option<SkinTile>> {
        let found = g.skins_of(name);
        g.slots_of(name)
            .iter()
            .map(|s| {
                s.and_then(|k| found.get(k)).map(|k| SkinTile {
                    name: k.name.clone(),
                    model: c2_formats::cooked::model_key(&k.file),
                    file: k.file.clone(),
                    menu: k.menu,
                })
            })
            .collect()
    }

    /// The animals a console's list shows through `filter` (its text
    /// search aside, which the consoles do not offer), in
    /// [`Book::animals`] order. A catalog animal's map is where the island
    /// rules issue it; the others' are the areas they are reported on. An
    /// unidentified species counts as a dinosaur not found, and its name is
    /// never matched (`dhc::filter`).
    pub fn rows(&self, cat: &Catalog, rules: &Rules, g: &Guide, filter: &Filter) -> Vec<Row> {
        let n = cat.animals.len();
        let first_unknown = n + g.found.len();
        let mut out = Vec::new();
        for (item, (name, label, entry)) in self.animals(cat, g).into_iter().enumerate() {
            let found_wild = item.checked_sub(n).and_then(|k| g.found.get(k));
            let unknown = item
                .checked_sub(first_unknown)
                .and_then(|k| g.unknown.get(k));
            let kind = match found_wild.map(|f| f.kind) {
                Some(Find::Aquatic | Find::AquaticAmbient) => Kind::Aquatic,
                Some(Find::Ambient) => Kind::Ambient,
                _ => Kind::Dinosaurs,
            };
            let found = if item < n {
                g.listed_found.get(item).copied().unwrap_or(false)
            } else {
                found_wild.is_some()
            };
            let areas = found_wild.or(unknown).map(|u| &u.areas[..]);
            let facts = Facts {
                name: entry.map(|_| name.as_str()),
                kind,
                found,
                areas,
            };
            let passes = match filter.map {
                Some(m) if item < n => {
                    filter.accepts(&Facts {
                        areas: None,
                        ..facts
                    }) && native_areas(cat, rules, item, None).is_none_or(|a| a.contains(&m))
                }
                _ => filter.accepts(&facts),
            };
            if passes {
                out.push(Row {
                    item,
                    name,
                    label,
                    entry,
                    found,
                });
            }
        }
        out
    }
}

/// An original game's ambient wildlife (AI 1 to 9): found on any map.
pub fn original_wild(res: &ResData, areas: usize) -> Vec<Unlisted> {
    first_of_name(original_animals(res, areas))
}

/// [`original_wild`] before its names are joined: one entry per character.
pub fn original_animals(res: &ResData, areas: usize) -> Vec<Animal> {
    res.characters
        .iter()
        .enumerate()
        .filter_map(|(index, d)| {
            let (name, ai) = (d.name.as_deref()?.trim(), d.ai?);
            let kind = Find::of_wild(ai, d.basescore.unwrap_or(0) as f32)?;
            (!name.is_empty()).then(|| Animal {
                index,
                name: name.to_string(),
                kind,
                areas: (0..areas).collect(),
            })
        })
        .collect()
}

/// An original game's `animals` as the guide lists them: each name once,
/// with the kind of its first entry.
pub fn first_of_name(animals: Vec<Animal>) -> Vec<Unlisted> {
    let mut out: Vec<Unlisted> = Vec::new();
    for a in animals {
        if out.iter().any(|u| same(&u.name, &a.name)) {
            continue;
        }
        out.push(Unlisted {
            name: a.name,
            areas: a.areas,
            kind: a.kind,
        });
    }
    out
}

/// A line as plain text for a console's list: a heading, `LABEL  value`,
/// an indented item, or empty.
pub fn line_text(l: &Line) -> (String, bool) {
    match l {
        Line::Head(h) => (h.to_string(), true),
        Line::Fact(k, v) => (alloc::format!("{k}  {v}"), false),
        Line::Item(t) | Line::Link(_, t) => (alloc::format!("  {t}"), false),
        Line::Blank => (String::new(), false),
    }
}

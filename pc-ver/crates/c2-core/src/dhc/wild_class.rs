//! The Field Guide classes a recipe sets by hand
//! (`[[settings.species.class]]`, docs/SPECIES-VARIANTS.md D63), applied to
//! the ambient and aquatic list before the guide reads it. The built game
//! carries them in `_GUIDE.TXT`, which the PC game and the console cooker set
//! on the cooked registry, so every platform reads one answer. Only the
//! guide changes: the record keeps its names, so a find made under either
//! class stays.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use c2_formats::res_txt::{ResData, ResTxt};
use c2_formats::species_reg::{GroupKind, GuideClass, Registry};

use super::book::{first_of_name, original_animals};
use super::guide::{Find, Unlisted};
use super::wild::{animals, by_name, Animal};

/// A species the recipe classed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classed {
    /// The record's and the guide's name for it.
    pub animal: String,
    pub class: GuideClass,
    /// Its characters in the game's `characters`.
    pub characters: Vec<usize>,
}

/// The guide's kind for a class.
pub fn kind(class: GuideClass) -> Find {
    match class {
        // The guide has no kind of its own for these: a huntable is found
        // like a secret dinosaur, an Other entry is listed like ambients.
        GuideClass::Huntable => Find::Secret,
        GuideClass::Other => Find::Ambient,
        GuideClass::Aquatic => Find::Aquatic,
        GuideClass::WaterAmbient => Find::AquaticAmbient,
        GuideClass::Ambient => Find::Ambient,
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// The classed species of a cooked registry: each with its variants'
/// characters and the entries the build gave its model-only skins.
pub fn classes(reg: &Registry) -> Vec<Classed> {
    let mut out: Vec<Classed> = Vec::new();
    for c in &reg.characters {
        let Some(class) = c.guide else { continue };
        match out.iter_mut().find(|x| same(&x.animal, &c.animal)) {
            Some(x) => x.characters.push(c.index),
            None => out.push(Classed {
                animal: c.animal.trim().to_string(),
                class,
                characters: alloc::vec![c.index],
            }),
        }
    }
    for x in &mut out {
        let copies = reg
            .groups
            .iter()
            .filter(|g| g.kind == GroupKind::Skins && same(&g.animal, &x.animal))
            .flat_map(|g| &g.members)
            .filter(|m| m.identity)
            .map(|m| m.index);
        x.characters.extend(copies);
    }
    out
}

/// `list` with each classed species under its own name and kind: all its
/// characters, whatever they are called, become that one entry. Another
/// character of that name belongs to a species the registry names
/// differently, so it adds nothing to the classed one. A classed species
/// with no character in the list gets an entry with no area.
fn reclass(list: Vec<Animal>, classes: &[Classed]) -> Vec<Animal> {
    if classes.is_empty() {
        return list;
    }
    let mut listed = alloc::vec![false; classes.len()];
    let mut out: Vec<Animal> = list
        .into_iter()
        .filter_map(
            |a| match classes.iter().position(|c| c.characters.contains(&a.index)) {
                Some(i) => {
                    listed[i] = true;
                    Some(Animal {
                        name: classes[i].animal.clone(),
                        kind: kind(classes[i].class),
                        ..a
                    })
                }
                None => (!classes.iter().any(|c| same(&c.animal, &a.name))).then_some(a),
            },
        )
        .collect();
    for (c, _) in classes.iter().zip(listed).filter(|(_, l)| !l) {
        out.push(Animal {
            index: c.characters.first().copied().unwrap_or_default(),
            name: c.animal.clone(),
            kind: kind(c.class),
            areas: Vec::new(),
        });
    }
    out
}

/// A game's ambient and aquatic species as the guide lists them: a dialect
/// game's from its `raw` `_RES.TXT` (`wild::wildlife`), else an original
/// game's (`book::original_wild`), each classed one as `classes` say.
/// `areas`: the catalog's areas, each by its map number when it has one.
pub fn listing(
    raw: Option<&ResTxt>,
    res: &ResData,
    areas: &[Option<u32>],
    classes: &[Classed],
) -> Vec<Unlisted> {
    match raw {
        Some(raw) => by_name(reclass(animals(raw, areas), classes)),
        None => first_of_name(reclass(original_animals(res, areas.len()), classes)),
    }
}

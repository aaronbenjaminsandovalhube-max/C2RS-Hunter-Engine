//! Cautions about a skin placement (docs/SPECIES-VARIANTS.md D53), worked
//! out from the last build's [`Review`]. They explain; they never forbid,
//! except a placement that does nothing (the species already uses the
//! model): relationships across sources and species can be intended in a
//! modpack.
//!
//! Only the source's own data counts: a skin's source and species come
//! from its ID and the review, never from its file name, and models are
//! compared by their normalised path ([`disk_key`]: repeated `/`
//! collapsed). Saved answers are only ever reported, never changed
//! ([`existing`]).

use c2_formats::mee::MenuIdentity;

use super::ids::{disk_key, VariantId};
use super::review::{Review, SpeciesReview};
use super::settings::{Entry, SpeciesSettings};

/// What to tell the user about one placement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Caution {
    /// The target (or template) belongs to another source than the skin.
    CrossSource {
        skin_source: String,
        target: String,
        target_source: String,
    },
    /// A skin of one animal goes into a species of another name in the
    /// same source.
    CrossSpecies { from: String, target: String },
    /// The target already uses this model: the placement adds nothing.
    AlreadyUses { species: String },
    /// A saved identity answer picks the animal otherwise than its own
    /// source declares: `declared` and `now` are the menu entries, in
    /// words.
    IdentityDiffers {
        animal: String,
        declared: String,
        now: String,
    },
}

impl Caution {
    /// Whether the placement should not be offered: it would only repeat
    /// what the species already has.
    pub fn blocks(&self) -> bool {
        matches!(self, Caution::AlreadyUses { .. })
    }

    /// The explanation; `name` turns a source ID into the mod's name.
    pub fn text(&self, name: &dyn Fn(&str) -> String) -> String {
        match self {
            Caution::CrossSource {
                skin_source,
                target,
                target_source,
            } => format!(
                "This skin comes from {}, and {target} comes from {}. Mixing mods can be \
                 intended; check that the model suits {target}'s animation and behavior.",
                name(skin_source),
                name(target_source)
            ),
            Caution::CrossSpecies { from, target } => format!(
                "This skin is {from} in its own mod; it would become a skin of {target}, a \
                 different animal. Intended in some modpacks; check that it is not a mismatch."
            ),
            Caution::IdentityDiffers {
                animal,
                declared,
                now,
            } => format!(
                "{animal}: its mod declares it with {declared}; your answer picks it {now}. \
                 Kept as your answer; overriding a mod's menu can be intended."
            ),
            Caution::AlreadyUses { species } => format!(
                "{species} already uses this model, so placing it there adds nothing (a second \
                 entry would only duplicate it)."
            ),
        }
    }
}

/// What "Don't use" does, for the window that offers it.
pub const DONT_USE: &str =
    "Writes menuSlot = -2: the animal is never picked from the hunt menu and \
     never spawns in this modpack. It is not \"unsure\" or \"review later\"; to decide later, \
     leave the skin unanswered.";

fn species<'a>(r: &'a Review, id: &str) -> Option<&'a SpeciesReview> {
    r.sources
        .iter()
        .flat_map(|s| &s.species)
        .find(|sp| sp.id == id)
}

/// The species whose variants include `skin`, if any.
fn holder<'a>(r: &'a Review, skin: &str) -> Option<&'a SpeciesReview> {
    r.sources
        .iter()
        .flat_map(|s| &s.species)
        .find(|sp| sp.variants.iter().any(|v| v.id == skin))
}

fn source_of(id: &str) -> &str {
    id.split_once(':').map_or("", |(s, _)| s)
}

fn same_animal(a: &str, b: &str) -> bool {
    fn base(n: &str) -> String {
        let n = n.trim().to_lowercase();
        for suffix in ["(f)", "(m)", " f", " m", "_f", "_m"] {
            if let Some(b) = n.strip_suffix(suffix) {
                if !b.trim_end().is_empty() {
                    return b.trim_end().to_string();
                }
            }
        }
        n
    }
    base(a) == base(b)
}

/// Whether `sp` already uses the model of `skin`: a variant or a skin
/// listed among its models with the same normalised path.
fn uses_model(sp: &SpeciesReview, skin: &str) -> bool {
    let key = disk_key(VariantId(skin.to_string()).model_key());
    !key.is_empty()
        && (sp.variants.iter().any(|v| disk_key(&v.file) == key)
            || sp.models.iter().any(|(_, f, _)| disk_key(f) == key)
            || sp.variants.iter().any(|v| v.id == skin))
}

/// The cautions for putting `skin` into `targets` (one species, or the
/// members of a group not merged yet). `template`: the species is only
/// copied from (a model's own entry), so only its source matters.
pub fn placement(r: &Review, skin: &str, targets: &[&str], template: bool) -> Vec<Caution> {
    let mut out = Vec::new();
    let skin_source = source_of(skin);
    let from = holder(r, skin);
    let Some(first) = targets.iter().find_map(|t| species(r, t)) else {
        return out;
    };
    if !template {
        if let Some(sp) = targets
            .iter()
            .filter_map(|t| species(r, t))
            .find(|sp| uses_model(sp, skin))
        {
            out.push(Caution::AlreadyUses {
                species: sp.name.clone(),
            });
            return out;
        }
    }
    let target_source = source_of(&first.id);
    if !skin_source.is_empty() && target_source != skin_source {
        out.push(Caution::CrossSource {
            skin_source: skin_source.to_string(),
            target: first.name.clone(),
            target_source: target_source.to_string(),
        });
    } else if let (false, Some(from)) = (template, from) {
        if !targets.contains(&from.id.as_str()) && !same_animal(&from.own_name, &first.own_name) {
            out.push(Caution::CrossSpecies {
                from: from.name.clone(),
                target: first.name.clone(),
            });
        }
    }
    out
}

/// Saved answers that deserve a second look, `(skin ID, caution)`: only
/// reported, the answers stay as they are.
pub fn existing(r: &Review, s: &SpeciesSettings) -> Vec<(String, Caution)> {
    let mut out = Vec::new();
    // Identity answers that depart from the source's own binding (the
    // build's comparison, kept on the variant).
    let menu_name = |slot: usize| {
        r.menu_species
            .iter()
            .find(|m| m.2 == slot)
            .map_or_else(|| format!("hunt menu slot {slot}"), |m| m.1.clone())
    };
    for v in r
        .sources
        .iter()
        .flat_map(|s| &s.species)
        .flat_map(|sp| &sp.variants)
    {
        let Some(slot) = v.declared else { continue };
        let now = match v.identity {
            MenuIdentity::Slot(k) => format!("with {}", menu_name(k)),
            MenuIdentity::Roaming => "as a roaming animal".to_string(),
            MenuIdentity::Unselectable => "never from the menu".to_string(),
        };
        out.push((
            v.id.clone(),
            Caution::IdentityDiffers {
                animal: v.name.clone(),
                declared: v.declared_name.clone().unwrap_or_else(|| menu_name(slot)),
                now,
            },
        ));
    }
    for c in s.skins() {
        let (targets, template): (Vec<String>, bool) = match (&c.entry, &c.like) {
            (Some(Entry::Species(t)), _) => {
                // A merge not built yet stands for its members.
                let built = species(r, t).is_some();
                let members = s.merge_of(t).filter(|_| !built).map(|m| m.species.clone());
                (members.unwrap_or_else(|| vec![t.clone()]), false)
            }
            (Some(Entry::Own), Some(l)) => (vec![l.clone()], true),
            _ => continue,
        };
        let refs: Vec<&str> = targets.iter().map(String::as_str).collect();
        out.extend(
            placement(r, &c.id, &refs, template)
                .into_iter()
                .map(|w| (c.id.clone(), w)),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::species::review::{SourceReview, VariantReview};
    use c2_formats::mee::MenuIdentity;

    fn variant(id: &str, file: &str) -> VariantReview {
        VariantReview {
            id: id.into(),
            name: id.into(),
            file: file.into(),
            identity: MenuIdentity::Roaming,
            confirmed: false,
            secret: false,
            before: None,
            declared: None,
            declared_name: None,
            source_score: None,
            built_score: 0.0,
        }
    }

    fn sp(id: &str, name: &str, files: &[(&str, &str)]) -> SpeciesReview {
        SpeciesReview {
            id: id.into(),
            name: name.into(),
            own_name: name.into(),
            default: files.first().map(|f| f.0.to_string()).unwrap_or_default(),
            variants: files.iter().map(|(i, f)| variant(i, f)).collect(),
            ..Default::default()
        }
    }

    fn review() -> Review {
        Review {
            sources: vec![
                SourceReview {
                    id: "base".into(),
                    species: vec![sp(
                        "base:menu:rex",
                        "T-Rex",
                        &[("base:rex.car", "models/rex.car")],
                    )],
                    lost: Vec::new(),
                },
                SourceReview {
                    id: "fk".into(),
                    species: vec![
                        sp(
                            "fk:roam:a",
                            "Proceratosaurus",
                            &[("fk:x//proc.car", "ANIMALS/X//proc.car")],
                        ),
                        sp(
                            "fk:roam:b",
                            "Lusotitan",
                            &[("fk:y/luso.car|#9", "ANIMALS/Y/luso.car")],
                        ),
                    ],
                    lost: Vec::new(),
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn another_source_is_explained_not_forbidden() {
        let w = placement(&review(), "fk:x//proc.car", &["base:menu:rex"], false);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(
            matches!(&w[0], Caution::CrossSource { skin_source, target_source, .. }
            if skin_source == "fk" && target_source == "base")
        );
        assert!(!w[0].blocks());
        // The text names the mods, not their IDs, and does not call the
        // mix an error.
        let t = w[0].text(&|id| {
            if id == "fk" {
                "Fallen Kings".into()
            } else {
                "Base game".into()
            }
        });
        assert!(t.contains("Fallen Kings") && t.contains("Base game"), "{t}");
        assert!(!t.to_lowercase().contains("error"), "{t}");
        // A model-only skin of another source (no species of its own).
        let w = placement(&review(), "base:models/new.car", &["fk:roam:a"], false);
        assert!(matches!(w[..], [Caution::CrossSource { .. }]), "{w:?}");
        // A template from another source.
        let w = placement(&review(), "fk:models/new.car", &["base:menu:rex"], true);
        assert!(matches!(w[..], [Caution::CrossSource { .. }]), "{w:?}");
    }

    #[test]
    fn another_animal_of_the_same_source_is_a_caution() {
        let w = placement(&review(), "fk:x//proc.car", &["fk:roam:b"], false);
        assert!(
            matches!(&w[..], [Caution::CrossSpecies { from, target }]
                if from == "Proceratosaurus" && target == "Lusotitan"),
            "{w:?}"
        );
        // The same animal's sexes are not a different animal.
        let mut r = review();
        r.sources[1].species[0].own_name = "Lusotitan (F)".into();
        assert!(placement(&r, "fk:x//proc.car", &["fk:roam:b"], false).is_empty());
        // A model-only skin has no species to compare: nothing is guessed
        // from its file name.
        assert!(placement(&review(), "fk:animals/proc2.car", &["fk:roam:b"], false).is_empty());
    }

    #[test]
    fn a_species_that_uses_the_model_blocks_a_repeat_whatever_the_slashes() {
        // The skin's ID spells the path with one slash, the species' file
        // with two.
        let w = placement(&review(), "fk:animals/x/proc.car", &["fk:roam:a"], false);
        assert!(matches!(&w[..], [Caution::AlreadyUses { .. }]), "{w:?}");
        assert!(w[0].blocks());
        // A variant already in the species.
        let w = placement(&review(), "fk:y/luso.car|#9", &["fk:roam:b"], false);
        assert!(w[0].blocks(), "{w:?}");
        // A listed model-only skin counts too.
        let mut r = review();
        r.sources[1].species[1].models.push((
            "fk:animals//n.car".into(),
            "ANIMALS//N.car".into(),
            true,
        ));
        let w = placement(&r, "fk:animals/n.car", &["fk:roam:b"], false);
        assert!(w[0].blocks(), "{w:?}");
        // A template is only copied from: using its model is fine.
        assert!(placement(&review(), "fk:animals/x/proc.car", &["fk:roam:a"], true).is_empty());
    }

    #[test]
    fn saved_answers_are_reported_and_never_changed() {
        let mut s = SpeciesSettings::default();
        s.set_entry(
            "fk:animals/x/proc.car",
            Some(Entry::Species("fk:roam:a".into())),
        );
        s.set_entry(
            "fk:x//proc.car",
            Some(Entry::Species("base:menu:rex".into())),
        );
        s.set_entry("fk:ok.car", Some(Entry::Unused));
        let before = s.clone();
        let got = existing(&review(), &s);
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got
            .iter()
            .any(|(id, c)| id == "fk:animals/x/proc.car" && c.blocks()));
        assert!(got
            .iter()
            .any(|(id, c)| id == "fk:x//proc.car" && matches!(c, Caution::CrossSource { .. })));
        assert_eq!(s, before, "answers untouched");
        assert!(DONT_USE.contains("menuSlot = -2"));
    }
}

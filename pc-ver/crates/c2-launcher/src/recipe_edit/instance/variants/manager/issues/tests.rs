//! The skins with issues: placed skins leave the list at once, automatic
//! skins are never listed, and the 0.8.0 review only for an unreviewed
//! recipe.

use c2_mods::species::confirm::CandidateView;
use c2_mods::species::review::{SourceReview, SpeciesReview, VariantReview};
use c2_mods::species::SpeciesId;
use c2_mods::variants::SourceSpecies;

use super::*;

fn candidate(id: &str, kind: Kind, suggested: Option<&str>) -> CandidateView {
    CandidateView {
        id: id.into(),
        kind,
        label: id.rsplit(':').next().unwrap_or(id).into(),
        suggested: suggested.map(|s| SpeciesId(s.into())),
    }
}

/// Genesis-like: a probable Troodon and an unused model in a source of two
/// species; an add-on with one species and an alternate skin.
fn catalog() -> Catalog {
    Catalog {
        species: vec![
            SourceSpecies {
                source: "genesis".into(),
                source_name: "Genesis".into(),
                species: vec![
                    ("genesis:menu:stego".into(), "Stegosaurus".into()),
                    ("genesis:roam:troodon_f.car".into(), "Troodon (F)".into()),
                ],
                candidates: vec![
                    candidate(
                        "genesis:troo_jadem.car",
                        Kind::Probable,
                        Some("genesis:roam:troodon_f.car"),
                    ),
                    candidate("genesis:models/stego_df.car", Kind::ModelOnly, None),
                ],
            },
            SourceSpecies {
                source: "indo".into(),
                source_name: "Indoraptor".into(),
                species: vec![("indo:menu:indoraptor".into(), "Indoraptor".into())],
                candidates: vec![candidate("indo:indo_alt.car", Kind::ModelOnly, None)],
            },
        ],
        ..Default::default()
    }
}

fn variant(id: &str, name: &str, before: Option<MenuIdentity>) -> VariantReview {
    VariantReview {
        id: id.into(),
        name: name.into(),
        file: String::new(),
        identity: MenuIdentity::Unselectable,
        confirmed: false,
        secret: false,
        before,
        source_score: None,
        built_score: 0.0,
    }
}

/// The last build: Troodon made unselectable by the registry, an albino
/// grouped under Aerosteon, Indoraptor's alternate skin given an entry.
fn review() -> Review {
    let species = |id: &str, own: &str, variants: Vec<VariantReview>| SpeciesReview {
        id: id.into(),
        name: own.into(),
        own_name: own.into(),
        default: variants.first().map(|v| v.id.clone()).unwrap_or_default(),
        variants,
        ..Default::default()
    };
    let mut indo = species(
        "indo:menu:indoraptor",
        "Indoraptor",
        vec![variant("indo:indo.car", "Indoraptor", None)],
    );
    indo.models = vec![(
        "indo:indo_alt.car".into(),
        "mods/indo/indo_alt.car".into(),
        true,
    )];
    indo.auto = vec!["indo:indo_alt.car".into()];
    Review {
        sources: vec![
            SourceReview {
                id: "genesis".into(),
                species: vec![species(
                    "genesis:roam:troodon.car",
                    "Troodon",
                    vec![variant(
                        "genesis:troodon.car",
                        "Troodon",
                        Some(MenuIdentity::Slot(0)),
                    )],
                )],
                lost: Vec::new(),
            },
            SourceReview {
                id: "anach".into(),
                species: vec![species(
                    "anach:menu:aerosteon",
                    "Aerosteon",
                    vec![
                        variant("anach:aerosteon.car", "Aerosteon", None),
                        variant("anach:aerosteon_f.car", "Aerosteon (F)", None),
                        variant("anach:aerosteonalb.car", "Aerosteon Albino", None),
                    ],
                )],
                lost: Vec::new(),
            },
            SourceReview {
                id: "indo".into(),
                species: vec![indo],
                lost: Vec::new(),
            },
        ],
        ..Default::default()
    }
}

fn ids(list: &[Issue]) -> Vec<(&str, bool)> {
    list.iter()
        .map(|i| (i.id.as_str(), i.why.is_review()))
        .collect()
}

#[test]
fn unplaced_skins_are_listed_until_placed_and_automatic_ones_never() {
    let mut s = SpeciesSettings::default();
    s.mark_reviewed();
    let list = issues(&s, Some(&catalog()), Some(&review()));
    assert_eq!(
        ids(&list),
        [
            ("genesis:troo_jadem.car", false),
            ("genesis:models/stego_df.car", false)
        ],
        "Indoraptor's alternate skin is placed by default"
    );
    assert_eq!(
        list[0].why,
        Why::Unplaced {
            suggested: Some("genesis:roam:troodon_f.car".into())
        }
    );
    // Placed: gone at once.
    s.confirm("genesis:troo_jadem.car", "genesis:roam:troodon_f.car");
    s.set_entry("genesis:models/stego_df.car", Some(Entry::Unused));
    assert!(issues(&s, Some(&catalog()), Some(&review())).is_empty());
    // Taken out again: back, as pending.
    s.set_entry("genesis:troo_jadem.car", Some(Entry::Pending));
    let list = issues(&s, Some(&catalog()), Some(&review()));
    assert_eq!(ids(&list), [("genesis:troo_jadem.car", false)]);
    assert_eq!(list[0].why, Why::Pending);
    // A model on its own needs a template; the earlier "Not a skin" does
    // not ask.
    s.set_own("genesis:models/stego_df.car", None, None);
    assert_eq!(
        issues(&s, Some(&catalog()), Some(&review()))[1].why,
        Why::NoTemplate
    );
    s.set_entry("genesis:models/stego_df.car", None);
    s.reject.push("genesis:models/stego_df.car".into());
    assert_eq!(issues(&s, Some(&catalog()), Some(&review())).len(), 1);
}

#[test]
fn a_recipe_from_before_0_8_reviews_the_registrys_changes() {
    let s = SpeciesSettings::default();
    assert!(s.needs_review());
    // Without a build: one line asking for one.
    let list = issues(&s, Some(&catalog()), None);
    assert_eq!(list.last().map(|i| &i.why), Some(&Why::NotBuilt));
    // With one: the identity change, the grouped albino (not the female:
    // same name), the automatic skin.
    let list = issues(&s, Some(&catalog()), Some(&review()));
    let review_items: Vec<&Why> = list
        .iter()
        .filter(|i| i.why.is_review())
        .map(|i| &i.why)
        .collect();
    assert_eq!(
        review_items,
        [
            &Why::Identity {
                before: MenuIdentity::Slot(0),
                now: MenuIdentity::Unselectable
            },
            &Why::Grouped {
                species: "anach:menu:aerosteon".into()
            },
            &Why::AutoSkin {
                species: "indo:menu:indoraptor".into()
            },
        ]
    );
    // Each answer, saved in the recipe, removes its item.
    let mut s = s;
    s.set_identity(
        "genesis:troodon.car",
        Some(c2_mods::species::settings::MenuChoice::Unselectable),
    );
    s.confirm("anach:aerosteonalb.car", "anach:menu:aerosteon");
    s.set_entry("indo:indo_alt.car", Some(Entry::Unused));
    let list = issues(&s, Some(&catalog()), Some(&review()));
    assert!(!list.iter().any(|i| i.why.is_review()), "{list:?}");
    // Marked reviewed: nothing from 0.8.0 is asked again.
    let mut fresh = SpeciesSettings::default();
    fresh.mark_reviewed();
    let list = issues(&fresh, Some(&catalog()), Some(&review()));
    assert!(!list.iter().any(|i| i.why.is_review()));
}

#[test]
fn sex_suffixes_are_not_part_of_the_name() {
    assert_eq!(base_name("Troodon (F)"), ("troodon".into(), true));
    assert_eq!(base_name("Troodon M"), ("troodon".into(), true));
    assert_eq!(base_name(" Raptor "), ("raptor".into(), false));
    assert_eq!(base_name("(F)"), ("(f)".into(), false));
}

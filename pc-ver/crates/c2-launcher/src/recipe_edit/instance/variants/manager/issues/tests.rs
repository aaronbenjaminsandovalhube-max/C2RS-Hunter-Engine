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
        declared: None,
        declared_name: None,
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

fn one_source(candidates: Vec<CandidateView>) -> Catalog {
    Catalog {
        species: vec![SourceSpecies {
            source: "genesis".into(),
            source_name: "Genesis".into(),
            species: vec![
                ("genesis:menu:stego".into(), "Stegosaurus".into()),
                ("genesis:menu:rex".into(), "Rex".into()),
            ],
            candidates,
        }],
        ..Default::default()
    }
}

fn reviewed() -> SpeciesSettings {
    let mut s = SpeciesSettings::default();
    s.mark_reviewed();
    s
}

#[test]
fn an_unused_model_is_optional_and_a_probable_skin_needs_a_decision() {
    let list = issues(&reviewed(), Some(&catalog()), Some(&review()));
    let (probable, model) = (&list[0], &list[1]);
    assert!(probable.needs_decision() && !probable.optional());
    assert!(model.optional() && !model.needs_decision());
    // A model the user already took out of a species is not optional: it
    // waits for a place.
    let mut s = reviewed();
    s.set_entry("genesis:models/stego_df.car", Some(Entry::Pending));
    let list = issues(&s, Some(&catalog()), Some(&review()));
    let pending = list
        .iter()
        .find(|i| i.why == Why::Pending)
        .expect("pending");
    assert!(pending.needs_decision());
}

#[test]
fn one_physical_model_is_one_row() {
    // A probable skin and a model-only candidate for the same file, spelled
    // with different case and a doubled slash.
    let cat = one_source(vec![
        candidate(
            "genesis:models/Troo_x.car",
            Kind::Probable,
            Some("genesis:menu:rex"),
        ),
        candidate("genesis:models//troo_x.car", Kind::ModelOnly, None),
        candidate("genesis:models/other.car", Kind::ModelOnly, None),
        candidate("genesis:models/Other.car", Kind::ModelOnly, None),
    ]);
    let list = issues(&reviewed(), Some(&cat), None);
    let ids: Vec<&str> = list.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(
        ids,
        ["genesis:models/Troo_x.car", "genesis:models/other.car"]
    );
    // The kept rows are the skin that needs placing and one optional model;
    // no answer in the recipe was touched.
    assert!(list[0].needs_decision() && list[1].optional());
}

#[test]
fn causes_group_candidates_and_unused_models() {
    use groups::Cause;
    let cat = one_source(vec![
        candidate("genesis:a_f.car", Kind::Probable, Some("genesis:menu:rex")),
        candidate("genesis:a_m.car", Kind::Probable, Some("genesis:menu:rex")),
        candidate("genesis:b.car", Kind::Probable, Some("genesis:menu:stego")),
        candidate("genesis:models/m1.car", Kind::ModelOnly, None),
        candidate("genesis:models/m2.car", Kind::ModelOnly, None),
        candidate("genesis:models/m3.car", Kind::ModelOnly, None),
    ]);
    let list = issues(&reviewed(), Some(&cat), None);
    let d = groups::decisions(&list);
    assert_eq!(d.len(), 2);
    assert_eq!(d[0].cause, Cause::Match("genesis:menu:rex".into()));
    assert_eq!(d[0].members.len(), 2);
    assert_eq!(d[1].cause, Cause::Alone, "a cause of one is not a group");
    let u = groups::unused(&list);
    assert_eq!(u.len(), 1, "one row for the source, not one per model");
    assert_eq!((u[0].cause.clone(), u[0].members.len()), (Cause::Unused, 3));
    // Every issue is in exactly one group.
    let n: usize = d.iter().chain(&u).map(|g| g.members.len()).sum();
    assert_eq!(n, list.len());
}

#[test]
fn skins_moved_into_one_species_are_one_cause() {
    use groups::Cause;
    let s = SpeciesSettings::default();
    let mut rv = review();
    // A second albino under Aerosteon.
    rv.sources[1].species[0].variants.push(variant(
        "anach:aerosteonred.car",
        "Aerosteon Red",
        None,
    ));
    let list = issues(&s, Some(&catalog()), Some(&rv));
    let c = groups::changes(&list);
    let moved = c
        .iter()
        .find(|g| matches!(g.cause, Cause::Moved { auto: false, .. }))
        .expect("moved");
    assert_eq!(moved.members.len(), 2);
    assert!(c.iter().any(|g| g.cause == Cause::Alone), "identity change");
}

#[test]
fn leaving_a_model_out_is_counted_not_listed() {
    let cat = catalog();
    let mut s = reviewed();
    s.set_entry("genesis:models/stego_df.car", Some(Entry::Unused));
    assert_eq!(left_out(&s, Some(&cat)), 1);
    let list = issues(&s, Some(&cat), Some(&review()));
    assert!(!list.iter().any(|i| i.id == "genesis:models/stego_df.car"));
    assert_eq!(left_out(&reviewed(), Some(&cat)), 0);
}

#[test]
fn nothing_is_applied_by_listing() {
    let before = reviewed();
    let s = before.clone();
    let _ = issues(&s, Some(&catalog()), Some(&review()));
    assert_eq!(s, before, "listing and grouping never change an answer");
}

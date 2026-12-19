//! The hierarchy keeps a skin's source apart from the dinosaur it is in,
//! groups gendered pairs, filters, and orders the Add variant list.

use c2_formats::mee::MenuIdentity;
use c2_mods::species::review::{SourceReview, SpeciesReview, VariantReview};
use c2_mods::species::settings::Entry;

use super::super::issues::Why;
use super::*;

fn variant(id: &str, name: &str) -> VariantReview {
    VariantReview {
        id: id.into(),
        name: name.into(),
        file: String::new(),
        identity: MenuIdentity::Slot(11),
        confirmed: false,
        secret: false,
        before: None,
        declared: None,
        declared_name: None,
        source_score: Some(3.5),
        built_score: 3.5,
    }
}

fn species(id: &str, name: &str, slot: Option<usize>, skins: &[(&str, &str)]) -> SpeciesReview {
    SpeciesReview {
        id: id.into(),
        name: name.into(),
        own_name: name.into(),
        menu_slot: slot,
        default: skins[0].0.into(),
        variants: skins.iter().map(|(i, n)| variant(i, n)).collect(),
        ..Default::default()
    }
}

fn review() -> Review {
    Review {
        sources: vec![
            SourceReview {
                id: "genesis".into(),
                species: vec![
                    species(
                        "genesis:menu:igu",
                        "Iguanodon",
                        Some(11),
                        &[
                            ("genesis:igu_f", "Iguanodon (F)"),
                            ("genesis:igu_m", "Iguanodon (M)"),
                        ],
                    ),
                    species(
                        "genesis:roam:tf",
                        "Troodon (F)",
                        None,
                        &[("genesis:tf", "Troodon (F)")],
                    ),
                    species(
                        "genesis:roam:tm",
                        "Troodon (M)",
                        None,
                        &[("genesis:tm", "Troodon (M)")],
                    ),
                ],
                lost: Vec::new(),
            },
            SourceReview {
                id: "indo".into(),
                species: vec![species(
                    "indo:menu:indo",
                    "Indoraptor",
                    Some(12),
                    &[("indo:a", "Indoraptor")],
                )],
                lost: Vec::new(),
            },
        ],
        ..Default::default()
    }
}

fn names() -> Vec<(String, String)> {
    vec![
        ("genesis".into(), "Genesis Redux".into()),
        ("indo".into(), "Indoraptor".into()),
    ]
}

fn issue(id: &str, source: &str) -> Issue {
    Issue {
        id: id.into(),
        source: source.into(),
        label: id.into(),
        model_only: false,
        why: Why::Unplaced { suggested: None },
    }
}

#[test]
fn a_gendered_pair_is_one_dinosaur_and_skins_keep_their_source() {
    let t = build(&review(), &SpeciesSettings::default(), &[], &names());
    assert_eq!(t[0].name, "Genesis Redux");
    let names: Vec<&str> = t[0].dinos.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["Iguanodon", "Troodon"]);
    let troodon = &t[0].dinos[1];
    assert_eq!(troodon.skin_count(), 2);
    assert_eq!(troodon.species, ["genesis:roam:tf", "genesis:roam:tm"]);
    assert_eq!(t[0].dinos[0].menu_slot, Some(11));
    assert_eq!(t[0].dinos[0].score, Some(3.5));
}

#[test]
fn a_skin_placed_in_another_source_keeps_its_own_origin() {
    let mut r = review();
    let moved = r.sources[1].species.remove(0);
    r.sources[0].species[0]
        .variants
        .push(variant("indo:a", &moved.name));
    let t = build(&r, &SpeciesSettings::default(), &[], &names());
    let k = t[0].dinos[0]
        .skins
        .iter()
        .find(|k| k.id == "indo:a")
        .expect("listed");
    assert_eq!(k.origin, "indo");
    assert_eq!(t[0].dinos[0].name, "Iguanodon");
}

#[test]
fn a_field_guide_class_marks_its_dinosaur_as_modified() {
    let mut s = SpeciesSettings::default();
    s.set_class(
        "indo:menu:indo",
        Some(c2_mods::species::guide_class::GuideClass::Ambient),
    );
    let t = build(&review(), &s, &[], &names());
    assert!(t[1].dinos[0].modified);
    assert!(t[0].dinos.iter().all(|d| !d.modified));
}

#[test]
fn modified_and_review_follow_the_recipe_and_the_issues() {
    let mut s = SpeciesSettings::default();
    s.set_secret("genesis:igu_m", true);
    let waiting = Issue {
        why: Why::Pending,
        ..issue("genesis:tf", "genesis")
    };
    let t = build(&review(), &s, &[waiting], &names());
    assert!(t[0].dinos[0].modified && !t[0].dinos[0].review);
    assert!(t[0].dinos[1].review && !t[0].dinos[1].modified);
    assert_eq!(t[0].shown(Filter::Modified, "").len(), 1);
    assert_eq!(t[0].shown(Filter::NeedsReview, "").len(), 1);
    assert_eq!(t[1].shown(Filter::Modified, "").len(), 0);
}

#[test]
fn search_matches_dinosaurs_skins_and_sources() {
    let t = build(&review(), &SpeciesSettings::default(), &[], &names());
    assert_eq!(t[0].shown(Filter::All, "igu").len(), 1);
    assert_eq!(t[0].shown(Filter::All, "(m)").len(), 2, "a skin's name");
    assert_eq!(
        t[0].shown(Filter::All, "redux").len(),
        2,
        "the source's name lists all"
    );
    assert!(t[1].shown(Filter::All, "redux").is_empty());
}

#[test]
fn the_add_list_puts_unassigned_first_and_blocks_duplicates() {
    let t = build(&review(), &SpeciesSettings::default(), &[], &names());
    let waiting = [issue("genesis:igu_albino", "genesis")];
    let picks = candidates(&t, &waiting, &t[0].dinos[0]);
    assert_eq!(picks[0].id, "genesis:igu_albino");
    assert_eq!(picks[0].status, Status::Unassigned);
    let here: Vec<&str> = picks
        .iter()
        .filter(|p| p.status == Status::Here)
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(here, ["genesis:igu_f", "genesis:igu_m"]);
    assert_eq!(picks.last().map(|p| &p.status), Some(&Status::Here));
    let indo = picks.iter().find(|p| p.id == "indo:a").expect("listed");
    assert_eq!(indo.status, Status::Elsewhere("Indoraptor".into()));
    assert!(indo.empties, "moving its only skin hides its entry");
    assert_eq!(indo.origin, "indo");
}

#[test]
fn removing_is_an_assignment_not_a_deletion() {
    let mut s = SpeciesSettings::default();
    s.set_entry("genesis:igu_m", Some(Entry::Pending));
    assert_eq!(s.entry_of("genesis:igu_m"), Some(Entry::Pending));
    // The skin is still a real skin of its mod, offered again by ID.
    let waiting = Issue {
        why: Why::Pending,
        ..issue("genesis:igu_m", "genesis")
    };
    let t = build(&review(), &s, std::slice::from_ref(&waiting), &names());
    let picks = candidates(&t, &[waiting], &t[1].dinos[0]);
    assert!(picks
        .iter()
        .any(|p| p.id == "genesis:igu_m" && p.status == Status::NeedsReview));
}

/// One species of each group, single-skin, in one source.
fn mixed() -> Review {
    use c2_mods::species::category::Category as C;
    let sp = |id: &str, c: C| SpeciesReview {
        category: c,
        wild: (c != C::Huntable).then_some(c2_mods::species::Wild::Ambient),
        ..species(id, id, None, &[(&format!("{id}:skin"), id)])
    };
    Review {
        sources: vec![SourceReview {
            id: "mix".into(),
            species: vec![
                sp("mix:menu:raptor", C::Huntable),
                sp("mix:ambient:brachi", C::Ambient),
                sp("mix:aquatic:mosa", C::Aquatic),
                sp("mix:aquatic:fish", C::AquaticAmbient),
                sp("mix:ambient:poacher", C::Other),
            ],
            lost: Vec::new(),
        }],
        ..Default::default()
    }
}

#[test]
fn every_dinosaur_is_in_exactly_one_group_single_skin_included() {
    use c2_mods::species::category::Category as C;
    let t = build(&mixed(), &SpeciesSettings::default(), &[], &[]);
    let groups = t[0].grouped(Filter::All, "");
    let heads: Vec<C> = groups.iter().map(|g| g.0).collect();
    assert_eq!(
        heads,
        [
            C::Huntable,
            C::Aquatic,
            C::AquaticAmbient,
            C::Ambient,
            C::Other
        ]
    );
    let listed: usize = groups.iter().map(|g| g.1.len()).sum();
    assert_eq!(listed, t[0].dinos.len());
    assert_eq!(listed, 5);
    assert!(groups
        .iter()
        .all(|g| g.1.iter().all(|d| d.skin_count() == 1)));
}

#[test]
fn a_field_guide_class_moves_a_dinosaur_between_groups() {
    use c2_mods::species::category::Category as C;
    use c2_mods::species::guide_class::GuideClass;
    let mut s = SpeciesSettings::default();
    s.set_class("mix:ambient:brachi", Some(GuideClass::WaterAmbient));
    s.set_class("mix:menu:raptor", Some(GuideClass::Aquatic));
    let t = build(&mixed(), &s, &[], &[]);
    let cat = |n: &str| t[0].dinos.iter().find(|d| d.name == n).map(|d| d.category);
    assert_eq!(cat("mix:ambient:brachi"), Some(C::AquaticAmbient));
    assert_eq!(cat("mix:menu:raptor"), Some(C::Aquatic));
    assert_eq!(cat("mix:ambient:poacher"), Some(C::Other));
}

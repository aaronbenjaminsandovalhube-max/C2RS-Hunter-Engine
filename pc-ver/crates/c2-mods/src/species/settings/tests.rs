use super::*;

#[test]
fn answers_replace_each_other_and_round_trip() {
    let mut s = SpeciesSettings::default();
    assert!(s.is_empty());
    assert_eq!(s.registry, RegistryMode::Active);
    s.registry = RegistryMode::Off;
    s.confirm("g:troo_jadef.car", "g:roam:g:troodon_f.car");
    s.reject("s:variants/a.car");
    assert_eq!(
        s.confirmed("g:troo_jadef.car"),
        Some("g:roam:g:troodon_f.car".into())
    );
    s.reject("g:troo_jadef.car");
    assert_eq!(s.confirmed("g:troo_jadef.car"), None);
    assert!(s.rejected("g:troo_jadef.car"));
    s.confirm("s:variants/a.car", "s:menu:x");
    assert!(!s.rejected("s:variants/a.car"));
    let text = toml::to_string(&s).unwrap_or_else(|e| panic!("{e}"));
    assert!(text.contains("registry = \"off\""), "{text}");
    let back: SpeciesSettings = toml::from_str(&text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back, s);
    assert_eq!(
        toml::to_string(&SpeciesSettings::default()).unwrap_or_default(),
        ""
    );
    // A recipe without the key is active; an explicit level is kept.
    let missing: SpeciesSettings = toml::from_str("").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(missing.registry, RegistryMode::Active);
    let shadow: SpeciesSettings =
        toml::from_str("registry = \"shadow\"").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(shadow.registry, RegistryMode::Shadow);
}

#[test]
fn identity_choices_round_trip_in_the_documented_form() {
    let text = "[[identity]]\nvariant = \"a:x.car\"\nmenu = \"roaming\"\n\
                [[identity]]\nvariant = \"a:y.car\"\nmenu = { with = \"b:menu:carno\" }\n";
    let mut s: SpeciesSettings = toml::from_str(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(s.identity_of("a:x.car"), Some(&MenuChoice::Roaming));
    assert_eq!(
        s.identity_of("a:y.car"),
        Some(&MenuChoice::With("b:menu:carno".into()))
    );
    s.set_identity("a:x.car", Some(MenuChoice::Unselectable));
    s.set_identity("a:y.car", None);
    let back: SpeciesSettings =
        toml::from_str(&toml::to_string(&s).unwrap_or_default()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back, s);
    assert_eq!(back.identity.len(), 1);
}

#[test]
fn rebind_answers_replace_each_other_and_round_trip() {
    let mut s = SpeciesSettings::default();
    s.rebind("a:old.car", "a:new.car");
    assert_eq!(s.rebound("a:old.car"), Some("a:new.car"));
    s.dismiss("a:old.car");
    assert_eq!(s.rebound("a:old.car"), None);
    assert!(s.answered_lost("a:old.car"));
    s.rebind("a:old.car", "a:other.car");
    s.rebind("a:gone.car", "a:here.car");
    let text = toml::to_string(&s).unwrap_or_else(|e| panic!("{e}"));
    assert!(text.contains("[[rebind]]"), "{text}");
    let back: SpeciesSettings = toml::from_str(&text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back, s);
    assert!(back.dismiss.is_empty());
    s.forget_lost("a:old.car");
    assert!(!s.answered_lost("a:old.car"));
}

#[test]
fn earlier_confirm_and_reject_keys_load_as_skin_placements() {
    let text = "reject = [\"s:variants/a.car\"]\n\
                [[confirm]]\ncandidate = \"g:troo_jadef.car\"\nspecies = \"g:roam:troodon_f.car\"\n\
                [[skin]]\nid = \"g:other.car\"\nentry = \"unused\"\n";
    let s: SpeciesSettings = toml::from_str(text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        s.confirmed("g:troo_jadef.car"),
        Some("g:roam:troodon_f.car".into())
    );
    assert_eq!(s.entry_of("s:variants/a.car"), Some(Entry::Own));
    assert_eq!(s.entry_of("g:other.car"), Some(Entry::Unused));
    // Kept as written; changing one skin's answer moves it to `[[skin]]`.
    let out = toml::to_string(&s).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        out.contains("[[confirm]]") && out.contains("reject"),
        "{out}"
    );
    let back: SpeciesSettings = toml::from_str(&out).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back, s);
    let mut edited = s.clone();
    edited.set_secret("g:troo_jadef.car", true);
    assert!(edited.confirm.is_empty());
    assert_eq!(
        edited.confirmed("g:troo_jadef.car"),
        Some("g:roam:troodon_f.car".into())
    );
    assert_eq!(edited.skins().len(), 3);
    // `[[skin]]` wins over an earlier key for the same skin.
    let both = "reject = [\"g:x.car\"]\n[[skin]]\nid = \"g:x.car\"\nentry = \"g:menu:y\"\n";
    let s: SpeciesSettings = toml::from_str(both).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(s.confirmed("g:x.car"), Some("g:menu:y".into()));
}

#[test]
fn skin_answers_and_merges_round_trip_and_empty_answers_vanish() {
    let mut s = SpeciesSettings::default();
    s.set_entry("a:x.car", Some(Entry::Species("b:menu:rex".into())));
    s.set_secret("a:x.car", true);
    s.set_own(
        "a:skin.car",
        Some("a:menu:raptor".into()),
        Some("Raptor A".into()),
    );
    s.set_entry("a:y.car", Some(Entry::Pending));
    s.set_merge(MergeChoice {
        id: "g:merge:troodon".into(),
        name: "Troodon".into(),
        species: vec!["g:roam:tf.car".into(), "g:roam:tm.car".into()],
    });
    let text = toml::to_string(&s).unwrap_or_else(|e| panic!("{e}"));
    assert!(text.contains("entry = \"pending\""), "{text}");
    assert!(text.contains("like = \"a:menu:raptor\""), "{text}");
    let back: SpeciesSettings = toml::from_str(&text).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back, s);
    assert!(s.changes_gameplay());
    // What the earlier keys could say stays schema 1.
    let mut legacy = SpeciesSettings::default();
    legacy.confirm("a:x.car", "a:menu:rex");
    legacy.reject("a:y.car");
    legacy.set_entry("a:z.car", Some(Entry::Pending));
    assert!(!legacy.changes_gameplay());
    legacy.confirm("a:x.car", "b:menu:rex");
    assert!(legacy.changes_gameplay(), "another source's species");
    // Placing elsewhere drops the own entry's template and name.
    s.set_entry("a:skin.car", Some(Entry::Unused));
    assert_eq!(s.skin_of("a:skin.car").and_then(|c| c.like.clone()), None);
    // An answer with nothing left is removed.
    s.set_entry("a:x.car", None);
    assert!(s.secret("a:x.car"));
    s.set_secret("a:x.car", false);
    assert!(s.skin_of("a:x.car").is_none());
    // Removing a merge sends the skins placed in it back.
    s.set_entry("a:z.car", Some(Entry::Species("g:merge:troodon".into())));
    s.set_merge(MergeChoice {
        id: "g:merge:troodon".into(),
        ..Default::default()
    });
    assert!(s.merge.is_empty() && s.entry_of("a:z.car").is_none());
    // A word that is neither an entry nor a species ID is refused.
    assert!(
        toml::from_str::<SpeciesSettings>("[[skin]]\nid = \"a\"\nentry = \"bogus\"\n").is_err()
    );
}

#[test]
fn the_review_marker_is_kept_apart_from_the_format_version() {
    let mut s = SpeciesSettings::default();
    assert!(s.needs_review(), "written before 0.8.0");
    assert_eq!(s.version, 0);
    s.mark_reviewed();
    assert!(!s.needs_review());
    assert_eq!(
        (s.version, s.reviewed.as_deref()),
        (SETTINGS_VERSION, Some(REVIEW_FOR))
    );
    let text = toml::to_string(&s).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        text.contains("version = 1") && text.contains("reviewed = \"0.8.0\""),
        "{text}"
    );
    // An older review asks again; a later one does not.
    for (r, needs) in [
        ("0.7.1", true),
        ("0.8", false),
        ("v0.9.0", false),
        ("1.0.0", false),
    ] {
        s.reviewed = Some(r.into());
        assert_eq!(s.needs_review(), needs, "{r}");
    }
    // Neither changes the recipe's schema.
    assert!(!s.changes_gameplay());
}

#[test]
fn converting_earlier_keys_is_explicit_and_keeps_their_places() {
    let text = "reject = [\"g:own.car\"]\n\
                [[confirm]]\ncandidate = \"g:t.car\"\nspecies = \"g:roam:tf.car\"\n\
                [[skin]]\nid = \"g:new.car\"\nentry = \"g:menu:stego\"\n";
    let mut s: SpeciesSettings = toml::from_str(text).unwrap_or_else(|e| panic!("{e}"));
    // Reading changes nothing; "kept" is its own answer.
    assert_eq!(s.confirm.len(), 1);
    assert_eq!(s.legacy_confirm, None);
    s.legacy_confirm = Some(LegacyConfirm::Kept);
    let kept = toml::to_string(&s).unwrap_or_default();
    assert!(kept.contains("legacy_confirm = \"kept\""), "{kept}");
    assert!(!s.changes_gameplay(), "kept stays schema 1");
    s.convert_legacy();
    assert!(s.confirm.is_empty() && s.reject.is_empty());
    assert_eq!(s.legacy_confirm, None);
    assert_eq!(s.confirmed("g:t.car"), Some("g:roam:tf.car".into()));
    assert_eq!(s.entry_of("g:own.car"), Some(Entry::Own));
    assert_eq!(
        s.confirmed("g:new.car"),
        Some("g:menu:stego".into()),
        "untouched"
    );
    assert_eq!(s.skin.len(), 3);
}

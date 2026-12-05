use super::*;

fn entry(id: &str, files: &[(&str, &str)]) -> RecipeMod {
    RecipeMod {
        id: id.into(),
        files: files
            .iter()
            .map(|(p, h)| (p.to_string(), h.to_string()))
            .collect(),
        ..Default::default()
    }
}

fn other(name: &str, mods: Vec<RecipeMod>, dir: &std::path::Path) -> Other {
    let mut folders = BTreeMap::new();
    for m in &mods {
        folders.insert(m.id.clone(), dir.to_path_buf());
    }
    let recipe = Recipe {
        mods,
        ..Default::default()
    };
    Other {
        name: name.into(),
        recipe,
        folders,
    }
}

#[test]
fn wrapper_folders_do_not_separate_copies() {
    let a = entry(
        "a",
        &[("dl/HUNTDAT/X.CAR", "h1"), ("dl/HUNTDAT/Y.CAR", "h2")],
    );
    let b = entry("a", &[("HUNTDAT/X.CAR", "h1"), ("HUNTDAT/Y.CAR", "h2")]);
    assert_eq!(content(&a), content(&b));
    let c = entry("a", &[("HUNTDAT/X.CAR", "other")]);
    assert_ne!(content(&b), content(&c));
}

#[test]
fn the_same_content_is_one_row_with_every_user() {
    let d = std::env::temp_dir();
    let one = entry("dracorex", &[("HUNTDAT/D.CAR", "h")]);
    let mut two = entry("draco-rex", &[("HUNTDAT/D.CAR", "h")]);
    two.credit = "Someone".into();
    let others = [other("A", vec![one], &d), other("B", vec![two], &d)];
    let (rows, gone) = gather(&others, Kind::AddOn);
    assert_eq!((rows.len(), gone), (1, 0));
    assert_eq!(rows[0].used_by, ["A", "B"]);
    assert_eq!(rows[0].entry.credit, "Someone");
    assert_eq!(rows[0].other_ids.len(), 1);
}

#[test]
fn one_id_with_other_files_is_a_second_release() {
    let d = std::env::temp_dir();
    let others = [
        other("A", vec![entry("m", &[("HUNTDAT/A.CAR", "1")])], &d),
        other("B", vec![entry("m", &[("HUNTDAT/A.CAR", "2")])], &d),
    ];
    let (rows, _) = gather(&others, Kind::AddOn);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].release, Some((1, 2)));
    assert_eq!(rows[1].release, Some((2, 2)));
}

#[test]
fn gone_folders_and_empty_entries_are_not_offered() {
    let mut o = other(
        "A",
        vec![entry("m", &[("HUNTDAT/A.CAR", "1")])],
        &std::env::temp_dir(),
    );
    o.folders
        .insert("m".into(), PathBuf::from("/no/such/folder/c2rs"));
    o.recipe.mods.push(entry("empty", &[]));
    let (rows, gone) = gather(&[o], Kind::AddOn);
    assert_eq!((rows.len(), gone), (0, 1));
    assert!(gather(&[], Kind::Standalone).0.is_empty());
}

#[test]
fn clashes_with_this_instance() {
    let d = std::env::temp_dir();
    let m = entry("m", &[("HUNTDAT/A.CAR", "1")]);
    let (rows, _) = gather(&[other("A", vec![m.clone()], &d)], Kind::AddOn);
    let c = &rows[0];
    let mut target = Recipe::default();
    let folders = BTreeMap::new();
    assert_eq!(clash(c, &target, &folders), Clash::None);
    target
        .mods
        .push(entry("renamed", &[("x/HUNTDAT/A.CAR", "1")]));
    assert_eq!(clash(c, &target, &folders), Clash::Same);
    target.mods = vec![entry("m", &[("HUNTDAT/A.CAR", "9")])];
    assert_eq!(clash(c, &target, &folders), Clash::OtherRelease);
    target.mods = vec![entry("z", &[("HUNTDAT/Z.CAR", "9")])];
    let used = BTreeMap::from([("z".to_string(), d)]);
    assert_eq!(clash(c, &target, &used), Clash::Folder("z".into()));
}

#[test]
fn add_on_pins_follow_the_base() {
    let d = std::env::temp_dir();
    let mut o = other("A", vec![entry("m", &[("HUNTDAT/A.CAR", "1")])], &d);
    o.recipe.recipe.base = "c2".into();
    let (rows, _) = gather(&[o], Kind::AddOn);
    let mut target = Recipe::default();
    assert!(rows[0].needs_repin(&target));
    target.recipe.base = "c2".into();
    assert!(!rows[0].needs_repin(&target));
    target.overlays.push(entry("ov", &[]));
    assert!(rows[0].needs_repin(&target));
}

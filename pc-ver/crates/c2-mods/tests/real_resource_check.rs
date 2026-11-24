//! Missing-resource validator on the real games (local `source/` assets;
//! skipped, and counted as skipped, when absent): valid combinations pass,
//! Map Ambient Demo 2's hunter without its Modder's Edition overlay is found.
#![allow(clippy::expect_used)]

mod common;
mod real_data;

use std::path::{Path, PathBuf};

use c2_mods::resource_check::{check_vfs, Finding, Kind, Severity};
use c2_mods::standalone::{add_on_sources, build, Ambients, Options};

fn game_root(dir: &Path) -> Option<PathBuf> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if e.file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("huntdat")
                    && p.join("_RES.TXT").exists()
                {
                    return Some(d);
                }
                stack.push(p);
            }
        }
    }
    None
}

struct Paths {
    base: PathBuf,
    me: PathBuf,
    mad2: PathBuf,
    fk: PathBuf,
    gr: PathBuf,
    tri: PathBuf,
}

fn paths() -> Option<Paths> {
    let s = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source");
    let me_dir = s.join("mods-extracted/modders-edition");
    let p = Paths {
        base: s.join("c2-original"),
        me: me_dir.join("Carnivores Modders Edition 1.1.1/Carnivores 2"),
        mad2: me_dir.join("Map Ambient Demo 2"),
        fk: game_root(&s.join("mods-extracted/fallen-kings"))?,
        gr: game_root(&s.join("mods-extracted/genesis-redux"))?,
        tri: s.join("mods-extracted/triassic-mee/Triassic MEE"),
    };
    (p.base.join("HUNTDAT").exists() && p.me.join("HUNTDAT").exists() && p.mad2.exists())
        .then_some(p)
}

/// The validator's findings on a combined game: `games` combined over the
/// base (with the Modder's Edition when `overlay`), then `addons`.
fn findings(
    p: &Paths,
    tag: &str,
    overlay: bool,
    games: &[&PathBuf],
    addons: &[&PathBuf],
) -> Vec<Finding> {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../(testing)/real-rescheck-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&out);
    let mut bases = vec![p.base.clone()];
    if overlay {
        bases.push(p.me.clone());
    }
    let o = Options {
        ambients: Ambients::Tied,
        skip: vec![Default::default(); games.len()],
        unlisted: Vec::new(),
    };
    let games: Vec<PathBuf> = games.iter().map(|g| (*g).clone()).collect();
    let built = build(&bases, &games, &out, &o).expect("build");
    let v = c2_mods::vanilla(std::slice::from_ref(&out)).expect("vanilla");
    let sources = addons
        .iter()
        .map(|a| c2_mods::load_mod(&v, a).expect("load add-on"))
        .collect();
    let pk = add_on_sources(&out, sources, &built, &o, &Default::default()).expect("add-ons");
    let started = std::time::Instant::now();
    let f = check_vfs(&pk.vfs).expect("readable game");
    eprintln!("{tag}: {} findings in {:?}", f.len(), started.elapsed());
    for x in &f {
        eprintln!("  {x}");
    }
    let _ = std::fs::remove_dir_all(&out);
    f
}

fn missing_hunter_models(f: &[Finding]) -> Vec<&Finding> {
    f.iter()
        .filter(|f| {
            f.kind == Kind::MissingModel
                && f.severity <= Severity::Conditional
                && f.owner.contains("Hunter")
        })
        .collect()
}

/// A finding without the parts a combine renumbers: the character's index
/// and the area it was first seen on.
fn plain(f: &Finding) -> String {
    let owner = f.owner.split(" (#").next().unwrap_or_default();
    let detail = f.detail.split(" (area ").next().unwrap_or_default();
    format!(
        "{} {owner} {:?} {} {detail}",
        f.severity.label(),
        f.condition,
        f.path
    )
}

fn plains(f: &[Finding]) -> Vec<String> {
    let mut v: Vec<String> = f.iter().map(plain).collect();
    v.sort();
    v.dedup();
    v
}

#[test]
fn fallen_kings_hunters_are_judged_the_same_alone_and_combined_in_both_orders() {
    let Some(p) = paths() else {
        real_data::skip("local source/ assets not present");
        return;
    };
    let alone = plains(&findings(&p, "fk", true, &[&p.fk], &[]));
    let a = findings(&p, "fk-gr", true, &[&p.fk, &p.gr], &[]);
    let b = findings(&p, "gr-fk", true, &[&p.gr, &p.fk], &[]);
    for (tag, f) in [("fk-gr", &a), ("gr-fk", &b)] {
        assert!(
            f.iter().all(|f| f.severity != Severity::Required),
            "{tag}: a required model is missing: {:?}",
            f.iter()
                .filter(|f| f.severity == Severity::Required)
                .collect::<Vec<_>>()
        );
        assert!(missing_hunter_models(f).is_empty(), "{tag}");
        // The combine neither adds nor hides a finding of the game itself.
        let combined = plains(f);
        for x in &alone {
            assert!(combined.contains(x), "{tag}: lost `{x}`");
        }
    }
    assert_eq!(plains(&a), plains(&b), "the order changes the findings");
    // Every kill of the game's own hunters that has an animation is accepted:
    // the ones reported are Fallen Kings' own, past its hunter's table.
    assert!(a
        .iter()
        .filter(|f| matches!(f.kind, Kind::MissingAnimation { .. }))
        .all(|f| f.severity == Severity::Conditional));
}

#[test]
fn map_ambient_demo_2_without_its_overlay_is_found_and_with_it_is_not() {
    let Some(p) = paths() else {
        real_data::skip("local source/ assets not present");
        return;
    };
    let bare = findings(&p, "mad2-bare", false, &[&p.fk], &[&p.mad2]);
    let full = findings(&p, "mad2-full", true, &[&p.fk], &[&p.mad2]);
    let hunters = missing_hunter_models(&bare);
    assert!(
        !hunters.is_empty(),
        "the missing overlay hunter is not reported: {bare:?}"
    );
    assert!(
        missing_hunter_models(&full).is_empty(),
        "overlay present but a hunter is missing: {:?}",
        missing_hunter_models(&full)
    );
}

#[test]
fn triassic_mee_is_judged_on_its_own_models() {
    let Some(p) = paths() else {
        real_data::skip("local source/ assets not present");
        return;
    };
    if !p.tri.exists() {
        real_data::skip("Triassic MEE not present");
        return;
    }
    let f = findings(&p, "tri", true, &[&p.tri], &[]);
    assert!(
        !f.iter()
            .any(|f| matches!(f.kind, Kind::MissingAnimation { .. })),
        "{f:?}"
    );
}

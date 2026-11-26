//! ADDON-IDENTITY real-mod validation (local `source/` assets; each case is
//! skipped when its files are absent). Reproduces the adversarial review's
//! cases and prints, per case, the intended and surviving additions,
//! duplicate names, source-to-combined mappings, content and restriction
//! differences and provenance state (`-- --nocapture`).
//!
//! Whole games (Genesis Redux, Anachronous, Bilewaters) are standalone games
//! used as add-ons here to exercise the merge: preserving their characters
//! does not make a total conversion a supported add-on.
#![allow(clippy::expect_used)]

mod real_data;

use std::path::{Path, PathBuf};

use c2_formats::res_txt::ResTxt;
use c2_mods::res_merge::Change;
use c2_mods::species::addon::discover_addons;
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
                    && std::fs::read_dir(&p).ok()?.flatten().any(|f| {
                        f.file_name()
                            .to_string_lossy()
                            .eq_ignore_ascii_case("_res.txt")
                    })
                {
                    return Some(d);
                }
                stack.push(p);
            }
        }
    }
    None
}

fn read(p: &Path) -> ResTxt {
    ResTxt::parse(&std::fs::read_to_string(p).expect("res")).expect("parse")
}

fn chars(r: &ResTxt) -> &[c2_formats::res_txt::Block] {
    &r.section("characters").expect("characters").blocks
}

/// A block without the keys the build adds itself (`nativeAI`, `menuSlot`).
fn core(b: &c2_formats::res_txt::Block) -> c2_formats::res_txt::Block {
    let mut b = b.clone();
    b.entries
        .retain(|e| !["nativeai", "menuslot"].contains(&e.key.to_ascii_lowercase().as_str()));
    b
}

fn name(b: &c2_formats::res_txt::Block) -> String {
    b.get(&["name"])
        .unwrap_or_default()
        .trim_matches('\'')
        .to_string()
}

struct Case {
    label: &'static str,
    /// Overlay over the base game (the Modder's Edition), if any.
    overlay: Option<PathBuf>,
    addon: PathBuf,
    /// A whole game used as an add-on, not a supported add-on workflow.
    whole_game: bool,
}

#[test]
fn review_cases_keep_every_addition_and_restrict_only_those() {
    let s = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source");
    let base = s.join("c2-original");
    let me = s.join("mods-extracted/modders-edition");
    let Some(fk) = game_root(&s.join("mods-extracted/fallen-kings")) else {
        real_data::skip("Fallen Kings not present");
        return;
    };
    if !base.join("HUNTDAT").exists() {
        real_data::skip("local base game not present");
        return;
    }
    let overlay = game_root(&me.join("Carnivores Modders Edition 1.1.1"));
    let mad2 = me.join("Map Ambient Demo 2");
    let cases = [
        Case {
            label: "base + FK + Bilewaters",
            overlay: None,
            addon: s.join("addons-extracted/Bilewaters_1.1"),
            whole_game: true,
        },
        Case {
            label: "base + FK + Genesis Redux",
            overlay: None,
            addon: s.join("mods-extracted/genesis-redux"),
            whole_game: true,
        },
        Case {
            label: "base + FK + Anachronous",
            overlay: None,
            addon: s.join("mods-extracted/anachronous"),
            whole_game: true,
        },
        Case {
            label: "base + FK + Map Ambient Demo 2",
            overlay: None,
            addon: mad2.clone(),
            whole_game: false,
        },
        Case {
            label: "base + ME overlay + FK + Map Ambient Demo 2",
            overlay: overlay.clone(),
            addon: mad2,
            whole_game: false,
        },
    ];
    let mut coverage = real_data::Cases::default();
    for (i, c) in cases.iter().enumerate() {
        let Some(addon) = game_root(&c.addon).or_else(|| {
            c.addon
                .join("HUNTDAT/_RES.TXT")
                .exists()
                .then(|| c.addon.clone())
        }) else {
            coverage.missing(c.label, "add-on not present");
            continue;
        };
        if c.label.contains("ME overlay") && c.overlay.is_none() {
            coverage.missing(c.label, "overlay not present");
            continue;
        }
        let out =
            std::env::temp_dir().join(format!("c2-identity-probe-{}-{i}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        let o = Options {
            ambients: Ambients::Tied,
            skip: vec![Default::default()],
            unlisted: Vec::new(),
        };
        let mut bases = vec![base.clone()];
        bases.extend(c.overlay.clone());
        let built = build(&bases, std::slice::from_ref(&fk), &out, &o).expect("build");
        let combined = read(&out.join("HUNTDAT/_RES.TXT"));
        let v = c2_mods::vanilla(std::slice::from_ref(&out)).expect("vanilla");
        let m = c2_mods::load_mod(&v, &addon).expect("load add-on");
        let intended = m
            .res_changes
            .iter()
            .filter(|ch| match ch {
                Change::Add { section, .. } => section.eq_ignore_ascii_case("characters"),
                Change::Modify { section, index, .. } => {
                    section.eq_ignore_ascii_case("characters") && *index >= built.base_chars
                }
                _ => false,
            })
            .count();
        let pk = add_on_sources(&out, vec![m], &built, &o, &Default::default()).expect("add-ons");
        let merged = &pk.merged.res;
        let (cb, mb) = (chars(&combined), chars(merged));
        let appended = mb.len() - cb.len();
        // Duplicate names across the merged game.
        let mut seen: Vec<String> = Vec::new();
        let mut dups = Vec::new();
        for (k, b) in mb.iter().enumerate() {
            let n = name(b).to_lowercase();
            // Only appended blocks count: a base slot an add-on replaces
            // takes the add-on's name by design.
            if k >= cb.len() && seen.contains(&n) {
                dups.push(name(b));
            }
            seen.push(n);
        }
        let dups_in_combined = {
            let mut s2: Vec<String> = Vec::new();
            cb.iter()
                .filter(|b| {
                    let n = name(b).to_lowercase();
                    let d = s2.contains(&n);
                    s2.push(n);
                    d
                })
                .count()
        };
        // Content differences: base slots replaced by the add-on; any change
        // at or past `base_chars` would be a standalone's lost.
        let base_changed: Vec<usize> = (0..cb.len())
            .filter(|&k| core(&cb[k]) != core(&mb[k]))
            .collect();
        let standalone_changed: Vec<usize> = base_changed
            .iter()
            .copied()
            .filter(|&k| k >= built.base_chars)
            .collect();
        // Restriction differences: written `_RES.TXT` against the merge, over
        // every slot that existed before the add-on.
        let path = pk
            .vfs
            .resolve("huntdat/_res.txt")
            .expect("res")
            .path
            .clone();
        let written = ResTxt::parse(&String::from_utf8_lossy(&pk.vfs.read(&path).expect("read")))
            .expect("parse");
        let wb = chars(&written);
        let restricted: Vec<String> = (0..cb.len())
            .filter(|&k| wb[k].subs != mb[k].subs)
            .map(|k| name(&mb[k]))
            .collect();
        let tied_new = (cb.len()..mb.len())
            .filter(|&k| wb[k].subs != mb[k].subs)
            .count();
        // Provenance.
        let regs = discover_addons(&pk);
        let mut prov = String::from("ok");
        let mut mapped = 0;
        for r in &regs {
            match r {
                Ok(a) => {
                    mapped += a.indices.iter().filter(|&&(_, at)| at >= cb.len()).count();
                    let max = a.indices.iter().map(|&(_, at)| at).max().unwrap_or(0);
                    if max >= mb.len() {
                        prov = format!("index {max} out of range");
                    }
                }
                Err(e) => prov = format!("error: {e:?}"),
            }
        }
        println!(
            "== {}{}\n   intended {intended}, surviving {appended}; combined dup names {dups_in_combined}, appended blocks with a used name {} {:?}\n   source->combined: {mapped} appended indices mapped; base slots changed by the add-on {} ; standalone slots changed {standalone_changed:?}\n   pre-existing slots restricted: {restricted:?}; appended blocks tied {tied_new}\n   conflicts {}; provenance {prov}; notes {}",
            c.label,
            if c.whole_game {
                " [whole game used as an add-on: unsupported workflow]"
            } else {
                ""
            },
            dups.len(),
            dups,
            base_changed.len(),
            pk.merged.conflicts.len(),
            pk.notes.len(),
        );
        for &k in &standalone_changed {
            println!("   slot {k}: '{}' -> '{}'", name(&cb[k]), name(&mb[k]));
            for e in &mb[k].entries {
                if !cb[k].entries.contains(e) {
                    println!("     + {} = {}", e.key, e.value);
                }
            }
            for e in &cb[k].entries {
                if !mb[k].entries.contains(e) {
                    println!("     - {} = {}", e.key, e.value);
                }
            }
            println!("     subs equal: {}", cb[k].subs == mb[k].subs);
        }
        for (k, b) in mb.iter().enumerate() {
            if name(b) == "Stegosaurus" {
                println!(
                    "   Stegosaurus at {k} file {:?} ai {:?}",
                    b.get(&["file"]),
                    b.get(&["ai"])
                );
            }
        }
        if let Ok(dir) = std::env::var("C2_PROBE_DUMP") {
            let dir = PathBuf::from(dir);
            std::fs::create_dir_all(&dir).expect("dump dir");
            let tag: String = c
                .label
                .chars()
                .map(|ch| if ch.is_alphanumeric() { ch } else { '_' })
                .collect();
            std::fs::write(dir.join(format!("{tag}.RES.TXT")), written.write()).expect("dump");
        }
        coverage.ran();
        if std::env::var("C2_PROBE_REPORT_ONLY").is_ok() {
            let _ = std::fs::remove_dir_all(&out);
            continue;
        }
        // Zero silent loss, no restriction of pre-existing characters, no
        // standalone replaced, provenance in range.
        assert_eq!(appended, intended, "{}", c.label);
        assert!(standalone_changed.is_empty(), "{}", c.label);
        assert!(restricted.is_empty(), "{}: {restricted:?}", c.label);
        assert_eq!(prov, "ok", "{}", c.label);
        assert!(
            dups.is_empty(),
            "{}: appended blocks reuse names {dups:?}",
            c.label
        );
        let _ = std::fs::remove_dir_all(&out);
    }
    coverage.finish();
}

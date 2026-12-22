//! The UI-only overlay made from a mobile APK (`mobile_base::build_ui`) and
//! its pin in a recipe: output, determinism, and what launch protection says
//! of it. The APK is synthetic.
#![allow(clippy::expect_used)]

use std::io::Write as _;
use std::path::{Path, PathBuf};

use c2_mods::mobile_base::{
    build_ui, is_ui_overlay, marker_hash, marker_source, overlay_digest, UI_MARKER,
};
use c2_mods::recipe::{
    check_folder, locate_games, overlay_roots, pin_game, sha256, sha256_file, OverlayCheck,
};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("c2-ui-overlay-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("scratch");
        Self(d)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A 32-bit, opaque, uncompressed TGA of one colour.
fn tga(w: u16, h: u16, rgb: [u8; 3]) -> Vec<u8> {
    let mut d = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    d.extend(w.to_le_bytes());
    d.extend(h.to_le_bytes());
    d.extend([32, 0x28]);
    for _ in 0..w * h {
        d.extend([rgb[2], rgb[1], rgb[0], 255]);
    }
    d
}

fn sprite(name: &str, texture: &str, x: u32, y: u32) -> String {
    format!(
        "sprite {name} {{\n\ttexture = \"{texture}\"\n\ttc_x = {x}\n\ttc_y = {y}\n\t\
         tc_width = 4\n\ttc_height = 4\n}}\n\n"
    )
}

/// An APK with the interface's sprites in two atlases (`gui_a` for the
/// shared pieces, `gui_b` for per-item buttons only), a font, the compass
/// and one area map picture.
fn apk(path: &Path, tint: u8) {
    let mut cfg = String::new();
    for (n, t, x, y) in [
        ("menu_hunt_cell_button", "gui_a", 0, 0),
        ("button_small_01", "gui_a", 4, 0),
        ("optic_sight", "gui_a", 0, 4),
        ("button_dino_active_1", "gui_b", 0, 0),
        ("button_dino_inactive_1", "gui_b", 4, 0),
        ("button_area_active_1", "gui_b", 0, 4),
        ("button_weapon_active_1", "gui_b", 4, 4),
        ("game_weapon_button_1", "gui_b", 4, 4),
    ] {
        cfg += &sprite(n, t, x, y);
    }
    let font = "common lineHeight=10 base=8 scaleW=8 scaleH=8\n\
                page id=0 file=\"lith18_0.tga\"\n\
                char id=65 x=0 y=0 width=4 height=4 xoffset=0 yoffset=0 xadvance=4\n";
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("assets/ui/sprites_gui.cfg", cfg.into_bytes()),
        ("assets/textures/gui_a.tga", tga(8, 8, [tint, 20, 30])),
        ("assets/textures/gui_b.tga", tga(8, 8, [90, tint, 30])),
        ("assets/textures/compas.tga", tga(8, 8, [10, 10, tint])),
        (
            "assets/textures/maps/area1_day_map.tga",
            tga(8, 8, [1, 2, 3]),
        ),
        ("assets/fonts/lith18.fnt", font.as_bytes().to_vec()),
        ("assets/fonts/lith18_0.tga", tga(8, 8, [255, 255, 255])),
        ("assets/areas/area1.man", vec![0; 4]),
        ("res/mipmap/ic_launcher.png", vec![0; 4]),
    ];
    let mut w = zip::ZipWriter::new(std::fs::File::create(path).expect("create"));
    for (p, d) in files {
        w.start_file(p, zip::write::SimpleFileOptions::default())
            .expect("start");
        w.write_all(&d).expect("write");
    }
    w.finish().expect("finish");
}

fn files_under(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).expect("dir").flatten() {
            let r = format!("{rel}{}", e.file_name().to_string_lossy());
            if e.path().is_dir() {
                walk(&e.path(), &format!("{r}/"), out);
            } else {
                out.push(r);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, "", &mut out);
    out.sort();
    out
}

#[test]
fn the_overlay_has_the_shared_art_and_no_per_item_sprites() {
    let s = Scratch::new("shape");
    let apk_path = s.0.join("game.apk");
    apk(&apk_path, 40);
    let out = s.0.join("ui");
    let built = build_ui(&apk_path, &out).expect("build_ui");
    let cfg = std::fs::read_to_string(out.join("HUNTDAT/MOBILE/SPRITES.CFG")).expect("cfg");
    let mut sprites = std::collections::BTreeMap::new();
    c2_formats::mobile_ui::parse(&cfg, &mut sprites);
    let names: Vec<&str> = sprites.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        ["button_small_01", "menu_hunt_cell_button", "optic_sight"]
    );
    assert_eq!((built.sprites, built.dropped), (3, 5));
    for prefix in [
        "button_area_",
        "button_dino_",
        "button_weapon_",
        "game_weapon_button_",
    ] {
        assert!(!cfg.contains(prefix), "{prefix}");
    }
    // Only what the kept sprites use: no atlas of per-item buttons, no map
    // pictures, no game files, no icon, no title.
    assert_eq!(
        files_under(&out),
        [
            "HUNTDAT/MOBILE/COMPAS.PNG",
            "HUNTDAT/MOBILE/GUI_A.PNG",
            "HUNTDAT/MOBILE/LITH18.FNT",
            "HUNTDAT/MOBILE/LITH18_0.PNG",
            "HUNTDAT/MOBILE/SPRITES.CFG",
            "HUNTDAT/MOBILE/phone-ui.txt",
        ]
    );
    assert!(!out.join("HUNTDAT/MOBILE/MAPS").exists());
    assert!(!out.join("HUNTDAT/_RES.TXT").exists());
    assert!(!out.join("from-apk.txt").exists());
}

#[test]
fn the_marker_records_the_apk_it_came_from() {
    let s = Scratch::new("marker");
    let apk_path = s.0.join("game.apk");
    apk(&apk_path, 40);
    let out = s.0.join("ui");
    let built = build_ui(&apk_path, &out).expect("build_ui");
    let want = sha256_file(&apk_path).expect("hash");
    assert_eq!(built.source, want);
    let text = std::fs::read_to_string(out.join(UI_MARKER)).expect("marker");
    assert_eq!(marker_source(&text), Some(want.clone()));
    // Known from the APK's hash alone.
    assert_eq!(marker_hash(&want), sha256(text.as_bytes()));
    assert!(is_ui_overlay(&out));
    // A marker's absence, or a different file under its name, is no overlay.
    assert!(!is_ui_overlay(&s.0));
    std::fs::write(out.join(UI_MARKER), "something else").expect("write");
    assert!(!is_ui_overlay(&out));
}

#[test]
fn building_twice_gives_the_same_files_and_digest() {
    let s = Scratch::new("determinism");
    let apk_path = s.0.join("game.apk");
    apk(&apk_path, 40);
    let (a, b) = (s.0.join("a"), s.0.join("b"));
    let (ba, bb) = (
        build_ui(&apk_path, &a).expect("a"),
        build_ui(&apk_path, &b).expect("b"),
    );
    assert_eq!(ba.digest, bb.digest);
    assert_eq!(ba.digest, overlay_digest(&a).expect("digest"));
    for f in files_under(&a) {
        assert_eq!(
            std::fs::read(a.join(&f)).expect("a"),
            std::fs::read(b.join(&f)).expect("b"),
            "{f}"
        );
    }
    // Building again over its own output changes nothing.
    assert_eq!(build_ui(&apk_path, &a).expect("again").digest, ba.digest);
    // Another APK, another digest; any edit, addition or removal shows.
    let other = s.0.join("other.apk");
    apk(&other, 41);
    assert_ne!(
        build_ui(&other, &s.0.join("c")).expect("c").digest,
        ba.digest
    );
    let before = ba.digest;
    std::fs::write(a.join("HUNTDAT/MOBILE/COMPAS.PNG"), b"edited").expect("edit");
    assert_ne!(overlay_digest(&a).expect("edited"), before);
    std::fs::remove_file(a.join("HUNTDAT/MOBILE/COMPAS.PNG")).expect("remove");
    assert_ne!(overlay_digest(&a).expect("removed"), before);
}

#[test]
fn a_folder_that_is_not_an_overlay_is_not_replaced() {
    let s = Scratch::new("refuse");
    let apk_path = s.0.join("game.apk");
    apk(&apk_path, 40);
    let out = s.0.join("game");
    std::fs::create_dir_all(out.join("HUNTDAT/MOBILE")).expect("mkdir");
    std::fs::write(out.join("HUNTDAT/MOBILE/KEEP.TXT"), b"keep").expect("write");
    assert!(build_ui(&apk_path, &out).is_err());
    assert!(out.join("HUNTDAT/MOBILE/KEEP.TXT").is_file());
    // An APK with no interface sprites is refused too.
    let bare = s.0.join("bare.apk");
    let mut w = zip::ZipWriter::new(std::fs::File::create(&bare).expect("create"));
    w.start_file("assets/x", zip::write::SimpleFileOptions::default())
        .expect("start");
    w.finish().expect("finish");
    assert!(build_ui(&bare, &s.0.join("none")).is_err());
}

/// The recipe's entry for the overlay `dir`: every file with its hash, as
/// the launcher pins it.
fn pinned(dir: &Path, id: &str) -> c2_mods::recipe::RecipeMod {
    let mut m = pin_game(dir).expect("pin_game");
    m.id = id.into();
    m
}

fn given(id: &str, dir: &Path) -> PathBuf {
    PathBuf::from(format!("{id}={}", dir.display()))
}

fn roots(found: &[c2_mods::recipe::Located]) -> Result<Vec<PathBuf>, String> {
    overlay_roots(found, &[])
}

#[test]
fn a_pinned_ui_overlay_matches_and_any_change_is_refused() {
    let s = Scratch::new("pin");
    let apk_path = s.0.join("game.apk");
    apk(&apk_path, 40);
    let out = s.0.join("ui");
    build_ui(&apk_path, &out).expect("build_ui");
    let entry = pinned(&out, "phone-ui");
    // The marker and the art are all pinned; no rules file is needed.
    assert!(entry.files.keys().any(|k| k.ends_with("phone-ui.txt")));
    assert!(!entry.files.keys().any(|k| k.ends_with("_RES.TXT")));
    let found = locate_games(std::slice::from_ref(&entry), &[given("phone-ui", &out)]);
    assert_eq!(found[0].overlay_check(), OverlayCheck::Matches(&out));
    assert_eq!(roots(&found), Ok(vec![out.clone()]));

    // A file edited after pinning: refused unless accepted by name.
    let sprites = out.join("HUNTDAT/MOBILE/SPRITES.CFG");
    let original = std::fs::read(&sprites).expect("read");
    std::fs::write(&sprites, b"sprite evil { }").expect("tamper");
    let found = locate_games(std::slice::from_ref(&entry), &[given("phone-ui", &out)]);
    assert_eq!(found[0].overlay_check(), OverlayCheck::Differs(&out));
    let why = roots(&found).expect_err("refused");
    assert!(why.contains("1 different"), "{why}");
    assert!(overlay_roots(&found, &["phone-ui".to_string()]).is_ok());
    std::fs::write(&sprites, &original).expect("restore");

    // A file removed.
    let font = out.join("HUNTDAT/MOBILE/LITH18.FNT");
    let kept = std::fs::read(&font).expect("read");
    std::fs::remove_file(&font).expect("remove");
    let found = locate_games(std::slice::from_ref(&entry), &[given("phone-ui", &out)]);
    assert!(roots(&found).expect_err("refused").contains("1 missing"));
    std::fs::write(&font, kept).expect("restore");

    // A file added: everything in the folder is merged, so it is refused.
    let extra = out.join("HUNTDAT/MOBILE/EXTRA.PNG");
    std::fs::write(&extra, b"not pinned").expect("add");
    let found = locate_games(std::slice::from_ref(&entry), &[given("phone-ui", &out)]);
    assert_eq!(found[0].overlay_check(), OverlayCheck::Differs(&out));
    let why = roots(&found).expect_err("refused");
    assert!(why.contains("1 not pinned"), "{why}");
    let report = found[0].report("overlay", &[]).join("\n");
    assert!(
        report.contains("NEEDS ATTENTION") && report.contains("extra.png"),
        "{report}"
    );
    std::fs::remove_file(&extra).expect("remove");
    let found = locate_games(std::slice::from_ref(&entry), &[given("phone-ui", &out)]);
    assert_eq!(found[0].overlay_check(), OverlayCheck::Matches(&out));
}

#[test]
fn an_overlay_from_another_apk_does_not_match_the_pin() {
    let s = Scratch::new("other-apk");
    let (a, b) = (s.0.join("a.apk"), s.0.join("b.apk"));
    apk(&a, 40);
    apk(&b, 41);
    let (ua, ub) = (s.0.join("ua"), s.0.join("ub"));
    build_ui(&a, &ua).expect("a");
    build_ui(&b, &ub).expect("b");
    let entry = pinned(&ua, "phone-ui");
    let one = check_folder(&entry, &ub, true);
    assert_eq!(one.overlay_check(), OverlayCheck::Differs(&ub));
    assert!(roots(&[one]).is_err());
}

#[test]
fn only_a_marked_folder_goes_without_rules() {
    let s = Scratch::new("no-rules");
    let apk_path = s.0.join("game.apk");
    apk(&apk_path, 40);
    let out = s.0.join("ui");
    build_ui(&apk_path, &out).expect("build_ui");
    let entry = pinned(&out, "phone-ui");
    // The marker gone: no rules and no marker, so never accepted.
    std::fs::remove_file(out.join(UI_MARKER)).expect("remove");
    let found = locate_games(std::slice::from_ref(&entry), &[given("phone-ui", &out)]);
    assert_eq!(found[0].overlay_check(), OverlayCheck::NotFound);
    assert!(overlay_roots(&found, &["phone-ui".to_string()]).is_err());
}

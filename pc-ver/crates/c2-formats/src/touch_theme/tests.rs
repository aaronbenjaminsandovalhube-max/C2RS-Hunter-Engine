use super::*;
use std::path::PathBuf;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("c2-theme-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn png_of(w: u32, h: u32, fill: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut px = Vec::new();
    for y in 0..h {
        for x in 0..w {
            px.extend_from_slice(&fill(x, y));
        }
    }
    template::encode_png(&Pic {
        w: w as usize,
        h: h as usize,
        px,
    })
    .unwrap()
}

/// A synthetic sheet with only the fire region painted.
fn fire_only(size: u32) -> Vec<u8> {
    let s = size / spec::BASE;
    let (x, y, w, h) = spec::region(Ctl::Fire).at(false, s).unwrap();
    png_of(size, size, |px, py| {
        if px >= x && px < x + w && py >= y && py < y + h {
            [200, 10, 10, 255]
        } else {
            [0; 4]
        }
    })
}

fn theme_dir(root: &std::path::Path, id: &str, manifest: &str, sheet: &[u8]) -> PathBuf {
    let d = root.join(id);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("theme.toml"), manifest).unwrap();
    std::fs::write(d.join("sheet.png"), sheet).unwrap();
    d
}

const GOOD: &str = "name = \"Mine\"\nformat = 1\n";

#[test]
fn good_theme_with_a_partial_sheet_validates_and_warns() {
    let root = temp("good");
    let d = theme_dir(&root, "mine", GOOD, &fire_only(1024));
    let t = validate(&d).unwrap();
    assert_eq!((t.name.as_str(), t.scale), ("Mine", 1));
    assert!(t.picture(Ctl::Fire, false).is_some());
    assert!(t.picture(Ctl::Call, false).is_none(), "blank falls back");
    assert!(t.picture(Ctl::Fire, true).is_none(), "no pressed picture");
    assert_eq!(t.warnings.len(), spec::REGIONS.len() - 1);
}

#[test]
fn a_2048_sheet_is_read_at_double_scale() {
    let root = temp("big");
    let d = theme_dir(&root, "big", GOOD, &fire_only(2048));
    let t = validate(&d).unwrap();
    assert_eq!(t.scale, 2);
    assert_eq!(t.picture(Ctl::Fire, false).unwrap().w, 208);
}

#[test]
fn errors_name_the_file_and_field() {
    let root = temp("bad");
    let wrong = png_of(1000, 1000, |_, _| [1, 1, 1, 255]);
    let e = validate(&theme_dir(&root, "a", GOOD, &wrong)).unwrap_err();
    assert!(
        e.to_string().contains("sheet.png") && e.to_string().contains("1000x1000"),
        "{e}"
    );
    let e = validate(&theme_dir(
        &root,
        "b",
        "name = \"x\"\nformat = 2\n",
        &fire_only(1024),
    ))
    .unwrap_err();
    assert!(e.to_string().contains("theme.toml: format"), "{e}");
    let e = validate(&theme_dir(&root, "c", "name = [", &fire_only(1024))).unwrap_err();
    assert!(e.to_string().starts_with("theme.toml"), "{e}");
    let long = format!("name = \"{}\"\nformat = 1\n", "n".repeat(25));
    let e = validate(&theme_dir(&root, "d", &long, &fire_only(1024))).unwrap_err();
    assert!(e.to_string().contains("name"), "{e}");
    let e = validate(&theme_dir(
        &root,
        "e",
        "name = \"x\"\nformat = 1\nsheet = \"../s.png\"\n",
        &[],
    ))
    .unwrap_err();
    assert!(e.to_string().contains("sheet"), "{e}");
    let blank = png_of(1024, 1024, |_, _| [0; 4]);
    let e = validate(&theme_dir(&root, "f", GOOD, &blank)).unwrap_err();
    assert!(e.to_string().contains("transparent"), "{e}");
    let e = validate(&theme_dir(&root, "Bad Id", GOOD, &fire_only(1024))).unwrap_err();
    assert!(e.to_string().contains("folder name"), "{e}");
    let e = validate(&theme_dir(&root, "g", GOOD, b"not a png")).unwrap_err();
    assert!(e.to_string().contains("sheet.png"), "{e}");
}

#[test]
fn the_template_validates_and_every_region_has_a_picture() {
    let root = temp("tpl");
    let d = root.join("template");
    template::write_template(&d).unwrap();
    let t = validate(&d).unwrap();
    assert!(t.warnings.is_empty(), "{:?}", t.warnings);
    for r in &spec::REGIONS {
        assert!(t.picture(r.ctl, false).is_some(), "{}", r.name);
        assert_eq!(t.picture(r.ctl, true).is_some(), r.pressed.is_some());
    }
    assert!(d.join("guide.png").exists() && d.join("README.txt").exists());
}

#[test]
fn the_template_is_the_drawn_default_and_deterministic() {
    let a = drawn::sheet(1024);
    let root = temp("tpl2");
    template::write_template(&root.join("t")).unwrap();
    let t = validate(&root.join("t")).unwrap();
    assert_eq!(t.sheet, a);
}

#[test]
fn bare_png_import_wraps_and_numbers_duplicates() {
    let root = temp("imp");
    let src = root.join("My Cool Buttons!.png");
    std::fs::write(&src, fire_only(1024)).unwrap();
    let themes = root.join("themes");
    let id = import_png(&src, &themes).unwrap();
    assert_eq!(id, "my-cool-buttons");
    assert_eq!(
        validate(&themes.join(&id)).unwrap().name,
        "My Cool Buttons!"
    );
    assert_eq!(import_png(&src, &themes).unwrap(), "my-cool-buttons-2");
    let bad = root.join("bad.png");
    std::fs::write(&bad, png_of(512, 512, |_, _| [9, 9, 9, 255])).unwrap();
    assert!(import_png(&bad, &themes).is_err());
    assert!(!themes.join("bad").exists(), "nothing written on failure");
    assert_eq!(
        installed_ids(&themes),
        ["my-cool-buttons", "my-cool-buttons-2"]
    );
}

#[test]
fn resolve_prefers_instance_then_global_then_default() {
    let have = vec!["a".to_string(), "b".to_string()];
    assert_eq!(resolve("a", "b", &have), Choice::Theme("a".into()));
    assert_eq!(resolve("", "b", &have), Choice::Theme("b".into()));
    assert_eq!(resolve("gone", "b", &have), Choice::Theme("b".into()));
    assert_eq!(resolve("gone", "gone", &have), Choice::Default);
    assert_eq!(resolve("default", "b", &have), Choice::Default);
    assert_eq!(resolve("", "", &have), Choice::Default);
}

#[test]
fn cycling_wraps_through_default() {
    let have = vec!["a".to_string(), "b".to_string()];
    let mut c = Choice::Default;
    let mut seen = Vec::new();
    for _ in 0..4 {
        c = next(&c, &have);
        seen.push(c.clone());
    }
    assert_eq!(
        seen,
        [
            Choice::Theme("a".into()),
            Choice::Theme("b".into()),
            Choice::Default,
            Choice::Theme("a".into())
        ]
    );
    assert_eq!(next(&Choice::Default, &[]), Choice::Default);
    assert_eq!(next(&Choice::Theme("zz".into()), &have), Choice::Default);
}

#[test]
fn id_rules() {
    assert!(valid_id("a-b2") && !valid_id("A") && !valid_id("") && !valid_id(&"a".repeat(25)));
    assert_eq!(id_from("  Foo__Bar "), "foo-bar");
    assert_eq!(id_from("!!"), "");
}

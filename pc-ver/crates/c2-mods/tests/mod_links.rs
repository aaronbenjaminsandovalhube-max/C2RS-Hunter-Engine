//! Links inside an unpacked mod folder: those leading outside it are not
//! read; those staying inside it still work.
#![cfg(unix)]
#![allow(clippy::expect_used)]

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use c2_formats::car::{self, Car};
use c2_formats::model::Mesh;
use c2_mods::{build, load_mod, materialize, vanilla};

const RES: &str = "weapons {\n{\n name = 'Pistol'\n power = 1\n}\n}\ncharacters {\n{\n name = 'Hunter'\n file = 'hunter.car'\n ai = 0\n}\n{\n name = 'Parasaurolophus'\n ai = 10\n}\n}\n.\n";

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("c2-mods-links-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("mkdir");
    d
}

fn write(root: &Path, path: &str, data: &[u8]) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    std::fs::write(p, data).expect("write");
}

fn link(root: &Path, path: &str, target: impl AsRef<Path>) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    symlink(target, p).expect("link");
}

fn base(name: &str) -> PathBuf {
    let b = tmp(name);
    write(&b, "HUNTDAT/_RES.TXT", RES.as_bytes());
    write(&b, "HUNTDAT/hunter.car", &empty_model());
    b
}

fn empty_model() -> Vec<u8> {
    car::write(&Car {
        name_raw: [0; 32],
        mesh: Mesh {
            vertices: vec![],
            faces: vec![],
            texture: vec![],
        },
        animations: vec![],
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    })
}

/// Links to dummy files and a folder outside `m`, plus one inside it.
fn outside_links(out: &Path, m: &Path, prefix: &str) {
    write(out, "secret.tga", b"outside file");
    write(out, "dir/inner.tga", b"outside folder");
    link(m, &format!("{prefix}ABS.TGA"), out.join("secret.tga"));
    link(
        m,
        &format!("{prefix}REL.TGA"),
        "../../../outside/secret.tga",
    );
    link(m, &format!("{prefix}FOLDER"), out.join("dir"));
    link(m, &format!("{prefix}DANGLING.TGA"), "nowhere.tga");
    link(m, &format!("{prefix}INSIDE.TGA"), "REAL.TGA");
}

#[test]
fn a_mod_folders_links_outside_it_are_not_read_or_built() {
    let (base, m, out, pack_dir) = (base("base-a"), tmp("mod"), tmp("outside"), tmp("pack"));
    write(&m, "HUNTDAT/REAL.TGA", b"real");
    outside_links(&out, &m, "HUNTDAT/");
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("vanilla");
    let src = load_mod(&v, &m).expect("mod");
    let mut files = src.files.clone();
    files.sort();
    assert_eq!(files, ["HUNTDAT/INSIDE.TGA", "HUNTDAT/REAL.TGA"]);
    for name in ["ABS.TGA", "REL.TGA", "FOLDER", "DANGLING.TGA"] {
        assert!(
            src.notes.iter().any(|n| n.contains(name)),
            "{name}: {:?}",
            src.notes
        );
    }
    let pack = build(&bases, vec![src]).expect("build");
    materialize(&pack, &pack_dir).expect("materialize");
    let read = |p: &str| std::fs::read(pack_dir.join("HUNTDAT").join(p)).ok();
    assert_eq!(read("REAL.TGA").as_deref(), Some(&b"real"[..]));
    assert_eq!(read("INSIDE.TGA").as_deref(), Some(&b"real"[..]));
    for gone in ["ABS.TGA", "REL.TGA", "FOLDER/inner.tga", "FOLDER"] {
        assert_eq!(read(gone), None, "{gone}");
        assert!(!pack_dir.join("HUNTDAT").join(gone).exists(), "{gone}");
    }
    for d in [base, m, out, pack_dir] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn a_loose_add_ons_links_outside_it_are_not_read() {
    let (base, m, out) = (base("base-b"), tmp("loose"), tmp("loose-outside"));
    write(&m, "beast.car", &empty_model());
    write(
        &m,
        "RES_ENTRY.txt",
        b"{\n name = 'Beast'\n file = 'beast.car'\n ai = 18\n}\n",
    );
    write(&out, "secret.tga", b"outside file");
    write(&out, "dir/other.car", &empty_model());
    link(&m, "abs.car", out.join("dir/other.car"));
    link(&m, "rel.tga", "../../../loose-outside/secret.tga");
    link(&m, "folder", out.join("dir"));
    link(&m, "inside.car", "beast.car");
    let bases = [base.clone()];
    let v = vanilla(&bases).expect("vanilla");
    let src = load_mod(&v, &m).expect("mod");
    let outside = out.canonicalize().expect("real");
    for (game, disk) in &src.map {
        let real = disk.canonicalize().unwrap_or_else(|_| disk.clone());
        assert!(!real.starts_with(&outside), "{game} <- {}", disk.display());
    }
    for name in ["abs.car", "rel.tga", "folder"] {
        assert!(
            src.notes.iter().any(|n| n.contains(name)),
            "{name}: {:?}",
            src.notes
        );
    }
    assert!(
        src.notes.iter().all(|n| !n.contains("inside.car")),
        "{:?}",
        src.notes
    );
    for d in [base, m, out] {
        let _ = std::fs::remove_dir_all(d);
    }
}

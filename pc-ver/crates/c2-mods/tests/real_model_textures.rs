//! Model textures of the real games, pinned before HDTEX (local `source/`
//! assets; skipped when absent). Every `.CAR`, `.3DF` and `.RSC` object
//! (model and distance sprite) of Carnivores 2 and Ice Age, and every
//! character and area object of the phone games' APKs, goes through the
//! path the game uses (`car::parse` / `three_df::parse` / `rsc::parse`, or
//! `mobile::car_from_in` / `mobile_area::rsc_from`, then
//! `PreparedModel::from_mesh`), and its output is compared with
//! `real_model_textures.txt`: hashes only, no game data.
//!
//! Each line is keyed by the hash of the bytes the import read, so another
//! release of a file is reported as not pinned (`C2-REAL-PARTIAL`), never
//! as a change. A pinned file whose output differs fails the test.
//! `C2_BLESS_MODEL_TEXTURES=1` rewrites the table from the local files; do
//! not bless to make a change pass (`docs/TEST-INVENTORY.md`, "Model
//! texture goldens"). The synthetic counterpart that CI runs is
//! `c2-core/tests/texture_golden.rs`.
#![allow(clippy::expect_used)]

mod real_data;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use c2_core::model::{sprite_mesh, PreparedModel};
use c2_formats::model::Mesh;
use c2_formats::{car, mobile, mobile_area, rsc, three_df};
use c2_vfs::Backend;
use sha2::{Digest, Sha256};

const TABLE: &str = "real_model_textures.txt";
const BLESS: &str = "C2_BLESS_MODEL_TEXTURES";
/// Folders an APK's `.cat` model can be in (`mobile_base.rs`).
const KINDS: [&str; 3] = ["characters", "weapons", "misc"];

/// FNV-1a, 64-bit, as `c2-core/tests/texture_golden.rs`.
fn fnv(bytes: impl IntoIterator<Item = u8>) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn short_sha(h: Sha256) -> String {
    h.finalize()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// One model's output: its 16-bit texture as the format code gives it, the
/// prepared 256x256 RGBA8 texture, and the prepared faces (indices, UV
/// bits, flags).
fn outputs(mesh: &Mesh) -> [String; 3] {
    let p = PreparedModel::from_mesh(mesh);
    assert_eq!(p.texture_rgba.len(), 256 * 256 * 4, "prepared texture size");
    let faces = p.faces.iter().flat_map(|f| {
        let mut b = Vec::new();
        f.v.iter().for_each(|v| b.extend(v.to_le_bytes()));
        f.uv.iter()
            .flatten()
            .for_each(|c| b.extend(c.to_bits().to_le_bytes()));
        b.extend(f.flags.to_le_bytes());
        b
    });
    [
        fnv(mesh.texture.iter().flat_map(|v| v.to_le_bytes())),
        fnv(p.texture_rgba.iter().copied()),
        fnv(faces),
    ]
}

/// One model's `(path, source, outputs)`.
type Model = (String, String, [String; 3]);

/// `(set, path, source)` to the three output hashes.
type Table = BTreeMap<(String, String, String), [String; 3]>;

fn read_table(path: &Path) -> Table {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut t = Table::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(f.len(), 6, "{TABLE}: malformed line: {line}");
        t.insert(
            (f[0].into(), f[1].into(), f[2].into()),
            [f[3].into(), f[4].into(), f[5].into()],
        );
    }
    t
}

fn write_table(path: &Path, t: &Table) {
    let mut s = String::from(
        "# Model texture goldens (real_model_textures.rs): set, path, source hash,\n\
         # 16-bit texture, prepared RGBA8, prepared faces. Hashes only, no game data.\n",
    );
    for ((set, p, src), [a, b, c]) in t {
        s.push_str(&format!("{set} {p} {src} {a} {b} {c}\n"));
    }
    std::fs::write(path, s).expect("write the table");
}

/// The folder holding `HUNTDAT` under `dir`, at most three folders down.
fn game_root(dir: &Path, depth: usize) -> Option<PathBuf> {
    let mut found = Vec::new();
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        if e.file_name().eq_ignore_ascii_case("huntdat") {
            return Some(dir.to_path_buf());
        }
        found.push(p);
    }
    found.sort();
    found
        .iter()
        .filter(|_| depth > 0)
        .find_map(|p| game_root(p, depth - 1))
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            files_under(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// What one installed game gives, per model.
fn pc_game(root: &Path) -> Vec<Model> {
    let mut files = Vec::new();
    files_under(&root.join("HUNTDAT"), &mut files);
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let ext = f
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_uppercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "CAR" | "3DF" | "RSC") {
            continue;
        }
        let rel = f
            .strip_prefix(root)
            .expect("under the root")
            .to_string_lossy()
            .replace('\\', "/");
        let data = std::fs::read(&f).expect("read a game file");
        let src = short_sha(Sha256::new_with_prefix(&data));
        match ext.as_str() {
            "CAR" => {
                let c = car::parse(&data).unwrap_or_else(|e| panic!("{rel}: {e}"));
                out.push((rel, src, outputs(&c.mesh)));
            }
            "3DF" => {
                let m = three_df::parse(&data).unwrap_or_else(|e| panic!("{rel}: {e}"));
                out.push((rel, src, outputs(&m.mesh)));
            }
            _ => {
                let r = rsc::parse(&data).unwrap_or_else(|e| panic!("{rel}: {e}"));
                for (k, o) in r.objects.iter().enumerate() {
                    out.push((format!("{rel}#obj{k}"), src.clone(), outputs(&o.model.mesh)));
                    let s = sprite_mesh(&o.model.mesh, &o.sprite);
                    out.push((format!("{rel}#obj{k}-sprite"), src.clone(), outputs(&s)));
                }
            }
        }
    }
    out
}

/// An APK's files, with every byte the import reads added to a hash: the
/// import's source key.
struct Recorded<'a> {
    zip: &'a c2_vfs::ZipBackend,
    read: RefCell<Sha256>,
}

impl<'a> Recorded<'a> {
    fn new(zip: &'a c2_vfs::ZipBackend) -> Self {
        Self {
            zip,
            read: RefCell::new(Sha256::new()),
        }
    }

    fn source(self) -> String {
        short_sha(self.read.into_inner())
    }
}

impl mobile::Assets for Recorded<'_> {
    fn get(&self, path: &str) -> Option<Vec<u8>> {
        let d = self.zip.read(path).ok()?;
        let mut h = self.read.borrow_mut();
        h.update(path.as_bytes());
        h.update((d.len() as u64).to_le_bytes());
        h.update(&d);
        Some(d)
    }
}

/// What one APK gives: its characters (by `.cat`) and its areas' objects,
/// terrain tiles and skies (by `.rst`).
fn apk(path: &Path) -> Vec<Model> {
    let zip = c2_vfs::ZipBackend::new(path, "").expect("open the APK");
    let files = zip.files();
    let has = |p: &str| files.iter().any(|f| f == p);
    let mut out = Vec::new();
    for f in files
        .iter()
        .filter(|f| f.starts_with("assets/characters/") && f.ends_with(".cat"))
    {
        let text = String::from_utf8_lossy(&zip.read(f).expect("read a .cat")).into_owned();
        let cat = mobile::parse_cat(&text).unwrap_or_else(|e| panic!("{f}: {e}"));
        let Some(kind) = KINDS
            .iter()
            .find(|k| has(&format!("assets/models/{k}/{}", cat.model)))
        else {
            eprintln!("{f}: model {} in none of {KINDS:?}; not checked", cat.model);
            continue;
        };
        let rec = Recorded::new(&zip);
        let c = mobile::car_from_in(&cat, &rec, kind).unwrap_or_else(|e| panic!("{f}: {e}"));
        out.push((f.clone(), rec.source(), outputs(&c.mesh)));
    }
    for f in files
        .iter()
        .filter(|f| f.starts_with("assets/areas/") && f.ends_with(".rst"))
    {
        let rec = Recorded::new(&zip);
        let text = String::from_utf8_lossy(&mobile::Assets::get(&rec, f).expect("read a .rst"))
            .into_owned();
        let rst = mobile_area::parse_rst(&text).unwrap_or_else(|e| panic!("{f}: {e}"));
        let r = mobile_area::rsc_from(&rst, &rec).unwrap_or_else(|e| panic!("{f}: {e}"));
        let src = rec.source();
        for (k, o) in r.objects.iter().enumerate() {
            out.push((format!("{f}#obj{k}"), src.clone(), outputs(&o.model.mesh)));
            let s = sprite_mesh(&o.model.mesh, &o.sprite);
            out.push((format!("{f}#obj{k}-sprite"), src.clone(), outputs(&s)));
        }
        // Terrain and sky keep their sizes under HDTEX; pinned here too.
        let u16s = |t: &[Vec<u16>]| fnv(t.iter().flatten().flat_map(|v| v.to_le_bytes()));
        let n = |t: &[Vec<u16>]| fnv(t.iter().flat_map(|v| (v.len() as u64).to_le_bytes()));
        out.push((
            format!("{f}#tiles"),
            src.clone(),
            [u16s(&r.textures), n(&r.textures), "-".into()],
        ));
        out.push((
            format!("{f}#skies"),
            src,
            [u16s(&r.skies), n(&r.skies), "-".into()],
        ));
    }
    out
}

#[test]
fn real_model_textures_match_their_golden_hashes() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = here.join("../../../source");
    let table_path = here.join("tests").join(TABLE);
    let golden = read_table(&table_path);
    let bless = std::env::var_os(BLESS).is_some();

    let mut sets: Vec<(&str, Option<Vec<Model>>)> = Vec::new();
    let c2 = source.join("c2-original");
    sets.push(("c2", c2.join("HUNTDAT").is_dir().then(|| pc_game(&c2))));
    sets.push((
        "ice-age",
        game_root(&source.join("ice-age"), 3).map(|r| pc_game(&r)),
    ));
    let mut apks: Vec<PathBuf> = std::fs::read_dir(source.join("mobile"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("apk")))
                .collect()
        })
        .unwrap_or_default();
    apks.sort();
    let phone: Vec<_> = apks.iter().flat_map(|p| apk(p)).collect();
    sets.push(("apk", (!phone.is_empty()).then_some(phone)));

    let mut cases = real_data::Cases::default();
    let mut changed = Vec::new();
    let mut table = golden.clone();
    for (set, models) in sets {
        let Some(models) = models else {
            cases.missing(set, "not found under source/");
            continue;
        };
        let (mut pinned, mut unpinned) = (0, Vec::new());
        for (path, src, got) in models {
            // One field per column: a space in a name is written `%20`.
            let key = (set.to_string(), path.replace(' ', "%20"), src);
            match golden.get(&key) {
                Some(want) if *want == got => pinned += 1,
                Some(want) => {
                    pinned += 1;
                    changed.push(format!(
                        "{} {}: expected {want:?}, got {got:?}",
                        key.0, key.1
                    ));
                }
                None => unpinned.push(key.1.clone()),
            }
            table.insert(key, got);
        }
        eprintln!("{set}: {pinned} pinned, {} not in {TABLE}", unpinned.len());
        if pinned > 0 {
            cases.ran();
        }
        if !unpinned.is_empty() && !bless {
            let first: Vec<&str> = unpinned.iter().take(5).map(String::as_str).collect();
            cases.missing(
                &format!("{set} unpinned"),
                &format!(
                    "{} models not in {TABLE} (another release of the files?), e.g. {}",
                    unpinned.len(),
                    first.join(", ")
                ),
            );
        }
    }
    if bless {
        write_table(&table_path, &table);
        eprintln!("{BLESS}: wrote {} lines to {TABLE}", table.len());
        return;
    }
    for c in &changed {
        eprintln!("CHANGED {c}");
    }
    assert!(
        changed.is_empty(),
        "{} pinned model textures changed (lines above). The 256x256 path must stay \
         byte-identical; see docs/TEST-INVENTORY.md, \"Model texture goldens\".",
        changed.len()
    );
    cases.finish();
}

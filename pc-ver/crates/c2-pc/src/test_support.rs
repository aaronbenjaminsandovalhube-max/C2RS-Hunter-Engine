//! Helpers the tests share: scratch folders that are removed when the test
//! ends, and the user's own game for the tests that need it.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// The environment variable that makes a missing game a failure.
pub const REQUIRE_GAME: &str = "C2_REQUIRE_GAME";

/// A scratch folder in the system's temporary one, removed on drop (also
/// when the test panics). Links inside it are removed, not followed: a
/// folder of links to the user's game leaves the game as it was.
pub struct Scratch(PathBuf);

impl Scratch {
    /// A new, empty folder named after `name`, this process and a counter.
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("c2-{name}-{n}-{}", std::process::id()));
        remove(&dir);
        std::fs::create_dir_all(&dir).expect("scratch folder");
        Scratch(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        remove(&self.0);
    }
}

/// Removes `dir` and what is in it. `remove_dir_all` unlinks a symbolic link
/// without entering it; a link given as `dir` itself is unlinked too.
fn remove(dir: &Path) {
    match std::fs::symlink_metadata(dir) {
        Ok(m) if m.is_dir() => {
            let _ = std::fs::remove_dir_all(dir);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(dir);
        }
        Err(_) => {}
    }
}

/// The game folder named by `C2_ORIGINAL_DIR`. Without it the test says so
/// and has nothing to check, unless `C2_REQUIRE_GAME` is set (as in a run
/// meant to cover the game's tests), which makes that a failure.
pub fn original_game(test: &str) -> Option<PathBuf> {
    let game = std::env::var_os("C2_ORIGINAL_DIR").map(PathBuf::from);
    if game.is_none() {
        let why = "C2_ORIGINAL_DIR is not set";
        assert!(
            std::env::var_os(REQUIRE_GAME).is_none(),
            "{test}: {why} and {REQUIRE_GAME} is set"
        );
        eprintln!("SKIPPED {test}: {why}");
    }
    game
}

/// A `.glb` of a square two metres wide facing glTF's +z (the front), its
/// one texture a `side` square PNG of `pixel(x, y)`, all of it on the square.
pub fn glb_quad(side: u32, pixel: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let corners = [[-1.0f32, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let positions: Vec<[f32; 3]> = corners.iter().map(|c| [c[0], c[1], 0.0]).collect();
    let uvs: Vec<[f32; 2]> = corners
        .iter()
        .map(|c| [(c[0] + 1.0) / 2.0, (1.0 - c[1]) / 2.0])
        .collect();
    glb(&positions, &uvs, &[0, 1, 2, 0, 2, 3], side, pixel)
}

/// A `.glb` of one mesh with one texture, a `side` square PNG of
/// `pixel(x, y)`.
pub fn glb(
    positions: &[[f32; 3]],
    uvs: &[[f32; 2]],
    indices: &[u32],
    side: u32,
    pixel: impl Fn(u32, u32) -> [u8; 3],
) -> Vec<u8> {
    let rgba: Vec<u8> = (0..side * side)
        .flat_map(|i| {
            let [r, g, b] = pixel(i % side, i / side);
            [r, g, b, 255]
        })
        .collect();
    let mut bin = Vec::new();
    let mut views = Vec::new();
    for part in [
        bytemuck::cast_slice(positions),
        bytemuck::cast_slice(uvs),
        bytemuck::cast_slice(indices),
        &crate::png::encode_rgba(side, side, &rgba),
    ] {
        views.push(serde_json::json!({
            "buffer": 0, "byteOffset": bin.len(), "byteLength": part.len()}));
        bin.extend_from_slice(part);
        bin.resize(bin.len().next_multiple_of(4), 0);
    }
    let accessor = |view: usize, component: u32, count: usize, kind: &str| {
        serde_json::json!({
            "bufferView": view, "componentType": component, "count": count, "type": kind})
    };
    let doc = serde_json::json!({
        "asset": {"version": "2.0"},
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{
            "attributes": {"POSITION": 0, "TEXCOORD_0": 1}, "indices": 2, "material": 0}]}],
        "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
        "textures": [{"source": 0}],
        "images": [{"bufferView": 3, "mimeType": "image/png"}],
        "accessors": [
            accessor(0, 5126, positions.len(), "VEC3"),
            accessor(1, 5126, uvs.len(), "VEC2"),
            accessor(2, 5125, indices.len(), "SCALAR")],
        "bufferViews": views,
        "buffers": [{"byteLength": bin.len()}],
    });
    let mut json = serde_json::to_vec(&doc).expect("json");
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    let word = |out: &mut Vec<u8>, n: usize| out.extend_from_slice(&(n as u32).to_le_bytes());
    word(&mut out, 2);
    word(&mut out, 12 + 8 + json.len() + 8 + bin.len());
    word(&mut out, json.len());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    word(&mut out, bin.len());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

#[test]
fn a_scratch_folder_of_links_is_removed_without_touching_what_they_point_at() {
    let target = Scratch::new("support-target");
    std::fs::write(target.path().join("kept.txt"), "x").unwrap();
    let kept = target.path().join("kept.txt");
    let path = {
        let s = Scratch::new("support-links");
        std::fs::create_dir(s.path().join("inner")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(target.path(), s.path().join("inner/link")).unwrap();
        s.path().to_path_buf()
    };
    assert!(!path.exists(), "removed on drop");
    assert!(kept.is_file(), "the linked folder is left alone");
}

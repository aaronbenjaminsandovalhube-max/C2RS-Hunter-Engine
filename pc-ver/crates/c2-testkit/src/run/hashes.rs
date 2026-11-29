//! SHA-256 of what a run read: definitions, artifacts, game folders.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

fn hex(hasher: Sha256) -> String {
    c2_mods::recipe::hex_lower(&hasher.finalize())
}

pub(super) fn bytes(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex(h)
}

fn read_into(path: &Path, hasher: &mut Sha256) -> std::io::Result<u64> {
    let mut file = std::fs::File::open(path)?;
    let mut buffer = vec![0; 1 << 16];
    let mut total = 0;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            return Ok(total);
        }
        hasher.update(&buffer[..n]);
        total += n as u64;
    }
}

pub(super) fn file(path: &Path) -> std::io::Result<String> {
    let mut h = Sha256::new();
    read_into(path, &mut h)?;
    Ok(hex(h))
}

/// Files under `dir`, by their path from it. Linked folders are not entered.
fn files(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            files(&path, &format!("{name}/"), out)?;
        } else if path.is_file() {
            out.push((name, path));
        }
    }
    Ok(())
}

/// Every file of a folder, names and content: the same folder, the same hash.
pub(super) fn tree(dir: &Path, hasher: &mut Sha256) -> std::io::Result<()> {
    let mut found = Vec::new();
    files(dir, "", &mut found)?;
    found.sort();
    for (name, path) in found {
        hasher.update(name.as_bytes());
        hasher.update([0]);
        let n = read_into(&path, hasher)?;
        hasher.update(n.to_le_bytes());
    }
    Ok(())
}

/// The content hash of the games a test reads: their `HUNTDAT` folders.
pub(super) fn games(games: &[(&str, PathBuf)]) -> std::io::Result<String> {
    let mut h = Sha256::new();
    for (id, root) in games {
        h.update(id.as_bytes());
        h.update([0]);
        let huntdat = c2_regress::original::wine::find_ci(root, "HUNTDAT")
            .unwrap_or_else(|| root.join("HUNTDAT"));
        tree(&huntdat, &mut h)?;
    }
    Ok(hex(h))
}

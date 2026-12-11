//! Paths a script names: always inside its own folder.

use std::path::{Path, PathBuf};

/// `path` (with `/` or `\` between parts) as a path inside a folder, or
/// `None` if it could leave it: absolute, a drive, `..`, or empty.
pub fn relative(path: &str) -> Option<PathBuf> {
    if path.is_empty() || path.contains('\0') || path.contains(':') {
        return None;
    }
    if path.starts_with('/') || path.starts_with('\\') {
        return None;
    }
    let mut out = PathBuf::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return None,
            p => out.push(p),
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// The names in a folder, sorted; folders end in `/`.
pub fn list(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .flatten()
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() {
                format!("{name}/")
            } else {
                name
            }
        })
        .collect();
    out.sort();
    out
}

/// Every file under a folder, with its folders (`maps/a.json`), sorted.
pub fn list_all(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else if let Ok(rel) = p.strip_prefix(root) {
                let parts: Vec<String> = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                out.push(parts.join("/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_inside() {
        assert_eq!(relative("a/b.lua"), Some(PathBuf::from("a").join("b.lua")));
        assert_eq!(relative("./a"), Some(PathBuf::from("a")));
        assert_eq!(relative("a\\b"), Some(PathBuf::from("a").join("b")));
        for bad in ["", "/etc/passwd", "\\x", "../x", "a/../../x", "C:x", "a/.."] {
            assert_eq!(relative(bad), None, "{bad}");
        }
    }
}

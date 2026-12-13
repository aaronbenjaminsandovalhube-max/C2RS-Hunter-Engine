//! Paths a script names: always inside its own folder (the mod's, or its
//! data folder). The name is checked as text first ([`relative`]), then
//! what it leads to on disk is resolved (`canonicalize`), so a link inside
//! the folder cannot lead out of it.

#[cfg(feature = "runtime")]
use std::collections::HashSet;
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

/// The file or folder `path` names in `root`, resolved, if it exists and
/// lies inside `root`.
pub fn existing(root: &Path, path: &str) -> Option<PathBuf> {
    let base = std::fs::canonicalize(root).ok()?;
    let real = std::fs::canonicalize(root.join(relative(path)?)).ok()?;
    real.starts_with(&base).then_some(real)
}

/// Where to write the file `path` names in `root`: its folders are made
/// one at a time (`root` too), and none of them, nor a file already there,
/// may be a link or lead outside `root`.
#[cfg(feature = "runtime")]
pub fn writable(root: &Path, path: &str) -> Result<PathBuf, String> {
    let rel = relative(path).ok_or("not a name in the data folder")?;
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let base = std::fs::canonicalize(root).map_err(|e| e.to_string())?;
    let parts: Vec<_> = rel.components().collect();
    let Some((file, folders)) = parts.split_last() else {
        return Err("not a name in the data folder".into());
    };
    let mut at = base.clone();
    for part in folders {
        at.push(part);
        match std::fs::symlink_metadata(&at) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => return Err("leads outside the data folder, or through a file".into()),
            Err(_) => std::fs::create_dir(&at).map_err(|e| e.to_string())?,
        }
    }
    at.push(file);
    match std::fs::symlink_metadata(&at) {
        Ok(m) if m.is_file() => Ok(at),
        Ok(_) => Err("is a link or a folder".into()),
        Err(_) => Ok(at),
    }
}

/// The file `path` names in `root`, to delete: the entry itself (a link is
/// removed, not what it points to), if its folder lies inside `root`.
#[cfg(feature = "runtime")]
pub fn deletable(root: &Path, path: &str) -> Option<PathBuf> {
    let base = std::fs::canonicalize(root).ok()?;
    let at = root.join(relative(path)?);
    let folder = std::fs::canonicalize(at.parent()?).ok()?;
    (folder.starts_with(&base) && !std::fs::symlink_metadata(&at).ok()?.is_dir())
        .then(|| folder.join(at.file_name().unwrap_or_default()))
}

/// The names in the folder `path` names in `root` (`None`: `root`
/// itself), sorted; folders end in `/`. Entries leading outside `root`
/// are left out.
#[cfg(feature = "runtime")]
pub fn list(root: &Path, path: Option<&str>) -> Vec<String> {
    let Ok(base) = std::fs::canonicalize(root) else {
        return Vec::new();
    };
    let dir = match path {
        None => base.clone(),
        Some(p) => match existing(root, p) {
            Some(d) => d,
            None => return Vec::new(),
        },
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let real = std::fs::canonicalize(e.path()).ok()?;
            if !real.starts_with(&base) {
                return None;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            Some(if real.is_dir() {
                format!("{name}/")
            } else {
                name
            })
        })
        .collect();
    out.sort();
    out
}

/// Every file under `root`, with its folders (`maps/a.json`), sorted, and
/// their sizes. Entries leading outside `root` are left out.
#[cfg(feature = "runtime")]
pub fn list_all_sized(root: &Path) -> Vec<(String, u64)> {
    fn walk(
        base: &Path,
        dir: &Path,
        rel: &str,
        seen: &mut HashSet<PathBuf>,
        out: &mut Vec<(String, u64)>,
    ) {
        if !seen.insert(dir.to_path_buf()) {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let Ok(real) = std::fs::canonicalize(e.path()) else {
                continue;
            };
            if !real.starts_with(base) {
                continue;
            }
            let name = format!("{rel}{}", e.file_name().to_string_lossy());
            if real.is_dir() {
                walk(base, &real, &format!("{name}/"), seen, out);
            } else {
                out.push((name, std::fs::metadata(&real).map_or(0, |m| m.len())));
            }
        }
    }
    let mut out = Vec::new();
    if let Ok(base) = std::fs::canonicalize(root) {
        walk(&base, &base, "", &mut HashSet::new(), &mut out);
    }
    out.sort();
    out
}

/// [`list_all_sized`] without the sizes.
#[cfg(feature = "runtime")]
pub fn list_all(root: &Path) -> Vec<String> {
    list_all_sized(root).into_iter().map(|(n, _)| n).collect()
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

    /// Links inside a folder that lead out of it are not followed.
    #[cfg(all(unix, feature = "runtime"))]
    #[test]
    fn links_out_of_the_folder_are_refused() {
        use std::os::unix::fs::symlink;
        let tmp = std::env::temp_dir().join(format!("c2-script-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let (root, outside) = (tmp.join("mod"), tmp.join("outside"));
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "secret").unwrap();
        std::fs::write(root.join("own.txt"), "own").unwrap();
        symlink(outside.join("secret.txt"), root.join("file-link.txt")).unwrap();
        symlink(&outside, root.join("dir-link")).unwrap();
        symlink(
            root.join("own.txt"),
            root.join("sub").join("inside-link.txt"),
        )
        .unwrap();

        assert!(existing(&root, "own.txt").is_some());
        assert!(existing(&root, "sub/inside-link.txt").is_some());
        assert_eq!(existing(&root, "file-link.txt"), None);
        assert_eq!(existing(&root, "dir-link/secret.txt"), None);
        assert_eq!(existing(&root, "dir-link"), None);

        assert_eq!(list(&root, None), vec!["own.txt", "sub/"]);
        assert_eq!(list(&root, Some("dir-link")), Vec::<String>::new());
        assert_eq!(list_all(&root), vec!["own.txt", "sub/inside-link.txt"]);

        assert!(writable(&root, "dir-link/new.txt").is_err());
        assert!(writable(&root, "file-link.txt").is_err());
        assert!(writable(&root, "new/deeper/a.txt").is_ok());
        assert!(root.join("new").join("deeper").is_dir());
        assert!(!outside.join("new.txt").exists());

        assert_eq!(deletable(&root, "dir-link/secret.txt"), None);
        let link = deletable(&root, "file-link.txt").unwrap();
        std::fs::remove_file(link).unwrap();
        assert!(
            outside.join("secret.txt").is_file(),
            "the link went, not its target"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

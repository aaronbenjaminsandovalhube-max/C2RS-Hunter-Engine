//! Whether a prebuilt console app (3DS, Wii U) is older than its source.
//! A pack built around an old binary silently lacks newer engine changes,
//! the same hazard as an old Android engine APK (`android::engine_is_stale`).
//! The check needs a source tree (the binary sitting where the platform's
//! build puts it); an installed launcher with a tools folder skips it.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A console platform whose app is built from this repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Console {
    ThreeDs,
    WiiU,
}

/// Shared engine crates both consoles are built from.
const SHARED: [&str; 3] = [
    "pc-ver/crates/c2-core",
    "pc-ver/crates/c2-formats",
    "pc-ver/crates/c2-vfs",
];

impl Console {
    pub fn name(self) -> &'static str {
        match self {
            Console::ThreeDs => "3DS",
            Console::WiiU => "Wii U",
        }
    }

    /// A folder only this platform's source tree has.
    fn marker(self) -> &'static str {
        match self {
            Console::ThreeDs => "3ds-ver/c2-3ds/src",
            Console::WiiU => "wiiu-ver/perf-probe/src",
        }
    }

    /// Source folders, scanned recursively.
    fn dirs(self) -> Vec<&'static str> {
        let own = match self {
            Console::ThreeDs => "3ds-ver/c2-3ds",
            Console::WiiU => "wiiu-ver/perf-probe/src",
        };
        let mut d = vec![own];
        d.extend(SHARED);
        d
    }

    /// Source folders whose own files (not subfolders) count.
    fn flat_dirs(self) -> &'static [&'static str] {
        match self {
            Console::ThreeDs => &["3ds-ver"],
            Console::WiiU => &["wiiu-ver/perf-probe"],
        }
    }
}

/// The repository root a console binary was built in: the nearest ancestor
/// of `binary` that holds the platform's sources. `None` for a binary in a
/// tools folder.
pub fn source_root(console: Console, binary: &Path) -> Option<PathBuf> {
    binary
        .ancestors()
        .skip(1)
        .find(|a| a.join(console.marker()).is_dir())
        .map(Path::to_path_buf)
}

/// Whether source under `root` changed after `binary` was built. A missing
/// binary or missing sources are not stale (nothing to compare).
pub fn is_stale(console: Console, root: &Path, binary: &Path) -> bool {
    let Ok(built) = fs::metadata(binary).and_then(|m| m.modified()) else {
        return false;
    };
    let newer = |p: &Path| {
        fs::metadata(p)
            .and_then(|m| m.modified())
            .is_ok_and(|t: SystemTime| t > built)
    };
    console
        .flat_dirs()
        .iter()
        .any(|d| flat_newer(&root.join(d), &newer))
        || console
            .dirs()
            .iter()
            .any(|d| tree_newer(&root.join(d), &newer))
}

fn is_source(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|x| x.to_str()),
        Some("rs" | "toml" | "lock" | "wgsl" | "c" | "h" | "S" | "vert" | "frag" | "gsh" | "txt")
    )
}

/// Any source file directly in `dir` is newer.
fn flat_newer(dir: &Path, newer: &dyn Fn(&Path) -> bool) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    rd.flatten()
        .map(|e| e.path())
        .any(|p| p.is_file() && is_source(&p) && newer(&p))
}

/// Any source file under `dir` is newer; build output and hidden folders
/// are skipped.
fn tree_newer(dir: &Path, newer: &dyn Fn(&Path) -> bool) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    rd.flatten().any(|e| {
        let p = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        if p.is_dir() {
            !matches!(&*name, "target" | "build") && !name.starts_with('.') && tree_newer(&p, newer)
        } else {
            is_source(&p) && newer(&p)
        }
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::time::Duration;

    fn at(p: &Path, t: SystemTime) {
        fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    fn write(p: &Path, t: SystemTime) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "x").unwrap();
        at(p, t);
    }

    #[test]
    fn a_3ds_app_older_than_its_source_is_stale() {
        let t = crate::publish::tests::Temp::new();
        let root = &t.0;
        let now = SystemTime::now();
        let old = now - Duration::from_secs(100);
        let bin = root.join("3ds-ver/target/armv6k-nintendo-3ds/release/c2-3ds.3dsx");
        let src = root.join("3ds-ver/c2-3ds/src/main.rs");
        let shared = root.join("pc-ver/crates/c2-core/src/hunt.rs");
        write(&src, old);
        write(&shared, old);
        write(&root.join("3ds-ver/Cargo.toml"), old);
        write(&bin, now - Duration::from_secs(50));
        assert_eq!(
            source_root(Console::ThreeDs, &bin).as_deref(),
            Some(root.as_path())
        );
        assert!(!is_stale(Console::ThreeDs, root, &bin));
        // A shared crate edit counts.
        at(&shared, now);
        assert!(is_stale(Console::ThreeDs, root, &bin));
        at(&shared, old);
        // So does the app's own source and its Cargo files.
        at(&src, now);
        assert!(is_stale(Console::ThreeDs, root, &bin));
        at(&src, old);
        at(&root.join("3ds-ver/Cargo.toml"), now);
        assert!(is_stale(Console::ThreeDs, root, &bin));
        at(&root.join("3ds-ver/Cargo.toml"), old);
        // Build output and other file kinds do not.
        write(&root.join("pc-ver/crates/c2-core/target/x.rs"), now);
        write(&root.join("pc-ver/crates/c2-core/notes.md"), now);
        assert!(!is_stale(Console::ThreeDs, root, &bin));
        // Wii U sources are not 3DS inputs.
        write(&root.join("wiiu-ver/perf-probe/src/lib.rs"), now);
        assert!(!is_stale(Console::ThreeDs, root, &bin));
    }

    #[test]
    fn a_wii_u_app_is_compared_with_its_probe_sources() {
        let t = crate::publish::tests::Temp::new();
        let root = &t.0;
        let now = SystemTime::now();
        let old = now - Duration::from_secs(100);
        let bin = root.join("wiiu-ver/perf-probe/build/c2-wiiu-perf-probe.rpx");
        write(&root.join("wiiu-ver/perf-probe/src/lib.rs"), old);
        write(&root.join("wiiu-ver/perf-probe/main.c"), old);
        write(&root.join("pc-ver/crates/c2-vfs/src/lib.rs"), old);
        write(&bin, now - Duration::from_secs(50));
        assert_eq!(
            source_root(Console::WiiU, &bin).as_deref(),
            Some(root.as_path())
        );
        assert!(!is_stale(Console::WiiU, root, &bin));
        at(&root.join("wiiu-ver/perf-probe/main.c"), now);
        assert!(is_stale(Console::WiiU, root, &bin));
        at(&root.join("wiiu-ver/perf-probe/main.c"), old);
        at(&root.join("pc-ver/crates/c2-vfs/src/lib.rs"), now);
        assert!(is_stale(Console::WiiU, root, &bin));
    }

    #[test]
    fn missing_sources_or_binary_are_not_stale() {
        let t = crate::publish::tests::Temp::new();
        let root = &t.0;
        // A tools folder: no source tree around the binary.
        let bin = root.join("tools/c2-3ds.3dsx");
        write(&bin, SystemTime::now() - Duration::from_secs(500));
        assert!(source_root(Console::ThreeDs, &bin).is_none());
        assert!(!is_stale(Console::ThreeDs, root, &bin));
        assert!(!is_stale(Console::WiiU, root, &bin));
        // No binary to compare.
        assert!(!is_stale(Console::ThreeDs, root, &root.join("none.3dsx")));
    }
}

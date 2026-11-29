//! Writing the combined game to its folder.

use std::path::Path;

use c2_vfs::Vfs;

use super::{io, Result, REPORT_FILE};
use crate::pack::staging_dir;
use crate::ModError;

/// Writes the combined game to `out`: empty, missing, or an earlier export,
/// which is replaced. Like [`crate::pack::materialize`], it is written beside
/// `out` and swapped in only when complete.
pub(super) fn write_out(vfs: &Vfs, out: &Path, report: &str) -> Result<()> {
    if out.exists() {
        let empty = std::fs::read_dir(out).map_err(io(out))?.next().is_none();
        if !empty && !out.join(crate::pack::PACK_MARKER).exists() {
            return Err(ModError::NotAPack(out.to_path_buf()));
        }
    }
    let stage = staging_dir(out);
    if stage.exists() {
        std::fs::remove_dir_all(&stage).map_err(io(&stage))?;
    }
    if let Err(e) = fill(vfs, &stage, report) {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(e);
    }
    if out.exists() {
        std::fs::remove_dir_all(out).map_err(io(out))?;
    }
    std::fs::rename(&stage, out).map_err(io(out))?;
    Ok(())
}

/// The export's files into the new folder `out`, its marker last.
fn fill(vfs: &Vfs, out: &Path, report: &str) -> Result<()> {
    std::fs::create_dir_all(out).map_err(io(out))?;
    for (_, r) in vfs.files() {
        let dst = out.join(&r.path);
        if let Some(p) = dst.parent() {
            std::fs::create_dir_all(p).map_err(io(p))?;
        }
        match vfs.disk_path(&r.path) {
            Some(src) => {
                let src = std::fs::canonicalize(&src).map_err(io(&src))?;
                if std::fs::hard_link(&src, &dst).is_err() {
                    std::fs::copy(&src, &dst).map_err(io(&dst))?;
                }
            }
            None => std::fs::write(&dst, vfs.read(&r.path)?).map_err(io(&dst))?,
        }
    }
    std::fs::write(out.join(REPORT_FILE), report).map_err(io(out))?;
    std::fs::write(out.join(crate::pack::PACK_MARKER), "built by c2rs\n").map_err(io(out))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use c2_vfs::{DirBackend, MemBackend};

    use super::*;

    #[test]
    fn a_failed_export_keeps_the_old_one_and_can_be_run_again() {
        let top = std::env::temp_dir().join(format!("c2-mods-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        let (source, out) = (top.join("source"), top.join("out"));
        std::fs::create_dir_all(&source).expect("mkdir");
        std::fs::write(source.join("b.bin"), b"new").expect("write");
        let vfs = |extra: bool| {
            let mut vfs = Vfs::new();
            let mut mem = MemBackend::new();
            mem.insert("a.txt", b"new".to_vec());
            vfs.push("generated", Box::new(mem));
            if extra {
                let dir = DirBackend::new(&source).expect("index");
                vfs.push("game", Box::new(dir));
            }
            vfs
        };
        write_out(&vfs(false), &out, "first").expect("first export");
        // A source file that vanishes after indexing fails the copy.
        let broken = vfs(true);
        std::fs::remove_file(source.join("b.bin")).expect("remove");
        let failed = write_out(&broken, &out, "second");
        let kept = std::fs::read_to_string(out.join(REPORT_FILE));
        std::fs::write(source.join("b.bin"), b"new").expect("write");
        let again = write_out(&vfs(true), &out, "third");
        let report = std::fs::read_to_string(out.join(REPORT_FILE));
        let copied = std::fs::read(out.join("b.bin"));
        let left: Vec<_> = std::fs::read_dir(&top)
            .expect("list")
            .flatten()
            .map(|e| e.file_name())
            .collect();
        std::fs::remove_dir_all(&top).expect("clean");
        assert!(failed.is_err());
        assert_eq!(kept.expect("old report"), "first");
        again.expect("a later export");
        assert_eq!(report.expect("report"), "third");
        assert_eq!(copied.expect("copied"), b"new");
        assert_eq!(left.len(), 2, "no staging folder is left: {left:?}");
    }
}

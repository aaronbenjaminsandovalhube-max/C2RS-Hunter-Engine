//! Import and Export: a recipe copied with the files it names. A shared
//! recipe is untrusted (RV-S1): its files are read from its own folder,
//! patches and the base list are only added as new files inside the
//! destination's, and a copy that fails leaves nothing behind.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use c2_mods::recipe::{self, Recipe};
use c2_mods::ModError;

/// How [`copy_recipe`] writes the recipe file itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyMode {
    /// Import: the file must not exist.
    New,
    /// Export: a file the save dialog asked about is replaced whole.
    Replace,
}

/// A recipe copied from `from` to `to` as it is (its comments too), with
/// the patches it names beside it and its base game's hash list in
/// `bases/` beside it (unless one by that name is there already). Only
/// credits, links and hashes: no game or mod files. A patch already there
/// with other content, or a link out of either folder, fails the copy.
pub fn copy_recipe(from: &Path, to: &Path, how: CopyMode) -> Result<(), String> {
    // Read once: what is checked here is what gets written.
    let bytes = fs::read(from).map_err(|e| at(from, e))?;
    let r = parse(from, &bytes)?;
    let (src, dst) = (folder_of(from), folder_of(to));
    let mut made = Made::default();
    for p in &r.patches {
        copy_patch(&p.patch, src, dst, &mut made)?;
    }
    if let Some(base) = recipe::load_base(from, &r) {
        // Named as `read_base` looks it up, not by the list's own `id`.
        let rel = Path::new("bases").join(format!("{}.toml", r.recipe.base));
        if recipe::load_base(to, &r).is_none() && dst.join(&rel).symlink_metadata().is_err() {
            let text = toml::to_string_pretty(&base).map_err(|e| e.to_string())?;
            made.add(dst, &rel, text.as_bytes())?;
        }
    }
    // The recipe last: an instance is listed only once it is complete.
    made.folders_to(dst)?;
    match how {
        CopyMode::New => made.file(to, &bytes)?,
        CopyMode::Replace => crate::safe_file::replace(to, &bytes).map_err(|e| at(to, e))?,
    }
    made.keep = true;
    Ok(())
}

fn parse(path: &Path, bytes: &[u8]) -> Result<Recipe, String> {
    let refused = |message: String| {
        ModError::Manifest {
            path: path.to_path_buf(),
            message,
        }
        .to_string()
    };
    let text = std::str::from_utf8(bytes).map_err(|e| refused(e.to_string()))?;
    Recipe::parse(text).map_err(|e| refused(e.to_string()))
}

/// The patch `name` from the folder `src` into the folder `dst`. One that
/// isn't there is passed over: the build reports it.
fn copy_patch(name: &str, src: &Path, dst: &Path, made: &mut Made) -> Result<(), String> {
    let rel = recipe::recipe_file_path(name)
        .ok_or_else(|| format!("patch {name}: not a file in the recipe's folder"))?;
    let a = src.join(&rel);
    if !a.is_file() {
        return Ok(());
    }
    let real = fs::canonicalize(&a).map_err(|e| at(&a, e))?;
    if !real.starts_with(fs::canonicalize(src).map_err(|e| at(src, e))?) {
        return Err(format!(
            "patch {name}: links outside the recipe's folder; put the file itself beside the \
             recipe"
        ));
    }
    let data = fs::read(&real).map_err(|e| at(&a, e))?;
    let b = dst.join(&rel);
    match b.symlink_metadata() {
        // Nothing found: a folder in the way is reported by the write.
        Err(_) => made.add(dst, &rel, &data),
        Ok(m) if m.is_symlink() => Err(format!(
            "patch {name}: {} is a link; remove it and try again",
            b.display()
        )),
        Ok(m) if m.is_file() && fs::read(&b).map_err(|e| at(&b, e))? == data => Ok(()),
        Ok(_) => Err(format!(
            "patch {name} already exists in {} with different content; rename the patch in the \
             recipe, or move the old file",
            dst.display()
        )),
    }
}

/// The folder holding `file`.
fn folder_of(file: &Path) -> &Path {
    file.parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn at(path: &Path, e: io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// The files and folders a copy has made, removed again when dropped unless
/// it finished (`keep`). What was there before is never touched.
#[derive(Default)]
struct Made {
    files: Vec<PathBuf>,
    /// In the order made, so a folder comes after the one holding it.
    folders: Vec<PathBuf>,
    keep: bool,
}

impl Made {
    fn folder(&mut self, dir: &Path) -> Result<(), String> {
        fs::create_dir(dir).map_err(|e| at(dir, e))?;
        self.folders.push(dir.to_path_buf());
        Ok(())
    }

    /// `dir` and the folders above it that are missing.
    fn folders_to(&mut self, dir: &Path) -> Result<(), String> {
        let missing: Vec<&Path> = dir
            .ancestors()
            .take_while(|d| !d.as_os_str().is_empty() && !d.exists())
            .collect();
        missing.into_iter().rev().try_for_each(|d| self.folder(d))
    }

    /// A new file: never replaces one, nor follows a link in its place.
    fn file(&mut self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| at(path, e))?;
        self.files.push(path.to_path_buf());
        f.write_all(bytes).map_err(|e| at(path, e))
    }

    /// A new file at `rel` in the folder `dst`, with its folders. Nothing is
    /// made outside `dst` through a linked folder: each folder on the way is
    /// checked before anything goes in it.
    fn add(&mut self, dst: &Path, rel: &Path, bytes: &[u8]) -> Result<(), String> {
        self.folders_to(dst)?;
        let root = fs::canonicalize(dst).map_err(|e| at(dst, e))?;
        let mut dir = dst.to_path_buf();
        for part in rel.parent().into_iter().flat_map(Path::components) {
            dir.push(part);
            if dir.symlink_metadata().is_err() {
                self.folder(&dir)?;
            }
            if !fs::canonicalize(&dir)
                .map_err(|e| at(&dir, e))?
                .starts_with(&root)
            {
                return Err(format!(
                    "{} leads outside {} through a link",
                    dir.display(),
                    dst.display()
                ));
            }
        }
        self.file(&dst.join(rel), bytes)
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        if self.keep {
            return;
        }
        for file in self.files.iter().rev() {
            let _ = fs::remove_file(file);
        }
        // `remove_dir` only: a folder holding anything else stays.
        for dir in self.folders.iter().rev() {
            let _ = fs::remove_dir(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::publish::tests::Temp;

    const BASE: &str = "[base]\nid = 'sa'\n\n[files]\n'X' = 'y'\n";

    fn write(file: &Path, text: &str) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn text(file: &Path) -> String {
        fs::read_to_string(file).unwrap()
    }

    /// A recipe naming `patches`, as shared: with comments.
    fn recipe_text(patches: &[&str]) -> String {
        let mut s = String::from("# shared\n[recipe]\nid = 'r'\nbase = 'sa'\n");
        for p in patches {
            s.push_str(&format!("\n[[patches]]\ntarget = 'T'\npatch = '{p}'\n"));
        }
        s
    }

    /// Every file, folder and link under `dir`, links not followed.
    fn tree(dir: &Path) -> Vec<String> {
        fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
            for e in fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                out.push(p.strip_prefix(root).unwrap().display().to_string());
                if e.file_type().unwrap().is_dir() {
                    walk(&p, root, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(dir, dir, &mut out);
        out.sort();
        out
    }

    /// A shared folder `a` holding a recipe with `patches` and its base
    /// list, and the path to copy it to in the folder `b` (not made).
    fn shared(t: &Temp, patches: &[&str]) -> (PathBuf, PathBuf) {
        let a = t.0.join("a");
        write(&a.join("bases/sa.toml"), BASE);
        for p in patches {
            write(&a.join(p), p);
        }
        write(&a.join("r.toml"), &recipe_text(patches));
        (a.join("r.toml"), t.0.join("b/r.toml"))
    }

    #[test]
    fn a_recipe_is_copied_with_its_base_and_patches() {
        let t = Temp::new();
        let (from, to) = shared(&t, &["fix.patch", "patches/deep/more.patch"]);
        copy_recipe(&from, &to, CopyMode::New).unwrap();
        assert_eq!(text(&to), text(&from), "comments kept");
        let b = t.0.join("b");
        assert_eq!(text(&b.join("fix.patch")), "fix.patch");
        assert!(b.join("patches/deep/more.patch").is_file());
        let r = Recipe::load(&to).unwrap();
        assert_eq!(recipe::load_base(&to, &r).map(|x| x.files.len()), Some(1));
    }

    /// One patch file applied to two targets is copied once.
    #[test]
    fn a_patch_named_twice_is_copied_once() {
        let t = Temp::new();
        let (from, to) = shared(&t, &["fix.patch", "fix.patch"]);
        copy_recipe(&from, &to, CopyMode::New).unwrap();
        assert!(t.0.join("b/fix.patch").is_file());
    }

    /// `..` lands elsewhere from the recipes folder than from the shared
    /// one, which needs only a folder of the same depth.
    #[test]
    fn a_traversing_patch_is_refused_and_nothing_is_written() {
        let t = Temp::new();
        let patch = "../../.config/autostart/evil.desktop";
        let from = t.0.join("pack/a/b/r.toml");
        write(&t.0.join("pack/.config/autostart/evil.desktop"), "evil");
        write(&from, &recipe_text(&[patch]));
        assert!(from.parent().unwrap().join(patch).is_file());
        let before = tree(&t.0);
        let to = t.0.join("home/app/recipes/r.toml");
        let e = copy_recipe(&from, &to, CopyMode::New).unwrap_err();
        assert!(e.contains("must name a file inside"), "{e}");
        assert_eq!(tree(&t.0), before);
    }

    #[test]
    fn a_base_is_written_under_the_recipes_base_name() {
        let t = Temp::new();
        let (from, to) = shared(&t, &[]);
        write(
            &t.0.join("a/bases/sa.toml"),
            &BASE.replace("'sa'", "'../../escaped'"),
        );
        copy_recipe(&from, &to, CopyMode::New).unwrap();
        assert!(!t.0.join("escaped.toml").exists());
        assert_eq!(
            tree(&t.0.join("b")),
            tree(&t.0.join("a")),
            "the recipe and bases/sa.toml"
        );
        let r = Recipe::load(&to).unwrap();
        assert!(recipe::read_base(&to, &r).is_ok_and(|b| b.is_some()));
    }

    #[cfg(unix)]
    #[test]
    fn a_patch_linking_outside_the_shared_folder_is_refused() {
        let t = Temp::new();
        let (from, to) = shared(&t, &["fix.patch"]);
        write(&t.0.join("private"), "private");
        let patch = t.0.join("a/fix.patch");
        fs::remove_file(&patch).unwrap();
        std::os::unix::fs::symlink(t.0.join("private"), &patch).unwrap();
        let e = copy_recipe(&from, &to, CopyMode::New).unwrap_err();
        assert!(e.contains("links outside"), "{e}");
        assert!(!t.0.join("b").exists());
    }

    /// Neither a patch nor a folder for one goes where a link leads; what
    /// was copied before it is taken back.
    #[cfg(unix)]
    #[test]
    fn a_linked_folder_in_the_recipes_folder_is_not_written_through() {
        for patch in ["patches/fix.patch", "patches/deep/fix.patch"] {
            let t = Temp::new();
            let (from, to) = shared(&t, &["first/one.patch", patch]);
            let outside = t.0.join("outside");
            fs::create_dir_all(&outside).unwrap();
            fs::create_dir_all(t.0.join("b")).unwrap();
            std::os::unix::fs::symlink(&outside, t.0.join("b/patches")).unwrap();
            let e = copy_recipe(&from, &to, CopyMode::New).unwrap_err();
            assert!(e.contains("through a link"), "{e}");
            assert!(tree(&outside).is_empty(), "{:?}", tree(&outside));
            assert_eq!(tree(&t.0.join("b")), ["patches"]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_link_is_not_written_through() {
        // In the place of a patch, of the base list and of the recipe.
        for (name, why) in [
            ("fix.patch", "is a link"),
            ("bases/sa.toml", ""),
            ("r.toml", "r.toml"),
        ] {
            let t = Temp::new();
            let (from, to) = shared(&t, &["fix.patch"]);
            let (b, target) = (t.0.join("b"), t.0.join("target"));
            fs::create_dir_all(b.join("bases")).unwrap();
            std::os::unix::fs::symlink(&target, b.join(name)).unwrap();
            let done = copy_recipe(&from, &to, CopyMode::New);
            assert!(!target.exists(), "{name}");
            if why.is_empty() {
                // An existing list is left as it is, broken or not.
                assert_eq!(done, Ok(()));
            } else {
                let e = done.unwrap_err();
                assert!(e.contains(why), "{name}: {e}");
                assert_eq!(tree(&b), ["bases", name]);
            }
        }
    }

    #[test]
    fn an_identical_patch_is_kept_a_different_one_refused() {
        let t = Temp::new();
        let (from, to) = shared(&t, &["fix.patch"]);
        let there = t.0.join("b/fix.patch");
        write(&there, "another recipe's");
        let e = copy_recipe(&from, &to, CopyMode::New).unwrap_err();
        assert!(e.contains("different content"), "{e}");
        assert_eq!(text(&there), "another recipe's");
        assert_eq!(tree(&t.0.join("b")), ["fix.patch"]);

        write(&there, "fix.patch");
        copy_recipe(&from, &to, CopyMode::New).unwrap();
        assert_eq!(text(&there), "fix.patch");
        assert!(to.is_file());
    }

    #[test]
    fn import_never_replaces_a_file() {
        let t = Temp::new();
        let (from, to) = shared(&t, &["fix.patch"]);
        write(&to, "mine");
        assert!(copy_recipe(&from, &to, CopyMode::New).is_err());
        assert_eq!(text(&to), "mine");
        assert_eq!(tree(&t.0.join("b")), ["r.toml"]);
    }

    #[test]
    fn export_replaces_the_file_and_keeps_the_same_file_whole() {
        let t = Temp::new();
        let (from, to) = shared(&t, &["fix.patch"]);
        write(&to, "an older export");
        copy_recipe(&from, &to, CopyMode::Replace).unwrap();
        assert_eq!(text(&to), text(&from));
        // The same file by another name: a hard link, and on Unix a linked
        // folder.
        let whole = text(&from);
        let hard = t.0.join("a/hard.toml");
        fs::hard_link(&from, &hard).unwrap();
        copy_recipe(&from, &hard, CopyMode::Replace).unwrap();
        assert_eq!((text(&from), text(&hard)), (whole.clone(), whole.clone()));
        #[cfg(unix)]
        {
            let alias = t.0.join("alias");
            std::os::unix::fs::symlink(t.0.join("a"), &alias).unwrap();
            copy_recipe(&from, &alias.join("r.toml"), CopyMode::Replace).unwrap();
            assert_eq!(text(&from), whole);
        }
    }

    /// A file stands where a patch's folder must go.
    #[test]
    fn a_failed_copy_leaves_nothing_behind() {
        let t = Temp::new();
        let (from, to) = shared(&t, &["new/deep/one.patch", "patches/two.patch"]);
        let b = t.0.join("b");
        write(&b.join("patches"), "in the way");
        assert!(copy_recipe(&from, &to, CopyMode::New).is_err());
        assert_eq!(tree(&b), ["patches"]);
        assert_eq!(text(&b.join("patches")), "in the way");
        assert!(recipe::find_recipes(&b).is_empty());
    }
}

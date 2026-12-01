//! Where recovery copies go, and what the PC's folders refuse.

use std::path::{Path, PathBuf};

use super::{default_places, folder_names};

fn places(os: &str, vars: &[(&str, &str)]) -> Vec<PathBuf> {
    let env = |k: &str| {
        vars.iter()
            .find(|(n, _)| *n == k)
            .map(|(_, v)| PathBuf::from(v))
    };
    default_places(os, env, Path::new("/tmp").to_path_buf())
}

#[test]
fn a_players_own_folder_comes_before_the_temporary_one() {
    let temp = PathBuf::from("/tmp/c2rs-recovery-ann");
    let linux = places("linux", &[("HOME", "/home/ann"), ("USER", "ann")]);
    assert_eq!(
        linux,
        [
            PathBuf::from("/home/ann/.local/state/c2rs-recovery"),
            temp.clone()
        ]
    );
    // Not the saves' folder, wherever those were moved.
    let state = places(
        "linux",
        &[
            ("HOME", "/home/ann"),
            ("XDG_STATE_HOME", "/state"),
            ("XDG_DATA_HOME", "/data"),
            ("USER", "ann"),
        ],
    );
    assert_eq!(state[0], PathBuf::from("/state/c2rs-recovery"));
    // A relative one is ignored, as the XDG rules say.
    let odd = places(
        "linux",
        &[("HOME", "/h"), ("XDG_STATE_HOME", "state"), ("USER", "ann")],
    );
    assert_eq!(odd[0], PathBuf::from("/h/.local/state/c2rs-recovery"));
    // Windows keeps saves under APPDATA (roaming); copies go local.
    let windows = places(
        "windows",
        &[
            ("APPDATA", "/roaming"),
            ("LOCALAPPDATA", "/local"),
            ("USERNAME", "ann"),
        ],
    );
    assert_eq!(windows, [PathBuf::from("/local/c2rs-recovery"), temp]);
    let mac = places("macos", &[("HOME", "/Users/ann")]);
    assert_eq!(mac[0], PathBuf::from("/Users/ann/c2rs-recovery"));
    // No folder of the player's: the temporary one alone, under a safe name.
    assert_eq!(
        places("linux", &[("USER", "../a b")]),
        [PathBuf::from("/tmp/c2rs-recovery-ab")]
    );
}

#[test]
fn a_folder_name_ends_in_its_separator() {
    let sep = std::path::MAIN_SEPARATOR;
    let one = PathBuf::from("a").join("b");
    let two = format!("c{sep}");
    assert_eq!(
        folder_names(&[one.clone(), PathBuf::from(&two)]),
        [format!("{}{sep}", one.display()), two]
    );
}

/// The temporary folder is shared: a name another has made a link of is not
/// written through.
#[cfg(unix)]
#[test]
fn a_linked_folder_in_the_shared_temporary_folder_is_refused() {
    use super::Folders;
    use c2_core::save_file::Disk;

    let root = std::env::temp_dir().join(format!("c2-recovery-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let shared = root.join("shared");
    let elsewhere = root.join("elsewhere");
    std::fs::create_dir_all(&shared).expect("shared");
    std::fs::create_dir_all(&elsewhere).expect("elsewhere");
    std::os::unix::fs::symlink(&elsewhere, shared.join("c2rs-recovery-ann")).expect("a link");
    let mut disk = Folders {
        shared: shared.clone(),
    };
    let linked = format!("{}/", shared.join("c2rs-recovery-ann").display());
    assert!(disk.make_dir(&linked).is_err());
    // The player's own is made, and kept to them.
    let own = format!("{}/", shared.join("c2rs-recovery-bob").display());
    disk.make_dir(&own).expect("made");
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&own).expect("there").permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    // A file is never written through a link either.
    let target = elsewhere.join("kept");
    std::fs::write(&target, b"kept").expect("a file");
    std::os::unix::fs::symlink(&target, shared.join("file.new")).expect("a link");
    let path = shared.join("file.new").display().to_string();
    disk.write(&path, b"new").expect("written beside");
    assert_eq!(std::fs::read(&target).expect("kept"), b"kept");
    assert_eq!(std::fs::read(&path).expect("new"), b"new");
    std::fs::remove_dir_all(root).expect("cleanup");
}

//! The install engine against a real folder: refused file lists, and a power
//! cut after every single write. The screens and the network are tested
//! against the real launcher (`c2-launcher`, `lan/client_tests.rs`).

#![allow(clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use c2_net::lan::{FileCheck, PackageKind};
use c2_net::{Fingerprint, PackIdentity};

use super::install::{commit, plan, recover, Work};
use super::remote::{Build, Fail, RemoteFile};
use super::target::Target;
use super::{Card, Kind, StdCard};

mod update;

/// SHA-256 by way of the transfer's own check (no direct dependency).
fn sha(data: &[u8]) -> [u8; 32] {
    let mut check = FileCheck::new();
    check.update(data);
    check.digest()
}

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("c2-from-pc-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).expect("temp");
        Self(d)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn put(root: &Path, path: &str, data: &[u8]) {
    let full = root.join(path);
    fs::create_dir_all(full.parent().expect("parent")).expect("mkdir");
    fs::write(full, data).expect("write");
}

fn get(root: &Path, path: &str) -> Option<Vec<u8>> {
    fs::read(root.join(path)).ok()
}

/// A card that stops working after a number of changes, as if the power went.
struct Cut {
    card: StdCard,
    left: usize,
}

impl Cut {
    fn spend(&mut self) -> Result<(), String> {
        match self.left.checked_sub(1) {
            Some(n) => {
                self.left = n;
                Ok(())
            }
            None => Err("power cut".into()),
        }
    }
}

impl Card for Cut {
    fn kind(&mut self, path: &str) -> Result<Kind, String> {
        self.card.kind(path)
    }
    fn read_at(&mut self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, String> {
        self.card.read_at(path, offset, out)
    }
    fn create(&mut self, path: &str, append: bool) -> Result<(), String> {
        self.spend()?;
        self.card.create(path, append)
    }
    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        self.spend()?;
        self.card.write(data)
    }
    fn close(&mut self) -> Result<(), String> {
        self.card.close()
    }
    fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        self.spend()?;
        self.card.rename(from, to)
    }
    fn remove(&mut self, path: &str) -> Result<(), String> {
        self.spend()?;
        self.card.remove(path)
    }
    fn make_dir(&mut self, path: &str) -> Result<(), String> {
        self.spend()?;
        self.card.make_dir(path)
    }
    fn list(&mut self, path: &str) -> Result<Vec<(String, bool)>, String> {
        self.card.list(path)
    }
    fn free(&mut self) -> Option<u64> {
        self.card.free()
    }
}

struct Quiet<C>(C);

impl<C: Card> Work for Quiet<C> {
    fn card(&mut self) -> &mut dyn Card {
        &mut self.0
    }
    fn step(&mut self, _: &str, _: u64, _: u64) -> bool {
        true
    }
}

fn plenty(_: &Path) -> Option<u64> {
    Some(1 << 40)
}

fn card(root: &Path) -> StdCard {
    StdCard::new(root, plenty)
}

fn identity(n: u8) -> PackIdentity {
    PackIdentity::new(Fingerprint([n; 32]))
}

type Files = Vec<(&'static str, Vec<u8>)>;

fn build(folder: &str, version: u8, files: &Files) -> (Build, Vec<RemoteFile>) {
    let listed: Vec<RemoteFile> = files
        .iter()
        .map(|(path, data)| RemoteFile {
            path: (*path).into(),
            size: data.len() as u64,
            sha256: sha(data),
        })
        .collect();
    let build = Build {
        id: [1; 8],
        // The install engine does not look at it.
        kind: PackageKind::WiiUInstall,
        files: listed.len() as u32,
        bytes: listed.iter().map(|f| f.size).sum(),
        identity: Some(identity(version)),
        folder: folder.into(),
        title: "Test".into(),
        areas: "AREA1".into(),
        target: String::new(),
        version: String::new(),
    };
    (build, listed)
}

/// Plans an install and puts the files where a download would have.
fn downloaded(
    root: &Path,
    target: &Target,
    build: &Build,
    listed: &[RemoteFile],
    files: &Files,
) -> super::install::Plan {
    let plan = plan(
        &mut Quiet(card(root)),
        target,
        build,
        listed,
        &mut [0; 4096],
    )
    .expect("plan");
    for f in &plan.fetch {
        put(root, &f.ready(&plan.stage), &files[f.number as usize].1);
    }
    plan
}

fn wiiu_files(version: u8) -> Files {
    let info = format!(
        "wiiu = 1\nareas = AREA1\n{}",
        identity(version).info_lines()
    );
    let mut files: Files = vec![
        ("HUNTDAT/AREAS/AREA1.MAP", vec![version; 500]),
        ("HUNTDAT/_RES.TXT", b"the same in both".to_vec()),
    ];
    let mut list = String::from("HUNTDAT/AREAS/AREA1.MAP\nHUNTDAT/_RES.TXT\n");
    if version == 2 {
        files.push(("HUNTDAT/NEW.BIN", vec![9; 20]));
        list.push_str("HUNTDAT/NEW.BIN\n");
    }
    files.push(("FILES.TXT", list.into_bytes()));
    files.push(("game.wuhb", vec![version; 30]));
    files.push(("INFO.TXT", info.into_bytes()));
    files
}

fn wiiu() -> Target {
    Target::WiiU {
        running: "other".into(),
    }
}

const APP: &str = "wiiu/apps/game";

fn old_wiiu_install(root: &Path) {
    for (path, data) in wiiu_files(1) {
        put(root, &format!("{APP}/{path}"), &data);
    }
    put(root, &format!("{APP}/trophy00.sav"), b"my save");
}

fn is_version(root: &Path, version: u8) -> bool {
    wiiu_files(version)
        .iter()
        .all(|(path, data)| get(root, &format!("{APP}/{path}")).as_ref() == Some(data))
}

#[test]
fn only_changed_files_are_fetched_and_saves_stay() {
    let t = Temp::new("update");
    old_wiiu_install(&t.0);
    let files = wiiu_files(2);
    let (b, listed) = build("game", 2, &files);
    let plan = downloaded(&t.0, &wiiu(), &b, &listed, &files);
    let fetched: Vec<&str> = plan
        .fetch
        .iter()
        .map(|f| files[f.number as usize].0)
        .collect();
    assert!(!fetched.contains(&"HUNTDAT/_RES.TXT"), "{fetched:?}");
    assert!(fetched.contains(&"INFO.TXT"));
    // Nothing installed has changed yet.
    assert!(is_version(&t.0, 1));
    commit(&mut card(&t.0), &wiiu(), &b, &plan).expect("commit");
    assert!(is_version(&t.0, 2));
    assert_eq!(
        get(&t.0, &format!("{APP}/trophy00.sav")).as_deref(),
        Some(&b"my save"[..])
    );
    assert!(!t.0.join(APP).join("c2rs-download").exists());
}

#[test]
fn a_power_cut_at_any_point_leaves_the_old_install_or_finishes_the_new() {
    for cut_after in 0.. {
        let t = Temp::new("cut");
        old_wiiu_install(&t.0);
        let files = wiiu_files(2);
        let (b, listed) = build("game", 2, &files);
        let plan = downloaded(&t.0, &wiiu(), &b, &listed, &files);
        let mut cut = Cut {
            card: card(&t.0),
            left: cut_after,
        };
        let done = commit(&mut cut, &wiiu(), &b, &plan).is_ok();
        // The next start.
        let journal = t.0.join(APP).join("c2rs-download/COMMIT").exists();
        recover(&mut card(&t.0), &wiiu()).expect("recover");
        if done || journal {
            assert!(is_version(&t.0, 2), "cut after {cut_after}");
        } else if !is_version(&t.0, 2) {
            assert!(is_version(&t.0, 1), "cut after {cut_after}");
        }
        assert_eq!(
            get(&t.0, &format!("{APP}/trophy00.sav")).as_deref(),
            Some(&b"my save"[..])
        );
        if done {
            assert!(cut_after > 5, "the cut was exercised");
            break;
        }
    }
}

#[test]
fn a_build_that_is_not_what_was_listed_is_not_installed() {
    let t = Temp::new("lies");
    old_wiiu_install(&t.0);
    let files = wiiu_files(2);
    let (mut b, listed) = build("game", 2, &files);
    // The package claimed another modset than its INFO.TXT has.
    b.identity = Some(identity(7));
    let plan = downloaded(&t.0, &wiiu(), &b, &listed, &files);
    let r = commit(&mut card(&t.0), &wiiu(), &b, &plan);
    assert!(matches!(r, Err(Fail::Unusable(_))), "{r:?}");
    assert!(is_version(&t.0, 1));

    // Same modset, but the package claimed areas its INFO.TXT does not have.
    let (mut b, listed) = build("game", 2, &files);
    b.areas = "AREA1,AREA2".into();
    assert!(!wiiu().installed(&mut card(&t.0), &b));
    let plan = downloaded(&t.0, &wiiu(), &b, &listed, &files);
    let r = commit(&mut card(&t.0), &wiiu(), &b, &plan);
    assert!(matches!(r, Err(Fail::Unusable(_))), "{r:?}");
    assert!(is_version(&t.0, 1));

    // A FILES.TXT that names a file the build does not have.
    let mut files = wiiu_files(2);
    files.retain(|(p, _)| *p != "HUNTDAT/NEW.BIN");
    let (b, listed) = build("game", 2, &files);
    let plan = downloaded(&t.0, &wiiu(), &b, &listed, &files);
    let r = commit(&mut card(&t.0), &wiiu(), &b, &plan);
    assert!(matches!(r, Err(Fail::Unusable(_))), "{r:?}");
    assert!(is_version(&t.0, 1));
}

fn refused(target: &Target, folder: &str, extra: &str) -> bool {
    let t = Temp::new("refused");
    old_wiiu_install(&t.0);
    let mut files = wiiu_files(2);
    let (b, mut listed) = build(folder, 2, &files);
    files.push(("x", vec![1]));
    listed.push(RemoteFile {
        path: extra.into(),
        size: 1,
        sha256: sha(&[1]),
    });
    let r = plan(&mut Quiet(card(&t.0)), target, &b, &listed, &mut [0; 64]);
    assert!(is_version(&t.0, 1));
    matches!(r, Err(Fail::Unusable(_)))
}

#[test]
fn a_build_cannot_write_saves_or_leave_its_folder() {
    for path in [
        "trophy00.sav",
        "settings.txt",
        "meta.xml",
        "other.wuhb",
        "../../x",
        "HUNTDAT/../../x",
        "c2rs-download/COMMIT",
        // Twice, and a file that is also a folder.
        "huntdat/_res.txt",
        "HUNTDAT/_RES.TXT/x",
    ] {
        assert!(refused(&wiiu(), "game", path), "{path:?}");
    }
    let android = Target::Android;
    for path in ["c2rs/trophy00.sav", "args.txt", "addons/x", "game"] {
        let t = Temp::new("android-refused");
        let files = android_files(1);
        let (b, mut listed) = build("a", 1, &files);
        listed.push(RemoteFile {
            path: path.into(),
            size: 0,
            sha256: sha(&[]),
        });
        let r = plan(&mut Quiet(card(&t.0)), &android, &b, &listed, &mut [0; 64]);
        assert!(matches!(r, Err(Fail::Unusable(_))), "{path:?}");
    }
}

#[test]
fn another_apps_folder_is_left_alone() {
    let t = Temp::new("other-app");
    put(&t.0, "wiiu/apps/game/meta.xml", b"<app/>");
    put(&t.0, "wiiu/apps/game/boot.rpx", b"not ours");
    let files = wiiu_files(1);
    let (b, listed) = build("game", 1, &files);
    let r = plan(&mut Quiet(card(&t.0)), &wiiu(), &b, &listed, &mut [0; 64]);
    assert!(matches!(r, Err(Fail::Card(_))));
}

#[test]
fn the_running_app_file_is_not_replaced() {
    let t = Temp::new("running");
    old_wiiu_install(&t.0);
    let files = wiiu_files(2);
    let (b, listed) = build("game", 2, &files);
    let running = Target::WiiU {
        running: "game".into(),
    };
    let plan = downloaded(&t.0, &running, &b, &listed, &files);
    commit(&mut card(&t.0), &running, &b, &plan).expect("commit");
    assert_eq!(get(&t.0, "wiiu/apps/game/game.wuhb"), Some(vec![1; 30]));
    assert_eq!(
        get(&t.0, "wiiu/apps/game/HUNTDAT/NEW.BIN"),
        Some(vec![9; 20])
    );
}

#[test]
fn a_full_card_is_found_before_anything_is_written() {
    let t = Temp::new("full");
    let files = wiiu_files(1);
    let (b, listed) = build("game", 1, &files);
    let full = StdCard::new(&t.0, |_| Some(100));
    let r = plan(&mut Quiet(full), &wiiu(), &b, &listed, &mut [0; 64]);
    assert!(matches!(r, Err(Fail::Space { free: 100, .. })), "{r:?}");
    assert!(!t.0.join("wiiu").exists());
}

fn android_files(version: u8) -> Files {
    let mut files: Files = vec![
        ("game/HUNTDAT/_RES.TXT", vec![version; 40]),
        ("game/HUNTDAT/AREAS/AREA1.MAP", b"map".to_vec()),
    ];
    if version == 1 {
        files.push(("game/HUNTDAT/OLD/GONE.BIN", b"old".to_vec()));
        files.push(("balance.toml", b"old balance".to_vec()));
    } else {
        files.push(("offer-survival", Vec::new()));
    }
    files.push((
        "game/C2RS/INFO.TXT",
        identity(version).info_lines().into_bytes(),
    ));
    files
}

#[test]
fn an_android_update_removes_what_the_new_game_does_not_have() {
    for cut_after in 0.. {
        let t = Temp::new("android");
        for (path, data) in android_files(1) {
            put(&t.0, path, &data);
        }
        put(&t.0, "c2rs/trophy00.sav", b"save");
        put(&t.0, "addons/mine/x", b"addon");
        let files = android_files(2);
        let (b, listed) = build("a", 2, &files);
        let plan = downloaded(&t.0, &Target::Android, &b, &listed, &files);
        let mut cut = Cut {
            card: card(&t.0),
            left: cut_after,
        };
        let done = commit(&mut cut, &Target::Android, &b, &plan).is_ok();
        let journal = t.0.join("c2rs-download/COMMIT").exists();
        recover(&mut card(&t.0), &Target::Android).expect("recover");
        // Cut during the last tidying, the new game is already whole.
        let new = files
            .iter()
            .all(|(path, data)| get(&t.0, path).as_ref() == Some(data));
        if done || journal || new {
            for (path, data) in &files {
                assert_eq!(get(&t.0, path).as_ref(), Some(data), "{path} {cut_after}");
            }
            assert_eq!(get(&t.0, "balance.toml"), None);
            assert!(!t.0.join("game/HUNTDAT/OLD").exists(), "{cut_after}");
        } else {
            for (path, data) in android_files(1) {
                assert_eq!(get(&t.0, path), Some(data), "{path} {cut_after}");
            }
        }
        assert_eq!(get(&t.0, "c2rs/trophy00.sav"), Some(b"save".to_vec()));
        assert_eq!(get(&t.0, "addons/mine/x"), Some(b"addon".to_vec()));
        if done {
            break;
        }
    }
}

fn pack(version: u32, target: &str) -> Vec<u8> {
    let info = format!(
        "pack = {version}\ntarget = {target}\nareas = AREA1\n{}",
        identity(1).info_lines()
    );
    c2_formats::cooked::write_pack(&[("C2RS/INFO.TXT".into(), info.into_bytes())])
}

#[test]
fn a_pack_the_app_cannot_read_does_not_replace_one_it_can() {
    let n3ds = Target::N3ds {
        dir: "3ds/c2rs".into(),
        new_model: false,
        oldest: 4,
        newest: 5,
    };
    let good = pack(5, "o3ds");
    for (bad, why) in [
        (pack(9, "o3ds"), "pack versions"),
        (pack(5, "n3ds"), "New 3DS"),
        (b"not a pack at all, whatever it says".to_vec(), "pack"),
    ] {
        let t = Temp::new("pack");
        put(&t.0, "3ds/c2rs/mine.c2pk", &good);
        let files: Files = vec![("mine.c2pk", bad)];
        let (b, listed) = build("mine", 1, &files);
        let plan = downloaded(&t.0, &n3ds, &b, &listed, &files);
        match commit(&mut card(&t.0), &n3ds, &b, &plan) {
            Err(Fail::Unusable(e)) => assert!(e.contains(why), "{e}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(get(&t.0, "3ds/c2rs/mine.c2pk").as_ref(), Some(&good));
    }
}

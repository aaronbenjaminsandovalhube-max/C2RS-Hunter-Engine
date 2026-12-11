//! Replacing the app itself: a power cut after every single write, a console
//! that will not move a running app, and files that must be refused.

use c2_formats::net::app::{AppForm, STAMP_3DS};
use c2_formats::net::lan::PackageKind;

use super::*;
use crate::from_pc::update::swap;
use crate::from_pc::{confirm, recover_app, RunningApp};

const APP: &str = "3ds/mine/mine.3dsx";
const PREVIOUS: &str = "3ds/mine/mine-previous.3dsx";
const STAGED: &str = "3ds/mine/c2rs-app/mine.3dsx.new";
const NOTE: &str = "3ds/mine/c2rs-app/UPDATE";
const SAVE: &str = "3ds/mine/trophy00.sav";

fn app() -> RunningApp {
    RunningApp::from_file(
        AppForm::Threedsx,
        STAMP_3DS,
        "mine",
        "3ds/mine",
        "mine.3dsx",
    )
}

fn threedsx(n: u8) -> Vec<u8> {
    let mut data = b"3DSX".to_vec();
    data.resize(100, n);
    data
}

fn offered(form: &str, folder: &str, name: &str, data: &[u8]) -> (Build, Vec<RemoteFile>) {
    let listed = vec![RemoteFile {
        path: name.into(),
        size: data.len() as u64,
        sha256: sha(data),
    }];
    let build = Build {
        id: [2; 8],
        kind: PackageKind::ConsoleApp,
        files: 1,
        bytes: data.len() as u64,
        identity: None,
        folder: folder.into(),
        title: "app".into(),
        areas: String::new(),
        target: form.into(),
        version: "2.0.0".into(),
    };
    (build, listed)
}

/// A card with an installed app and the next one downloaded and committed.
fn ready(name: &str) -> Temp {
    let t = Temp::new(name);
    put(&t.0, APP, &threedsx(1));
    put(&t.0, SAVE, b"my save");
    put(&t.0, STAGED, &threedsx(2));
    t
}

#[test]
fn an_update_keeps_the_old_app_startable_until_the_new_one_has_run() {
    let t = Temp::new("app-flow");
    put(&t.0, APP, &threedsx(1));
    put(&t.0, SAVE, b"my save");
    let new = threedsx(2);
    let (build, mut listed) = offered("3dsx", "mine", "mine.3dsx", &new);
    let target = Target::App(app());
    app().rename_listed(&build, &mut listed).expect("listed");
    let files: Files = vec![("mine.3dsx.new", new.clone())];
    let plan = downloaded(&t.0, &target, &build, &listed, &files);
    commit(&mut card(&t.0), &target, &build, &plan).expect("commit");
    // Downloaded, but nothing replaced yet.
    assert_eq!(get(&t.0, APP), Some(threedsx(1)));
    swap(&mut card(&t.0), &app(), "2.0.0").expect("swap");
    assert_eq!(get(&t.0, APP), Some(new.clone()));
    assert_eq!(get(&t.0, PREVIOUS), Some(threedsx(1)));

    // The old version running again changes nothing.
    confirm(&mut card(&t.0), &app());
    assert_eq!(get(&t.0, PREVIOUS), Some(threedsx(1)));
    // The new version running puts the old one out of the way, not away.
    let mut updated = app();
    updated.version = "2.0.0".into();
    confirm(&mut card(&t.0), &updated);
    assert_eq!(get(&t.0, PREVIOUS), None);
    assert_eq!(get(&t.0, "3ds/mine/mine.3dsx.old"), Some(threedsx(1)));
    assert_eq!(get(&t.0, APP), Some(new));
    assert_eq!(get(&t.0, NOTE), None);
    assert_eq!(get(&t.0, SAVE).as_deref(), Some(&b"my save"[..]));
}

#[test]
fn a_power_cut_during_the_swap_always_leaves_an_app_to_start() {
    for cut_after in 0.. {
        let t = ready("app-cut");
        let mut cut = Cut {
            card: card(&t.0),
            left: cut_after,
        };
        let done = swap(&mut cut, &app(), "2.0.0").is_ok();
        let whole = |path: &str| {
            let data = get(&t.0, path);
            data == Some(threedsx(1)) || data == Some(threedsx(2))
        };
        assert!(whole(APP) || whole(PREVIOUS), "cut after {cut_after}");
        // The next start, of whichever is there.
        recover_app(&mut card(&t.0), &app()).expect("recover");
        assert!(whole(APP), "cut after {cut_after}");
        assert_eq!(get(&t.0, SAVE).as_deref(), Some(&b"my save"[..]));
        if done {
            assert_eq!(get(&t.0, APP), Some(threedsx(2)));
            assert!(cut_after >= 3, "the cut was exercised");
            break;
        }
    }
}

#[test]
fn a_second_update_keeps_the_version_that_is_known_to_start() {
    for cut_after in 0.. {
        let t = ready("app-again");
        // Version 2 went in but never started; the player runs version 1's
        // copy and takes version 3.
        put(&t.0, APP, &threedsx(2));
        put(&t.0, PREVIOUS, &threedsx(1));
        put(&t.0, STAGED, &threedsx(3));
        let from_copy = RunningApp::from_file(
            AppForm::Threedsx,
            STAMP_3DS,
            "mine",
            "3ds/mine",
            "mine-previous.3dsx",
        );
        assert!(from_copy.previous);
        assert_eq!(from_copy.file, "mine.3dsx");
        let mut cut = Cut {
            card: card(&t.0),
            left: cut_after,
        };
        let done = swap(&mut cut, &from_copy, "3.0.0").is_ok();
        // The copy that works is not touched.
        confirm(&mut card(&t.0), &from_copy);
        assert_eq!(get(&t.0, PREVIOUS), Some(threedsx(1)), "{cut_after}");
        if done {
            assert_eq!(get(&t.0, APP), Some(threedsx(3)));
            break;
        }
    }
}

/// A console that will not let go of the running app's file.
struct Held(StdCard);

impl Card for Held {
    fn kind(&mut self, path: &str) -> Result<Kind, String> {
        self.0.kind(path)
    }
    fn read_at(&mut self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, String> {
        self.0.read_at(path, offset, out)
    }
    fn create(&mut self, path: &str, append: bool) -> Result<(), String> {
        self.0.create(path, append)
    }
    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        self.0.write(data)
    }
    fn close(&mut self) -> Result<(), String> {
        self.0.close()
    }
    fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        if from == APP {
            return Err("in use".into());
        }
        self.0.rename(from, to)
    }
    fn remove(&mut self, path: &str) -> Result<(), String> {
        if path == APP {
            return Err("in use".into());
        }
        self.0.remove(path)
    }
    fn make_dir(&mut self, path: &str) -> Result<(), String> {
        self.0.make_dir(path)
    }
    fn list(&mut self, path: &str) -> Result<Vec<(String, bool)>, String> {
        self.0.list(path)
    }
    fn free(&mut self) -> Option<u64> {
        self.0.free()
    }
}

#[test]
fn a_running_app_that_cannot_be_moved_is_left_as_it_was() {
    let t = ready("app-held");
    let r = swap(&mut Held(card(&t.0)), &app(), "2.0.0");
    assert_eq!(r, Err("in use".into()));
    assert_eq!(get(&t.0, APP), Some(threedsx(1)));
    assert_eq!(get(&t.0, PREVIOUS), None);
    // The new one stays for the player, and no update looks half done.
    assert_eq!(get(&t.0, STAGED), Some(threedsx(2)));
    assert_eq!(get(&t.0, NOTE), None);
    recover_app(&mut card(&t.0), &app()).expect("recover");
    assert_eq!(get(&t.0, APP), Some(threedsx(1)));
}

#[test]
fn only_this_installs_app_of_this_form_is_taken() {
    let data = threedsx(2);
    for (form, folder, name) in [
        ("3dsx", "other", "other.3dsx"),
        ("cia", "mine", "mine.cia"),
        ("3dsx", "mine", "other.3dsx"),
        ("3dsx", "mine", "mine.c2pk"),
        ("3dsx", "mine", "trophy00.sav"),
    ] {
        let (build, mut listed) = offered(form, folder, name, &data);
        let r = app().rename_listed(&build, &mut listed);
        assert!(
            matches!(r, Err(Fail::Unusable(_))),
            "{form} {folder} {name}"
        );
    }
    let (build, mut listed) = offered("3dsx", "mine", "mine.3dsx", &data);
    listed.push(listed[0].clone());
    assert!(app().rename_listed(&build, &mut listed).is_err());
    listed.truncate(1);
    listed[0].size = 1 << 30;
    assert!(app().rename_listed(&build, &mut listed).is_err());
    // The engine writes nothing but the prepared file, whatever is listed.
    let t = Temp::new("app-path");
    let (build, listed) = offered("3dsx", "mine", "../mine.3dsx", &data);
    let target = Target::App(app());
    let r = plan(
        &mut Quiet(card(&t.0)),
        &target,
        &build,
        &listed,
        &mut [0; 64],
    );
    assert!(matches!(r, Err(Fail::Unusable(_))), "{r:?}");
}

#[test]
fn a_file_that_is_not_an_app_is_not_kept() {
    let t = Temp::new("app-magic");
    put(&t.0, APP, &threedsx(1));
    let junk = vec![9; 100];
    let (build, mut listed) = offered("3dsx", "mine", "mine.3dsx", &junk);
    app().rename_listed(&build, &mut listed).expect("listed");
    let target = Target::App(app());
    let files: Files = vec![("mine.3dsx.new", junk)];
    let plan = downloaded(&t.0, &target, &build, &listed, &files);
    let r = commit(&mut card(&t.0), &target, &build, &plan);
    assert!(matches!(r, Err(Fail::Unusable(_))), "{r:?}");
    assert_eq!(get(&t.0, STAGED), None);
    assert_eq!(get(&t.0, APP), Some(threedsx(1)));
}

/// The parts of a `.cia` a console reads before installing it.
fn cia(title: u64) -> Vec<u8> {
    let mut data = vec![0; 0x2040 + 0x300];
    data[..4].copy_from_slice(&0x2020u32.to_le_bytes());
    data[0x2040..0x2044].copy_from_slice(&0x0001_0004u32.to_be_bytes());
    let at = 0x2040 + 4 + 0x13c + 0x4c;
    data[at..at + 8].copy_from_slice(&title.to_be_bytes());
    data
}

#[test]
fn a_title_only_takes_its_own_title() {
    let mine = 0x0004_0000_0f12_3400;
    let running = RunningApp::title(STAMP_3DS, "mine", "3ds/mine", mine);
    for (data, good) in [
        (cia(mine), true),
        (cia(mine + 0x100), false),
        (cia(mine)[..0x2050].to_vec(), false),
        (threedsx(1), false),
    ] {
        let t = Temp::new("app-cia");
        put(&t.0, "x.cia", &data);
        let r = running.check(&mut card(&t.0), "x.cia");
        assert_eq!(r.is_ok(), good, "{r:?}");
    }
}

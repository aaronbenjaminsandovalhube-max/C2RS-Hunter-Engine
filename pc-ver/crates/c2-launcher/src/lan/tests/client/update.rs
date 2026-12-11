//! A console updating its own app from the PC, against the real server.

use c2_formats::net::app::{AppForm, STAMP_3DS};

use super::*;

/// Newer than any launcher these tests run in.
const NEWER: &str = "999.0.0";

/// An app as a build of `folder` leaves it, with its version recorded.
fn built(pc: &Pc, path: &str, data: &[u8], version: &str) {
    let at = pc.temp.0.join("sd").join(path);
    write(&at, data);
    write(
        &pc.temp.0.join("sd").join(format!("{path}.version")),
        format!("app = {version}\nsize = {}\n", data.len()).as_bytes(),
    );
}

fn threedsx(n: u32) -> Vec<u8> {
    [&b"3DSX"[..], &noise(200_000, n)].concat()
}

fn cia(title: u64) -> Vec<u8> {
    let mut data = vec![0; 0x2040 + 0x300];
    data[..4].copy_from_slice(&0x2020u32.to_le_bytes());
    data[0x2040..0x2044].copy_from_slice(&0x0001_0004u32.to_be_bytes());
    let at = 0x2040 + 4 + 0x13c + 0x4c;
    data[at..at + 8].copy_from_slice(&title.to_be_bytes());
    data
}

/// A card with an install: its app, a pack and a save.
fn install(card: &Path) {
    write(&card.join("3ds/mine/mine.3dsx"), b"3DSX the old app");
    write(&card.join("3ds/mine/mine.c2pk"), b"a pack");
    write(&card.join("3ds/mine/trophy00.sav"), b"my save");
}

fn homebrew() -> RunningApp {
    RunningApp::from_file(
        AppForm::Threedsx,
        STAMP_3DS,
        "mine",
        "3ds/mine",
        "mine.3dsx",
    )
}

fn untouched(card: &Path) {
    assert_eq!(
        read(card, "3ds/mine/trophy00.sav").as_deref(),
        Some(&b"my save"[..])
    );
    assert_eq!(
        read(card, "3ds/mine/mine.c2pk").as_deref(),
        Some(&b"a pack"[..])
    );
}

#[test]
fn a_3ds_updates_its_own_app_and_keeps_the_old_one_until_it_has_run() {
    let pc = Pc::new("app-3dsx");
    let new = threedsx(1);
    built(&pc, "3ds/mine/mine.3dsx", &new, NEWER);
    // Another install's app is not offered to this one.
    built(&pc, "3ds/theirs/theirs.3dsx", &threedsx(2), NEWER);
    let card = pc.temp.0.join("card");
    install(&card);
    let mut player = Player::new(&pc, &card);
    player.app = Some(homebrew());
    player.will_connect(Some(pc.open()));
    player.will(&[
        ("Choose a game", "Update this app to 999.0.0"),
        ("App update", "Update"),
        ("Updated", "Close"),
    ]);
    assert_eq!(player.run(n3ds()), Outcome::Updated, "{}", player.said);
    assert_eq!(read(&card, "3ds/mine/mine.3dsx"), Some(new.clone()));
    assert_eq!(
        read(&card, "3ds/mine/mine-previous.3dsx").as_deref(),
        Some(&b"3DSX the old app"[..])
    );
    untouched(&card);

    // The new app's first start.
    let mut updated = homebrew();
    updated.version = NEWER.into();
    let mut sd = StdCard::new(&card, plenty);
    from_pc::recover_app(&mut sd, &updated).expect("recover");
    from_pc::confirm(&mut sd, &updated);
    assert!(!card.join("3ds/mine/mine-previous.3dsx").exists());
    assert_eq!(read(&card, "3ds/mine/mine.3dsx"), Some(new));
    untouched(&card);
}

#[test]
fn a_stopped_app_download_leaves_the_app_and_continues() {
    let pc = Pc::new("app-stop");
    let new = [&b"3DSX"[..], &noise(3 << 20, 4)].concat();
    built(&pc, "3ds/mine/mine.3dsx", &new, NEWER);
    let card = pc.temp.0.join("card");
    install(&card);
    let mut player = Player::new(&pc, &card);
    player.app = Some(homebrew());
    player.stop_at = Some(1 << 20);
    player.will_connect(Some(pc.open()));
    player.will(&[
        ("Choose a game", "Update this app"),
        ("App update", "Update"),
        ("Stopped", "Back"),
        ("Choose a game", "Back"),
        ("Choose your PC", "Back"),
        ("No compatible pack found", "Go back"),
    ]);
    assert_eq!(player.run(n3ds()), Outcome::Back);
    assert_eq!(
        read(&card, "3ds/mine/mine.3dsx").as_deref(),
        Some(&b"3DSX the old app"[..])
    );
    player.will_connect(None);
    player.will(&[
        ("Choose a game", "Update this app"),
        ("App update", "Update"),
        ("Updated", "Close"),
    ]);
    assert_eq!(player.run(n3ds()), Outcome::Updated);
    assert_eq!(read(&card, "3ds/mine/mine.3dsx"), Some(new));
    untouched(&card);
}

#[test]
fn a_title_is_installed_by_the_system_or_left_for_fbi() {
    const TITLE: u64 = 0x0004_0000_0f12_3400;
    let pc = Pc::new("app-cia");
    built(&pc, "cia/mine.cia", &cia(TITLE), NEWER);
    let card = pc.temp.0.join("card");
    install(&card);
    let mut player = Player::new(&pc, &card);
    player.app = Some(RunningApp::title(STAMP_3DS, "mine", "3ds/mine", TITLE));
    player.title_fails = Some("error 0xD8E0806A");
    player.will_connect(Some(pc.open()));
    player.will(&[
        ("Choose a game", "Update this app"),
        ("App update", "Update"),
        ("Not replaced", "Back"),
        ("Choose a game", "Back"),
        ("Choose your PC", "Back"),
        ("No compatible pack found", "Go back"),
    ]);
    assert_eq!(player.run(n3ds()), Outcome::Back);
    let kept = "3ds/mine/c2rs-app/mine.cia";
    assert_eq!(read(&card, kept), Some(cia(TITLE)));
    assert!(player.said.contains("with FBI"), "{}", player.said);
    assert!(player.said.contains("0xD8E0806A"), "{}", player.said);

    // It works the next time, from the file already there.
    player.title_fails = None;
    player.will_connect(None);
    player.will(&[
        ("Choose a game", "Update this app"),
        ("App update", "Update"),
        ("Updated", "Close"),
    ]);
    assert_eq!(player.run(n3ds()), Outcome::Updated);
    assert_eq!(player.titles, [kept, kept]);
    assert!(!card.join(kept).exists());
    untouched(&card);
}

#[test]
fn another_titles_cia_is_never_given_to_the_system() {
    let pc = Pc::new("app-wrong-title");
    built(&pc, "cia/mine.cia", &cia(0x0004_0000_0f99_9900), NEWER);
    let card = pc.temp.0.join("card");
    install(&card);
    let mut player = Player::new(&pc, &card);
    player.app = Some(RunningApp::title(
        STAMP_3DS,
        "mine",
        "3ds/mine",
        0x0004_0000_0f12_3400,
    ));
    player.will_connect(Some(pc.open()));
    player.will(&[
        ("Choose a game", "Update this app"),
        ("App update", "Update"),
        ("Not installed", "Back"),
        ("Choose a game", "Back"),
        ("Choose your PC", "Back"),
        ("No compatible pack found", "Go back"),
    ]);
    assert_eq!(player.run(n3ds()), Outcome::Back);
    assert!(player.titles.is_empty());
}

#[test]
fn without_a_recorded_version_there_is_no_app_to_take() {
    let pc = Pc::new("app-none");
    // An app copied there by hand, or built by an older launcher.
    write(&pc.temp.0.join("sd/3ds/mine/mine.3dsx"), &threedsx(1));
    // And one whose record is of another file.
    built(&pc, "wiiu/apps/triassic/triassic.wuhb", b"WUHB", NEWER);
    write(
        &pc.temp.0.join("sd/wiiu/apps/triassic/triassic.wuhb"),
        b"WUHB rebuilt by hand",
    );
    let offered = pc.library.rescan();
    assert!(
        offered.iter().all(|b| b.kind != PackageKind::ConsoleApp),
        "{offered:?}"
    );
    let card = pc.temp.0.join("card");
    install(&card);
    let mut player = Player::new(&pc, &card);
    player.app = Some(homebrew());
    player.will_connect(Some(pc.open()));
    player.will(&[
        ("Choose a game", "Back"),
        ("Choose your PC", "Back"),
        ("No compatible pack found", "Go back"),
    ]);
    assert_eq!(player.run(n3ds()), Outcome::Back);
    assert!(
        player.said.contains("no app for this install"),
        "{}",
        player.said
    );
}

#[test]
fn a_continued_download_shows_the_whole_total() {
    let pc = Pc::new("flow-total");
    let card = pc.temp.0.join("card");
    let target = || Target::WiiU {
        running: "c2rs".into(),
    };
    let mut player = Player::new(&pc, &card);
    player.stop_at = Some(6000);
    player.will_connect(Some(pc.open()));
    player.will(&[
        ("Choose a game", "Test game"),
        ("Test game", "Download"),
        ("Stopped", "Back"),
        ("Choose a game", "Back"),
        ("Choose your PC", "Back"),
        ("No compatible pack found", "Go back"),
    ]);
    assert_eq!(player.run(target()), Outcome::Back);
    let total = player.total;
    player.reached = 0;
    player.total = 0;
    player.will_connect(None);
    player.will_install("Test game");
    assert!(matches!(player.run(target()), Outcome::Installed(_)));
    assert_eq!(player.total, total);
}

//! The consoles' and phone's whole flow (`c2_core::from_pc`) against the real
//! server: a scripted player presses the buttons, and the "card" is a folder.

use std::cell::Cell;
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use c2_core::from_pc::{
    self, Address, Card, Config, Found, Input, Link, Outcome, Platform, PollLink, RunningApp,
    StdCard, Target, View,
};

use super::*;

mod update;

/// Presses a button on the screen with this title: the one with this label, or
/// the first whose label starts with it.
type Step = (&'static str, String);

struct Player {
    card: StdCard,
    discovery: SocketAddrV4,
    script: VecDeque<Step>,
    /// The first screen's button.
    connect: &'static str,
    /// Press "Stop" once this much has downloaded.
    stop_at: Option<u64>,
    stopped: bool,
    /// Drop the connection once, after this many bytes.
    drop_after: Rc<Cell<Option<usize>>>,
    /// Every line shown.
    said: String,
    /// The furthest the progress bar got.
    reached: u64,
    /// The total of the last download's progress bar.
    total: u64,
    /// The app the player is running, which the PC may update.
    app: Option<RunningApp>,
    /// What installing a title does: `None` works.
    title_fails: Option<&'static str>,
    /// The titles installed, by path.
    titles: Vec<String>,
}

/// A connection that can be made to fail part way.
struct Flaky {
    link: PollLink<fn() -> bool>,
    drop_after: Rc<Cell<Option<usize>>>,
}

impl Link for Flaky {
    type Error = io::Error;

    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.link.read(out)?;
        if let Some(left) = self.drop_after.get() {
            match left.checked_sub(n) {
                Some(left) => self.drop_after.set(Some(left)),
                None => {
                    self.drop_after.set(None);
                    return Err(io::ErrorKind::ConnectionReset.into());
                }
            }
        }
        Ok(n)
    }

    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        self.link.write_all(data)
    }
}

fn plenty(_: &Path) -> Option<u64> {
    Some(1 << 40)
}

impl Player {
    fn new(pc: &Pc, card: &Path) -> Self {
        let Some(SocketAddr::V4(discovery)) = pc.server.discovery_address() else {
            panic!("no discovery socket");
        };
        std::fs::create_dir_all(card).expect("card");
        Self {
            card: StdCard::new(card, plenty),
            discovery,
            script: VecDeque::new(),
            connect: "Connect to PC",
            stop_at: None,
            stopped: false,
            drop_after: Rc::default(),
            said: String::new(),
            reached: 0,
            total: 0,
            app: None,
            title_fails: None,
            titles: Vec::new(),
        }
    }

    fn will(&mut self, steps: &[(&'static str, &str)]) {
        self.script
            .extend(steps.iter().map(|(t, l)| (*t, l.to_string())));
    }

    /// Connect, find the PC, and (with a code) pair.
    fn will_connect(&mut self, code: Option<[u8; 4]>) {
        self.will(&[
            ("No compatible pack found", self.connect),
            ("Choose your PC", "Test PC"),
        ]);
        for digit in code.into_iter().flatten() {
            self.will(&[("Enter the code", &char::from(digit).to_string())]);
        }
        if code.is_some() {
            self.will(&[("Enter the code", "Pair")]);
        }
    }

    fn will_install(&mut self, title: &'static str) {
        self.will(&[
            ("Choose a game", title),
            (title, "Download"),
            ("Done", "Continue"),
        ]);
    }

    fn run(&mut self, target: Target) -> Outcome {
        let config = Config {
            target,
            device: "Test device",
            pairing_file: "link/c2rs-link.txt".into(),
            heading: "No compatible pack found".into(),
            detail: vec!["There is no game here yet.".into()],
            others: Vec::new(),
            app: self.app.clone(),
            restart_to_play: false,
        };
        let outcome = from_pc::run(self, &config);
        assert!(self.script.is_empty(), "unused: {:?}", self.script);
        outcome
    }
}

impl Platform for Player {
    type Link = Flaky;

    fn card(&mut self) -> &mut dyn Card {
        &mut self.card
    }

    fn discover(&mut self) -> Vec<Found> {
        from_pc::discover(&[self.discovery], Duration::from_millis(400))
    }

    fn connect(&mut self, at: Address) -> Result<Flaky, String> {
        let go_on: fn() -> bool = || true;
        Ok(Flaky {
            link: from_pc::connect(at, go_on)?,
            drop_after: self.drop_after.clone(),
        })
    }

    fn random(&mut self, out: &mut [u8]) -> bool {
        out.fill(0x42);
        true
    }

    fn frame(&mut self, view: &View) -> Option<Input> {
        self.stopped = false;
        self.said += &format!("{}\n{}\n", view.title, view.lines.join("\n"));
        let Some((title, label)) = self.script.pop_front() else {
            panic!("no step for {view:?}");
        };
        assert_eq!(view.title, title, "{view:?}");
        let items = &view.items;
        let i = items
            .iter()
            .position(|i| i.label == label)
            .or_else(|| items.iter().position(|i| i.label.starts_with(&label)));
        let Some(i) = i.filter(|&i| items[i].enabled) else {
            panic!("no button {label:?} on {view:?}");
        };
        Some(Input::Pick(i))
    }

    fn working(&mut self, view: &View) -> bool {
        if let Some((done, total)) = view.progress {
            if view.lines.first().is_some_and(|l| l == "Downloading") {
                self.total = total;
                self.reached = self.reached.max(done);
                if self.stop_at.is_some_and(|at| done >= at) {
                    self.stop_at = None;
                    self.stopped = true;
                }
            }
        }
        !self.stopped
    }

    fn closing(&self) -> bool {
        false
    }

    fn install_title(&mut self, path: &str) -> Result<(), String> {
        self.titles.push(path.into());
        self.title_fails.map_or(Ok(()), |why| Err(why.into()))
    }
}

fn n3ds() -> Target {
    Target::N3ds {
        dir: "3ds/c2rs".into(),
        new_model: false,
        oldest: 4,
        newest: 5,
    }
}

fn android_package(dir: &Path) {
    write(&dir.join(crate::android::MARKER), b"made by the launcher\n");
    write(&dir.join("c2rs.apk"), b"not sent");
    let game = dir.join("files/game");
    write(&game.join("HUNTDAT/_RES.TXT"), &noise(9000, 1));
    write(&game.join("HUNTDAT/AREAS/AREA1.MAP"), &noise(70_000, 2));
    write(
        &game.join("C2RS/INFO.TXT"),
        identity().info_lines().as_bytes(),
    );
    write(&dir.join("files/balance.toml"), b"[balance]\n");
}

/// Adds an Android package to what the PC offers.
fn with_android(pc: &Pc) {
    let sd = pc.temp.0.join("sd");
    let out = pc.temp.0.join("android");
    android_package(&out.join("My game"));
    pc.library.set_roots(Roots {
        three_ds: vec![sd.clone()],
        wiiu: vec![sd],
        android: vec![out],
    });
}

fn read(card: &Path, path: &str) -> Option<Vec<u8>> {
    std::fs::read(card.join(path)).ok()
}

fn staged(card: &Path, folder: &str) -> Vec<(PathBuf, u64)> {
    std::fs::read_dir(card.join(folder))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.path(), e.metadata().expect("size").len()))
        .collect()
}

#[test]
fn a_3ds_pairs_downloads_a_pack_and_remembers_the_pc() {
    let pc = Pc::new("flow-3ds");
    let card = pc.temp.0.join("card");
    let mut player = Player::new(&pc, &card);
    player.will_connect(Some(pc.open()));
    player.will_install("mine: mine");
    let outcome = player.run(n3ds());
    let Outcome::Installed(done) = outcome else {
        panic!("{outcome:?}\n{}", player.said);
    };
    assert_eq!(done.pack.as_deref(), Some("3ds/c2rs/mine.c2pk"));
    assert_eq!(
        read(&card, "3ds/c2rs/mine.c2pk"),
        std::fs::read(pc.pack_file()).ok()
    );
    assert!(!card.join("3ds/c2rs/c2rs-download").exists());

    // Next time: no code, and the pack is marked as there.
    player.will_connect(None);
    player.will(&[
        ("Choose a game", "mine"),
        ("mine: mine", "Back"),
        ("Choose a game", "Back"),
        ("Choose your PC", "Back"),
        ("No compatible pack found", "Go back"),
    ]);
    assert_eq!(player.run(n3ds()), Outcome::Back);
    assert!(player.said.contains("already installed"), "{}", player.said);
}

#[test]
fn a_stopped_download_is_continued() {
    let pc = Pc::new("flow-resume");
    let card = pc.temp.0.join("card");
    // An older pack under the same name stays as it is until the new one is
    // whole.
    write(&card.join("3ds/c2rs/mine.c2pk"), b"the old pack");
    write(&card.join("3ds/c2rs/mine.sav"), b"my save");
    let mut player = Player::new(&pc, &card);
    player.stop_at = Some(1 << 20);
    player.will_connect(Some(pc.open()));
    player.will(&[
        ("Choose a game", "mine"),
        ("mine: mine", "Download"),
        ("Stopped", "Back"),
        ("Choose a game", "Back"),
        ("Choose your PC", "Back"),
        ("No compatible pack found", "Go back"),
    ]);
    assert_eq!(player.run(n3ds()), Outcome::Back);
    assert_eq!(
        read(&card, "3ds/c2rs/mine.c2pk").as_deref(),
        Some(&b"the old pack"[..])
    );
    let parts = staged(&card, "3ds/c2rs/c2rs-download");
    assert_eq!(parts.len(), 1, "{parts:?}");
    let had = parts[0].1;
    assert!(had >= 1 << 20 && had < pc.payload.len() as u64, "{had}");

    player.reached = 0;
    player.will_connect(None);
    player.will_install("mine: mine");
    assert!(matches!(player.run(n3ds()), Outcome::Installed(_)));
    assert_eq!(
        read(&card, "3ds/c2rs/mine.c2pk"),
        std::fs::read(pc.pack_file()).ok()
    );
    assert_eq!(
        read(&card, "3ds/c2rs/mine.sav").as_deref(),
        Some(&b"my save"[..])
    );
}

#[test]
fn a_dropped_connection_is_picked_up_without_asking() {
    let pc = Pc::new("flow-drop");
    let card = pc.temp.0.join("card");
    let mut player = Player::new(&pc, &card);
    player.drop_after.set(Some(2 << 20));
    player.will_connect(Some(pc.open()));
    player.will_install("mine: mine");
    let outcome = player.run(n3ds());
    assert!(matches!(outcome, Outcome::Installed(_)), "{}", player.said);
    assert_eq!(player.drop_after.get(), None, "it was dropped");
    assert_eq!(
        read(&card, "3ds/c2rs/mine.c2pk"),
        std::fs::read(pc.pack_file()).ok()
    );
}

#[test]
fn a_wrong_code_can_be_typed_again() {
    let pc = Pc::new("flow-code");
    let card = pc.temp.0.join("card");
    let code = pc.open();
    let mut wrong = code;
    wrong[0] = b'0' + (wrong[0] - b'0' + 1) % 10;
    let mut player = Player::new(&pc, &card);
    player.will_connect(Some(wrong));
    for digit in code {
        player.will(&[("Enter the code", &char::from(digit).to_string())]);
    }
    player.will(&[("Enter the code", "Pair")]);
    player.will_install("mine: mine");
    assert!(matches!(player.run(n3ds()), Outcome::Installed(_)));
    assert!(player.said.contains("Tries left: 4"), "{}", player.said);
}

#[test]
fn the_address_can_be_typed_and_a_forgotten_device_pairs_again() {
    let pc = Pc::new("flow-address");
    let card = pc.temp.0.join("card");
    write(
        &card.join("link/c2rs-link.txt"),
        format!("client = {}\nkey = {}\n", "01".repeat(16), "02".repeat(32)).as_bytes(),
    );
    let mut player = Player::new(&pc, &card);
    let code = pc.open();
    player.will(&[
        ("No compatible pack found", "Connect to PC"),
        ("Choose your PC", "Type the address"),
    ]);
    let address = pc.server.address().to_string();
    // The keypad has no ":", so a test server's port cannot be typed: type
    // the host, then go back and take the discovered one.
    let host = address.split(':').next().expect("host");
    for key in host.chars() {
        player.will(&[("The PC's address", &key.to_string())]);
    }
    player.will(&[("The PC's address", "Back"), ("Choose your PC", "Test PC")]);
    for digit in code {
        player.will(&[("Enter the code", &char::from(digit).to_string())]);
    }
    player.will(&[("Enter the code", "Pair")]);
    player.will_install("mine: mine");
    assert!(matches!(player.run(n3ds()), Outcome::Installed(_)));
    assert!(player.said.contains("pair again"), "{}", player.said);
}

#[test]
fn a_pc_that_cannot_prove_itself_is_pointed_out_and_nothing_is_taken() {
    let pc = Pc::new("flow-unproven");
    let card = pc.temp.0.join("card");
    // The PC knows this device, by another key than the one on its card.
    pc.paired();
    write(
        &card.join("link/c2rs-link.txt"),
        format!("client = {}\nkey = {}\n", "01".repeat(16), "02".repeat(32)).as_bytes(),
    );
    let mut player = Player::new(&pc, &card);
    player.will(&[
        ("No compatible pack found", "Connect to PC"),
        ("Choose your PC", "Test PC"),
        ("Not your PC?", "Back"),
        ("Choose your PC", "Back"),
        ("No compatible pack found", "Go back"),
    ]);
    assert!(matches!(player.run(n3ds()), Outcome::Back));
    assert!(
        player.said.contains("could not prove it is the one"),
        "{}",
        player.said
    );
    assert!(!card.join("3ds/c2rs/mine.c2pk").exists());
}

#[test]
fn a_wii_u_installs_a_game_and_an_update_keeps_its_saves() {
    let pc = Pc::new("flow-wiiu");
    let card = pc.temp.0.join("card");
    let target = || Target::WiiU {
        running: "c2rs".into(),
    };
    let mut player = Player::new(&pc, &card);
    player.will_connect(Some(pc.open()));
    player.will_install("Test game");
    let outcome = player.run(target());
    let Outcome::Installed(done) = outcome else {
        panic!("{outcome:?}\n{}", player.said);
    };
    assert_eq!(done.folder, "wiiu/apps/triassic");
    assert_eq!(done.name, "triassic");
    let source = pc.temp.0.join("sd/wiiu/apps/triassic");
    let app = card.join("wiiu/apps/triassic");
    let same =
        |name: &str| std::fs::read(source.join(name)).ok() == std::fs::read(app.join(name)).ok();
    for name in [
        "INFO.TXT",
        "FILES.TXT",
        "triassic.wuhb",
        "HUNTDAT/AREAS/FILE079.BIN",
    ] {
        assert!(same(name), "{name}");
    }
    // The PC's own saves are not sent.
    assert!(!app.join("trophy00.sav").exists());

    write(&app.join("trophy00.sav"), b"console save");
    write(
        &source.join("HUNTDAT/AREAS/FILE003.BIN"),
        b"changed on the PC",
    );
    player.reached = 0;
    player.will_connect(None);
    player.will_install("Test game");
    assert!(matches!(player.run(target()), Outcome::Installed(_)));
    assert!(same("HUNTDAT/AREAS/FILE003.BIN"));
    assert_eq!(
        std::fs::read(app.join("trophy00.sav")).ok().as_deref(),
        Some(&b"console save"[..])
    );
    // Only what changed came over again.
    assert!(player.reached < 1000, "{}", player.reached);
}

#[test]
fn an_android_device_gets_the_game_folder() {
    let pc = Pc::new("flow-android");
    with_android(&pc);
    let card = pc.temp.0.join("card");
    write(&card.join("game/HUNTDAT/STALE.BIN"), b"from an older build");
    write(&card.join("c2rs/trophy00.sav"), b"phone save");
    let mut player = Player::new(&pc, &card);
    player.connect = "Get from PC";
    player.will_connect(Some(pc.open()));
    player.will_install("My game");
    let outcome = player.run(Target::Android);
    assert!(matches!(outcome, Outcome::Installed(_)), "{}", player.said);
    let source = pc.temp.0.join("android/My game/files");
    for path in [
        "game/HUNTDAT/_RES.TXT",
        "game/HUNTDAT/AREAS/AREA1.MAP",
        "game/C2RS/INFO.TXT",
        "balance.toml",
    ] {
        assert_eq!(read(&card, path), read(&source, path), "{path}");
    }
    assert!(!card.join("game/HUNTDAT/STALE.BIN").exists());
    assert!(!card.join("c2rs.apk").exists());
    assert_eq!(
        read(&card, "c2rs/trophy00.sav").as_deref(),
        Some(&b"phone save"[..])
    );
}

//! The Missions page on the Wii U menu: its tabs and rows, the unlock (floor,
//! warning, "Hide next time", the hunter's files), a mission's hunt choice,
//! the bar colours and that nothing is skipped for memory. Made-up game data,
//! so these always run.

use super::{font, install, menu, ui};
use c2_core::dhc::terminal::{Notice, Screen};
use c2_core::save_file::Disk;
use menu::{button::*, Action, Id, Menu, Page, Surface};

/// A game over two areas: Dodo (10 points), Raptor (50), Rex (90), and the
/// weapons Pistol, Shotgun, Rifle, with the map rules `world`.
fn game(world: &str) -> install::Install {
    let animals = [("Rex", 90), ("Dodo", 10), ("Raptor", 50)];
    let characters: String = animals
        .iter()
        .enumerate()
        .map(|(i, (n, p))| format!("{{\n name = '{n}'\n ai = {}\n price = {p}\n}}\n", 10 + i))
        .collect();
    let weapons: String = ["Pistol", "Shotgun", "Rifle"]
        .iter()
        .map(|n| format!("{{\n name = '{n}'\n}}\n"))
        .collect();
    let mut mem = c2_vfs::MemBackend::new();
    mem.insert(
        "HUNTDAT/_RES.TXT",
        format!("weapons {{\n{weapons}}}\ncharacters {{\n{characters}}}\n").into_bytes(),
    );
    mem.insert("HUNTDAT/_WORLD.TXT", world.as_bytes().to_vec());
    let mut vfs = c2_vfs::Vfs::new();
    vfs.push("game", Box::new(mem));
    let info = install::Install::open(
        vfs,
        install::Info {
            areas: vec!["AREA1".into(), "AREA2".into()],
            ..Default::default()
        },
    );
    info.expect("rules")
}

const WORLD: &str = "area area1\n\
    mission e1\ntitle First steps\nanimal Dodo\nweapon Pistol\nkill 1 Dodo\n\
    mission e2\ntitle Second\nanimal Raptor\nweapon Shotgun\nequipment Radar\nkill 1\n\
    mission h1\ntitle Rex run\ntier hard\nanimal Rex\nweapon Rifle\nkill 1 Rex\nlimit 600\n";

fn open(world: &str, score: i32) -> Menu {
    let mut m = Menu::new(font());
    m.set_install(game(world));
    m.room.score = score;
    m.open_title();
    // The terminal's boot log takes the first button.
    m.input(B);
    m
}

/// The Missions page from the title.
fn page(m: &mut Menu) {
    m.focus = Id::Missions;
    m.input(A);
    assert_eq!(m.page, Page::Missions);
}

fn term(m: &Menu) -> &c2_core::dhc::terminal::Terminal {
    m.mission_terminal().expect("open")
}

#[derive(Default)]
struct Card(Vec<(String, Vec<u8>)>);
impl Disk for Card {
    fn read(&mut self, p: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.iter().find(|f| f.0 == p).map(|f| f.1.clone()))
    }
    fn exists(&mut self, p: &str) -> Result<bool, String> {
        Ok(self.0.iter().any(|f| f.0 == p))
    }
    fn write(&mut self, p: &str, b: &[u8]) -> Result<(), String> {
        self.0.retain(|f| f.0 != p);
        self.0.push((p.into(), b.to_vec()));
        Ok(())
    }
    fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        let f = self.0.iter_mut().find(|f| f.0 == from).ok_or("none")?;
        f.0 = to.into();
        Ok(())
    }
    fn remove(&mut self, p: &str) -> Result<(), String> {
        self.0.retain(|f| f.0 != p);
        Ok(())
    }
    fn make_dir(&mut self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn the_title_offers_missions_only_when_the_game_has_one() {
    let m = open(WORLD, 300);
    assert!(m.items().iter().any(|(id, _)| *id == Id::Missions));
    let none = open("area area1\n", 300);
    assert!(!none.items().iter().any(|(id, _)| *id == Id::Missions));
    // The classic look lists it too.
    let mut classic = open(WORLD, 300);
    classic.load_settings("dhc_terminal=0\n");
    assert!(classic.items().iter().any(|(id, _)| *id == Id::Missions));
}

#[test]
fn easy_and_hard_tabs_split_the_rows_and_the_pad_moves_between_them() {
    let mut m = open(WORLD, 300);
    page(&mut m);
    assert_eq!(term(&m).mission_rows().len(), 2);
    m.input(RIGHT);
    assert!(term(&m).mission_hard());
    assert_eq!(term(&m).mission_rows().len(), 1);
    m.input(L);
    assert!(!term(&m).mission_hard());
    m.input(DOWN);
    assert_eq!(term(&m).mission_row(), 1);
    // B goes back to the title.
    m.input(B);
    assert_eq!(m.page, Page::Title);
    assert_eq!(m.focus, Id::Missions);
}

#[test]
fn a_hard_mission_waits_for_the_easy_ones_and_an_unlock_is_refused_below_the_floor() {
    let mut m = open(WORLD, 205);
    page(&mut m);
    m.input(RIGHT);
    m.input(A);
    assert_eq!(term(&m).notice, Some(Notice::MissionLocked));
    m.record.missions.complete("e1", 30);
    m.record.missions.complete("e2", 40);
    m.input(B);
    page(&mut m);
    m.input(RIGHT);
    // 205 - 200 = 5, under the cheapest animal (10): refused, nothing paid.
    m.input(A);
    assert_eq!(term(&m).notice, Some(Notice::MissionFloor(10)));
    assert!(term(&m).unlock_ask().is_none());
    assert_eq!(m.room.score, 205);
    assert_eq!(m.action, Action::None);
}

#[test]
fn an_unlock_asks_first_pays_once_and_hides_the_warning_per_hunter() {
    let mut m = open(WORLD, 300);
    m.record.missions.complete("e1", 30);
    m.record.missions.complete("e2", 40);
    page(&mut m);
    m.input(RIGHT);
    m.input(A);
    let ask = term(&m).unlock_ask().expect("the warning");
    assert_eq!(ask.cost, 200);
    // B cancels the question and keeps the points.
    m.input(B);
    assert!(term(&m).unlock_ask().is_none());
    assert_eq!(m.page, Page::Missions);
    assert_eq!(m.room.score, 300);
    m.input(A);
    m.input(X);
    assert!(term(&m).unlock_ask().expect("still asking").hide);
    m.input(A);
    assert_eq!(m.room.score, 100);
    assert!(m.record.missions.record("h1").is_some_and(|r| r.unlocked));
    assert!(m.record.missions.hide_warning);
    // Paid: the row is open, and playing it costs nothing.
    assert_eq!(term(&m).mission_rows()[0].cost, 0);
    m.input(A);
    assert_eq!(m.action, Action::Hunt);
    assert_eq!(m.room.score, 100);
    // The files carry both changes, once the card is at hand.
    let mut card = Card::default();
    assert!(m.write_missions(&mut card));
    assert!(!m.write_missions(&mut card));
    let sav = card.read("trophy00.sav").unwrap().expect("save");
    let rec = card.read("trophy00.rec").unwrap().expect("record");
    let mut again = Menu::new(font());
    again.load_profile(menu::PROFILE_SAVE, &sav);
    again.load_profile(menu::PROFILE_RECORD, &rec);
    assert_eq!(again.room.score, 100);
    assert!(again
        .record
        .missions
        .record("h1")
        .is_some_and(|r| r.unlocked));
    assert!(again.record.missions.hide_warning);
    // Next time the hunter skips the warning and pays at once.
    let mut other = open(WORLD, 500);
    other.record = again.record.clone();
    other.record.missions = {
        let mut s = c2_core::dhc::missions::State::default();
        s.complete("e1", 1);
        s.complete("e2", 1);
        s.line(&["mission_warning", "hide"]);
        s
    };
    page(&mut other);
    other.input(RIGHT);
    other.input(A);
    assert!(term(&other).unlock_ask().is_none());
    assert_eq!(other.room.score, 300);
}

#[test]
fn a_mission_starts_with_its_locked_loadout_and_gives_the_choice_back() {
    let mut m = open(WORLD, 300);
    m.choice.tranq = 1;
    let own = m.choice;
    page(&mut m);
    m.input(DOWN);
    m.input(A);
    assert_eq!(m.action, Action::Hunt);
    // Second: area AREA1, the Raptor (cheapest first: Dodo 0, Raptor 1), Shotgun, radar.
    assert_eq!(m.choice.area, 0);
    assert!(m.choice.animals.has(1) && !m.choice.animals.has(0) && !m.choice.animals.has(2));
    assert!(m.choice.weapons.has(1) && !m.choice.weapons.has(0));
    assert_eq!(
        (
            m.choice.radar,
            m.choice.camo,
            m.choice.tranq,
            m.choice.observer
        ),
        (1, 0, 0, 0)
    );
    // The player's own settings are what the settings file keeps.
    assert!(m.settings_text().contains("tranq=1"));
    let plan = m.take_mission_plan().expect("plan");
    assert_eq!(plan.id, "e2");
    assert_eq!(m.choice, own);
    assert!(m.take_mission_plan().is_none());
}

#[test]
fn the_wii_u_skips_nothing_for_size_but_leaves_out_what_the_game_lacks() {
    let big = "area area1\n\
        mission big\nanimal Dodo\nanimal Raptor\nanimal Rex\nweapon Pistol\nweapon Shotgun\nweapon Rifle\n\
        kill 99 Dodo\nkill 99 Raptor\nkill 99 Rex\nlimit 86400\n\
        mission nomap\n";
    let world = format!(
        "{big}area area9\nmission elsewhere\nanimal Dodo\nweapon Pistol\n\
         area area1\nmission nogun\nanimal Dodo\nweapon Bazooka\n\
         mission noanimal\nanimal Moa\nweapon Pistol\n"
    );
    let mut m = open(&world, 0);
    page(&mut m);
    let ids: Vec<String> = term(&m)
        .mission_rows()
        .iter()
        .map(|r| {
            term(&m).missions().unwrap().list[r.index]
                .mission
                .id
                .clone()
        })
        .collect();
    assert_eq!(ids, ["big"]);
}

#[test]
fn rows_scroll_with_the_focus() {
    let mut world = String::from("area area1\n");
    for i in 0..9 {
        world.push_str(&format!("mission m{i}\nanimal Dodo\nweapon Pistol\n"));
    }
    let mut m = open(&world, 0);
    page(&mut m);
    for _ in 0..7 {
        m.input(DOWN);
    }
    assert_eq!(term(&m).mission_row(), 7);
    assert_eq!(m.mission_first(), 3);
    for _ in 0..7 {
        m.input(UP);
    }
    assert_eq!(m.mission_first(), 0);
}

#[test]
fn touch_picks_tabs_rows_and_the_questions_buttons() {
    use menu::missions::{hit, Hit};
    assert_eq!(hit(100.0, 110.0, false), Some(Hit::Tab(false)));
    assert_eq!(hit(300.0, 110.0, false), Some(Hit::Tab(true)));
    assert_eq!(hit(600.0, 170.0, false), Some(Hit::Row(0)));
    assert_eq!(hit(600.0, 170.0 + 94.0, false), Some(Hit::Row(1)));
    assert_eq!(hit(60.0, 670.0, false), Some(Hit::Back));
    // With the question open only its buttons answer.
    assert_eq!(hit(600.0, 170.0, true), None);
    assert_eq!(hit(300.0, 500.0, true), Some(Hit::Unlock));
    assert_eq!(hit(800.0, 500.0, true), Some(Hit::Cancel));
    assert_eq!(hit(300.0, 420.0, true), Some(Hit::Hide));
    let mut m = open(WORLD, 300);
    page(&mut m);
    m.touch(300.0, 110.0);
    assert!(term(&m).mission_hard());
    m.touch(60.0, 670.0);
    assert_eq!(m.page, Page::Title);
    assert_ne!(term_is_open(&m), Screen::Missions);
}

fn term_is_open(m: &Menu) -> Screen {
    m.mission_terminal().map_or(Screen::Main, |t| t.screen)
}

fn pixel(px: &[u8], x: usize, y: usize) -> [u8; 3] {
    let at = (y * ui::WIDTH as usize + x) * 4;
    [px[at], px[at + 1], px[at + 2]]
}

#[test]
fn the_bar_is_empty_until_completed_then_green_and_red_once_failed() {
    let mut m = open(WORLD, 300);
    m.record.missions.complete("e1", 30);
    m.record.missions.fail("e2");
    page(&mut m);
    let (w, h) = (ui::WIDTH as usize, ui::HEIGHT as usize);
    let mut px = vec![0u8; w * h * 4];
    m.draw(&mut ui::Canvas::new(&mut px, w, w, h), Surface::Tv);
    // Row 0 (completed) and row 1 (failed): the bar is 14 units above each row's foot.
    assert_eq!(pixel(&px, 700, 234), [0x33, 0xcc, 0x55]);
    assert_eq!(pixel(&px, 700, 234 + 94), [0xdd, 0x33, 0x33]);
    // A mission not tried: the bar's well, neither colour.
    let mut fresh = open(WORLD, 300);
    page(&mut fresh);
    let mut px = vec![0u8; w * h * 4];
    fresh.draw(&mut ui::Canvas::new(&mut px, w, w, h), Surface::Tv);
    let empty = pixel(&px, 700, 234);
    assert!(
        empty != [0x33, 0xcc, 0x55] && empty != [0xdd, 0x33, 0x33],
        "{empty:?}"
    );
}

#[test]
fn the_unlock_question_draws() {
    let mut m = open(WORLD, 300);
    m.record.missions.complete("e1", 30);
    m.record.missions.complete("e2", 40);
    page(&mut m);
    m.input(RIGHT);
    m.input(A);
    assert!(term(&m).unlock_ask().is_some());
    let (w, h) = (ui::WIDTH as usize, ui::HEIGHT as usize);
    for surface in [Surface::Tv, Surface::GamePad] {
        let mut px = vec![0u8; w * h * 4];
        m.draw(&mut ui::Canvas::new(&mut px, w, w, h), surface);
        assert!(px.iter().any(|&b| b != 0));
    }
}

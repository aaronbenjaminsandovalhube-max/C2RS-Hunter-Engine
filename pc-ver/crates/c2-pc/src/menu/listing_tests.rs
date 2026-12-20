//! Hide, don't strike, on the original hunt setup (both layouts) and the
//! plain terminal's setup tabs, over a made-up game. The shared rules are
//! tested in `c2-core` (`dhc::tests::listing`); this drives a real [`Menu`],
//! so it needs a GPU adapter.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::*;

/// Names the scratch folder in the child process of the test below.
const CHILD: &str = "C2_TEST_MENU_LISTING";

/// Menu order (so item indices): Rex, Dodo, Raptor, then `Filler 00`..;
/// listed cheapest first. AREA1 hides the raptor, every even filler and the
/// shotgun, and costs 100; AREA2 hides nothing and issues only the pistol.
fn game(root: &Path) -> PathBuf {
    let huntdat = root.join("game/HUNTDAT");
    std::fs::create_dir_all(huntdat.join("AREAS")).unwrap();
    let animal =
        |n: &str, ai: usize, p: i32| format!("{{\n name = '{n}'\n ai = {ai}\n price = {p}\n}}\n");
    let mut characters = animal("Rex", 10, 90) + &animal("Dodo", 11, 1) + &animal("Raptor", 12, 50);
    for i in 0..20 {
        characters += &animal(&format!("Filler {i:02}"), 13 + i, 100 + i as i32);
    }
    let res = format!(
        "weapons {{\n{{\n name = 'Pistol'\n price = 10\n}}\n{{\n name = 'Shotgun'\n price = 40\n}}\n\
         {{\n name = 'Rifle'\n price = 60\n}}\n}}\ncharacters {{\n{characters}}}\n\
         prices {{\n area = 100\n area = 0\n}}\n"
    );
    std::fs::write(huntdat.join("_RES.TXT"), res).unwrap();
    let mut dhc = String::from("island area1\nhide animal Raptor\nhide weapon Shotgun\n");
    for i in (0..20).step_by(2) {
        dhc += &format!("hide animal Filler {i:02}\n");
    }
    dhc += "island area2\nweapon Pistol\n";
    std::fs::write(huntdat.join("_DHC.TXT"), dhc).unwrap();
    for area in ["AREA1.MAP", "AREA2.MAP"] {
        std::fs::write(huntdat.join("AREAS").join(area), []).unwrap();
    }
    root.join("game")
}

const REX: usize = 0;
const DODO: usize = 1;
const RAPTOR: usize = 2;
const PISTOL: usize = 0;
const SHOTGUN: usize = 1;
const RIFLE: usize = 2;

/// The user data folder is process-wide, so the menu runs in a child process
/// whose data folder is a scratch one.
#[test]
#[ignore = "requires an available wgpu adapter"]
fn the_original_menus_and_the_terminal_leave_hidden_items_out() {
    if let Some(root) = std::env::var_os(CHILD) {
        child(Path::new(&root)).unwrap();
        std::fs::write(Path::new(&root).join("child-ran"), []).unwrap();
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-menu-listing")
        .join(std::process::id().to_string());
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (_, module) = module_path!().split_once("::").unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--include-ignored"])
        .arg(format!(
            "{module}::the_original_menus_and_the_terminal_leave_hidden_items_out"
        ))
        .env(CHILD, &root)
        .env("XDG_DATA_HOME", root.join("user"))
        .env("APPDATA", root.join("user"))
        .env("HOME", root.join("user"))
        .status()
        .unwrap();
    assert!(status.success());
    assert!(
        root.join("child-ran").exists(),
        "the child test did not run"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

fn child(root: &Path) -> anyhow::Result<()> {
    let (gpu, _target) = Gpu::offscreen((800, 600))?;
    let mut m = Menu::new(&gpu, &game(root), None)?;
    m.name = "Listing".into();
    m.accept_waiver();
    m.pc.remember_hunt = 0;
    m.pc.dhc_terminal = 0;
    m.pc.dhc_advanced = 0;
    m.pc.all_huntable = 0;
    m.offer_animals();
    original(&mut m);
    prices(&mut m);
    leftovers(&mut m);
    mobile_layout(&mut m, &gpu);
    terminal(&mut m);
    Ok(())
}

fn fresh(m: &mut Menu, score: i32, area: usize) {
    if let Some(s) = m.me_mut() {
        s.score = score;
    }
    m.choice = Choice {
        time: 1,
        ..Default::default()
    };
    m.open_setup();
    m.pick(0, area);
    assert_eq!(m.choice.area, area);
}

/// The cursor on row `row` (of those on screen) of list `col`.
fn point(m: &mut Menu, col: usize, row: usize) {
    let r = m.columns[col].rect;
    m.cursor = Some((r.0 + 10.0, r.1 + 6.0 + row as f32 * ROW_H + 1.0));
}

fn click() -> Input {
    let mut input = Input::default();
    input.clicked = true;
    input
}

fn original(m: &mut Menu) {
    fresh(m, 10_000, 1);
    assert_eq!(&m.listed(1)[..3], [DODO, RAPTOR, REX]);
    // Restricted by an island list: still listed.
    assert_eq!(m.listed(2), [PISTOL, SHOTGUN, RIFLE]);
    // Scrolled to the end of the long list, then to the map that hides half.
    for _ in 0..40 {
        m.scroll_list(1, 1);
    }
    let rows = m.columns[1].visible();
    assert_eq!(m.columns[1].scroll, 23 - rows);
    m.pick(0, 0);
    assert_eq!(m.listed(1).len(), 12);
    assert_eq!(m.columns[1].scroll, 12usize.saturating_sub(rows));
    assert_eq!(m.listed(2), [PISTOL, RIFLE]);
    m.columns[1].scroll = 0;
    // The second row is the rex: the raptor takes none.
    point(m, 1, 1);
    assert_eq!(m.row_at(1), Some(REX));
    m.update_setup(&click(), 0);
    assert_eq!(m.choice.dinos.iter().collect::<Vec<_>>(), [REX]);
    point(m, 2, 1);
    assert_eq!(m.row_at(2), Some(RIFLE));
    point(m, 2, 2);
    assert_eq!(m.row_at(2), None, "no third row");
    // A hidden item can't be picked even when asked for.
    m.pick(1, RAPTOR);
    m.pick(2, SHOTGUN);
    assert!(!m.choice.dinos.has(RAPTOR) && m.choice.weapons.is_empty());
    let mut out = Vec::new();
    m.draw_setup(&mut out, 0);
    assert!(!out.is_empty());
}

fn prices(m: &mut Menu) {
    // The raptor (50) and the shotgun (40) are dropped on the way to AREA1,
    // so their 90 points help pay its 100.
    fresh(m, 110, 1);
    m.pick(1, RAPTOR);
    m.pick(2, SHOTGUN);
    // AREA2 issues only the pistol, so the shotgun is refused there.
    assert!(m.choice.weapons.is_empty());
    m.pick(2, PISTOL);
    assert_eq!(m.remaining(), 50);
    assert_eq!(m.hidden_cost(0), 50);
    m.pick(0, 0);
    assert_eq!((m.choice.area, m.remaining()), (0, 0));
    assert!(m.choice.dinos.is_empty());
    assert_eq!(m.choice.weapons, Bits::bit(PISTOL));
    // Refused, nothing is dropped.
    fresh(m, 60, 1);
    m.pick(1, RAPTOR);
    m.pick(2, PISTOL);
    m.pick(0, 0);
    assert_eq!(m.choice.area, 1);
    assert!(m.choice.dinos.has(RAPTOR));
}

fn leftovers(m: &mut Menu) {
    // A survival leaves its weapon in the choice; the hunt setup drops what
    // the area hides.
    fresh(m, 1000, 0);
    m.choice.survival = Some(SurvivalKind::Modded);
    m.choice.weapons = Bits::bit(SHOTGUN);
    assert_eq!(
        m.listed(2),
        [PISTOL, SHOTGUN, RIFLE],
        "a survival hides none"
    );
    m.open_setup();
    assert_eq!((m.choice.survival, m.choice.weapons), (None, Bits::NONE));
    // A remembered hunt on the area, kept before the area hid its picks.
    fresh(m, 150, 0);
    m.pc.remember_hunt = 1;
    m.choice.dinos = Bits::bit(DODO);
    m.choice.dinos.set(RAPTOR);
    m.choice.weapons = Bits::bit(PISTOL) | Bits::bit(SHOTGUN);
    m.remember_hunt();
    m.choice = Choice::default();
    m.recall_hunt();
    m.pc.remember_hunt = 0;
    // With the hidden picks counted the account would not cover the rest.
    assert_eq!(m.choice.dinos.iter().collect::<Vec<_>>(), [DODO]);
    assert_eq!(m.choice.weapons, Bits::bit(PISTOL));
    assert_eq!(m.remaining(), 150 - 100 - 1 - 10);
}

fn mobile_layout(m: &mut Menu, gpu: &Gpu) {
    fresh(m, 10_000, 0);
    m.mobile = Some(mobile::Art::new(&mut m.hud, gpu));
    for (page, col) in [(1, 1), (2, 2)] {
        m.mobile_page = page;
        let cells = m.mobile_cells();
        let items: Vec<usize> = cells.iter().map(|c| c.0).collect();
        assert_eq!(items, m.listed(col));
        // Tapping the second hexagon picks the item drawn there.
        let (i, x, y, ..) = cells[1];
        m.cursor = Some((x, y));
        m.update_mobile(&click());
        assert!(m.picked_mask(col).has(i), "page {page}");
        assert!(!m.hides(col, i));
        let mut out = Vec::new();
        m.draw_mobile(&mut out);
        assert!(!out.is_empty());
    }
    m.mobile = None;
    m.mobile_page = 0;
}

fn terminal(m: &mut Menu) {
    fresh(m, 10_000, 0);
    m.pc.dhc_terminal = 1;
    let mut v = m.build_terminal(false);
    v.term.act(c2_core::dhc::terminal::Action::Confirm);
    v.term.act(c2_core::dhc::terminal::Action::Tab(
        c2_core::dhc::Tab::Targets,
    ));
    let shown = v.term.listed(c2_core::dhc::Tab::Targets);
    m.term = Some(v);
    m.screen = Screen::Terminal;
    let rows: Vec<usize> = m
        .terminal_hits()
        .into_iter()
        .filter_map(|(_, h)| match h {
            terminal::Hit::Row(i) => Some(i),
            _ => None,
        })
        .collect();
    assert_eq!(rows, shown[..rows.len()]);
    // The raptor (terminal row 1) has no pointer target.
    assert_eq!(&rows[..2], [0, 2]);
    let mut out = Vec::new();
    m.draw_terminal(&mut out);
    assert!(!out.is_empty());
    // A map that hides everything on a tab draws an empty list.
    for c in &mut m.dhc.as_mut().into_iter().flat_map(|d| &mut d.islands) {
        c.hidden_weapons = vec!["Pistol".into(), "Shotgun".into(), "Rifle".into()];
    }
    let mut v = m.build_terminal(false);
    v.term.act(c2_core::dhc::terminal::Action::Confirm);
    v.term
        .act(c2_core::dhc::terminal::Action::Tab(c2_core::dhc::Tab::Arms));
    assert!(v.term.listed(c2_core::dhc::Tab::Arms).is_empty());
    m.term = Some(v);
    out.clear();
    m.draw_terminal(&mut out);
    assert!(!out.is_empty());
}

const WIDE_CHILD: &str = "C2_TEST_MENU_WIDE_WEAPONS";

/// A game with 700 weapons and one animal, free of charge.
fn wide_game(root: &Path) -> PathBuf {
    let huntdat = root.join("game/HUNTDAT");
    std::fs::create_dir_all(huntdat.join("AREAS")).unwrap();
    let mut res = String::from("weapons {\n");
    for i in 0..700 {
        res += &format!("{{\n name = 'Gun {i:03}'\n price = 0\n}}\n");
    }
    res +=
        "}\ncharacters {\n{\n name = 'Rex'\n ai = 10\n price = 0\n}\n}\nprices {\n area = 0\n}\n";
    std::fs::write(huntdat.join("_RES.TXT"), res).unwrap();
    std::fs::write(huntdat.join("AREAS/AREA1.MAP"), []).unwrap();
    root.join("game")
}

/// Weapons 200 and 600 are picked, dropped and recalled like any other.
#[test]
#[ignore = "requires an available wgpu adapter"]
fn weapons_past_127_pick_drop_and_survive_a_recall() {
    if let Some(root) = std::env::var_os(WIDE_CHILD) {
        let (gpu, _target) = Gpu::offscreen((800, 600)).unwrap();
        let mut m = Menu::new(&gpu, &wide_game(Path::new(&root)), None).unwrap();
        m.name = "Wide".into();
        m.accept_waiver();
        m.pc.remember_hunt = 1;
        m.pc.all_huntable = 0;
        m.offer_animals();
        fresh(&mut m, 1000, 0);
        for w in [200, 600] {
            m.pick(2, w);
            assert!(m.choice.weapons.has(w), "weapon {w} picked");
        }
        m.pick(2, 200);
        assert!(!m.choice.weapons.has(200) && m.choice.weapons.has(600));
        m.pick(2, 200);
        m.pick(0, 0);
        m.pick(1, 0);
        m.remember_hunt();
        m.choice = Choice::default();
        m.recall_hunt();
        assert_eq!(m.choice.weapons.iter().collect::<Vec<_>>(), [200, 600]);
        std::fs::write(Path::new(&root).join("child-ran"), []).unwrap();
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-menu-wide")
        .join(std::process::id().to_string());
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let (_, module) = module_path!().split_once("::").unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--include-ignored"])
        .arg(format!(
            "{module}::weapons_past_127_pick_drop_and_survive_a_recall"
        ))
        .env(WIDE_CHILD, &root)
        .env("XDG_DATA_HOME", root.join("user"))
        .env("APPDATA", root.join("user"))
        .env("HOME", root.join("user"))
        .status()
        .unwrap();
    assert!(status.success());
    assert!(
        root.join("child-ran").exists(),
        "the child test did not run"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

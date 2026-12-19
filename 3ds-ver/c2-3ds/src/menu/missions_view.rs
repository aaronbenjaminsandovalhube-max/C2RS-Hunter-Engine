//! The 3DS Missions tab's logic and places: which missions it lists, each
//! row's bar and lock, what an unlock asks and whether it is refused, and
//! where each button sits on the bottom screen. The rules are
//! `c2_core::dhc::missions` (the same account and records as PC and
//! Android); this adds only what the list and its taps need.
//! Pure (no GPU, no pack), so `c2-cook` runs its tests on the host.

use c2_core::dhc::missions::{Lock, Missions, State};
use c2_core::dhc::Catalog;
use c2_formats::mission::Mission;

/// The bar of a row: empty until completed, then green; red once tried
/// and failed (and not yet completed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    Empty,
    Green,
    Red,
}

/// One listed mission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowView {
    /// Index into [`Missions::list`].
    pub index: usize,
    pub title: String,
    /// The allowed guns and equipment, one line.
    pub gear: String,
    pub bar: Bar,
    pub lock: Option<Lock>,
    /// Points still to pay to open it (0: open).
    pub cost: i32,
    pub done: bool,
    /// Best time, seconds; 0: none.
    pub best: u32,
}

/// The pack's missions the 3DS lists: those in its `_WORLD.TXT` (the
/// cooker already left out what the console cannot hold) whose map,
/// animals and weapons the menu's lists have.
pub fn load(world: Option<&[u8]>, cat: &Catalog) -> Missions {
    let mut m = world
        .map(|b| Missions::from_world(&c2_formats::world::World::parse(b)))
        .unwrap_or_default();
    m.retain_playable(cat);
    m
}

/// The allowed guns and equipment of `m`: `Rifle, Shotgun + Camo`.
pub fn gear_line(m: &Mission) -> String {
    let join = |v: &[String]| {
        v.iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (guns, kit) = (join(&m.weapons), join(&m.equipment));
    match (guns.is_empty(), kit.is_empty()) {
        (_, true) => guns,
        (true, false) => kit,
        _ => format!("{guns} + {kit}"),
    }
}

/// The rows of the easy (`hard` false) or hard tab, in order.
pub fn rows(missions: &Missions, state: &State, cat: &Catalog, hard: bool) -> Vec<RowView> {
    missions
        .tier(hard)
        .into_iter()
        .map(|index| {
            let m = &missions.list[index].mission;
            let rec = state.record(&m.id);
            let done = rec.is_some_and(|r| r.done);
            let failed = rec.is_some_and(|r| r.failed);
            RowView {
                index,
                title: m.label().into(),
                gear: gear_line(m),
                bar: match (done, failed) {
                    (true, _) => Bar::Green,
                    (false, true) => Bar::Red,
                    _ => Bar::Empty,
                },
                lock: missions.lock(index, state),
                cost: missions.to_pay(index, cat, state),
                done,
                best: rec.map_or(0, |r| r.best),
            }
        })
        .collect()
}

/// What tapping a row that is not locked does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unlock {
    /// Open: the hunt starts.
    Play,
    /// Not enough points for the price.
    Funds,
    /// Paying would leave less than the floor (the cheapest map, dinosaur
    /// and gun together).
    Floor(i32),
    /// Ask first (the warning), then pay `cost`.
    Warn(i32),
    /// The hunter hid the warning: pay `cost` now.
    Pay(i32),
}

/// What a tap on `row` does for an account of `score` points.
pub fn unlock(row: &RowView, cat: &Catalog, state: &State, score: i32) -> Unlock {
    if row.cost <= 0 {
        return Unlock::Play;
    }
    let floor = Missions::spending_floor(cat);
    if score < row.cost {
        Unlock::Funds
    } else if score - row.cost < floor {
        Unlock::Floor(floor)
    } else if state.hide_warning {
        Unlock::Pay(row.cost)
    } else {
        Unlock::Warn(row.cost)
    }
}

/// The text of the warning before an unlock is paid.
pub const WARNING: &str = c2_core::dhc::terminal::UNLOCK_WARNING;

/// `s` broken into lines of at most `n` characters, at spaces.
pub fn wrap(s: &str, n: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for w in s.split_whitespace() {
        if !cur.is_empty() && cur.len() + 1 + w.len() > n {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(&w.chars().take(n).collect::<String>());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

// The bottom screen.
pub const TAB_EASY: [f32; 4] = [8.0, 20.0, 150.0, 20.0];
pub const TAB_HARD: [f32; 4] = [162.0, 20.0, 150.0, 20.0];
pub const ROW_TOP: f32 = 44.0;
pub const ROW_H: f32 = 38.0;
pub const VISIBLE: usize = 4;
pub const BACK: [f32; 4] = [4.0, 212.0, 76.0, 24.0];
pub const UP: [f32; 4] = [100.0, 212.0, 56.0, 24.0];
pub const DOWN: [f32; 4] = [164.0, 212.0, 56.0, 24.0];
/// The message line above the bar.
pub const MESSAGE_Y: f32 = 198.0;
/// The unlock dialog: its box, the checkbox, and the two buttons.
pub const DIALOG: [f32; 4] = [12.0, 36.0, 296.0, 156.0];
pub const HIDE_BOX: [f32; 4] = [24.0, 128.0, 272.0, 20.0];
pub const PAY: [f32; 4] = [24.0, 156.0, 130.0, 26.0];
pub const CANCEL: [f32; 4] = [166.0, 156.0, 130.0, 26.0];
/// Characters a warning line holds inside the dialog.
pub const DIALOG_CHARS: usize = 32;

/// Row `slot` (0..[`VISIBLE`]) of the visible page.
pub fn row_rect(slot: usize) -> [f32; 4] {
    [8.0, ROW_TOP + slot as f32 * ROW_H, 304.0, ROW_H - 3.0]
}

/// The first row shown when `focus` is the focused one and `top` the
/// first shown before: the page scrolls just enough to keep it in view.
pub fn scroll(top: usize, focus: usize, len: usize) -> usize {
    let top = if focus < top {
        focus
    } else if focus >= top + VISIBLE {
        focus + 1 - VISIBLE
    } else {
        top
    };
    top.min(len.saturating_sub(VISIBLE))
}

/// A tap on the list screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Tab(bool),
    /// The row at this visible slot.
    Row(usize),
    Up,
    Down,
    Back,
}

fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}

/// What a tap at (x, y) lands on; `shown` rows are on the page.
pub fn hit(shown: usize, x: f32, y: f32) -> Option<Tap> {
    if inside(TAB_EASY, x, y) {
        return Some(Tap::Tab(false));
    }
    if inside(TAB_HARD, x, y) {
        return Some(Tap::Tab(true));
    }
    if inside(BACK, x, y) {
        return Some(Tap::Back);
    }
    if inside(UP, x, y) {
        return Some(Tap::Up);
    }
    if inside(DOWN, x, y) {
        return Some(Tap::Down);
    }
    (0..shown.min(VISIBLE))
        .find(|&s| inside(row_rect(s), x, y))
        .map(Tap::Row)
}

/// A tap on the unlock dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogTap {
    Hide,
    Pay,
    Cancel,
}

/// What a tap at (x, y) lands on in the dialog; elsewhere cancels.
pub fn dialog_hit(x: f32, y: f32) -> DialogTap {
    if inside(HIDE_BOX, x, y) {
        DialogTap::Hide
    } else if inside(PAY, x, y) {
        DialogTap::Pay
    } else {
        DialogTap::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_core::dhc::Item;
    use c2_formats::mission::{MissionRules, DEFAULT_TIME};

    fn item(name: &str, price: i32) -> Item {
        Item::new(name, price)
    }

    fn cat() -> Catalog {
        Catalog {
            areas: vec![item("Marsh", 10), item("Cliffs", 40)],
            animals: vec![item("Raptor", 20), item("Rex", 90)],
            weapons: vec![item("Rifle", 30), item("Bow", 5)],
            equipment: vec![item("Camo", 15)],
        }
    }

    fn mission(id: &str, hard: bool) -> Mission {
        Mission {
            id: id.into(),
            time: DEFAULT_TIME,
            hard,
            weapons: vec!["Rifle".into()],
            equipment: vec!["Camo".into()],
            ..Mission::default()
        }
    }

    fn missions(list: &[(&str, bool)]) -> Missions {
        Missions {
            rules: MissionRules::default(),
            list: list
                .iter()
                .map(|&(id, hard)| c2_core::dhc::missions::Entry {
                    area: "area1".into(),
                    mission: mission(id, hard),
                    entries: Vec::new(),
                    exits: Vec::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn a_missing_world_lists_nothing() {
        assert!(load(None, &cat()).is_empty());
    }

    #[test]
    fn the_tiers_split_easy_and_hard() {
        let m = missions(&[("a", false), ("b", true), ("c", false)]);
        let st = State::default();
        let easy = rows(&m, &st, &cat(), false);
        let hard = rows(&m, &st, &cat(), true);
        assert_eq!(easy.iter().map(|r| r.index).collect::<Vec<_>>(), vec![0, 2]);
        assert_eq!(hard.iter().map(|r| r.index).collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn the_bar_is_empty_green_or_red() {
        let m = missions(&[("a", false), ("b", false), ("c", false), ("d", false)]);
        let mut st = State::default();
        st.complete("a", 90);
        st.fail("b");
        // Completed after failing: green.
        st.fail("c");
        st.complete("c", 70);
        let bars: Vec<Bar> = rows(&m, &st, &cat(), false).iter().map(|r| r.bar).collect();
        assert_eq!(bars, [Bar::Green, Bar::Red, Bar::Green, Bar::Empty]);
    }

    #[test]
    fn the_gear_line_lists_guns_then_equipment() {
        let mut m = mission("a", false);
        m.weapons = vec!["Rifle".into(), " Bow ".into()];
        assert_eq!(gear_line(&m), "Rifle, Bow + Camo");
        m.equipment.clear();
        assert_eq!(gear_line(&m), "Rifle, Bow");
        m.weapons.clear();
        m.equipment = vec!["Camo".into()];
        assert_eq!(gear_line(&m), "Camo");
    }

    #[test]
    fn easy_rows_are_free_and_hard_rows_cost_until_unlocked() {
        let m = missions(&[("a", false), ("h", true)]);
        let mut st = State::default();
        st.complete("a", 60);
        assert_eq!(rows(&m, &st, &cat(), false)[0].cost, 0);
        let hard = &rows(&m, &st, &cat(), true)[0];
        // The flat price plus the locked Rifle (30) and Camo (15).
        assert_eq!(hard.cost, m.rules.hard_cost as i32 + 45);
        st.unlock("h");
        assert_eq!(rows(&m, &st, &cat(), true)[0].cost, 0);
        // A failed attempt costs nothing either way.
        st.fail("h");
        let r = &rows(&m, &st, &cat(), true)[0];
        assert_eq!((r.cost, r.bar), (0, Bar::Red));
    }

    #[test]
    fn hard_waits_for_the_easy_ones() {
        let m = missions(&[("a", false), ("h", true)]);
        let mut st = State::default();
        assert_eq!(rows(&m, &st, &cat(), true)[0].lock, Some(Lock::EasyFirst));
        st.complete("a", 60);
        assert_eq!(rows(&m, &st, &cat(), true)[0].lock, None);
    }

    #[test]
    fn the_floor_is_the_cheapest_map_dinosaur_and_gun() {
        assert_eq!(Missions::spending_floor(&cat()), 10 + 20 + 5);
    }

    #[test]
    fn an_unlock_is_refused_below_the_floor_and_warns_once() {
        let m = missions(&[("a", false), ("h", true)]);
        let mut st = State::default();
        st.complete("a", 60);
        let cost = rows(&m, &st, &cat(), true)[0].cost;
        let row = rows(&m, &st, &cat(), true).remove(0);
        let floor = 35;
        assert_eq!(unlock(&row, &cat(), &st, cost - 1), Unlock::Funds);
        assert_eq!(
            unlock(&row, &cat(), &st, cost + floor - 1),
            Unlock::Floor(floor)
        );
        assert_eq!(unlock(&row, &cat(), &st, cost + floor), Unlock::Warn(cost));
        st.hide_warning = true;
        assert_eq!(unlock(&row, &cat(), &st, cost + floor), Unlock::Pay(cost));
        // The hidden warning never skips the floor.
        assert_eq!(
            unlock(&row, &cat(), &st, cost + floor - 1),
            Unlock::Floor(floor)
        );
    }

    #[test]
    fn an_open_row_just_plays() {
        let m = missions(&[("a", false)]);
        let st = State::default();
        let row = rows(&m, &st, &cat(), false).remove(0);
        assert_eq!(unlock(&row, &cat(), &st, 0), Unlock::Play);
    }

    #[test]
    fn the_warning_is_the_shared_text() {
        assert!(WARNING.starts_with("Warning, spending points will be a permanent"));
        let lines = wrap(WARNING, DIALOG_CHARS);
        assert!(lines.iter().all(|l| l.len() <= DIALOG_CHARS));
        assert_eq!(lines.join(" "), WARNING);
    }

    #[test]
    fn the_list_scrolls_to_keep_the_focus_in_view() {
        assert_eq!(scroll(0, 3, 10), 0);
        assert_eq!(scroll(0, 4, 10), 1);
        assert_eq!(scroll(5, 2, 10), 2);
        assert_eq!(scroll(9, 9, 10), 6);
        assert_eq!(scroll(3, 0, 2), 0);
    }

    #[test]
    fn taps_hit_what_is_drawn() {
        for s in 0..VISIBLE {
            let r = row_rect(s);
            assert_eq!(hit(VISIBLE, r[0] + 1.0, r[1] + 1.0), Some(Tap::Row(s)));
        }
        // Only the rows shown answer.
        let r = row_rect(2);
        assert_eq!(hit(2, r[0] + 1.0, r[1] + 1.0), None);
        assert_eq!(hit(4, 10.0, 25.0), Some(Tap::Tab(false)));
        assert_eq!(hit(4, 200.0, 25.0), Some(Tap::Tab(true)));
        assert_eq!(hit(4, 10.0, 220.0), Some(Tap::Back));
        assert_eq!(hit(4, 110.0, 220.0), Some(Tap::Up));
        assert_eq!(hit(4, 170.0, 220.0), Some(Tap::Down));
        // The last row ends above the message line, which ends above the bar.
        assert!(row_rect(VISIBLE - 1)[1] + row_rect(0)[3] <= MESSAGE_Y);
    }

    #[test]
    fn the_dialog_answers_each_button() {
        assert_eq!(dialog_hit(30.0, 135.0), DialogTap::Hide);
        assert_eq!(dialog_hit(30.0, 160.0), DialogTap::Pay);
        assert_eq!(dialog_hit(170.0, 160.0), DialogTap::Cancel);
        assert_eq!(dialog_hit(2.0, 2.0), DialogTap::Cancel);
        // The dialog holds its buttons.
        for r in [HIDE_BOX, PAY, CANCEL] {
            assert!(r[0] >= DIALOG[0] && r[0] + r[2] <= DIALOG[0] + DIALOG[2]);
            assert!(r[1] >= DIALOG[1] && r[1] + r[3] <= DIALOG[1] + DIALOG[3]);
        }
    }
}

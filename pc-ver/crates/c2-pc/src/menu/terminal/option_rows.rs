//! Which rows each tab of the terminal's options shows, and where. The
//! normal sizes have four tabs whose rows all show; the compact sizes split
//! GAME into HUNT and GAME and show eight rows of a tab at a time, in one
//! column.

use super::geom::Geom;
use super::*;

/// A tab of the options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::menu) enum OptTab {
    /// Compact only: the rows about what a hunt has in it.
    Hunt,
    Game,
    Video,
    Controls,
    Dhc,
}

impl OptTab {
    pub(super) fn title(self) -> &'static str {
        match self {
            OptTab::Hunt => "HUNT",
            OptTab::Game => "GAME",
            OptTab::Video => "VIDEO",
            OptTab::Controls => "CONTROLS",
            OptTab::Dhc => "DHC OS",
        }
    }
}

/// The tabs, in order (`Menu::term_opt_tab` indexes them).
pub(super) fn tabs(compact: bool) -> &'static [OptTab] {
    use OptTab::*;
    if compact {
        &[Hunt, Game, Video, Controls, Dhc]
    } else {
        &[Game, Video, Controls, Dhc]
    }
}

/// Tab index `i` of the other sizes' tabs, in the sizes `compact` says.
pub(super) fn tab_in(i: usize, compact: bool) -> usize {
    if compact {
        i + 1
    } else {
        i.saturating_sub(1)
    }
}

/// Whether game row `name` is about what a hunt has in it (the compact
/// HUNT tab's).
fn is_hunt_row(name: &str) -> bool {
    matches!(
        name,
        "Aggressiveness"
            | "Density"
            | "All dinos huntable"
            | "Allow all dinos to be trophies"
            | "Total number of secret dinos on map"
            | "Dynamic time"
            | "Pitch black night"
            | "Multi ammo"
            | "Advanced observer mode"
            | "Hardcore survival"
    )
}

/// An option row's label (none: the trophies' row).
pub(super) fn label_of(o: &Opt) -> Option<&'static str> {
    match o {
        Opt::Slider(n, _)
        | Opt::Toggle(n, _, _)
        | Opt::PcSlider(n, _)
        | Opt::PcToggle(n, _)
        | Opt::Header(n) => Some(n),
        Opt::ClearTrophies | Opt::GetFromPc | Opt::Benchmark(_) => None,
    }
}

/// One row of a tab.
#[derive(Debug, Clone, Copy)]
pub(in crate::menu) enum Item {
    Row(Opt),
    /// A key binding, by its index in `ACTIONS`, or while the controller is
    /// listed, in `c2_pad::Action::ALL`.
    Key(usize),
}

/// A row and where it is (none: scrolled out of view).
#[derive(Debug, Clone, Copy)]
pub(in crate::menu) struct Placed {
    pub item: Item,
    pub rect: Option<Rect>,
}

/// A row's height in the normal sizes: the two labelled sliders take two
/// lines.
fn row_height(o: &Opt) -> f32 {
    match o {
        Opt::PcSlider("Total number of secret dinos on map", _) => 38.0,
        _ => ROW,
    }
}

/// A normal row's height (the original's key rows' 20, so GAME fits one
/// column).
pub(super) const ROW: f32 = 20.0;

/// Stacks `opts` down column `col` from its top.
fn stack(opts: &[Opt], col: Rect) -> Vec<Placed> {
    let mut y = col.1;
    opts.iter()
        .map(|o| {
            let h = row_height(o);
            let r = (col.0, y, col.2, h);
            y += h;
            Placed {
                item: Item::Row(*o),
                rect: Some(r),
            }
        })
        .collect()
}

/// The DHC OS rows (`dhc`: true) or the others of the game's, in a Play
/// Vanilla session (`classic`) or not; `in_hunt`: the settings over a hunt.
pub(super) fn game_rows(pc: &PcSettings, dhc: bool, classic: bool, in_hunt: bool) -> Vec<Opt> {
    let mut rows: Vec<Opt> = option_scroll::shown_in(&GAME_OPTS, pc, classic, in_hunt)
        .into_iter()
        .filter(|o| match o {
            Opt::PcToggle(n, _) | Opt::PcSlider(n, _) if is_control_row(n) => false,
            Opt::PcToggle(n, _) | Opt::PcSlider(n, _) => is_dhc_row(n) == dhc,
            _ => !dhc,
        })
        .collect();
    // The terminal's own row, which the original screen has no use for. On
    // Android the screen chooses the sizes unless it is on.
    if dhc && !classic {
        rows.push(LARGE_MENU);
    }
    // The Video tab is full: the benchmark's rows go with the terminal's.
    if dhc && !classic {
        rows.extend(
            option_scroll::shown_in(&VIDEO_OPTS, pc, classic, in_hunt)
                .into_iter()
                .filter(is_benchmark_row),
        );
    }
    rows
}

/// The benchmark's heading and rows (end of the Video list).
fn is_benchmark_row(o: &Opt) -> bool {
    matches!(o, Opt::Benchmark(_)) || matches!(o, Opt::Header(n) if *n == BENCHMARK)
}

/// Whether game row `name` is about how the hunter is controlled (the
/// touch rows, the gun's handling): shown on CONTROLS, not GAME, whose one
/// column is full.
fn is_control_row(name: &str) -> bool {
    crate::settings_touch::is_row(name)
        || matches!(
            name,
            "Fire reloads when empty" | "Pause weapon / call pickers" | "Map puts the gun away"
        )
}

/// The mouse rows and the control rows of the game's: the CONTROLS tab's
/// second column.
fn pointer_rows(pc: &PcSettings, classic: bool, in_hunt: bool) -> Vec<Opt> {
    let touch = option_scroll::shown_in(&GAME_OPTS, pc, classic, in_hunt)
        .into_iter()
        .filter(|o| label_of(o).is_some_and(is_control_row));
    MOUSE_OPTS.into_iter().chain(touch).collect()
}

/// Tab `tab`'s rows with their places. `first`: the compact tab's first row
/// shown.
pub(super) fn rows(
    g: Geom,
    tab: usize,
    pc: &PcSettings,
    (classic, in_hunt): (bool, bool),
    first: usize,
) -> Vec<Placed> {
    let list = tabs(g.compact);
    let tab = list[tab.min(list.len() - 1)];
    let video = || {
        let mut v = option_scroll::shown_in(&VIDEO_OPTS, pc, classic, in_hunt);
        v.retain(|o| !is_benchmark_row(o));
        v
    };
    let count = control_count(pc);
    // The Controls row, then the keys or buttons.
    let keys = std::iter::once(Item::Row(CONTROLS_MODE)).chain((0..count).map(Item::Key));
    if !g.compact {
        return match tab {
            OptTab::Game | OptTab::Hunt => {
                stack(&game_rows(pc, false, classic, in_hunt), g.opt_wide())
            }
            OptTab::Video => stack(&video(), g.opt_wide()),
            OptTab::Dhc => stack(&game_rows(pc, true, classic, in_hunt), g.opt_wide()),
            OptTab::Controls => {
                let cols = g.opt_cols();
                let c = cols[0];
                // Closer together as more keys are listed, so all of them
                // end above the help line.
                let row = (456.0 / (count + 1) as f32).floor().min(ROW);
                keys.enumerate()
                    .map(|(i, item)| Placed {
                        item,
                        rect: Some((c.0, c.1 + i as f32 * row, c.2, row)),
                    })
                    .chain(stack(&pointer_rows(pc, classic, in_hunt), cols[1]))
                    .collect()
            }
        };
    }
    let game = |hunt: bool| -> Vec<Item> {
        game_rows(pc, false, classic, in_hunt)
            .into_iter()
            .filter(|o| label_of(o).is_some_and(is_hunt_row) == hunt)
            .map(Item::Row)
            .collect()
    };
    let items: Vec<Item> = match tab {
        OptTab::Hunt => game(true),
        OptTab::Game => game(false),
        OptTab::Video => video().into_iter().map(Item::Row).collect(),
        OptTab::Dhc => game_rows(pc, true, classic, in_hunt)
            .into_iter()
            .map(Item::Row)
            .collect(),
        OptTab::Controls => pointer_rows(pc, classic, in_hunt)
            .into_iter()
            .map(Item::Row)
            .chain(keys)
            .collect(),
    };
    let col = g.opt_wide();
    items
        .into_iter()
        .enumerate()
        .map(|(i, item)| Placed {
            item,
            rect: i
                .checked_sub(first)
                .filter(|&k| k < g.opt_rows())
                .map(|k| (col.0, col.1 + k as f32 * g.opt_row(), col.2, g.opt_row())),
        })
        .collect()
}

/// The first row to show so that row `at` of `items` shows, from `first`:
/// a heading just above comes with it.
pub(super) fn show_row(items: &[Placed], first: usize, at: usize, visible: usize) -> usize {
    let mut first = first.clamp((at + 1).saturating_sub(visible), at);
    let heading = |i: usize| {
        matches!(
            items.get(i).map(|p| p.item),
            Some(Item::Row(Opt::Header(_)))
        )
    };
    if first == at && at > 0 && heading(at - 1) {
        first -= 1;
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(o: &Opt) -> &'static str {
        label_of(o).unwrap_or("clear trophies")
    }

    /// DHC OS on (the terminal's look), so every row shows.
    fn dhc_on() -> PcSettings {
        PcSettings {
            dhc_terminal: 1,
            ..PcSettings::default()
        }
    }

    /// Every row of every tab, scrolled through, in the sizes of `g`.
    fn all(g: Geom, tab: usize, pc: &PcSettings, classic: bool) -> Vec<Placed> {
        let n = rows(g, tab, pc, (classic, false), 0).len();
        let mut out = rows(g, tab, pc, (classic, false), 0);
        for (i, p) in out.iter_mut().enumerate() {
            if p.rect.is_none() {
                let first = (i + 1).saturating_sub(g.opt_rows()).min(n);
                p.rect = rows(g, tab, pc, (classic, false), first)[i].rect;
            }
        }
        out
    }

    /// Every option and key shows on exactly one tab, inside the panel,
    /// with no rows overlapping and none under the help line.
    #[test]
    fn tabs_show_every_row_once_inside_the_panel() {
        for win in [800.0, 1600.0, 2400.0] {
            check_layout(Geom::for_width(win));
            check_layout(Geom::for_width(win).sized(true));
        }
    }

    fn check_layout(g: Geom) {
        let pc = dhc_on();
        let panel = g.opt_panel();
        // The normal sizes keep a help line inside the panel.
        let bottom = if g.compact { g.status_y() } else { 546.0 };
        let mut names = Vec::new();
        let mut keys = Vec::new();
        for tab in 0..tabs(g.compact).len() {
            let placed = rows(g, tab, &pc, (false, false), 0);
            let shown: Vec<Rect> = placed.iter().filter_map(|p| p.rect).collect();
            for r in &shown {
                assert!(r.0 >= panel.0 && r.0 + r.2 <= panel.0 + panel.2);
                assert!(r.1 >= panel.1 && r.1 + r.3 <= bottom, "{tab} {r:?}");
                assert!(!g.compact || r.3 >= 56.0);
            }
            for (i, a) in shown.iter().enumerate() {
                for b in &shown[i + 1..] {
                    let apart = a.0 + a.2 <= b.0
                        || b.0 + b.2 <= a.0
                        || a.1 + a.3 <= b.1
                        || b.1 + b.3 <= a.1;
                    assert!(apart, "rows overlap on tab {tab}: {a:?} {b:?}");
                }
            }
            if g.compact {
                assert_eq!(shown.len(), placed.len().min(8));
            } else {
                assert_eq!(shown.len(), placed.len());
            }
            for p in all(g, tab, &pc, false) {
                assert!(p.rect.is_some(), "every row can be scrolled to");
                match p.item {
                    Item::Row(o) => names.push(name(&o)),
                    Item::Key(i) => keys.push(i),
                }
            }
        }
        let mut every: Vec<&str> = option_scroll::shown_in(&GAME_OPTS, &pc, false, false)
            .iter()
            .chain(&option_scroll::shown_in(&VIDEO_OPTS, &pc, false, false))
            .chain(&MOUSE_OPTS)
            .chain([&LARGE_MENU, &CONTROLS_MODE])
            .map(name)
            .collect();
        every.sort_unstable();
        names.sort_unstable();
        assert_eq!(names, every, "each row on exactly one tab");
        assert_eq!(keys, (0..action_count()).collect::<Vec<_>>());
    }

    /// The Controls row switches the list to the controller's buttons.
    #[test]
    fn the_controller_list_takes_the_keys_place() {
        let g = Geom::for_width(800.0);
        let pad = PcSettings {
            pad_controls: 1,
            ..dhc_on()
        };
        for compact in [false, true] {
            let g = g.sized(compact);
            let tab = if compact { 3 } else { 2 };
            let count = |pc: &PcSettings| {
                all(g, tab, pc, false)
                    .iter()
                    .filter(|p| matches!(p.item, Item::Key(_)))
                    .count()
            };
            assert_eq!(count(&pad), c2_pad::Action::ALL.len());
            assert_eq!(count(&dhc_on()), action_count());
        }
        assert_eq!(tab_in(2, true), 3);
        assert_eq!(tab_in(3, false), 2);
        assert_eq!(tab_in(0, false), 0);
    }

    #[test]
    fn a_focused_row_scrolls_into_view_with_its_heading() {
        let g = Geom::for_width(800.0).sized(true);
        let placed = rows(g, 2, &dhc_on(), (false, false), 0);
        let heading = placed
            .iter()
            .position(|p| matches!(p.item, Item::Row(Opt::Header(_))))
            .unwrap_or(0);
        assert_eq!(show_row(&placed, 0, 3, 8), 0);
        assert_eq!(show_row(&placed, 0, 12, 8), 5);
        assert_eq!(show_row(&placed, 15, heading + 1, 8), heading);
    }

    /// The Advanced DHC OS UI's row is on the DHC OS tab while the
    /// terminal is on, and nowhere while it is off.
    #[test]
    fn the_advanced_row_shows_only_with_dhc_os() {
        let g = Geom::for_width(800.0);
        let has = |pc: &PcSettings, tab: usize| {
            rows(g, tab, pc, (false, false), 0)
                .iter()
                .any(|p| matches!(p.item, Item::Row(o) if name(&o) == ADVANCED_DHC_UI))
        };
        let on = dhc_on();
        assert!(has(&on, 3) && !has(&on, 0));
        let off = PcSettings::default();
        assert!((0..4).all(|t| !has(&off, t)));
        assert!(!option_scroll::shown_in(&GAME_OPTS, &off, false, false)
            .iter()
            .any(|o| name(o) == ADVANCED_DHC_UI));
        // Play Vanilla shows no DHC OS rows at all.
        assert!(rows(g, 3, &on, (true, false), 0).is_empty());
    }
}

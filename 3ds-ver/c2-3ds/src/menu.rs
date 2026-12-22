//! The menus, touch-first (the owner's design, after the mobile game).
//!
//! The title: Play, Trophies (the trophy room), Quit, over the original's
//! main menu art. Play walks through three steps on the bottom screen while
//! the top screen sums up the picks:
//!
//! 1. Area: a hexagon grid of the areas (and the trophy room), and the time
//!    of day as sun / sunset / moon.
//! 2. Animals: a hexagon grid of the huntable species (several can be
//!    picked).
//! 3. Weapons and gear: a hexagon grid of both (plus extra ammo, 3DS only),
//!    tranquilizer and observer toggles, then Hunt.
//!
//! Prices, points and what is remembered follow `c2-pc`'s `menu.rs`
//! (`Menu.cpp`): picks can't cost more than the hunter's score; camouflage,
//! radar, cover scent and the tranquilizer are kept in the save.

use c2_core::area::TimeOfDay;
use c2_core::game::SurvivalKind;
use c2_formats::bits::Bits;
use c2_formats::sav::Save;
use c2_vfs::Vfs;

use crate::draw2d::{Canvas, Rgba, WHITE};
use crate::gpu::{Texture, BOTTOM_W};
use crate::hunt::PackInfo;
use crate::rules::{Roam, Rules};

mod bench_picks;
mod dhc_screens;
mod draw;
mod guide;
mod guide_draw;
mod guide_layout;
mod input;
mod item_grid;
mod listing;
mod missions;
mod missions_view;
mod pc_entry;
mod plan;
mod select;
mod settings_ui;
mod setup;
mod terminal;
mod terminal_draw;
mod title_layout;
mod title_page;
mod tranq;

use crate::settings::Settings;
use crate::ui::load;
use item_grid::{by_item, gear_items, Cell, OFF_PAGE};
use plan::{MemKey, Memory, O_SECRET};
pub use terminal::Keys;
use title_layout::TitleButton;

/// Accessories (`EQUIPn.TGA`), in `prices.acces` order. The original's
/// fourth, Double Ammo, isn't offered on the 3DS: the extra ammo gear takes
/// its place and its picture.
const EQUIPMENT: [&str; 3] = ["Camouflage", "Radar", "Cover Scent"];

/// At most this many animals and weapons per hunt: each one's model,
/// textures and sounds are loaded, and an Old 3DS has 64 MiB.
pub const MAX_PICKS: u32 = 3;
/// Time-of-day choices as the original lists them (`dtm=`).
const TIMES: [(TimeOfDay, &str); 3] = [
    (TimeOfDay::Dusk, "Dawn"),
    (TimeOfDay::Day, "Day"),
    (TimeOfDay::Night, "Night"),
];

/// Extra ammo gear (3DS only, the owner's idea): (price, refills, factor
/// on kill scores) for x1, x2, x3.
const EXTRA_AMMO: [(i32, u32, f32); 3] = [(10, 1, 0.95), (50, 2, 0.95), (150, 3, 1.0)];

/// The survival chooser's `i`-th button (more than one survival offered).
fn pick_rect(i: usize) -> [f32; 4] {
    [60.0, 42.0 + 36.0 * i as f32, 200.0, 30.0]
}
/// The hunters list: row `i`.
fn hunter_row(i: usize) -> [f32; 4] {
    [40.0, 8.0 + i as f32 * 30.0, 240.0, 26.0]
}

/// Settings screen: run speed bar with - / +, then the toggles.
// The hunt options screen.
const O_SPEED_BAR: [f32; 4] = [64.0, 24.0, 192.0, 20.0];
const O_SPEED_DOWN: [f32; 4] = [20.0, 20.0, 36.0, 28.0];
const O_SPEED_UP: [f32; 4] = [264.0, 20.0, 36.0, 28.0];
const O_AMBIENT: [f32; 4] = [40.0, 52.0, 240.0, 22.0];
const O_RANDOM: [f32; 4] = [40.0, 77.0, 240.0, 22.0];
const O_FRIENDLY: [f32; 4] = [40.0, 102.0, 240.0, 22.0];
const O_STEALTH: [f32; 4] = [40.0, 127.0, 118.0, 22.0];
/// Hunt options: every tree and plant as its sprite (performance), beside
/// the stealth crouch; the row below is the secret animals' (`plan.rs`).
const O_SPRITES: [f32; 4] = [162.0, 127.0, 118.0, 22.0];
/// Hunt options: bounded fleeing (experimental).
/// The secret animals' row (`plan.rs`) is at y 152; the page's message
/// line sits between this row (ends 197) and the bar (212).
const O_FLEE: [f32; 4] = [40.0, 177.0, 240.0, 20.0];

const BAR_Y: f32 = 212.0;
const BACK: [f32; 4] = [4.0, BAR_Y, 76.0, 24.0];
const NEXT: [f32; 4] = [240.0, BAR_Y, 76.0, 24.0];

const BG: Rgba = [16, 22, 16, 255];
const PANEL: Rgba = [32, 44, 30, 255];
const GOLD: Rgba = [240, 200, 70, 255];
const TEXT: Rgba = [160, 210, 130, 255];
const DIM: Rgba = [110, 110, 110, 255];
const RED: Rgba = [240, 80, 60, 255];
const DIMMED: Rgba = [140, 140, 140, 255];
/// The colours a settings screen is drawn in: the menu's own, or the DHC
/// OS terminal's (its setting on).
struct Look {
    bg: Rgba,
    panel: Rgba,
    /// A toggle that is on, a bar's fill.
    on: Rgba,
    label: Rgba,
    value: Rgba,
    title: Rgba,
}

const CLASSIC_LOOK: Look = Look {
    bg: BG,
    panel: PANEL,
    on: [60, 110, 60, 255],
    label: TEXT,
    value: WHITE,
    title: GOLD,
};

fn terminal_look() -> Look {
    Look {
        bg: crate::dhc_look::BG(),
        panel: crate::dhc_look::PANEL(),
        on: crate::dhc_look::LO(),
        label: crate::dhc_look::MD(),
        value: crate::dhc_look::HI(),
        title: crate::dhc_look::HI(),
    }
}

/// The colours of the hunt options page's top screen and its bar.
#[derive(Clone, Copy)]
struct Pal {
    text: Rgba,
    gold: Rgba,
    panel: Rgba,
    white: Rgba,
    dim: Rgba,
    blue: Rgba,
    red: Rgba,
    /// A toggle that is on, the HUNT button when it is ready.
    on: Rgba,
}

const CLASSIC_PAL: Pal = Pal {
    text: TEXT,
    gold: GOLD,
    panel: PANEL,
    white: WHITE,
    dim: DIM,
    blue: BLUE,
    red: RED,
    on: [60, 110, 60, 255],
};

fn terminal_pal() -> Pal {
    Pal {
        text: crate::dhc_look::MD(),
        gold: crate::dhc_look::AMBER,
        panel: crate::dhc_look::PANEL(),
        white: crate::dhc_look::HI(),
        dim: crate::dhc_look::LO(),
        blue: [120, 180, 255, 255],
        red: crate::dhc_look::RED,
        on: crate::dhc_look::LO(),
    }
}

/// Roaming add-ons (no call), as the grid rim and the hunt map show them.
const BLUE: Rgba = [120, 180, 255, 255];
/// Space between hexagons.
const GAP: f32 = 3.0;

/// A grid's sizes by item count: (up to this many items, columns, hexagon
/// radius), the first that holds them.
type Bands = [(usize, usize, f32)];

/// The smallest hexagon a grid draws (48 px across). A picture shows
/// 85 x 74 texels of its 128-wide texture, so a smaller cell only made
/// it hard to tell apart (60 animals at 30 px in large modpacks); a long
/// list takes more pages instead.
const MIN_CELL_R: f32 = 24.0;

const AREA_BANDS: &Bands = &[(6, 3, 34.0), (usize::MAX, 5, 24.0)];
const ANIMAL_BANDS: &Bands = &[(15, 5, 32.0), (usize::MAX, 7, 24.0)];
const GEAR_BANDS: &Bands = &[(12, 6, 30.0), (usize::MAX, 7, 24.0)];

/// The band of `bands` for `n` items: (columns, radius).
fn band(bands: &Bands, n: usize) -> (usize, f32) {
    let (_, cols, r) = bands
        .iter()
        .copied()
        .find(|b| n <= b.0)
        .unwrap_or((0, 1, MIN_CELL_R));
    (cols, r)
}

/// Every band's hexagons are at least [`MIN_CELL_R`] and its rows fit
/// across the bottom screen (as [`grid`] lays them out).
const fn bands_ok(bands: &Bands) -> bool {
    let mut i = 0;
    while i < bands.len() {
        let (_, cols, r) = bands[i];
        let rr = r + GAP / 2.0;
        let width = (cols - 1) as f32 * 1.5 * rr + 2.0 * rr;
        if r < MIN_CELL_R || width > BOTTOM_W as f32 {
            return false;
        }
        i += 1;
    }
    bands[bands.len() - 1].0 == usize::MAX
}
const _: () = assert!(bands_ok(AREA_BANDS) && bands_ok(ANIMAL_BANDS) && bands_ok(GEAR_BANDS));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Title,
    Settings,
    Area,
    Animals,
    Gear,
    /// Hunt options, before each hunt.
    Options,
    /// Pick a hunter, or make one.
    Hunters,
    /// The Field Guide (DHC OS look).
    Guide,
    /// The Missions tab.
    Missions,
}

struct Item {
    name: String,
    price: i32,
    /// Its menu picture: loaded while its grid page is shown
    /// ([`Menu::sync_pics`]; a combined game's would fill the console's
    /// video memory), from `pic_path`.
    pic: Option<Texture>,
    pic_path: String,
    /// Loading it was tried (the pack may have none).
    pic_tried: bool,
    /// An animal's place in the game's menu order (the menu's own, then
    /// the roaming add-ons): `dinos` is listed in another.
    place: usize,
}

impl Item {
    fn new(name: String, price: i32, pic_path: String) -> Self {
        Self {
            name,
            price,
            pic: None,
            pic_path,
            pic_tried: false,
            place: 0,
        }
    }

    /// The item at `place` in the game's menu order.
    fn at(mut self, place: usize) -> Self {
        self.place = place;
        self
    }

    /// Its picture loaded (`on`) or let go.
    fn want_pic(&mut self, vfs: &Vfs, on: bool) {
        if on && !self.pic_tried {
            self.pic = load(vfs, &self.pic_path);
            self.pic_tried = true;
        } else if !on && self.pic_tried {
            self.pic = None;
            self.pic_tried = false;
        }
    }
}

/// An animal in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    /// A menu slot: a hunt target (call id 10 + slot).
    Slot(usize),
    /// An add-on that roams (no menu slot): hunted under its own call
    /// slot, which can't be called (+10% score), with a picture `c2-cook`
    /// renders from its model.
    Roamer(Roam),
}

/// `n` flat-topped hexagons in rows of `cols`, centred across the bottom
/// screen, the first row's centres at `top + h/2`.
fn grid(n: usize, cols: usize, r: f32, top: f32) -> Vec<Cell> {
    // Laid out for r + GAP/2, drawn at r.
    let rr = r + GAP / 2.0;
    let h = rr * 3f32.sqrt();
    let cols = cols.min(n).max(1);
    let width = (cols - 1) as f32 * 1.5 * rr + 2.0 * rr;
    let x0 = (BOTTOM_W as f32 - width) / 2.0 + rr;
    (0..n)
        .map(|i| {
            let (c, row) = (i % cols, i / cols);
            let y = top + h / 2.0 + row as f32 * h + if c % 2 == 1 { h / 2.0 } else { 0.0 };
            (x0 + c as f32 * 1.5 * rr, y, r)
        })
        .collect()
}

/// A hunter with fewer points than a new hunter starts with is lifted to
/// them: points are needed, not spent, and kills only add, so a lower
/// score is a save made under an older (lower) start, or one that could
/// never hunt. Before, only a score under the cheapest hunt was lifted, and
/// in a game where some area, animal and weapon cost nothing that is 0: a
/// hunter at 0 stayed at 0 (owner, the all-in-one, 2026-11-01).
fn unstick(mut save: Save, menu: &c2_formats::menu_txt::MenuData) -> Save {
    save.score = save.score.max(menu.start_points());
    save
}

/// Settings > "Test points": what the picks are paid from.
const TEST_POINTS: i32 = 1_000_000;

/// A grid of hexagons in pages: the cells by item, how many pages, the
/// page shown.
struct Paged {
    cells: Vec<Cell>,
    pages: usize,
    page: usize,
}

/// [`grid`] in pages of as many rows as fit above `bottom`: page `page`'s
/// items laid out (the picked item's page when `page` is `None`), the
/// others [`OFF_PAGE`].
fn paged(n: usize, cols: usize, r: f32, bottom: f32, page: Option<usize>, picked: usize) -> Paged {
    let top = 2.0;
    let h = (r + GAP / 2.0) * 3f32.sqrt();
    let rows = (((bottom - top) / h - 0.5).floor() as usize).max(1);
    let per = rows * cols.min(n).max(1);
    let pages = n.div_ceil(per).max(1);
    let page = page.unwrap_or(picked / per).min(pages - 1);
    let on = grid(n.min(per), cols, r, top);
    let cells = (0..n)
        .map(|i| {
            if i / per == page {
                on[i % per]
            } else {
                OFF_PAGE
            }
        })
        .collect();
    Paged { cells, pages, page }
}

/// The bottom bar's page buttons (a grid of more than fits).
const PAGE_PREV: [f32; 4] = [82.0, BAR_Y, 24.0, 24.0];
const PAGE_NEXT: [f32; 4] = [214.0, BAR_Y, 24.0, 24.0];

pub struct Menu {
    c: Canvas,
    /// The title screen's art.
    title: Option<Texture>,
    trophy_room: bool,
    /// Quit was picked.
    pub quit: bool,
    /// Extra ammo tier: 0 none, 1..=3 (`EXTRA_AMMO`).
    extra_ammo: usize,
    /// Its picture: the original's Double Ammo (`EQUIP4`).
    ammo_pic: Option<Texture>,
    info: PackInfo,
    pub save: Save,
    step: Step,
    /// The grid page shown, and on which step (another step starts on
    /// its first page; the area grid on the picked area's).
    page: (Step, usize),
    /// Areas (`AREA1`..), then the trophy room if packed.
    areas: Vec<(String, Item)>,
    /// The animals offered (at most 64).
    dinos: Vec<(Pick, Item)>,
    /// The areas (index in `areas`) each roamer spawns in, by character.
    roams: std::collections::HashMap<usize, Vec<usize>>,
    rules: Rules,
    /// The last memory figure and the picks it was for.
    mem: std::cell::Cell<Option<(MemKey, Memory)>>,
    settings: Settings,
    /// What the SD card holds (settings, the save's game options): written
    /// only when changed (a write is slow).
    on_disk: (Settings, c2_formats::sav::Options),
    weapons: Vec<Item>,
    equip: Vec<Item>,
    area: usize,
    time: usize,
    /// Bits by position in `dinos`, `weapons`, `equip`.
    picked_dinos: Bits,
    /// Animals the pack's instance rules keep off the menu (last in
    /// `dinos`).
    hidden_dinos: Bits,
    picked_weapons: Bits,
    picked_equip: Bits,
    observer: bool,
    /// The last item tapped, for its name and price under the grid.
    focus: Option<String>,
    message: Option<String>,
    /// The menu loop shows the system keyboard for a new hunter's name.
    pub want_name: bool,
    /// Settings: "Remove unlocked trophies" tapped once.
    clear_armed: bool,
    /// "Show shadows" is asking whether to turn on.
    shadow_ask: bool,
    /// Settings: the tab shown (`settings_ui`).
    settings_tab: usize,
    /// Multi ammo's Half / Full tranq question is up on the gear page.
    tranq_ask: bool,
    /// "All dinos huntable" changed: the menu loop builds the menu again
    /// (its animal list).
    pub reload: bool,
    /// The hunter's record (the title shows it).
    record: c2_core::record::Record,
    /// A survival (README M13) instead of a hunt: free, the animals come.
    survival: Option<SurvivalKind>,
    /// The benchmark's seed for a survival's animals (`None`: the clock).
    fixed_seed: Option<u32>,
    /// Per animal in `dinos`: dangerous, a mod's, the T-Rex.
    kinds: Vec<(bool, bool, bool)>,
    /// Animals (bits by position in `dinos`) the survival brings besides
    /// the picks: hardcore's 1-3 mods' animals, custom's T-Rex, the mobile
    /// one's animals.
    extra_dinos: Bits,
    /// Classic survival is offered (the stock animals are in the pack).
    classic_survival: bool,
    /// Survival is offered at all: the pack's instance rules say so (the
    /// launcher's switch, `c2-cook --offer-survival`).
    survival_offered: bool,
    /// Choosing which survival (more than one offered).
    survival_pick: bool,
    /// The DHC OS terminal's state (`terminal`), used when its setting is
    /// on.
    term: terminal::Term,
    /// The Field Guide while it is open (`guide`).
    guide: Option<Box<guide::FieldGuide>>,
    /// The pack's missions the menu can play (read once).
    missions: c2_core::dhc::missions::Missions,
    /// The Missions tab while it is open (`missions`).
    mission_screen: Option<Box<missions::Screen>>,
}

pub(crate) fn title(vfs: &Vfs, file: &str, fallback: String) -> String {
    vfs.read(&format!("HUNTDAT/MENU/TXT/{file}"))
        .ok()
        .and_then(|d| {
            String::from_utf8_lossy(&d)
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(str::to_string)
        })
        .unwrap_or(fallback)
}

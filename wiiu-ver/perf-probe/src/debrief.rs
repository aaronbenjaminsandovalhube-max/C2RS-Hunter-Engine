//! The DHC OS screens over a hunt (the DHC OS look on): the field menu, its
//! questions and the end-of-hunt recaps, over the TV and the GamePad alike.
//! Their state, words and saving are shared
//! (`c2_core::dhc::hunt_end::console`); here the buttons and the GamePad's
//! touch screen feed them, and they are drawn into the hunt overlay's
//! texture. With the look off none of this runs. Independent of GX2.

use alloc::{format, string::String, vec::Vec};
use c2_core::area::TimeOfDay;
use c2_core::dhc::hunt_end::console::{frozen, Books, Console, Input, Step, Store};
use c2_core::dhc::hunt_end::{
    field, Button, Buttons, Choice, Page, RecapRow, RecapText, Targets, Text,
};
use c2_core::game::{Ending, Hunt, HuntRecord};
use c2_core::save_file::Disk;
use c2_formats::sav::Save;

use crate::menu::{button, Menu, PROFILE_RECORD, PROFILE_SAVE};
use crate::overlay::Overlay;
use crate::ui::{measure, rect, wrap, Canvas, Font, Rect, Rgba, HEIGHT, WIDTH};

/// A recap's list rows, and a row's height.
pub const ROWS: usize = 8;
const ROW: f32 = 28.0;

// What main.c does after a frame (`hunt_screen.h` SCREEN_*).
/// No screen: the hunt as it is.
pub const NONE: u32 = 0;
/// A screen over a hunt that goes on.
pub const LIVE: u32 = 1;
/// A screen over a finished hunt that stands still.
pub const STILL: u32 = 2;
/// Start the same hunt again.
pub const RESTART: u32 = 3;
/// Back to the title.
pub const MAIN_MENU: u32 = 4;

/// The screen's width, and its parts down from its top.
const PANEL_W: f32 = 680.0;
const RECAP_H: f32 = 640.0;
const LIST_Y: f32 = 200.0;
const TOTALS_Y: f32 = 436.0;
const VITALS_Y: f32 = 514.0;
const VITALS_H: f32 = 20.0;
const VITALS_X: f32 = 12.0;
/// The list's columns (left edge, width); the points end at the right.
const ANIMAL: (f32, f32) = (16.0, 234.0);
const WEAPON: (f32, f32) = (258.0, 100.0);
const RANGE: (f32, f32) = (366.0, 72.0);
const TROPHY: (f32, f32) = (446.0, 126.0);
const POINTS_W: f32 = 84.0;
const RIGHT: f32 = PANEL_W - 16.0;
/// Where the blinking line's two phases are drawn in the texture, under the
/// tallest screen.
const BRIGHT_SRC: f32 = 642.0;
const DIM_SRC: f32 = 662.0;

const AMBER: Rgba = [255, 194, 71, 255];
/// The blinking line's dim phase: still readable.
const AMBER_DIM: Rgba = [168, 128, 47, 255];

/// A frame's input from the controllers.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pad {
    pub ms: u32,
    /// Buttons newly pressed (`menu::button`).
    pub buttons: u32,
    /// Some button is down.
    pub held: bool,
    /// The finger on the GamePad, in the screen's 1280x720.
    pub touch: Option<(f32, f32)>,
}

/// The hunter's files as a hunt's end writes them: the menu's copy changes
/// only when the file has.
pub struct MenuStore<'a> {
    pub menu: &'a mut Menu,
    pub disk: &'a mut dyn Disk,
}

impl Store for MenuStore<'_> {
    fn save_room(&mut self, room: &Save, survival: bool) -> Result<(), String> {
        // A survival keeps no trophies here: the save stays as it is.
        if survival {
            return Ok(());
        }
        let old = core::mem::replace(&mut self.menu.room, room.clone());
        let done = self.menu.write_profile(self.disk, PROFILE_SAVE);
        if done.is_err() {
            self.menu.room = old;
        }
        done
    }

    fn keeps_survival(&self) -> bool {
        false
    }

    fn add_record(&mut self, lines: &HuntRecord) -> Result<(), String> {
        let old = self.menu.record.clone();
        lines.clone().apply(&mut self.menu.record);
        let done = self.menu.write_profile(self.disk, PROFILE_RECORD);
        if done.is_err() {
            self.menu.record = old;
        }
        done
    }
}

/// One hunt's screens.
pub struct Debrief {
    console: Console,
    /// A finger was down last frame.
    touching: bool,
    time: TimeOfDay,
}

/// An open screen, for drawing.
pub struct View<'a> {
    pub page: &'a Page,
    pub buttons: Vec<Button>,
    pub text: Text,
    pub recap: Option<&'a RecapText>,
    pub focus: usize,
    pub first: usize,
    pub bright: bool,
    pub time: &'static str,
}

impl Debrief {
    /// The screens of a hunt just loaded, whose weapons are `_RES.TXT`'s
    /// `weapons`; `None` with the DHC OS look off.
    pub fn for_hunt(menu: &Menu, hunt: &Hunt, weapons: &[usize]) -> Option<Self> {
        if !menu.dhc_terminal() {
            return None;
        }
        let books = Books {
            map: format!("AREA{}", hunt.area_no),
            area: String::from(menu.area_numbered(hunt.area_no)),
            weapons: weapons
                .iter()
                .map(|&w| String::from(menu.weapon_name(w)))
                .collect(),
        };
        Some(Debrief {
            console: Console::new(books, ROWS),
            touching: false,
            time: menu.choice.time_of_day(),
        })
    }

    /// The same for the next hunt like this one.
    pub fn next_hunt(&mut self) {
        self.console.next_hunt();
        self.touching = false;
    }

    /// Whether the controls are not the hunt's.
    pub fn blocks_hunt(&self) -> bool {
        self.console.blocks_hunt()
    }

    /// Whether the hunt stands still.
    pub fn still(&self, hunt: &Hunt) -> bool {
        frozen(hunt)
    }

    /// One frame, after its ticks: the open screen takes the input, then
    /// the screens follow the hunt. Returns what main.c does next.
    pub fn frame(&mut self, hunt: &mut Hunt, store: &mut dyn Store, pad: &Pad) -> u32 {
        let on = |b: u32| pad.buttons & b != 0;
        let field = self
            .console
            .screens()
            .dialog()
            .is_some_and(|d| field(d.page()));
        let came_down = pad.touch.is_some() && !self.touching;
        self.touching = pad.touch.is_some();
        let input = Input {
            ms: pad.ms.min(100),
            held: pad.held || pad.touch.is_some(),
            buttons: Buttons {
                up: on(button::UP),
                down: on(button::DOWN),
                left: on(button::LEFT),
                // D-pad Right is the pause in the field, as in the hunt.
                right: on(button::RIGHT) && !field,
                previous: on(button::L),
                next: on(button::R),
                activate: on(button::A),
                back: on(button::B),
                menu: on(button::PLUS),
                again: on(button::Y),
                pause: on(button::RIGHT) && field,
            },
            touch: pad.touch,
            skip: on(button::A) || on(button::PLUS) || came_down,
        };
        let targets = self.targets(hunt);
        let step = self
            .console
            .frame(hunt, store, &input, &targets)
            .or_else(|| self.console.after_ticks(hunt, store));
        match step {
            Some(Step::Restart) => RESTART,
            Some(Step::Menu) => MAIN_MENU,
            None if self.console.screens().dialog().is_none() => NONE,
            None if frozen(hunt) => STILL,
            None => LIVE,
        }
    }

    fn targets(&self, hunt: &Hunt) -> Targets {
        let screens = self.console.screens();
        screens.dialog().map_or_else(Targets::default, |d| {
            layout(d.page(), &screens.buttons(hunt)).targets()
        })
    }

    /// As the hunt closes: one more try at anything that could not be
    /// written, and the menu takes over what still can't be.
    pub fn close(&mut self, store: &mut MenuStore) {
        self.console.retry(store);
        if let Some(unsaved) = self.console.take_unsaved() {
            store.menu.hold_unsaved(unsaved);
        }
    }

    /// What the title says after the hunt.
    pub fn note(&self, hunt: &Hunt) -> Option<String> {
        if self.console.dropped() {
            return Some(String::from("The hunt was not saved"));
        }
        match self.console.ending()? {
            Ending::Escaped if hunt.opts.trophy => Some(String::from("Trophy room saved")),
            Ending::Escaped if hunt.survival.is_some() => {
                Some(format!("Survival ended at wave {}", hunt.wave()))
            }
            Ending::Escaped => Some(format!("Hunt saved: score {}", hunt.room.score)),
            _ => None,
        }
    }

    /// The open screen (`None`: no screen is open).
    pub fn view(&self, hunt: &Hunt) -> Option<View<'_>> {
        let screens = self.console.screens();
        let d = screens.dialog()?;
        let buttons = screens.buttons(hunt);
        Some(View {
            page: d.page(),
            focus: d.focused(&buttons),
            buttons,
            text: screens.text(hunt),
            recap: self.console.recap(),
            first: d.first_row(ROWS),
            bright: d.blink_bright(),
            time: match self.time {
                TimeOfDay::Dusk => "DAWN",
                TimeOfDay::Day => "DAY",
                TimeOfDay::Night => "NIGHT",
            },
        })
    }
}

/// Where a screen's panel and buttons are, in the screen's 1280x720.
pub struct Layout {
    pub panel: Rect,
    pub buttons: Vec<(Choice, Rect)>,
    pub list: Option<Rect>,
}

impl Layout {
    pub fn targets(&self) -> Targets {
        let array = |r: Rect| [r.x, r.y, r.w, r.h];
        Targets {
            buttons: self.buttons.iter().map(|&(c, r)| (c, array(r))).collect(),
            list: self.list.map(array),
            row: ROW,
            slop: 16.0,
        }
    }
}

pub fn layout(page: &Page, buttons: &[Button]) -> Layout {
    let recap = matches!(page, Page::Recap { .. });
    let n = buttons.len() as f32;
    let h = match page {
        Page::Menu => 140.0 + n * 80.0 + 36.0,
        Page::Recap { .. } => RECAP_H,
        _ => 440.0,
    };
    let panel = rect((WIDTH - PANEL_W) / 2.0, (HEIGHT - h) / 2.0, PANEL_W, h);
    let at = |x: f32, y: f32, w: f32, h: f32| rect(panel.x + x, panel.y + y, w, h);
    let buttons = buttons
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let i = i as f32;
            let r = match page {
                Page::Menu => at(24.0, 140.0 + i * 80.0, PANEL_W - 48.0, 70.0),
                Page::Recap { .. } => at(24.0 + i * 324.0, 540.0, 308.0, 68.0),
                _ => at(24.0 + i * 324.0, 320.0, 308.0, 76.0),
            };
            (b.choice, r)
        })
        .collect();
    Layout {
        panel,
        buttons,
        list: recap.then(|| at(12.0, LIST_Y, PANEL_W - 24.0, ROW * ROWS as f32)),
    }
}

/// Draws the open screen over the hunt: the overlay's quads (see
/// `Overlay::draw`, whose return this shares).
pub fn draw(
    overlay: &mut Overlay,
    menu: &Menu,
    view: &View,
    c: &mut Canvas,
    pos: &mut [f32],
    uv: &mut [f32],
) -> (usize, bool) {
    let lay = layout(view.page, &view.buttons);
    let mut pieces = alloc::vec![(rect(0.0, 0.0, lay.panel.w, lay.panel.h), lay.panel)];
    if view.recap.is_some_and(|r| r.vitals.is_some()) {
        // The blink only picks which strip shows: nothing is drawn again.
        let src = if view.bright { BRIGHT_SRC } else { DIM_SRC };
        pieces.push((
            rect(VITALS_X, src, PANEL_W - 2.0 * VITALS_X, VITALS_H),
            rect(
                lay.panel.x + VITALS_X,
                lay.panel.y + VITALS_Y,
                PANEL_W - 2.0 * VITALS_X,
                VITALS_H,
            ),
        ));
    }
    // Everything the screen says.
    let said = view.recap.map(|r| (r.title, &r.totals, r.rows.len()));
    let key = format!(
        "{:?}{:?}{said:?}{},{}",
        view.text, view.buttons, view.focus, view.first
    );
    overlay.draw_screen(c, pos, uv, key, |c| paint(menu, c, view, &lay), &pieces)
}

/// `text` at `size` in `w`: set smaller (to three quarters) while that
/// fits it, else cut, ending "..".
fn fit(font: &Font, size: f32, w: f32, text: &str) -> (f32, String) {
    let wide = measure(font, size, text);
    if wide <= w {
        return (size, String::from(text));
    }
    let small = (size * w / wide).max(size * 0.75);
    let mut s = String::from(text);
    if measure(font, small, &s) <= w {
        return (small, s);
    }
    while s.pop().is_some() && measure(font, small, &s) + measure(font, small, "..") > w {}
    (small, s + "..")
}

/// [`fit`], drawn with its left edge at `x`; returns the width drawn.
fn left(
    c: &mut Canvas,
    font: &Font,
    (x, y): (f32, f32),
    size: f32,
    w: f32,
    col: Rgba,
    text: &str,
) -> f32 {
    let (size, text) = fit(font, size, w, text);
    c.text(font, x, y, size, col, &text)
}

/// [`fit`], ending at `right`.
fn ending(
    c: &mut Canvas,
    font: &Font,
    (right, y): (f32, f32),
    size: f32,
    w: f32,
    col: Rgba,
    text: &str,
) {
    let (size, text) = fit(font, size, w, text);
    c.text(
        font,
        right - measure(font, size, &text),
        y,
        size,
        col,
        &text,
    );
}

/// [`fit`], centred across the panel.
fn centred(c: &mut Canvas, font: &Font, y: f32, size: f32, col: Rgba, text: &str) {
    let (size, text) = fit(font, size, PANEL_W - 32.0, text);
    c.text_centered(font, rect(0.0, y, PANEL_W, size), size, col, &text);
}

/// The panel, drawn at the texture's origin, and the blinking line's two
/// strips under it.
fn paint(menu: &Menu, c: &mut Canvas, v: &View, lay: &Layout) {
    let t = menu.theme();
    let font = menu.font();
    let (w, h) = (lay.panel.w, lay.panel.h);
    let panel = rect(0.0, 0.0, w, h);
    c.fill(panel, t.bg);
    c.frame(panel, 2.0, t.edge);
    left(c, font, (20.0, 12.0), 20.0, 360.0, t.dim, v.text.header);
    c.fill(rect(12.0, 40.0, w - 24.0, 2.0), t.edge);
    match (v.page, v.recap) {
        (Page::Recap { summary, .. }, Some(recap)) => {
            let colour = if summary.ending == Ending::Died {
                t.red
            } else {
                t.white
            };
            centred(c, font, 48.0, 44.0, colour, recap.title);
            if let Some(death) = &recap.death {
                centred(c, font, 96.0, 22.0, t.text, death);
            }
            centred(
                c,
                font,
                122.0,
                20.0,
                t.dim,
                &format!("{}  {}", recap.area, v.time),
            );
            centred(c, font, 145.0, 20.0, t.dim, &recap.stats);
            let n = recap.rows.len();
            if n > ROWS {
                let range = format!("KILLS {}-{} OF {n}", v.first + 1, (v.first + ROWS).min(n));
                ending(c, font, (w - 20.0, 12.0), 20.0, 260.0, t.text, &range);
            }
            paint_list(c, font, [t.dim, t.text, t.white], recap, v.first);
            c.fill(rect(12.0, TOTALS_Y - 6.0, w - 24.0, 2.0), t.edge);
            for (i, line) in recap.totals.iter().take(3).enumerate() {
                centred(
                    c,
                    font,
                    TOTALS_Y + 4.0 + 24.0 * i as f32,
                    22.0,
                    t.white,
                    line,
                );
            }
            if let Some(vitals) = recap.vitals {
                // It blinks, and stays readable between.
                let line = format!("[!] {vitals}");
                for (y, col) in [(BRIGHT_SRC, AMBER), (DIM_SRC, AMBER_DIM)] {
                    let strip = rect(VITALS_X, y, w - 2.0 * VITALS_X, VITALS_H);
                    c.fill(strip, t.bg);
                    c.text_centered(font, strip, 19.0, col, &line);
                }
            }
        }
        (Page::Menu, _) => {
            left(c, font, (24.0, 50.0), 22.0, w - 48.0, AMBER, v.text.status);
            for (i, line) in v.text.lines.iter().take(2).enumerate() {
                left(
                    c,
                    font,
                    (24.0, 80.0 + 27.0 * i as f32),
                    22.0,
                    w - 48.0,
                    t.text,
                    line,
                );
            }
        }
        _ => {
            ending(c, font, (w - 20.0, 12.0), 20.0, 260.0, AMBER, v.text.status);
            centred(c, font, 70.0, 34.0, AMBER, v.text.title);
            let lines = v
                .text
                .lines
                .iter()
                .flat_map(|l| wrap(font, 22.0, w - 48.0, l));
            for (i, line) in lines.take(6).enumerate() {
                centred(c, font, 130.0 + 28.0 * i as f32, 22.0, t.text, &line);
            }
        }
    }
    for (i, (b, &(_, r))) in v.buttons.iter().zip(&lay.buttons).enumerate() {
        let r = rect(r.x - lay.panel.x, r.y - lay.panel.y, r.w, r.h);
        let on = i == v.focus;
        c.fill(r, if on { t.focus } else { t.panel });
        c.frame(
            r,
            if on { 4.0 } else { 2.0 },
            if on { t.white } else { t.edge },
        );
        let colour = if on { t.white } else { t.text };
        let (size, label) = fit(font, 28.0, r.w - 60.0, b.label);
        let ly = if b.note.is_empty() {
            r.y + (r.h - size) / 2.0
        } else {
            r.y + 8.0
        };
        let x = r.x + (r.w - measure(font, size, &label)) / 2.0;
        c.text(font, x, ly, size, colour, &label);
        // A mark as well as the colour.
        if on {
            c.text(font, x - 24.0, ly, size, t.white, ">");
        }
        if !b.note.is_empty() {
            let (size, note) = fit(font, 20.0, r.w - 20.0, &b.note);
            c.text_centered(font, rect(r.x, r.y + 42.0, r.w, 22.0), size, t.dim, &note);
        }
    }
    let hint = match v.page {
        Page::Menu => "A select  B / + resume  Right pause  or tap",
        Page::Confirm(_) => "A select  B back  Right pause  or tap",
        Page::Recap { summary, .. } if summary.ending == Ending::Died => {
            "A select  Y retry  B exit  Up / Down scroll"
        }
        Page::Recap { .. } => "A select  Y try again  B exit  Up / Down scroll",
        _ => "A select  B back  or tap",
    };
    centred(c, font, h - 24.0, 18.0, t.dim, hint);
}

/// The recap's kills, in columns.
fn paint_list(
    c: &mut Canvas,
    font: &Font,
    [dim, mid, bright]: [Rgba; 3],
    recap: &RecapText,
    first: usize,
) {
    const HEAD: f32 = LIST_Y - 24.0;
    c.fill(rect(12.0, HEAD - 6.0, PANEL_W - 24.0, 2.0), dim);
    let n = recap.rows.len();
    if let Some(heading) = recap.heading {
        left(
            c,
            font,
            (ANIMAL.0, HEAD),
            19.0,
            PANEL_W - 32.0,
            AMBER,
            heading,
        );
    } else if n > 0 {
        let mut names = alloc::vec![(ANIMAL, "ANIMAL"), (WEAPON, "WEAPON"), (RANGE, "RANGE")];
        if recap.trophies {
            names.push((TROPHY, "TROPHY"));
        }
        for ((x, w), name) in names {
            left(c, font, (x, HEAD), 18.0, w, dim, name);
        }
        if recap.points {
            ending(c, font, (RIGHT, HEAD), 18.0, POINTS_W, dim, "POINTS");
        }
    }
    if let Some(empty) = recap.empty {
        centred(c, font, LIST_Y + 90.0, 24.0, mid, empty);
    }
    for (i, row) in recap.rows.iter().skip(first).take(ROWS).enumerate() {
        let y = LIST_Y + 4.0 + ROW * i as f32;
        paint_row(c, font, [mid, bright], row, y);
    }
}

fn paint_row(c: &mut Canvas, font: &Font, [mid, bright]: [Rgba; 2], row: &RecapRow, y: f32) {
    let (x, w) = ANIMAL;
    // The tags follow the name; each keeps part of the column.
    let tags = row.tags.join(" ");
    let tag_w = if tags.is_empty() {
        0.0
    } else {
        measure(font, 14.0, &tags).min(w * 0.45) + 8.0
    };
    let after = x + left(c, font, (x, y), 20.0, w - tag_w, bright, &row.animal) + 8.0;
    if !tags.is_empty() {
        left(c, font, (after, y + 3.0), 15.0, x + w - after, AMBER, &tags);
    }
    for ((x, w), s) in
        [WEAPON, RANGE, TROPHY]
            .into_iter()
            .zip([&row.weapon, &row.range, &row.trophy])
    {
        left(c, font, (x, y), 19.0, w, mid, s);
    }
    if !row.points.is_empty() {
        ending(c, font, (RIGHT, y), 20.0, POINTS_W, bright, &row.points);
    }
}

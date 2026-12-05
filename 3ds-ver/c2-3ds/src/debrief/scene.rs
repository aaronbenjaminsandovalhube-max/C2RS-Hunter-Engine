//! Where the DHC OS hunt screens go on the 3DS, as lists of boxes and 8x8
//! text, and their touch targets. The words and buttons are the shared
//! ones (`c2_core::dhc::hunt_end`): on the top screen what happened, on the
//! bottom the buttons and a recap's kill list. Nothing here touches the
//! console, so `c2-cook` builds it on the host and tests it.

use c2_core::dhc::hunt_end::{
    Button, Buttons, Countdown, Page, RecapRow, RecapText, Targets, Text,
};
use c2_core::game::Ending;

/// The screens' sizes.
pub const TOP: [f32; 2] = [400.0, 240.0];
pub const BOTTOM: [f32; 2] = [320.0, 240.0];

/// A recap's list rows on the bottom screen, and a row's height.
pub const ROWS: usize = 7;
const ROW: f32 = 24.0;
const LIST: [f32; 4] = [4.0, 16.0, 312.0, ROW * ROWS as f32];

/// The trophy room's leave button on the bottom screen.
pub const LEAVE_ROOM: [f32; 4] = [92.0, 208.0, 136.0, 28.0];

/// The terminal's colours by use (`dhc_look`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Back,
    Line,
    Bright,
    Mid,
    Low,
    Amber,
    /// The blinking line's dim phase: still readable.
    AmberDim,
    Red,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Fill([f32; 4], Ink),
    /// A one-pixel frame around the rectangle, filled.
    Frame([f32; 4], Ink, Ink),
    /// 8x8 text at `scale`, top left at (x, y).
    Text {
        x: f32,
        y: f32,
        scale: u8,
        ink: Ink,
        text: String,
    },
}

/// Both screens' drawing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    pub top: Vec<Item>,
    pub bottom: Vec<Item>,
}

/// An open screen, as the shared state has it.
pub struct View<'a> {
    pub page: &'a Page,
    pub buttons: &'a [Button],
    pub text: Text,
    pub recap: Option<&'a RecapText>,
    /// The focused button, and the recap list's first row shown.
    pub focus: usize,
    pub first: usize,
    /// The blinking line's phase.
    pub bright: bool,
    /// The hunt's time of day, for the recap.
    pub time: &'a str,
}

/// Which of the buttons newly pressed mean what (`down`), `l_held` keeping
/// L + SELECT the screenshot.
pub fn buttons(down: Keys, l_held: bool) -> Buttons {
    Buttons {
        up: down.up,
        down: down.down,
        left: down.left,
        right: down.right,
        previous: down.l,
        next: down.r,
        activate: down.a,
        back: down.b,
        menu: down.start,
        again: down.y,
        pause: down.select && !l_held,
    }
}

/// The 3DS's buttons newly pressed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Keys {
    pub a: bool,
    pub b: bool,
    pub y: bool,
    pub l: bool,
    pub r: bool,
    pub start: bool,
    pub select: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
}

/// The Circle Pad as a second D-Pad: a push past the middle presses once.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stick {
    way: [i8; 2],
}

impl Stick {
    /// Adds to `keys` the directions pushed this frame (`x`, `y` from -1
    /// to 1, up positive).
    pub fn press(&mut self, x: f32, y: f32, keys: &mut Keys) {
        let way = |v: f32| i8::from(v > 0.6) - i8::from(v < -0.6);
        let now = [way(x), way(y)];
        if now[0] != self.way[0] {
            keys.left |= now[0] < 0;
            keys.right |= now[0] > 0;
        }
        if now[1] != self.way[1] {
            keys.up |= now[1] > 0;
            keys.down |= now[1] < 0;
        }
        self.way = now;
    }
}

/// The touch targets of `page` with `buttons`.
pub fn targets(page: &Page, buttons: &[Button]) -> Targets {
    let recap = matches!(page, Page::Recap { .. });
    let n = buttons.len() as f32;
    let (h, gap) = (46.0, 8.0);
    let top = (BOTTOM[1] - n * h - (n - 1.0) * gap) / 2.0;
    let rect = |i: usize| {
        if recap {
            // Side by side under the list.
            [6.0 + 157.0 * i as f32, 190.0, 151.0, h]
        } else {
            [12.0, top + (h + gap) * i as f32, 296.0, h]
        }
    };
    Targets {
        buttons: buttons
            .iter()
            .enumerate()
            .map(|(i, b)| (b.choice, rect(i)))
            .collect(),
        list: recap.then_some(LIST),
        row: ROW,
        slop: 6.0,
    }
}

/// `text` cut to `n` letters, ending ".." when cut.
pub fn cut(text: &str, n: usize) -> String {
    if text.chars().count() <= n {
        return text.to_string();
    }
    let keep: String = text.chars().take(n.saturating_sub(2)).collect();
    keep + ".."
}

/// `text` broken into lines of at most `n` letters; a longer word (a path)
/// is broken too.
pub fn wrap(text: &str, n: usize) -> Vec<String> {
    let n = n.max(1);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let len = line.chars().count();
        if len > 0 && len + 1 + word.chars().count() <= n {
            line.push(' ');
            line.push_str(word);
            continue;
        }
        if len > 0 {
            lines.push(std::mem::take(&mut line));
        }
        for c in word.chars() {
            if line.chars().count() == n {
                lines.push(std::mem::take(&mut line));
            }
            line.push(c);
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

fn width(text: &str, scale: u8) -> f32 {
    text.chars().count() as f32 * 8.0 * f32::from(scale)
}

fn text(out: &mut Vec<Item>, x: f32, y: f32, ink: Ink, text: impl Into<String>) {
    out.push(Item::Text {
        x: x.floor(),
        y,
        scale: 1,
        ink,
        text: text.into(),
    });
}

/// Text centred on `cx`.
fn centred(out: &mut Vec<Item>, cx: f32, y: f32, scale: u8, ink: Ink, s: &str) {
    out.push(Item::Text {
        x: (cx - width(s, scale) / 2.0).floor(),
        y,
        scale,
        ink,
        text: s.to_string(),
    });
}

/// Text ending at `right`.
fn ending(out: &mut Vec<Item>, right: f32, y: f32, ink: Ink, s: &str) {
    text(out, right - width(s, 1), y, ink, s);
}

/// The open screen.
pub fn scene(v: &View) -> Scene {
    let mut s = Scene::default();
    match (v.page, v.recap) {
        (Page::Recap { summary, .. }, Some(recap)) => {
            let died = summary.ending == Ending::Died;
            recap_top(&mut s.top, v, recap, died);
            recap_list(&mut s.bottom, recap, v.first);
        }
        _ => {
            dialog_top(&mut s.top, v);
            s.bottom
                .push(Item::Fill([0.0, 0.0, BOTTOM[0], BOTTOM[1]], Ink::Back));
        }
    }
    draw_buttons(&mut s.bottom, v);
    s
}

/// The field menu, a question or a failed save: a panel low on the top
/// screen, so the pause's figures above it and the animals stay in sight.
fn dialog_top(out: &mut Vec<Item>, v: &View) {
    let panel = [16.0, 78.0, 368.0, 148.0];
    let cx = TOP[0] / 2.0;
    out.push(Item::Frame(panel, Ink::Back, Ink::Line));
    text(out, 24.0, 84.0, Ink::Low, v.text.header);
    let menu = matches!(v.page, Page::Menu);
    if !menu {
        ending(out, 376.0, 84.0, Ink::Amber, v.text.status);
    }
    out.push(Item::Fill([22.0, 95.0, 356.0, 1.0], Ink::Line));
    if menu {
        text(out, 24.0, 102.0, Ink::Amber, cut(v.text.status, 44));
        let lines = v.text.lines.iter().flat_map(|l| wrap(l, 44));
        for (i, line) in lines.take(6).enumerate() {
            text(out, 24.0, 120.0 + 13.0 * i as f32, Ink::Mid, line);
        }
    } else {
        let mut y = 101.0;
        for line in wrap(v.text.title, 22).into_iter().take(2) {
            centred(out, cx, y, 2, Ink::Amber, &line);
            y += 18.0;
        }
        y += 6.0;
        let lines = v.text.lines.iter().flat_map(|l| wrap(l, 44));
        for line in lines.take(5) {
            centred(out, cx, y, 1, Ink::Mid, &line);
            y += 12.0;
        }
    }
    let hint = match v.page {
        Page::Menu => "A SELECT  B/START RESUME  SELECT PAUSE",
        Page::Confirm(_) => "A SELECT  B BACK  SELECT PAUSE",
        _ => "A SELECT  B BACK",
    };
    centred(out, cx, 213.0, 1, Ink::Low, hint);
}

fn recap_top(out: &mut Vec<Item>, v: &View, recap: &RecapText, died: bool) {
    let cx = TOP[0] / 2.0;
    out.push(Item::Frame([8.0, 6.0, 384.0, 228.0], Ink::Back, Ink::Line));
    text(out, 16.0, 12.0, Ink::Low, v.text.header);
    out.push(Item::Fill([14.0, 23.0, 372.0, 1.0], Ink::Line));
    let ink = if died { Ink::Red } else { Ink::Bright };
    centred(out, cx, 30.0, 2, ink, &cut(recap.title, 23));
    if let Some(death) = &recap.death {
        for (i, line) in wrap(death, 46).into_iter().take(2).enumerate() {
            centred(out, cx, 52.0 + 11.0 * i as f32, 1, Ink::Mid, &line);
        }
    }
    let at = cut(&format!("{}  {}", recap.area, v.time), 46);
    centred(out, cx, 78.0, 1, Ink::Low, &at);
    centred(out, cx, 90.0, 1, Ink::Low, &cut(&recap.stats, 46));
    out.push(Item::Fill([14.0, 103.0, 372.0, 1.0], Ink::Line));
    let totals = recap.totals.iter().flat_map(|l| wrap(l, 46));
    for (i, line) in totals.take(5).enumerate() {
        centred(out, cx, 112.0 + 14.0 * i as f32, 1, Ink::Bright, &line);
    }
    // It blinks, and stays readable between.
    if let Some(vitals) = recap.vitals {
        let ink = if v.bright { Ink::Amber } else { Ink::AmberDim };
        centred(out, cx, 194.0, 1, ink, &format!("[!] {vitals}"));
    }
    let again = if died { "RETRY" } else { "TRY AGAIN" };
    let hint = format!("A SELECT  Y {again}  B EXIT  UP/DOWN");
    centred(out, cx, 217.0, 1, Ink::Low, &hint);
}

fn recap_list(out: &mut Vec<Item>, recap: &RecapText, first: usize) {
    out.push(Item::Fill([0.0, 0.0, BOTTOM[0], BOTTOM[1]], Ink::Back));
    let n = recap.rows.len();
    let range = (n > ROWS).then(|| format!("{}-{} OF {n}", first + 1, (first + ROWS).min(n)));
    if let Some(heading) = recap.heading {
        text(out, 8.0, 4.0, Ink::Amber, cut(heading, 27));
    } else if n > 0 {
        text(out, 8.0, 4.0, Ink::Low, "KILLS");
        if recap.points && range.is_none() {
            ending(out, 312.0, 4.0, Ink::Low, "POINTS");
        }
    }
    if let Some(range) = range {
        ending(out, 312.0, 4.0, Ink::Mid, &range);
    }
    out.push(Item::Fill([4.0, 14.0, 312.0, 1.0], Ink::Line));
    if let Some(empty) = recap.empty {
        centred(out, BOTTOM[0] / 2.0, 88.0, 1, Ink::Mid, empty);
    }
    for (i, row) in recap.rows.iter().skip(first).take(ROWS).enumerate() {
        draw_row(out, LIST[1] + ROW * i as f32, row);
    }
    out.push(Item::Fill([4.0, 185.0, 312.0, 1.0], Ink::Line));
}

/// A kill in two lines: the animal, its tags and points; the weapon, range
/// and trophy.
fn draw_row(out: &mut Vec<Item>, y: f32, row: &RecapRow) {
    let tags = row.tags.join(" ");
    // 38 letters across; the name gives way to the points and tags.
    let taken = [&tags, &row.points]
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().count() + 1)
        .sum::<usize>();
    let name = cut(&row.animal, 38usize.saturating_sub(taken).max(6));
    let after = 8.0 + width(&name, 1) + 8.0;
    text(out, 8.0, y + 3.0, Ink::Bright, name);
    if !tags.is_empty() {
        text(out, after, y + 3.0, Ink::Amber, tags);
    }
    if !row.points.is_empty() {
        ending(out, 312.0, y + 3.0, Ink::Bright, &row.points);
    }
    // 37 letters: the weapon gives way to the range and the trophy.
    let rest: String = [&row.range, &row.trophy]
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|s| format!("  {s}"))
        .collect();
    let room = 37usize.saturating_sub(rest.chars().count()).max(8);
    let detail = format!("{}{rest}", cut(&row.weapon, room));
    text(out, 16.0, y + 13.0, Ink::Mid, cut(&detail, 37));
}

fn draw_buttons(out: &mut Vec<Item>, v: &View) {
    let t = targets(v.page, v.buttons);
    // Large while every label fits so, with room for the mark.
    let large = v
        .buttons
        .iter()
        .zip(&t.buttons)
        .all(|(b, &(_, r))| width(b.label, 2) <= r[2] - 28.0);
    let scale = if large { 2 } else { 1 };
    for (i, (b, &(_, r))) in v.buttons.iter().zip(&t.buttons).enumerate() {
        let on = i == v.focus;
        let (fill, line) = if on {
            (Ink::Line, Ink::Bright)
        } else {
            (Ink::Back, Ink::Line)
        };
        out.push(Item::Frame(r, fill, line));
        let ink = if on { Ink::Bright } else { Ink::Mid };
        let [x, y, w, h] = r;
        let label = cut(b.label, ((w - 20.0) / 8.0) as usize);
        let tall = 8.0 * f32::from(scale);
        let ly = if b.note.is_empty() {
            y + ((h - tall) / 2.0).floor()
        } else {
            y + 8.0
        };
        centred(out, x + w / 2.0, ly, scale, ink, &label);
        // A mark as well as the colour.
        if on {
            let at = x + w / 2.0 - width(&label, scale) / 2.0 - 10.0;
            text(out, at, ly + (tall - 8.0) / 2.0, Ink::Bright, ">");
        }
        if !b.note.is_empty() {
            let note = cut(&b.note, ((w - 8.0) / 8.0) as usize);
            centred(out, x + w / 2.0, y + 30.0, 1, Ink::Low, &note);
        }
    }
}

/// The countdown to leaving, over the top screen while the hunt goes on.
pub fn banner(c: &Countdown) -> Vec<Item> {
    let cx = TOP[0] / 2.0;
    let mut out = vec![Item::Frame([12.0, 6.0, 376.0, 56.0], Ink::Back, Ink::Line)];
    centred(&mut out, cx, 11.0, 1, Ink::Mid, c.title);
    let seconds = format!("{} seconds left", c.seconds);
    centred(&mut out, cx, 25.0, 2, Ink::Bright, &seconds);
    centred(&mut out, cx, 48.0, 1, Ink::Low, &cut(c.note, 46));
    out
}

/// The button under a touch of the trophy room's bottom screen.
pub fn leave_room(x: f32, y: f32) -> bool {
    let [rx, ry, w, h] = LEAVE_ROOM;
    x >= rx && y >= ry && x < rx + w && y < ry + h
}

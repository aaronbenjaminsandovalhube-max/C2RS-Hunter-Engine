//! The Field Guide on the Wii U (FIELD GUIDE on the DHC OS title): the
//! shared console book (`c2_core::dhc::book`) with the animals' and areas'
//! lists on the GamePad (touch and buttons) and the focused one's picture
//! and file on the TV. Pictures are 2D only: an animal's menu picture, else
//! one drawn from its model (`Image::portrait`), which is also how each
//! skin is shown (no 3D view). The animals' list takes the kind, status and
//! map filters (`dhc::filter`, no text search).
//!
//! The guide is built on entering it and let go on leaving, with one drawn
//! picture kept at a time. Any change redraws both screens whole.

use alloc::{format, string::String, vec::Vec};

use c2_core::area::TimeOfDay;
use c2_core::dhc::book::{line_text, picture_files, Book, Row, SkinTile, Sources};
use c2_core::dhc::filter::{Filter, Kind};
use c2_core::dhc::guide::Guide;
use c2_core::dhc::{Catalog, Item, Rules as DhcRules};
use c2_formats::bits::Bits;

use super::{button, Menu, Surface, BACK, EQUIPMENT_NAMES, PORTRAIT_BACK};
use crate::install::Install;
use crate::ui::{measure, rect, wrap, Canvas, Clip, Font, Image, Rect, WIDTH};

/// The two lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    Animals,
    Areas,
}

// The GamePad's places (logical 1280x720, as every page).
const TABS: [Rect; 2] = [
    rect(800.0, 16.0, 210.0, 52.0),
    rect(1030.0, 16.0, 210.0, 52.0),
];
const CHIPS: [Rect; 3] = [
    rect(40.0, 84.0, 390.0, 52.0),
    rect(445.0, 84.0, 390.0, 52.0),
    rect(850.0, 84.0, 390.0, 52.0),
];
const LIST: Rect = rect(40.0, 150.0, 1200.0, 480.0);
const ROW: f32 = 48.0;
const ROWS: usize = 10;
const MID: Rect = rect(440.0, 648.0, 400.0, 60.0);
const SWITCH: Rect = rect(1048.0, 648.0, 200.0, 60.0);
// The TV's.
const PIC: Rect = rect(48.0, 96.0, 480.0, 280.0);
const FILE: Rect = rect(580.0, 96.0, 652.0, 594.0);
const FILE_SIZE: f32 = 22.0;
const FILE_LINE: f32 = 29.0;
/// The cache ids of drawn pictures (each new one takes the next).
const PIC_IDS: u32 = 0x4744_0000;
// The list's rows fit their frame; the file ends on the TV.
const _: () = assert!(ROWS as f32 * ROW <= LIST.h && FILE.y + FILE.h <= crate::ui::HEIGHT);

/// What a GamePad tap hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Tab(usize),
    Chip(usize),
    Row(usize),
    /// The scroll strip's upper (false) or lower half.
    Strip(bool),
    Back,
    Mid,
    Switch,
}

/// The picture shown: none, one of the menu's own, or one drawn here.
enum Pic {
    None,
    Menu(usize),
    Drawn(u32, Image),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PicKey {
    None,
    Menu(usize),
    /// A model's own picture files, best first (D56), and its file, to
    /// draw one from when it has none.
    Model(Vec<String>, String),
}

pub struct FieldGuide {
    cat: Catalog,
    rules: DhcRules,
    book: Book,
    guide: Guide,
    filter: Filter,
    pub shelf: Shelf,
    rows: Vec<Row>,
    focus: [usize; 2],
    first: [usize; 2],
    /// The file has the buttons: Up/Down scroll it, Left/Right browse.
    pub reading: bool,
    top: usize,
    skin: Option<usize>,
    /// The open file's lines wrapped for the TV: text, heading, indent.
    file: Vec<(String, bool, f32)>,
    file_key: Option<(Shelf, usize)>,
    pic_key: Option<PicKey>,
    pic: Pic,
    pic_count: u32,
}

impl FieldGuide {
    pub fn build(n: &Install, record: &c2_core::record::Record) -> Self {
        let shown = n.animals.len() - n.hidden;
        let items =
            |v: &mut dyn Iterator<Item = &str>| v.map(|s| Item::new(s, 0)).collect::<Vec<_>>();
        // Permits as the game's menu prices them (the Wii U setup shows none).
        let area_price = |k: usize| {
            n.rules
                .menu
                .areas
                .get(k.wrapping_sub(1))
                .map_or(0, |a| a.price)
        };
        let cat = Catalog {
            areas: n
                .areas
                .iter()
                .map(|a| Item {
                    stem: a.file.clone(),
                    ..Item::new(&a.name, area_price(a.number))
                })
                .collect(),
            animals: n
                .animals
                .iter()
                .take(shown)
                .map(|a| Item {
                    key: a.key.clone(),
                    ..Item::new(&a.name, a.price)
                })
                .collect(),
            weapons: items(&mut n.weapons.iter().map(String::as_str)),
            equipment: items(&mut EQUIPMENT_NAMES.into_iter()),
        };
        let rules = DhcRules {
            dhc: n.dhc.clone(),
            limits: Default::default(),
        };
        let first = n.areas.first().map_or("AREA1", |a| a.file.as_str());
        let neutral = n.rules.hunt(first, TimeOfDay::Day, Bits::ALL);
        let numbers: Vec<Option<u32>> = n.areas.iter().map(|a| Some(a.number as u32)).collect();
        let secrets: Vec<Vec<String>> = n
            .areas
            .iter()
            .map(|a| n.inst.secrets_on(&a.file).map(|s| s.name.clone()).collect())
            .collect();
        let registry = c2_core::load::species_registry(&n.vfs).and_then(Result::ok);
        let predation = n
            .vfs
            .read(c2_formats::predation::PATH)
            .ok()
            .map(|b| c2_formats::predation::Predation::parse(&b));
        let dialect = n.rules.dialect();
        let diet = |name: &str, ai: i32| {
            c2_core::dino::predation::diet(predation.as_ref(), name, dialect.then_some(ai), ai)
        };
        let book = Book::build(&Sources {
            cat: &cat,
            res: &neutral.res,
            raw: n.rules.raw(),
            areas: &numbers,
            secrets: &secrets,
            registry: registry.as_ref(),
            diet: &diet,
        });
        let guide = book.guide(&cat, Some(record));
        let filter = Filter::default();
        let rows = book.rows(&cat, &rules, &guide, &filter);
        FieldGuide {
            cat,
            rules,
            book,
            guide,
            filter,
            shelf: Shelf::Animals,
            rows,
            focus: [0; 2],
            first: [0; 2],
            reading: false,
            top: 0,
            skin: None,
            file: Vec::new(),
            file_key: None,
            pic_key: None,
            pic: Pic::None,
            pic_count: 0,
        }
    }

    pub fn len(&self) -> usize {
        match self.shelf {
            Shelf::Animals => self.rows.len(),
            Shelf::Areas => self.cat.areas.len(),
        }
    }

    pub fn focus(&self) -> usize {
        self.focus[self.shelf as usize]
    }

    fn row(&self) -> Option<&Row> {
        match self.shelf {
            Shelf::Animals => self.rows.get(self.focus()),
            Shelf::Areas => None,
        }
    }

    /// The focused animal's skin places (none: one skin, an area or an
    /// unidentified species).
    fn skins(&self) -> Vec<Option<SkinTile>> {
        match self.row() {
            Some(r) if r.entry.is_some() => self.book.skins(&self.guide, &r.name),
            _ => Vec::new(),
        }
    }

    fn set_focus(&mut self, row: usize) {
        let s = self.shelf as usize;
        self.focus[s] = row.min(self.len().saturating_sub(1));
        // Keep the focused row on the GamePad's page.
        let f = self.focus[s];
        if f < self.first[s] {
            self.first[s] = f;
        } else if f >= self.first[s] + ROWS {
            self.first[s] = f + 1 - ROWS;
        }
        self.top = 0;
        self.skin = None;
    }

    fn move_focus(&mut self, d: i32) {
        self.set_focus((self.focus() as i32 + d).max(0) as usize);
    }

    fn switch(&mut self) {
        self.shelf = match self.shelf {
            Shelf::Animals => Shelf::Areas,
            Shelf::Areas => Shelf::Animals,
        };
        self.reading = false;
        self.top = 0;
        self.skin = None;
    }

    /// The next skin place (`d` 1) or the one before; past either end, the
    /// species' own picture.
    fn step_skin(&mut self, d: i32) {
        let n = self.skins().len() as i32;
        if n == 0 {
            return;
        }
        let at = self.skin.map_or(-1, |k| k as i32);
        self.skin = usize::try_from((at + 1 + d).rem_euclid(n + 1) - 1).ok();
    }

    fn cycle_filter(&mut self, chip: usize) {
        if self.shelf != Shelf::Animals {
            return;
        }
        match chip {
            0 => self.filter.kind = self.filter.kind.next(),
            1 => self.filter.status = self.filter.status.next(),
            _ => self.filter.cycle_map(self.cat.areas.len()),
        }
        self.rows = self
            .book
            .rows(&self.cat, &self.rules, &self.guide, &self.filter);
        self.focus[0] = 0;
        self.first[0] = 0;
        self.top = 0;
        self.skin = None;
        self.reading = false;
    }

    /// Lines of the file the TV shows.
    fn file_rows() -> usize {
        (FILE.h / FILE_LINE) as usize
    }

    fn scroll(&mut self, d: i32) {
        let last = self.file.len().saturating_sub(Self::file_rows());
        self.top = (self.top as i32 + d).clamp(0, last as i32) as usize;
    }

    /// Button edges; whether anything changed.
    pub fn input(&mut self, buttons: u32) -> bool {
        use button::*;
        if buttons & R != 0 {
            self.switch();
        }
        if self.reading {
            for (bit, d) in [(UP, -1), (DOWN, 1)] {
                if buttons & bit != 0 {
                    self.scroll(d * 3);
                }
            }
            if buttons & LEFT != 0 {
                self.move_focus(-1);
            }
            if buttons & RIGHT != 0 {
                self.move_focus(1);
            }
            if buttons & (X | A) != 0 {
                self.step_skin(1);
            }
            if buttons & Y != 0 {
                self.step_skin(-1);
            }
        } else {
            for (bit, d) in [
                (UP, -1),
                (DOWN, 1),
                (LEFT, -(ROWS as i32)),
                (RIGHT, ROWS as i32),
            ] {
                if buttons & bit != 0 {
                    self.move_focus(d);
                }
            }
            if buttons & A != 0 && self.len() > 0 {
                self.reading = true;
            }
            if buttons & X != 0 {
                self.cycle_filter(0);
            }
            if buttons & Y != 0 {
                self.cycle_filter(1);
            }
            if buttons & L != 0 {
                self.cycle_filter(2);
            }
        }
        true
    }

    /// What a GamePad tap at (x, y) hits.
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some(t) = TABS.iter().position(|r| r.contains(x, y)) {
            return Some(Hit::Tab(t));
        }
        if self.shelf == Shelf::Animals {
            if let Some(c) = CHIPS.iter().position(|r| r.contains(x, y)) {
                return Some(Hit::Chip(c));
            }
        }
        for (r, h) in [(BACK, Hit::Back), (MID, Hit::Mid), (SWITCH, Hit::Switch)] {
            if r.contains(x, y) {
                return Some(h);
            }
        }
        if rect(LIST.x + LIST.w - 24.0, LIST.y, 24.0, LIST.h).contains(x, y) && self.len() > ROWS {
            return Some(Hit::Strip(y >= LIST.y + LIST.h * 0.5));
        }
        if LIST.contains(x, y) {
            let row = self.first[self.shelf as usize] + ((y - LIST.y) / ROW) as usize;
            return (row < self.len()).then_some(Hit::Row(row));
        }
        None
    }

    /// A GamePad tap: `Some(true)` asks to close the guide; `None`: it hit
    /// nothing.
    pub fn touch(&mut self, x: f32, y: f32) -> Option<bool> {
        match self.hit(x, y)? {
            Hit::Tab(t) if t != self.shelf as usize => self.switch(),
            Hit::Tab(_) => {}
            Hit::Chip(c) => self.cycle_filter(c),
            Hit::Row(r) if r == self.focus() => self.reading = !self.reading,
            Hit::Row(r) => self.set_focus(r),
            Hit::Strip(down) => {
                let s = self.shelf as usize;
                let last = self.len().saturating_sub(ROWS);
                self.first[s] = if down {
                    (self.first[s] + ROWS - 1).min(last)
                } else {
                    self.first[s].saturating_sub(ROWS - 1)
                };
            }
            Hit::Back if self.reading => self.reading = false,
            Hit::Back => return Some(true),
            Hit::Mid if !self.reading => self.reading = self.len() > 0,
            Hit::Mid if !self.skins().is_empty() => self.step_skin(1),
            Hit::Mid => self.move_focus(1),
            Hit::Switch => self.switch(),
        }
        Some(false)
    }

    /// Reads the focused file's text and draws its picture when they
    /// changed. `menu_pic(item)`: the menu's own picture of catalog animal
    /// `item`; `area_pic(a)`: of area `a`.
    pub fn sync(
        &mut self,
        n: &Install,
        font: &Font,
        record: &c2_core::record::Record,
        us: bool,
        menu_pic: impl Fn(usize) -> usize,
        area_pic: impl Fn(usize) -> usize,
    ) {
        let key = match self.shelf {
            Shelf::Animals => self.row().map(|r| (Shelf::Animals, r.item)),
            Shelf::Areas => {
                (self.focus() < self.cat.areas.len()).then_some((Shelf::Areas, self.focus()))
            }
        };
        if key != self.file_key {
            let lines = match key {
                Some((Shelf::Animals, i)) => {
                    self.book
                        .animal_lines(&self.cat, &self.rules, &self.guide, i, Some(record), us)
                }
                Some((Shelf::Areas, a)) => {
                    self.book
                        .area_lines(&self.cat, &self.rules, &self.guide, a, Some(record))
                }
                None => Vec::new(),
            };
            self.file.clear();
            for l in &lines {
                let (text, head) = line_text(l);
                let spaces = text.chars().take_while(|c| *c == ' ').count();
                let indent = spaces as f32 * measure(font, FILE_SIZE, " ");
                let body = text.trim_start();
                if body.is_empty() {
                    self.file.push((String::new(), head, 0.0));
                    continue;
                }
                for w in wrap(font, FILE_SIZE, FILE.w - 16.0 - indent, body) {
                    self.file.push((w, head, indent));
                }
            }
            self.file_key = key;
            self.top = 0;
        }
        let want = match (self.shelf, self.row()) {
            (Shelf::Areas, _) => PicKey::Menu(area_pic(self.focus())),
            (_, Some(r)) => match (r.entry, self.skin) {
                (None, _) => PicKey::None,
                (_, Some(k)) => self
                    .skins()
                    .get(k)
                    .cloned()
                    .flatten()
                    .map_or(PicKey::None, |t| PicKey::Model(t.pictures(), t.file)),
                (Some(_), None) if r.item < self.cat.animals.len() => {
                    PicKey::Menu(menu_pic(r.item))
                }
                (Some(e), None) => self
                    .book
                    .entries
                    .get(e)
                    .and_then(|e| e.file.clone())
                    .map_or(PicKey::None, |f| PicKey::Model(picture_files(&f, None), f)),
            },
            _ => PicKey::None,
        };
        if self.pic_key.as_ref() == Some(&want) {
            return;
        }
        self.pic = Pic::None;
        self.pic = match &want {
            PicKey::None => Pic::None,
            PicKey::Menu(i) => Pic::Menu(*i),
            PicKey::Model(pictures, file) => {
                // An empty frame (Triassic's 10th menu picture) is no picture.
                let own = pictures.iter().find_map(|p| {
                    let d = n.vfs.read(p).ok()?;
                    let t = c2_formats::tga::parse_console(&d).ok()?;
                    (!c2_formats::portrait::blank_picture(&t.pixels, t.width, t.height))
                        .then(|| Image::from_tga(&d))
                        .flatten()
                });
                let drawn = || {
                    n.vfs
                        .read(&format!("HUNTDAT/{file}"))
                        .ok()
                        .and_then(|d| Image::portrait(&d, PORTRAIT_BACK))
                };
                match own.or_else(drawn) {
                    Some(img) => {
                        self.pic_count = self.pic_count.wrapping_add(1);
                        Pic::Drawn(PIC_IDS | (self.pic_count & 0xffff), img)
                    }
                    None => Pic::None,
                }
            }
        };
        self.pic_key = Some(want);
    }
}

fn kind_label(k: Kind) -> &'static str {
    match k {
        Kind::All => "ALL",
        Kind::Dinosaurs => "DINOSAURS",
        Kind::Aquatic => "AQUATIC",
        Kind::Ambient => "AMBIENT",
    }
}

impl Menu {
    /// Opens the Field Guide (with a game).
    pub(super) fn open_guide(&mut self) {
        let Some(n) = self.install.as_ref() else {
            return;
        };
        self.guide = Some(alloc::boxed::Box::new(FieldGuide::build(n, &self.record)));
        self.page = super::Page::Guide;
        self.sync_guide();
        self.full = true;
    }

    fn sync_guide(&mut self) {
        let us = self.choice.units_us != 0;
        let (pic_dino, pic_area) = (self.bases.pic_dino, self.bases.pic_area);
        let (Some(g), Some(n)) = (self.guide.as_mut(), self.install.as_ref()) else {
            return;
        };
        g.sync(
            n,
            &self.font,
            &self.record,
            us,
            |i| pic_dino + i,
            |a| pic_area + a,
        );
    }

    /// Button edges on the guide; whether the screens changed.
    pub(super) fn guide_input(&mut self, buttons: u32) -> bool {
        let Some(g) = self.guide.as_mut() else {
            return false;
        };
        if buttons & button::B != 0 {
            if g.reading {
                g.reading = false;
            } else {
                self.close_guide();
                return true;
            }
        } else {
            g.input(buttons);
        }
        self.sync_guide();
        self.full = true;
        true
    }

    /// A GamePad tap on the guide; whether it hit anything.
    pub(super) fn guide_touch(&mut self, x: f32, y: f32) -> bool {
        let Some(g) = self.guide.as_mut() else {
            return false;
        };
        match g.touch(x, y) {
            None => return false,
            Some(true) => self.close_guide(),
            Some(false) => self.sync_guide(),
        }
        self.full = true;
        true
    }

    pub(super) fn close_guide(&mut self) {
        self.guide = None;
        self.go(super::Page::Title);
        self.focus = super::Id::FieldGuide;
        self.full = true;
    }

    /// The guide on `surface`: the lists on the GamePad, the file on the TV.
    pub(super) fn draw_guide(&self, c: &mut Canvas, surface: Surface) {
        let Some(g) = self.guide.as_deref() else {
            return;
        };
        match surface {
            Surface::GamePad => self.guide_lists(c, g),
            Surface::Tv => self.guide_file(c, g),
        }
    }

    fn guide_lists(&self, c: &mut Canvas, g: &FieldGuide) {
        let t = self.theme();
        let f = &self.font;
        c.text(f, 40.0, 26.0, 30.0, t.white, "FIELD GUIDE");
        for (i, (r, label)) in TABS.iter().zip(["ANIMALS", "AREAS"]).enumerate() {
            let on = g.shelf as usize == i;
            c.fill(*r, if on { t.focus } else { t.panel });
            c.frame(
                *r,
                if on { 3.0 } else { 2.0 },
                if on { t.white } else { t.edge },
            );
            c.text_centered(f, *r, 24.0, if on { t.white } else { t.text }, label);
        }
        if g.shelf == Shelf::Animals {
            let map = g
                .filter
                .map
                .and_then(|m| g.cat.areas.get(m))
                .map_or(String::from("ALL"), |a| a.name.to_uppercase());
            let chips = [
                (
                    format!("X KIND: {}", kind_label(g.filter.kind)),
                    g.filter.kind != Kind::All,
                ),
                (
                    format!("Y STATUS: {}", g.filter.status.label()),
                    g.filter.status != Default::default(),
                ),
                (format!("L MAP: {map}"), g.filter.map.is_some()),
            ];
            for (r, (label, lit)) in CHIPS.iter().zip(&chips) {
                c.fill(*r, if *lit { t.focus } else { t.panel });
                c.frame(*r, 2.0, if *lit { t.white } else { t.edge });
                c.text(
                    f,
                    r.x + 16.0,
                    r.y + (r.h - 22.0) * 0.5,
                    22.0,
                    if *lit { t.white } else { t.text },
                    label,
                );
            }
        }
        let first = g.first[g.shelf as usize];
        let n = g.len();
        for k in (first..n).take(ROWS) {
            let r = rect(
                LIST.x,
                LIST.y + (k - first) as f32 * ROW,
                LIST.w - 30.0,
                ROW - 6.0,
            );
            let focused = k == g.focus();
            c.fill(r, if focused { t.focus } else { t.panel });
            c.frame(
                r,
                if focused { 3.0 } else { 2.0 },
                if focused && !g.reading {
                    t.white
                } else if focused {
                    t.gold
                } else {
                    t.edge
                },
            );
            let (name, right, col, rcol) = match g.shelf {
                Shelf::Animals => {
                    let row = &g.rows[k];
                    match (row.entry, row.label) {
                        (None, _) => (row.name.clone(), "UNIDENTIFIED", t.dim, t.red),
                        (_, Some(l)) => (
                            row.name.clone(),
                            if l.starts_with("AMBIENT") {
                                "AMBIENT"
                            } else {
                                l
                            },
                            t.text,
                            t.dim,
                        ),
                        _ if row.found => (row.name.clone(), "FOUND", t.white, t.gold),
                        _ => (row.name.clone(), "", t.text, t.dim),
                    }
                }
                Shelf::Areas => (
                    g.cat.areas.get(k).map_or(String::new(), |a| a.name.clone()),
                    "SURVEY",
                    t.text,
                    t.dim,
                ),
            };
            let y = r.y + (r.h - 26.0) * 0.5;
            c.text(f, r.x + 16.0, y, 26.0, col, &name.to_uppercase());
            let w = measure(f, 22.0, right);
            c.text(
                f,
                r.x + r.w - 16.0 - w,
                r.y + (r.h - 22.0) * 0.5,
                22.0,
                rcol,
                right,
            );
        }
        if n == 0 {
            let why = if g.filter.narrows() && g.shelf == Shelf::Animals {
                "NO FILES MATCH THE FILTERS"
            } else {
                "NOTHING ON FILE"
            };
            c.text(f, LIST.x + 16.0, LIST.y + 12.0, 26.0, t.dim, why);
        }
        if n > ROWS {
            let track = rect(LIST.x + LIST.w - 14.0, LIST.y, 8.0, LIST.h - 6.0);
            c.fill(track, t.panel);
            c.frame(track, 1.0, t.edge);
            let h = (track.h * ROWS as f32 / n as f32).max(24.0);
            let y = track.y + (track.h - h) * first as f32 / (n - ROWS) as f32;
            c.fill(rect(track.x, y, track.w, h), t.text);
        }
        let skins = !g.skins().is_empty();
        let mid = match (g.reading, skins) {
            (false, _) => "A READ FILE",
            (true, true) => "X NEXT SKIN",
            (true, false) => "NEXT FILE",
        };
        for (r, label, lit) in [
            (BACK, if g.reading { "B LIST" } else { "B BACK" }, false),
            (MID, mid, false),
            (
                SWITCH,
                if g.shelf == Shelf::Animals {
                    "R AREAS"
                } else {
                    "R ANIMALS"
                },
                true,
            ),
        ] {
            c.fill(r, if lit { t.focus } else { t.panel });
            c.frame(r, 2.0, if lit { t.white } else { t.edge });
            c.text_centered(f, r, 24.0, if lit { t.white } else { t.text }, label);
        }
    }

    fn guide_file(&self, c: &mut Canvas, g: &FieldGuide) {
        let t = self.theme();
        let f = &self.font;
        c.text(
            f,
            48.0,
            28.0,
            26.0,
            t.white,
            "DINOHUNT CORP // DHC-OS // FIELD GUIDE",
        );
        c.fill(rect(48.0, 68.0, WIDTH - 96.0, 2.0), t.edge);
        let n = g.len();
        if n > 0 {
            let pos = format!("{}/{n}", g.focus() + 1);
            let w = measure(f, 24.0, &pos);
            c.text(f, WIDTH - 48.0 - w, 30.0, 24.0, t.dim, &pos);
        }
        c.fill(PIC.inset(-2.0), t.edge);
        c.fill(PIC, t.well);
        let row = g.row();
        let skins = g.skins();
        let unknown = row.is_some_and(|r| r.entry.is_none());
        let img = match &g.pic {
            Pic::None => None,
            Pic::Menu(i) => self.pic(*i).map(|img| (*i as u32, img)),
            Pic::Drawn(id, img) => Some((*id, img)),
        };
        match img {
            Some((id, img)) => {
                // The original menu pictures: their top 357x208 is the picture.
                let src = rect(
                    0.0,
                    0.0,
                    img.w as f32,
                    (img.w as f32 * 208.0 / 357.0).min(img.h as f32),
                );
                c.image_cached(
                    &mut self.tiles.borrow_mut(),
                    id,
                    img,
                    src,
                    PIC,
                    Clip::None,
                    1.0,
                );
            }
            None if unknown || g.skin.is_some() => c.text_centered(f, PIC, 96.0, t.dim, "???"),
            None if n > 0 => c.text_centered(f, PIC, 24.0, t.dim, "NO IMAGE ON FILE"),
            None => {}
        }
        // Under the picture: name, kind, status, skin, keys.
        let (name, kind, status, scol) = match (g.shelf, row) {
            (Shelf::Animals, Some(r)) => {
                let (s, col) = match (r.entry, r.found) {
                    (None, _) => ("UNIDENTIFIED", t.red),
                    (_, true) => ("FOUND", t.white),
                    _ => ("NOT FOUND YET", t.dim),
                };
                (
                    r.name.clone(),
                    r.label.unwrap_or(if unknown { "" } else { "DINOSAUR" }),
                    s,
                    col,
                )
            }
            (Shelf::Areas, _) => (
                g.cat
                    .areas
                    .get(g.focus())
                    .map_or(String::new(), |a| a.name.clone()),
                "AREA SURVEY",
                "",
                t.text,
            ),
            _ => (String::new(), "", "", t.text),
        };
        let x = PIC.x;
        c.text(f, x, 396.0, 34.0, t.white, &name.to_uppercase());
        c.text(f, x, 442.0, 24.0, t.text, kind);
        c.text(f, x, 474.0, 24.0, scol, status);
        if !skins.is_empty() {
            let which = match g.skin {
                None => String::from("OWN"),
                Some(k) => skins
                    .get(k)
                    .and_then(Option::as_ref)
                    .map_or(String::from("???"), |s| s.name.to_uppercase()),
            };
            let at = g.skin.map_or(0, |k| k + 1);
            c.text(
                f,
                x,
                506.0,
                24.0,
                t.gold,
                &format!("SKIN {at}/{}: {which}", skins.len()),
            );
        }
        let keys: &[&str] = match (g.reading, skins.is_empty()) {
            (false, _) => &[
                "A  READ THE FILE",
                "X / Y / L  FILTERS",
                "R  ANIMALS / AREAS",
            ],
            (true, true) => &[
                "UP / DOWN  SCROLL",
                "LEFT / RIGHT  BROWSE",
                "B  BACK TO THE LIST",
            ],
            (true, false) => &["UP / DOWN  SCROLL", "LEFT / RIGHT  BROWSE", "X / Y  SKINS"],
        };
        for (i, k) in keys.iter().enumerate() {
            c.text(f, x, 576.0 + i as f32 * 32.0, 22.0, t.dim, k);
        }
        // The file.
        let rows = FieldGuide::file_rows();
        for (i, (text, head, indent)) in g.file.iter().skip(g.top).take(rows).enumerate() {
            let y = FILE.y + i as f32 * FILE_LINE;
            c.text(
                f,
                FILE.x + indent,
                y,
                FILE_SIZE,
                if *head { t.white } else { t.text },
                text,
            );
        }
        if g.file.len() > rows {
            let track = rect(WIDTH - 40.0, FILE.y, 6.0, FILE.h);
            c.fill(track, t.panel);
            let h = (track.h * rows as f32 / g.file.len() as f32).max(24.0);
            let y = track.y + (track.h - h) * g.top as f32 / (g.file.len() - rows) as f32;
            c.fill(
                rect(track.x, y, track.w, h),
                if g.reading { t.white } else { t.dim },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::HEIGHT;

    #[test]
    fn gamepad_places_do_not_overlap() {
        let mut all: Vec<Rect> = TABS.to_vec();
        all.extend(CHIPS);
        all.extend([LIST, BACK, MID, SWITCH]);
        for (i, a) in all.iter().enumerate() {
            assert!(a.x >= 0.0 && a.y >= 0.0 && a.x + a.w <= WIDTH && a.y + a.h <= HEIGHT);
            for b in &all[i + 1..] {
                let apart =
                    a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
    }
}

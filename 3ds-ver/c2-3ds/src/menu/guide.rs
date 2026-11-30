//! The Field Guide on the 3DS (FIELD GUIDE on the DHC OS title): the
//! shared console book (`c2_core::dhc::book`) with the animals' and areas'
//! lists on the bottom screen and the focused one's picture and file on the
//! top screen. Pictures are 2D only: an animal's menu picture, else the
//! one `c2-cook` draws from its model (`C2RS/MENU/R/<key>.TX`), which is
//! also how each skin is shown (no 3D view). The animals' list takes the
//! kind, status and map filters (`dhc::filter`, no text search).
//!
//! The guide is built on entering it and let go on leaving, with one
//! picture loaded at a time.

use c2_core::area::TimeOfDay;
use c2_core::dhc::book::{line_text, Book, Row, SkinTile, Sources};
use c2_core::dhc::filter::Filter;
use c2_core::dhc::guide::Guide;
use c2_core::dhc::Catalog;
use c2_formats::bits::Bits;
use c2_vfs::Vfs;

use super::guide_layout::{self as gl, Hit};
use super::{Keys, Menu, Step};
use crate::gpu::Texture;
use crate::ui::load;

/// The two lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shelf {
    Animals,
    Areas,
}

impl Shelf {
    fn index(self) -> usize {
        self as usize
    }
}

/// Which file the cached text is.
type FileKey = (Shelf, usize);

pub(super) struct FieldGuide {
    /// The hunt menu's lists, its hidden animals left out (they are found
    /// like secret ones).
    pub cat: Catalog,
    /// Per catalog animal, its menu picture (the hunt menu's).
    pics: Vec<String>,
    pub book: Book,
    pub guide: Guide,
    pub filter: Filter,
    pub shelf: Shelf,
    /// The animals the filter lets through.
    pub rows: Vec<Row>,
    /// The focused row of each list.
    pub focus: [usize; 2],
    /// The file has the D-pad: Up/Down scroll it, Left/Right browse.
    pub reading: bool,
    /// The file's first line shown.
    pub top: usize,
    /// The skin place shown; `None`: the species' own picture.
    pub skin: Option<usize>,
    /// The open file's lines, wrapped, and which file they are.
    pub file: Option<(FileKey, Vec<(String, bool)>)>,
    /// The picture shown: its files, best first (none: no picture), and
    /// the texture of the first one there.
    pub pic: Option<(Vec<String>, Option<Texture>)>,
}

impl FieldGuide {
    fn build(vfs: &Vfs, m: &Menu) -> Self {
        let shown: Vec<usize> = (0..m.dinos.len())
            .filter(|&i| !m.hidden_dinos.has(i))
            .collect();
        // The hunt menu's items, which keep their menu-order keys.
        let cat = Catalog {
            animals: shown
                .iter()
                .filter_map(|&i| m.term.cat.animals.get(i).cloned())
                .collect(),
            ..m.term.cat.clone()
        };
        let pics = shown
            .iter()
            .map(|&i| m.dinos[i].1.pic_path.clone())
            .collect();
        let stems: Vec<&str> = m.areas.iter().map(|(s, _)| s.as_str()).collect();
        let first = stems.first().copied().unwrap_or("AREA1");
        let neutral = m.rules.hunt(first, TimeOfDay::Day, Bits::ALL);
        let numbers: Vec<Option<u32>> = stems.iter().map(|s| c2_formats::mee::area_of(s)).collect();
        let inst = crate::instance_rules::get();
        let secrets: Vec<Vec<String>> = stems
            .iter()
            .map(|s| inst.secrets_on(s).map(|x| x.name.clone()).collect())
            .collect();
        let registry = c2_core::load::species_registry(vfs).and_then(Result::ok);
        let predation = vfs
            .read(c2_formats::predation::PATH)
            .ok()
            .map(|b| c2_formats::predation::Predation::parse(&b));
        let dialect = m.rules.dialect();
        let diet = |name: &str, ai: i32| {
            c2_core::dino::predation::diet(predation.as_ref(), name, dialect.then_some(ai), ai)
        };
        let book = Book::build(&Sources {
            cat: &cat,
            res: &neutral.res,
            raw: m.rules.raw(),
            areas: &numbers,
            secrets: &secrets,
            registry: registry.as_ref(),
            diet: &diet,
        });
        let guide = book.guide(&cat, Some(&m.record));
        let filter = Filter::default();
        let rows = book.rows(&cat, &m.term.rules, &guide, &filter);
        FieldGuide {
            cat,
            pics,
            book,
            guide,
            filter,
            shelf: Shelf::Animals,
            rows,
            focus: [0; 2],
            reading: false,
            top: 0,
            skin: None,
            file: None,
            pic: None,
        }
    }

    /// How many rows the shown list has.
    pub fn len(&self) -> usize {
        match self.shelf {
            Shelf::Animals => self.rows.len(),
            Shelf::Areas => self.cat.areas.len(),
        }
    }

    pub fn focus(&self) -> usize {
        self.focus[self.shelf.index()]
    }

    /// The focused animal's row.
    pub fn row(&self) -> Option<&Row> {
        match self.shelf {
            Shelf::Animals => self.rows.get(self.focus()),
            Shelf::Areas => None,
        }
    }

    /// The focused animal's skin places (none for one skin, an area or an
    /// unidentified species).
    pub fn skins(&self) -> Vec<Option<SkinTile>> {
        match self.row() {
            Some(r) if r.entry.is_some() => self.book.skins(&self.guide, &r.name),
            _ => Vec::new(),
        }
    }

    /// The file the focused row opens.
    fn key(&self) -> Option<FileKey> {
        let item = match self.shelf {
            Shelf::Animals => self.row()?.item,
            Shelf::Areas => self.focus(),
        };
        Some((self.shelf, item))
    }

    /// The picture for the focused row and skin: `None` for none (an
    /// unidentified species, a skin not found yet).
    /// The picture files for the focused row and skin, best first; empty
    /// for none (an unidentified species, a skin not found yet). A model's
    /// own picture (`S`, D56: supplied, or the menu picture drawn for it)
    /// comes before the one drawn from it (`R`).
    fn pic_paths(&self, areas: &[String]) -> Vec<String> {
        let model = |key: &str| {
            vec![
                format!("C2RS/MENU/S/{key}.TX"),
                format!("C2RS/MENU/R/{key}.TX"),
            ]
        };
        match self.shelf {
            Shelf::Areas => areas.get(self.focus()).cloned().into_iter().collect(),
            Shelf::Animals => {
                let Some((r, Some(entry))) = self.row().map(|r| (r, r.entry)) else {
                    return Vec::new();
                };
                if let Some(k) = self.skin {
                    return self
                        .skins()
                        .get(k)
                        .and_then(Option::as_ref)
                        .map_or(Vec::new(), |t| model(&t.model));
                }
                match self.pics.get(r.item) {
                    Some(p) => vec![p.clone()],
                    None => self
                        .book
                        .entries
                        .get(entry)
                        .and_then(|e| e.model.as_deref())
                        .map_or(Vec::new(), model),
                }
            }
        }
    }

    fn set_focus(&mut self, row: usize) {
        let n = self.len();
        self.focus[self.shelf.index()] = row.min(n.saturating_sub(1));
        self.top = 0;
        self.skin = None;
    }

    fn move_focus(&mut self, d: i32) {
        let row = (self.focus() as i32 + d).max(0) as usize;
        self.set_focus(row);
    }

    fn switch(&mut self, shelf: Shelf) {
        if self.shelf != shelf {
            self.shelf = shelf;
            self.reading = false;
            self.top = 0;
            self.skin = None;
        }
    }

    /// The next skin place (`d` 1) or the one before (-1); past either
    /// end, the species' own picture.
    fn step_skin(&mut self, d: i32) {
        let n = self.skins().len() as i32;
        if n == 0 {
            return;
        }
        // Positions: -1 the species' own, then 0..n.
        let at = self.skin.map_or(-1, |k| k as i32);
        let next = (at + 1 + d).rem_euclid(n + 1) - 1;
        self.skin = usize::try_from(next).ok();
    }

    /// Cycles filter `chip` (0 kind, 1 status, 2 map); the list starts
    /// from its top.
    fn cycle_filter(&mut self, chip: usize, rules: &c2_core::dhc::Rules) {
        if self.shelf != Shelf::Animals {
            return;
        }
        match chip {
            0 => self.filter.kind = self.filter.kind.next(),
            1 => self.filter.status = self.filter.status.next(),
            _ => self.filter.cycle_map(self.cat.areas.len()),
        }
        self.rows = self.book.rows(&self.cat, rules, &self.guide, &self.filter);
        self.focus[0] = 0;
        self.top = 0;
        self.skin = None;
        self.reading = false;
    }
}

impl Menu {
    /// The Field Guide is open.
    pub fn guide_active(&self) -> bool {
        self.step == Step::Guide
    }

    /// Back to the title; the guide is let go.
    fn close_guide(&mut self) {
        self.guide = None;
        self.step = Step::Title;
    }

    /// One frame of the guide's input.
    pub fn guide_input(&mut self, k: Keys, tap: Option<(f32, f32)>) {
        if k.start {
            self.close_guide();
            return;
        }
        let rules = &self.term.rules;
        let Some(g) = self.guide.as_mut() else {
            if k.b || k.l {
                self.close_guide();
            }
            return;
        };
        if k.b || k.l {
            if g.reading {
                g.reading = false;
            } else {
                self.close_guide();
                return;
            }
        }
        if k.r {
            let other = match g.shelf {
                Shelf::Animals => Shelf::Areas,
                Shelf::Areas => Shelf::Animals,
            };
            g.switch(other);
        }
        if g.reading {
            let len = g.file.as_ref().map_or(0, |(_, l)| l.len());
            if k.up {
                g.top = gl::scroll(g.top, -1, len);
            }
            if k.down {
                g.top = gl::scroll(g.top, 1, len);
            }
            if k.left {
                g.move_focus(-1);
            }
            if k.right {
                g.move_focus(1);
            }
            if k.x || k.a {
                g.step_skin(1);
            }
            if k.y {
                g.step_skin(-1);
            }
        } else {
            if k.up {
                g.move_focus(-1);
            }
            if k.down {
                g.move_focus(1);
            }
            if k.left {
                g.move_focus(-(gl::ROWS as i32));
            }
            if k.right {
                g.move_focus(gl::ROWS as i32);
            }
            if k.a && g.len() > 0 {
                g.reading = true;
            }
            if k.x {
                g.cycle_filter(0, rules);
            }
            if k.y {
                g.cycle_filter(1, rules);
            }
            if k.select {
                g.cycle_filter(2, rules);
            }
        }
        let Some((x, y)) = tap else {
            return;
        };
        let chips = g.shelf == Shelf::Animals;
        match gl::hit(x, y, chips, g.len(), g.focus()) {
            Some(Hit::Tab(0)) => g.switch(Shelf::Animals),
            Some(Hit::Tab(_)) => g.switch(Shelf::Areas),
            Some(Hit::Chip(c)) => g.cycle_filter(c, rules),
            Some(Hit::Row(r)) if r == g.focus() => g.reading = !g.reading,
            Some(Hit::Row(r)) => g.set_focus(r),
            Some(Hit::Back) if g.reading => g.reading = false,
            Some(Hit::Back) => self.close_guide(),
            Some(Hit::Mid) if !g.reading => g.reading = g.len() > 0,
            Some(Hit::Mid) if !g.skins().is_empty() => g.step_skin(1),
            Some(Hit::Mid) => g.move_focus(1),
            Some(Hit::Switch) => {
                let other = match g.shelf {
                    Shelf::Animals => Shelf::Areas,
                    Shelf::Areas => Shelf::Animals,
                };
                g.switch(other);
            }
            None => {}
        }
    }

    /// Builds the guide on entry; reads the focused file's text and loads
    /// its picture when they change.
    pub(super) fn guide_sync(&mut self, vfs: &Vfs) {
        if self.guide.is_none() {
            let g = FieldGuide::build(vfs, self);
            self.guide = Some(Box::new(g));
        }
        let us = self.save.options.sys != 0;
        let areas: Vec<String> = self.areas.iter().map(|a| a.1.pic_path.clone()).collect();
        let (rules, rec) = (&self.term.rules, &self.record);
        let Some(g) = self.guide.as_mut() else {
            return;
        };
        let key = g.key();
        if g.file.as_ref().map(|(k, _)| Some(*k)) != Some(key) {
            g.file = key.map(|(shelf, i)| {
                let lines = match shelf {
                    Shelf::Animals => {
                        g.book
                            .animal_lines(&g.cat, rules, &g.guide, i, Some(rec), us)
                    }
                    Shelf::Areas => g.book.area_lines(&g.cat, rules, &g.guide, i, Some(rec)),
                };
                let text: Vec<(String, bool)> = lines.iter().map(line_text).collect();
                ((shelf, i), gl::wrap(&text, gl::FILE_CHARS))
            });
            g.top = 0;
        }
        let paths = g.pic_paths(&areas);
        if g.pic.as_ref().map(|(p, _)| p) != Some(&paths) {
            // The old picture goes before the new one loads.
            g.pic = None;
            let tex = paths.iter().find_map(|p| load(vfs, p));
            g.pic = Some((paths, tex));
        }
    }
}

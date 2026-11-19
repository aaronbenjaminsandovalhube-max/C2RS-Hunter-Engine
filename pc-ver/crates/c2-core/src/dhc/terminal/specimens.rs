//! The field manual as a database (PC and Android): an index of the
//! catalog's areas, animals and weapons (and the unlisted species the
//! hunter found, `dhc::guide`), and one item's file, shown after a short
//! retrieval sequence. A file opens from the index or from the hunt setup
//! ([`Action::Inspect`]) and goes back where it came from; a file's links
//! (an area's animals and weapons, a weapon's areas) open their own files,
//! which go back to it, and an animal's skins found switch its model.
//! Left and right step the shown file to the one before or after it in its
//! list (wrapping), at once, as browsing. What a file says is
//! `dhc::specimen`, `dhc::survey` and `dhc::armoury`.

use alloc::string::String;
use alloc::vec::Vec;

use super::{Action, FileRef, Screen, Terminal};
use crate::dhc::guide::{Unlisted, UNKNOWN_NAME};
use crate::dhc::specimen::{retrieve_log, retrieve_shown, RETRIEVE_S};
use crate::dhc::{armoury, survey, Item, Tab};

/// What a file's link does when picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// Opens item `i` of the guide's list (`Terminal::guide_item`).
    File(Tab, usize),
    /// Shows skin `k` of the animal's skins found in its model (picked
    /// again: its own model).
    Skin(usize),
}

/// The index's lists, in the setup's order.
pub const INDEX_TABS: [Tab; 3] = [Tab::Area, Tab::Targets, Tab::Arms];

/// Tiles in a row of the skin box.
pub const SKIN_COLS: usize = 4;

/// Files opened from links before the oldest is forgotten.
const MAX_FILES: usize = 8;

impl Terminal {
    /// The index's list.
    pub fn index_tab(&self) -> Tab {
        self.index_tab
    }

    /// The focused row of the index's list.
    pub fn index_row(&self) -> usize {
        self.index_rows[self.index_tab.index()]
    }

    /// The file shown (none: no file open).
    pub fn open_file_ref(&self) -> Option<FileRef> {
        self.files.last().copied()
    }

    /// How many items the guide lists of `kind`: the catalog's, and for
    /// animals the unlisted species found after them, then the
    /// unidentified ones.
    pub fn guide_len(&self, kind: Tab) -> usize {
        let n = self.cat.list(kind).len();
        if kind == Tab::Targets {
            n + self.guide.found.len() + self.guide.unknown.len()
        } else {
            n
        }
    }

    /// Item `i` of the guide's list `kind`: the catalog's item, or past
    /// the catalog's animals an unlisted species found (its name; no
    /// price, never picked), or an unidentified one ([`UNKNOWN_NAME`]).
    pub fn guide_item(&self, kind: Tab, i: usize) -> Option<Item> {
        let list = self.cat.list(kind);
        match list.get(i) {
            Some(it) => Some(it.clone()),
            None if kind == Tab::Targets => match self.guide.found.get(i - list.len()) {
                Some(f) => Some(Item::new(&f.name, 0)),
                None => self.guide_unknown(i).map(|_| Item::new(UNKNOWN_NAME, 0)),
            },
            None => None,
        }
    }

    /// The unidentified species guide item `i` of the animals is, when it
    /// is one. Its name is for the platform's bookkeeping only: never show
    /// it.
    pub fn guide_unknown(&self, i: usize) -> Option<&Unlisted> {
        let at = i.checked_sub(self.cat.animals.len() + self.guide.found.len())?;
        self.guide.unknown.get(at)
    }

    /// Whether guide item `i` of the animals is an unlisted species found
    /// (not in the hunt setup, and not an unidentified one).
    pub fn guide_unlisted(&self, i: usize) -> bool {
        let n = self.cat.animals.len();
        i >= n && i < n + self.guide.found.len()
    }

    /// The kind of find guide item `i` of the animals is, when it is an
    /// unlisted species found.
    pub fn guide_find(&self, i: usize) -> Option<crate::dhc::guide::Find> {
        self.guide_unlisted(i)
            .then(|| self.guide.found.get(i - self.cat.animals.len()))
            .flatten()
            .map(|u| u.kind)
    }

    /// The shown file's item (index into its list of the guide).
    pub fn file(&self) -> usize {
        self.files.last().map_or(0, |f| f.i)
    }

    /// The shown file's list: an area, an animal or a weapon.
    pub fn file_kind(&self) -> Tab {
        self.files.last().map_or(Tab::Targets, |f| f.kind)
    }

    /// The shown file's focused link.
    pub fn file_link(&self) -> Option<usize> {
        self.files.last().and_then(|f| f.link)
    }

    /// The skin the shown animal's model shows (index into its skins
    /// found; none: its own model).
    pub fn file_skin(&self) -> Option<usize> {
        self.files.last().and_then(|f| f.skin)
    }

    /// The skins found of the shown animal (none for another file).
    pub fn file_skins(&self) -> &[crate::dhc::guide::Skin] {
        match self.files.last() {
            Some(f) if f.kind == Tab::Targets => match self.cat.animals.get(f.i) {
                Some(a) => self.guide.skins_of(&a.name),
                None => &[],
            },
            _ => &[],
        }
    }

    /// The shown animal's skin places, found or not (none for another
    /// file, or an animal with one skin only).
    pub fn file_slots(&self) -> &[Option<usize>] {
        match self.files.last() {
            Some(f) if f.kind == Tab::Targets => match self.cat.animals.get(f.i) {
                Some(a) => self.guide.slots_of(&a.name),
                None => &[],
            },
            _ => &[],
        }
    }

    /// The skin box's focused place (none: the box is closed).
    pub fn skin_picker(&self) -> Option<usize> {
        self.files.last().and_then(|f| f.picker)
    }

    /// The unlisted species found that may turn up on area `area`, by
    /// their index in the guide's animals.
    pub fn found_on(&self, area: usize) -> Vec<usize> {
        let n = self.cat.animals.len();
        self.guide
            .found
            .iter()
            .enumerate()
            .filter(|(_, f)| f.areas.contains(&area))
            .map(|(j, _)| n + j)
            .collect()
    }

    /// How many of the species named in `appear` (those that may turn up
    /// on an area) the guide does not know: neither the catalog lists
    /// them nor has the hunter found them.
    pub fn unknown(&self, appear: &[String]) -> usize {
        survey::unknown_beside(&self.cat, &self.guide.found, appear)
    }

    /// The open files, oldest first (the shown one last).
    pub fn files(&self) -> &[FileRef] {
        &self.files
    }

    /// The screen the first open file goes back to.
    pub fn file_from(&self) -> Screen {
        self.file_from
    }

    /// The shown file's links, in the order its lines list them: an
    /// area's animals and weapons (each only when the island rules
    /// restrict them) and the unlisted species found there, a weapon's
    /// areas, an animal's skins found.
    pub fn links(&self) -> Vec<Link> {
        let files = |v: Vec<(Tab, usize)>| v.into_iter().map(|(t, i)| Link::File(t, i));
        match self.files.last() {
            // As the survey lists them: the animals, those identified,
            // the weapons.
            Some(f) if f.kind == Tab::Area => {
                let (animals, arms): (Vec<_>, Vec<_>) = survey::links(&self.cat, &self.rules, f.i)
                    .into_iter()
                    .partition(|l| l.0 == Tab::Targets);
                let found = self.found_on(f.i).into_iter().map(|i| (Tab::Targets, i));
                files(animals.into_iter().chain(found).chain(arms).collect()).collect()
            }
            Some(f) if f.kind == Tab::Arms => {
                files(armoury::links(&self.cat, &self.rules, f.i)).collect()
            }
            // An unidentified species: the areas it is reported on.
            Some(f) if f.kind == Tab::Targets && self.guide_unknown(f.i).is_some() => {
                let areas = self.guide_unknown(f.i).map_or(&[][..], |u| &u.areas[..]);
                files(areas.iter().map(|&a| (Tab::Area, a)).collect()).collect()
            }
            Some(_) => (0..self.file_skins().len()).map(Link::Skin).collect(),
            None => Vec::new(),
        }
    }

    /// The file is still being retrieved (its log shows, not the file).
    pub fn retrieving(&self) -> bool {
        self.screen == Screen::Specimen && self.clock() < RETRIEVE_S
    }

    /// The shown file's retrieval log.
    pub fn retrieve_log(&self) -> Vec<String> {
        let kind = self.file_kind();
        let name = self.guide_item(kind, self.file()).map(|a| a.name);
        retrieve_log(kind, name.as_deref().unwrap_or(""), self.specimen_models)
    }

    /// Lines of the retrieval log shown so far.
    pub fn retrieve_shown(&self) -> usize {
        retrieve_shown(self.retrieve_log().len(), self.clock())
    }

    /// Opens the file of item `i` of `kind`, to go back to `from`.
    pub(super) fn open_file(&mut self, kind: Tab, i: usize, from: Screen) {
        if kind == Tab::Gear || i >= self.guide_len(kind) {
            return;
        }
        self.files.clear();
        self.files.push(FileRef {
            kind,
            i,
            link: None,
            skin: None,
            picker: None,
        });
        self.file_from = from;
        if from == Screen::Specimens {
            self.index_tab = kind;
            self.index_rows[kind.index()] = self
                .index_view(kind)
                .iter()
                .position(|&j| j == i)
                .unwrap_or(0);
        }
        self.go(Screen::Specimen);
    }

    /// Opens link `k` of the shown file. A file already open is shown again
    /// (the ones after it close); a new one is retrieved. A skin's link
    /// shows that skin, or the animal's own model again.
    fn open_link(&mut self, k: usize) {
        let Some(link) = self.links().get(k).copied() else {
            return;
        };
        if let Some(top) = self.files.last_mut() {
            top.link = Some(k);
        }
        let (kind, i) = match link {
            Link::File(kind, i) => (kind, i),
            Link::Skin(s) => {
                if let Some(top) = self.files.last_mut() {
                    top.skin = (top.skin != Some(s)).then_some(s);
                }
                return;
            }
        };
        if let Some(at) = self.files.iter().position(|f| (f.kind, f.i) == (kind, i)) {
            self.files.truncate(at + 1);
            self.show_retrieved();
            return;
        }
        if self.files.len() >= MAX_FILES {
            self.files.remove(0);
        }
        self.files.push(FileRef {
            kind,
            i,
            link: None,
            skin: None,
            picker: None,
        });
        self.go(Screen::Specimen);
    }

    /// Closes the shown file: back to the one it was opened from, else
    /// where the first came from.
    fn close_file(&mut self) {
        self.files.pop();
        if self.files.is_empty() {
            self.go(self.file_from);
        } else {
            self.show_retrieved();
        }
    }

    /// Steps the shown file `step` items along its list (wrapping) and
    /// shows it at once, its link focus cleared. The index (or the setup's
    /// list) the first file came from follows, so going back lands on it.
    fn browse(&mut self, step: isize) {
        let first = self.files.len() == 1;
        let Some(kind) = self.files.last().map(|f| f.kind) else {
            return;
        };
        // A file opened from the setup browses the setup's list.
        // and one opened from the index, the index's (filtered) list.
        let view: Vec<usize> = if first && self.file_from == Screen::Specimens {
            self.index_view(kind)
        } else if first && self.file_from == Screen::Setup {
            (0..self.cat.list(kind).len()).collect()
        } else {
            (0..self.guide_len(kind)).collect()
        };
        let n = view.len();
        let Some(top) = self.files.last_mut().filter(|_| n >= 2) else {
            return;
        };
        let at = view.iter().position(|&j| j == top.i).unwrap_or(0);
        let pos = (at as isize + step).rem_euclid(n as isize) as usize;
        let i = view[pos];
        *top = FileRef {
            kind,
            i,
            link: None,
            skin: None,
            picker: None,
        };
        if first {
            match self.file_from {
                Screen::Specimens => self.index_rows[kind.index()] = pos,
                Screen::Setup if self.tab == kind => self.rows[kind.index()] = i,
                _ => {}
            }
        }
        self.show_retrieved();
    }

    /// Shows the top file at once (it was retrieved before).
    fn show_retrieved(&mut self) {
        self.go(Screen::Specimen);
        self.step(RETRIEVE_S);
    }

    pub(super) fn act_specimens(&mut self, a: Action) {
        if self.act_filter(a) {
            return;
        }
        let tab = self.index_tab;
        let view = self.index_view(tab);
        let n = view.len();
        let last = n.saturating_sub(1);
        let row = &mut self.index_rows[tab.index()];
        let at = INDEX_TABS.iter().position(|&t| t == tab).unwrap_or(1);
        match a {
            Action::Up => *row = row.saturating_sub(1),
            Action::Down => *row = (*row + 1).min(last),
            Action::Left => self.index_tab = INDEX_TABS[(at + 2) % 3],
            Action::Right => self.index_tab = INDEX_TABS[(at + 1) % 3],
            Action::Tab(t) if INDEX_TABS.contains(&t) => self.index_tab = t,
            Action::Focus(i) if i < n => *row = i,
            Action::Pick(i) => {
                if let Some(&g) = view.get(i) {
                    self.open_file(tab, g, Screen::Specimens)
                }
            }
            Action::Confirm | Action::Inspect => {
                if let Some(&g) = view.get((*row).min(last)) {
                    self.open_file(tab, g, Screen::Specimens)
                }
            }
            Action::Back => self.go(Screen::Main),
            _ => {}
        }
    }

    /// The skin box, open on the shown animal's file: it takes the keys.
    /// The arrows move the focus over the places, a pick shows a skin
    /// found (one never found only tells so); Inspect and Back close it.
    fn act_skin_box(&mut self, a: Action) {
        let n = self.file_slots().len();
        let Some(top) = self.files.last_mut() else {
            return;
        };
        let at = top.picker.unwrap_or(0);
        match a {
            Action::Back | Action::Inspect => top.picker = None,
            Action::Left => top.picker = Some(at.saturating_sub(1)),
            Action::Right => top.picker = Some((at + 1).min(n - 1)),
            Action::Up if at >= SKIN_COLS => top.picker = Some(at - SKIN_COLS),
            Action::Down if at + SKIN_COLS < n => top.picker = Some(at + SKIN_COLS),
            Action::Focus(i) if i < n => top.picker = Some(i),
            Action::Pick(i) if i < n => {
                top.picker = Some(i);
                self.show_slot(i);
            }
            Action::Confirm => self.show_slot(at),
            _ => {}
        }
    }

    /// Shows the skin at place `i` in the model, or its own model again
    /// when it is the one shown. A place not found does nothing.
    fn show_slot(&mut self, i: usize) {
        let Some(k) = self.file_slots().get(i).copied().flatten() else {
            return;
        };
        if let Some(top) = self.files.last_mut() {
            top.skin = (top.skin != Some(k)).then_some(k);
        }
    }

    /// Opens the skin box on the shown animal's file, focused on the skin
    /// shown, else the first found, else the first place.
    fn open_skin_box(&mut self) {
        let slots = self.file_slots();
        if slots.len() < 2 {
            return;
        }
        let shown = self.file_skin();
        let at = slots
            .iter()
            .position(|s| s.is_some() && *s == shown)
            .or_else(|| slots.iter().position(Option::is_some))
            .unwrap_or(0);
        if let Some(top) = self.files.last_mut() {
            top.picker = Some(at);
        }
    }

    pub(super) fn act_specimen(&mut self, a: Action) {
        if self.skin_picker().is_some() && !self.retrieving() {
            self.act_skin_box(a);
            return;
        }
        let links = self.links().len();
        match a {
            Action::Inspect if !self.retrieving() => self.open_skin_box(),
            Action::Back => self.close_file(),
            // Skipping the retrieval shows the file.
            _ if self.retrieving() => {
                if matches!(a, Action::Skip | Action::Confirm | Action::Pick(_)) {
                    self.skip_retrieval();
                }
            }
            Action::Left => self.browse(-1),
            Action::Right => self.browse(1),
            // The links take the focus; a pick opens one.
            Action::Up | Action::Down if links > 0 => {
                if let Some(top) = self.files.last_mut() {
                    top.link = Some(match (a, top.link) {
                        (Action::Down, None) => 0,
                        (Action::Down, Some(k)) => (k + 1).min(links - 1),
                        (_, k) => k.unwrap_or(0).saturating_sub(1),
                    });
                }
            }
            Action::Focus(k) if k < links => {
                if let Some(top) = self.files.last_mut() {
                    top.link = Some(k);
                }
            }
            Action::Pick(k) if k < links => self.open_link(k),
            Action::Confirm => match self.file_link().filter(|&k| k < links) {
                Some(k) => self.open_link(k),
                // A file without a focused link closes (the pad's A).
                None => self.close_file(),
            },
            _ => {}
        }
    }

    /// Shows the open file now, as if its retrieval had run.
    fn skip_retrieval(&mut self) {
        self.step(RETRIEVE_S);
    }
}

//! The recipe page (Add-ons tab): a recipe (`recipes/*.toml`) dropped on
//! the window or opened, a folder given for each of its entries (picked,
//! dropped, or found in a downloads folder), each checked against the
//! recipe's hashes off the UI thread. Only the files the recipe lists are
//! taken from a folder. Once used, play and the 3DS and Wii U builds go by
//! the recipe (`config::RecipeUse`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use c2_mods::recipe::{self, Base, Located, Recipe, RecipeMod};
use eframe::egui::{self, RichText};

use crate::app::{help, panel};
use crate::config::RecipeUse;
use crate::link;
use crate::theme;

mod base;
mod overlay;
pub use base::BaseProblem;
pub(crate) use base::{holds_game, no_data};
pub use overlay::Differs;

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Unset,
    Checking,
    Ok(String),
    /// Missing, different, or not checkable.
    Bad(String),
    /// The base game only: no folder, or no game in it.
    NoGame(String),
    /// The base game only: compared with the base, and another game.
    Differs(String),
}

impl Status {
    fn show(&self, ui: &mut egui::Ui) {
        match self {
            Status::Unset => ui.label(RichText::new("no folder").color(theme::dim())),
            Status::Checking => ui.spinner(),
            Status::Ok(s) => ui.label(RichText::new(s).color(theme::text())),
            Status::Bad(s) | Status::NoGame(s) | Status::Differs(s) => {
                ui.label(RichText::new(s).color(theme::red()))
            }
        };
    }
}

pub struct Row {
    /// `overlay`, `standalone` or `mod`.
    pub kind: &'static str,
    pub entry: RecipeMod,
    /// A whole game (overlay or standalone) rather than an add-on.
    pub game: bool,
    pub folder: Option<PathBuf>,
    pub status: Status,
    /// The folder came from the last session and its check is still running:
    /// a search hit may replace it. A folder the player picked is not replaced.
    pub remembered: bool,
    /// A pinned overlay's folder that differs and may be used anyway.
    pub differs: Option<Differs>,
    /// The first file of the row's folder that is not as pinned.
    pub(crate) difference: Option<crate::apk_repair::Difference>,
    /// The player chose to use that folder although it differs.
    pub accept: bool,
}

pub(crate) enum Msg {
    Row(usize, PathBuf, Located),
    /// A downloads folder looked through: how many entries it gave.
    Scanned(usize),
    Base(Status),
    /// A game elsewhere (a standalone, or one in the search folders) that
    /// matches the base the Game tab's does not: the recipe's game.
    Found(PathBuf, Status),
}

/// What the page asks of the launcher.
pub enum Ask {
    Nothing,
    /// Use the recipe as it is set up ([`Page::to_use`]).
    Use,
    /// ... and play it.
    Play,
    Close,
    /// Build the game from the player's APK, for this recipe.
    ChooseApk,
    /// Add a folder to the mod and add-on search folders, and search it.
    AddSearchDir(PathBuf),
}

pub struct Page {
    pub path: PathBuf,
    pub recipe: Recipe,
    base: Option<Base>,
    /// The recipe names a base whose hash list is missing or broken: the
    /// game can't be checked, so it is played only after "Use anyway".
    base_error: Option<String>,
    /// The recipe's own game folder; `None`: the Game tab's game with its
    /// overlays.
    pub game: Option<PathBuf>,
    /// `RecipeUse::base_removed`, as the page was opened.
    base_removed: bool,
    pub rows: Vec<Row>,
    base_status: Status,
    /// Downloads folders being looked through.
    scanning: usize,
    /// The launcher's search folders, shown beside the missing downloads.
    pub searched: Vec<PathBuf>,
    note: Option<String>,
    /// Continue to Play or a console builder once the downloads are ready.
    pub next: Option<crate::instances::Destination>,
    /// Folders to look through (with the folders in them) when the Game
    /// tab's game is not the recipe's base: a standalone recipe's game is
    /// rarely the Game tab's.
    candidates: Vec<PathBuf>,
    /// The launcher's game the base was last checked against, while the
    /// instance had none of its own: kept as the instance's own game once
    /// used, so it never follows another game later (owner's report
    /// 2026-11-05: an instance played the APK game set up afterwards).
    fallback: Option<PathBuf>,
    /// The player chose to play a game whose files differ from the
    /// recipe's base (another version of it).
    pub accept_base: bool,
    /// The game folder the player accepted before (kept by the launcher):
    /// the box starts ticked for that folder only.
    accepted_for: Option<PathBuf>,
    /// The folder accepted before for each pinned overlay, by id.
    overlays_accepted_for: BTreeMap<String, PathBuf>,
    requests: Vec<crate::jobs::recipe::Check>,
    /// Download pages opened from this page, by URL: the list's marks.
    opened: BTreeSet<String>,
}

/// Whether a recipe entry's checked folder has every listed file as the
/// recipe pins it, as a status.
fn status_of(l: &Located) -> Status {
    if l.complete() {
        Status::Ok(format!("ok ({} files)", l.ok.len()))
    } else if l.root.is_none() {
        Status::Bad("not in that folder".into())
    } else {
        Status::Bad(format!(
            "{} missing, {} different",
            l.missing.len(),
            l.mismatched.len()
        ))
    }
}

impl Page {
    /// The recipe at `path`, with the folders of `used` if it is the same
    /// recipe; `game_dirs` is the Game tab's game and overlays, and
    /// `candidates` other folders to look through for the recipe's base.
    pub fn open(
        path: &Path,
        used: Option<&RecipeUse>,
        game_dirs: Vec<PathBuf>,
        candidates: Vec<PathBuf>,
    ) -> Result<Self, String> {
        let r = Recipe::load(path).map_err(|e| e.to_string())?;
        let (base, base_error) = match recipe::read_base(path, &r) {
            Ok(b) => (b, None),
            Err(e) => (None, Some(e)),
        };
        let used = used.filter(|u| u.path == path);
        let rows = recipe::entries(&r)
            .map(|(kind, m, game)| Row {
                kind,
                entry: m.clone(),
                game,
                folder: used.and_then(|u| u.folders.get(&m.id).cloned()),
                status: Status::Unset,
                remembered: false,
                differs: None,
                difference: None,
                accept: false,
            })
            .collect();
        let mut p = Page {
            path: path.to_path_buf(),
            recipe: r,
            base,
            base_error,
            game: used.and_then(|u| u.game.clone()),
            base_removed: used.is_some_and(|u| u.base_removed),
            rows,
            base_status: Status::Unset,
            scanning: 0,
            searched: Vec::new(),
            note: None,
            next: None,
            candidates,
            fallback: None,
            accept_base: false,
            accepted_for: None,
            overlays_accepted_for: BTreeMap::new(),
            requests: Vec::new(),
            opened: BTreeSet::new(),
        };
        for i in 0..p.rows.len() {
            if let Some(d) = p.rows[i].folder.clone() {
                p.check_row(i, d);
                p.rows[i].remembered = true;
            }
        }
        p.check_base(game_dirs);
        Ok(p)
    }

    pub fn is_apk_base(&self) -> bool {
        self.base.as_ref().is_some_and(|b| !b.base.apk.is_empty())
    }

    /// The hash of the APK the base is built from, if it is.
    pub fn apk_hash(&self) -> Option<&str> {
        let apk = self.base.as_ref().map(|b| b.base.apk.as_str());
        apk.filter(|a| !a.is_empty())
    }

    /// Still checking something.
    pub fn working(&self) -> bool {
        self.scanning > 0
            || self.base_status == Status::Checking
            || self.rows.iter().any(|r| r.status == Status::Checking)
    }

    /// Every entry has its folder, matching, and the game is the recipe's
    /// base (its hash list), or the player accepted a different version of
    /// the base or of a pinned overlay. Launch protection: a wrong game is
    /// never played or built silently.
    pub fn ready(&self) -> bool {
        (matches!(self.base_status, Status::Ok(_)) || self.base_accepted())
            && self.rows.iter().all(Row::usable)
    }

    /// The instance's game as it will be used: its own, else the one it was
    /// checked against.
    pub fn game(&self) -> Option<PathBuf> {
        self.game.clone().or_else(|| self.fallback.clone())
    }

    pub fn to_use(&self) -> RecipeUse {
        RecipeUse {
            path: self.path.clone(),
            game: self.game(),
            overlays: None,
            folders: self
                .rows
                .iter()
                .filter_map(|r| Some((r.entry.id.clone(), r.folder.clone()?)))
                .collect(),
            on: true,
            base_removed: self.base_removed(),
        }
    }

    /// The player removed the APK game and none has been chosen since.
    pub fn base_removed(&self) -> bool {
        self.base_removed && self.game.is_none()
    }

    fn check_row(&mut self, i: usize, dir: PathBuf) {
        let Some(row) = self.rows.get_mut(i) else {
            return;
        };
        row.folder = Some(dir.clone());
        row.status = Status::Checking;
        row.remembered = false;
        row.differs = None;
        row.difference = None;
        row.accept = row.accepted_before(&self.overlays_accepted_for);
        self.requests.push(crate::jobs::recipe::Check::Row {
            index: i,
            dir,
            entry: row.entry.clone(),
            game: row.game,
        });
    }

    /// Looks through folders (downloads folders, or entries' own folders)
    /// for the entries that have none yet: each found complete is taken.
    pub fn scan(&mut self, dirs: Vec<PathBuf>) {
        let open: Vec<usize> = (0..self.rows.len())
            .filter(|&i| {
                let r = &self.rows[i];
                if r.held() {
                    return false;
                }
                match r.status {
                    Status::Ok(_) => false,
                    Status::Checking => r.remembered,
                    _ => true,
                }
            })
            .collect();
        if open.is_empty() || dirs.is_empty() {
            return;
        }
        let mods = Recipe {
            mods: open
                .iter()
                .filter(|&&i| !self.rows[i].game)
                .map(|&i| self.rows[i].entry.clone())
                .collect(),
            ..Default::default()
        };
        let games: Vec<RecipeMod> = open
            .iter()
            .filter(|&&i| self.rows[i].game)
            .map(|&i| self.rows[i].entry.clone())
            .collect();
        let index: Vec<usize> = open
            .iter()
            .filter(|&&i| !self.rows[i].game)
            .chain(open.iter().filter(|&&i| self.rows[i].game))
            .copied()
            .collect();
        self.scanning += 1;
        self.requests.push(crate::jobs::recipe::Check::Scan {
            mods: Box::new(mods),
            games,
            index,
            dirs,
        });
    }

    /// Takes in the checks that finished.
    pub(crate) fn apply(&mut self, messages: Vec<Msg>) {
        for m in messages {
            match m {
                Msg::Row(i, dir, l) => {
                    if let Some(r) = self.rows.get_mut(i) {
                        // The check of the row's folder, or a find for a row
                        // still to do; a find also replaces a remembered folder
                        // whose check is still running. A pick since then wins.
                        if r.folder.as_ref() == Some(&dir)
                            || !matches!(r.status, Status::Checking | Status::Ok(_))
                            || (r.remembered && r.status == Status::Checking)
                        {
                            r.folder = Some(dir);
                            r.status = status_of(&l);
                            r.remembered = false;
                            r.checked(&l);
                        }
                    }
                }
                Msg::Scanned(n) => {
                    self.scanning = self.scanning.saturating_sub(1);
                    let left = self.rows.iter().filter(|r| !r.usable()).count();
                    self.note = Some(format!("{n} found there; {left} still to find."));
                }
                Msg::Base(s) => self.base_status = s,
                Msg::Found(g, s) => {
                    self.game = Some(crate::config::game_root(&g));
                    self.base_status = s;
                }
            }
        }
    }

    /// Submit the page's queued checks together to the launcher's one worker.
    pub(crate) fn dispatch(&mut self, handle: &mut crate::jobs::Handle) {
        if self.requests.is_empty() || handle.busy() {
            return;
        }
        let checks = std::mem::take(&mut self.requests);
        if let Err(e) = handle.start_task("Checking recipe files", move |_| {
            Ok(crate::jobs::Completion::Recipe(
                checks
                    .into_iter()
                    .flat_map(crate::jobs::recipe::Check::run)
                    .collect(),
            ))
        }) {
            self.failed(&e);
        }
    }

    pub(crate) fn failed(&mut self, error: &str) {
        self.requests.clear();
        self.scanning = 0;
        if self.base_status == Status::Checking {
            self.base_status = Status::Bad(error.into());
        }
        for row in &mut self.rows {
            if row.status == Status::Checking {
                row.status = Status::Bad(error.into());
            }
        }
        self.note = Some(error.into());
    }

    /// The entries not found yet (once nothing is being checked).
    pub fn missing(&self) -> Vec<&Row> {
        if self.working() {
            return Vec::new();
        }
        self.rows.iter().filter(|r| !r.usable()).collect()
    }

    /// The downloads still to get, each with its author and download page.
    /// Pages open one at a time: "Open next page" opens the first one not
    /// opened yet, and each row has its own "Open". Returns a page to open.
    fn missing_ui(&self, ui: &mut egui::Ui, ask: &mut Ask) -> Option<String> {
        let missing = self.missing();
        if missing.is_empty() {
            return None;
        }
        let next = next_link(&missing, &self.opened);
        let mut open = None;
        panel(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Missing: {}", missing.len()))
                        .color(theme::red())
                        .strong(),
                );
                let links: Vec<&str> = missing
                    .iter()
                    .map(|r| r.entry.url.as_str())
                    .filter(|u| !u.is_empty())
                    .collect();
                if !links.is_empty() && ui.button("Copy the links").clicked() {
                    ui.ctx().copy_text(links.join("\n"));
                }
                if ui
                    .add_enabled(next.is_some(), egui::Button::new("Open next page"))
                    .on_disabled_hover_text("Every download page here is open.")
                    .clicked()
                {
                    open = next.map(str::to_string);
                }
            });
            help(
                ui,
                "Download each from its page and unpack it into its own folder inside your \
                 mods folder, then add that folder here or under Settings; or give its \
                 folder below.",
            );
            ui.horizontal(|ui| {
                if ui.button("Add a mod folder...").clicked() {
                    if let Some(d) = crate::pick::FileDialog::new().pick_folder() {
                        *ask = Ask::AddSearchDir(d);
                    }
                }
                if self.searched.is_empty() {
                    ui.label(RichText::new("No mod and add-on folders set.").color(theme::dim()));
                } else {
                    let names: Vec<String> = self
                        .searched
                        .iter()
                        .map(|d| d.display().to_string())
                        .collect();
                    ui.label(
                        RichText::new(format!("Searched: {}", names.join(", ")))
                            .color(theme::dim()),
                    );
                }
            });
            for r in &missing {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&r.entry.id).color(theme::sand()));
                    if !r.entry.credit.is_empty() {
                        ui.label(
                            RichText::new(format!("by {}", r.entry.credit)).color(theme::dim()),
                        );
                    }
                    if r.entry.url.is_empty() {
                        ui.label(RichText::new("no link in the recipe").color(theme::dim()));
                    } else if link::is_web(&r.entry.url) {
                        if ui.button("Open").clicked() {
                            open = Some(r.entry.url.clone());
                        }
                        if self.opened.contains(&r.entry.url) {
                            ui.label(RichText::new("opened").color(theme::dim()));
                        }
                    } else {
                        ui.label(RichText::new("no web page").color(theme::dim()));
                    }
                });
            }
        });
        ui.add_space(4.0);
        open
    }

    /// Opens a download page. It is marked opened only once the browser has
    /// it; a failure is shown on the page.
    fn open_page(&mut self, ctx: &egui::Context, url: &str) {
        match link::open(ctx, url) {
            Ok(()) => {
                self.opened.insert(url.to_string());
            }
            Err(e) => self.note = Some(e),
        }
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        game_dirs: &[PathBuf],
        busy: bool,
        play: bool,
        handle: &mut crate::jobs::Handle,
    ) -> Ask {
        let mut ask = Ask::Nothing;
        // A download page a link asked to open this frame.
        let mut open: Option<String> = None;
        let r = &self.recipe.recipe;
        ui.label(
            RichText::new(format!("Recipe: {} {}", r.name, r.version))
                .size(18.0)
                .color(theme::sand())
                .strong(),
        );
        help(
            ui,
            &format!(
                "{} — give each entry its folder: {} Only the files the recipe lists are taken \
                 from each folder; nothing else in it is used.",
                self.path.display(),
                crate::touch::ENTRY_FOLDERS.get()
            ),
        );
        ui.add_space(4.0);
        let mut pick_game = false;
        panel(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Game").color(theme::sand()).strong());
                ui.label(&self.recipe.recipe.base);
                if let Some(b) = &self.base {
                    if !b.base.credit.is_empty() {
                        ui.label(RichText::new(&b.base.credit).color(theme::dim()));
                    }
                    if link::is_web(&b.base.url) && ui.link("download page").clicked() {
                        open = Some(b.base.url.clone());
                    }
                }
            });
            // Wrapped: a long path must not push the status out of sight.
            ui.horizontal_wrapped(|ui| {
                let shown = match self.game() {
                    Some(g) => g.display().to_string(),
                    None => "none yet".into(),
                };
                ui.label(RichText::new(shown).color(theme::path()));
                self.base_status.show(ui);
            });
            if self.base_error.is_some() {
                ui.label(
                    RichText::new(
                        "The hash list is missing or broken, so this game can't be checked \
                         against the files the recipe expects. It may not match them. Use it \
                         anyway, or restore the list under recipes/bases/.",
                    )
                    .color(theme::red()),
                );
                if self.list_unusable() {
                    let size = egui::vec2(160.0, crate::touch::TOUCH);
                    ui.horizontal(|ui| {
                        if self.accept_base {
                            ui.label("Using this game unchecked.");
                            if ui.add(egui::Button::new("Cancel").min_size(size)).clicked() {
                                self.accept_base = false;
                            }
                        } else if ui
                            .add(egui::Button::new("Use anyway").min_size(size))
                            .clicked()
                        {
                            self.accept_base = true;
                        }
                    });
                }
            }
            if self.base_differs() && !self.is_apk_base() {
                ui.label(
                    RichText::new(
                        "That folder isn't this instance's base game (its files differ from \
                         the recipe's hashes). Choose the right folder, or use it anyway if it is \
                         another version of the same game.",
                    )
                    .color(theme::red()),
                );
                ui.checkbox(&mut self.accept_base, "Use this game anyway");
            }
            ui.horizontal(|ui| {
                if self.is_apk_base()
                    && ui
                        .add_enabled(!busy, egui::Button::new("Choose the APK..."))
                        .on_hover_text(crate::touch::APK_PICK_HELP.get())
                        .clicked()
                {
                    ask = Ask::ChooseApk;
                }
                if ui.button("Choose game folder...").clicked() {
                    pick_game = true;
                }
            });
        });
        if pick_game {
            if let Some(p) = crate::pick::FileDialog::new().pick_folder() {
                // The game folder in it (a download's parent picked).
                self.game = Some(crate::config::game_root(&p));
                self.check_base(game_dirs.to_vec());
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Look in a downloads folder...").clicked() {
                if let Some(d) = crate::pick::FileDialog::new().pick_folder() {
                    self.scan(vec![d]);
                }
            }
            if self.scanning > 0 {
                ui.spinner();
                ui.label("looking...");
            } else if let Some(n) = &self.note {
                ui.label(RichText::new(n).color(theme::dim()));
            }
        });
        ui.add_space(4.0);
        open = open.or(self.missing_ui(ui, &mut ask));
        let mut browse: Option<usize> = None;
        let mut clear: Option<usize> = None;
        if self.rows.is_empty() {
            help(ui, "Nothing to download: the recipe is the game alone.");
        } else {
            panel(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(380.0)
                    .id_salt("recipe-rows")
                    .show(ui, |ui| {
                        egui::Grid::new("recipe-grid")
                            .striped(true)
                            .spacing([10.0, 4.0])
                            .show(ui, |ui| {
                                for (i, row) in self.rows.iter().enumerate() {
                                    ui.label(RichText::new(row.kind).color(theme::dim()));
                                    let credit = if row.entry.credit.is_empty() {
                                        "credit not given".to_string()
                                    } else {
                                        row.entry.credit.clone()
                                    };
                                    ui.label(&row.entry.id).on_hover_text(credit);
                                    if row.entry.url.is_empty() {
                                        ui.label(RichText::new("no link").color(theme::dim()));
                                    } else if !link::is_web(&row.entry.url) {
                                        ui.label(RichText::new("no web page").color(theme::dim()));
                                    } else if ui
                                        .link("download")
                                        .on_hover_text(&row.entry.url)
                                        .clicked()
                                    {
                                        open = Some(row.entry.url.clone());
                                    }
                                    let folder = row.folder.as_ref().map_or(String::new(), |f| {
                                        f.file_name().map_or_else(
                                            || f.display().to_string(),
                                            |n| n.to_string_lossy().into_owned(),
                                        )
                                    });
                                    let l = ui.label(RichText::new(folder).color(theme::path()));
                                    if let Some(f) = &row.folder {
                                        l.on_hover_text(f.display().to_string());
                                    }
                                    row.status.show(ui);
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Browse...").clicked() {
                                            browse = Some(i);
                                        }
                                        if row.folder.is_some() && ui.small_button("x").clicked() {
                                            clear = Some(i);
                                        }
                                    });
                                    ui.end_row();
                                }
                            });
                    });
            });
        }
        if let Some(i) = browse {
            if let Some(d) = crate::pick::FileDialog::new().pick_folder() {
                self.check_row(i, d);
            }
        }
        if let Some(r) = clear.and_then(|i| self.rows.get_mut(i)) {
            r.folder = None;
            r.status = Status::Unset;
            r.differs = None;
            r.difference = None;
            r.accept = false;
        }
        self.overlays_ui(ui);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let ready = self.ready() && !self.working();
            if ui
                .add_enabled(
                    ready,
                    egui::Button::new(
                        RichText::new("Use this instance")
                            .color(theme::gold())
                            .strong(),
                    )
                    .fill(theme::green()),
                )
                .on_disabled_hover_text(
                    "Every entry needs its folder, matching (ok) or chosen to be used anyway.",
                )
                .clicked()
            {
                ask = Ask::Use;
            }
            if play
                && ui
                    .add_enabled(
                        ready && !busy,
                        egui::Button::new("Play").fill(theme::green()),
                    )
                    .clicked()
            {
                ask = Ask::Play;
            }
            if ui.button("Cancel").clicked() {
                ask = Ask::Close;
            }
            let left = self.rows.iter().filter(|r| !r.usable()).count();
            if left > 0 {
                ui.label(RichText::new(format!("{left} to go")).color(theme::dim()));
            }
        });
        if let Some(url) = open {
            self.open_page(ui.ctx(), &url);
        }
        self.dispatch(handle);
        ask
    }
}

/// The first missing entry whose download page is a web page not opened yet.
pub(crate) fn next_link<'a>(missing: &[&'a Row], opened: &BTreeSet<String>) -> Option<&'a str> {
    missing
        .iter()
        .map(|r| r.entry.url.as_str())
        .find(|u| link::is_web(u) && !opened.contains(*u))
}

#[cfg(test)]
mod tests;

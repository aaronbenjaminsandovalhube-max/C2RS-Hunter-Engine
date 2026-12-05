//! The "Choose from list" dialog: entries from the player's other
//! instances, checked against their files before they can be added.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;

use super::reuse::{self, Candidate, Clash, Key, Verdict};
use super::*;
use crate::app::help;

/// The open dialog.
pub struct Reuse {
    kind: Kind,
    rows: Vec<Candidate>,
    gone: usize,
    selected: BTreeSet<usize>,
    search: String,
    show_all: bool,
}

/// Checks waiting or done for the dialog.
#[derive(Default)]
pub struct Checks {
    done: BTreeMap<Key, Verdict>,
    queue: VecDeque<(Key, RecipeMod)>,
}

impl Checks {
    /// The next folder to check, off the UI thread.
    pub fn next(&mut self) -> Option<(Key, RecipeMod)> {
        self.queue.pop_front()
    }

    pub fn finished(&mut self, key: Key, verdict: Verdict) {
        self.done.insert(key, verdict);
    }

    fn want(&mut self, c: &Candidate) {
        let key = c.key();
        if !self.done.contains_key(&key) && !self.queue.iter().any(|(k, _)| *k == key) {
            self.queue.push_back((key, c.entry.clone()));
        }
    }
}

fn status(checks: &Checks, c: &Candidate) -> (String, bool) {
    match checks.done.get(&c.key()) {
        None => ("checking...".into(), false),
        Some(Verdict::Verified(n)) => (format!("verified ({n} files)"), true),
        Some(Verdict::Problem(why)) => (why.clone(), false),
    }
}

impl Editor {
    /// The other instances the list draws on.
    pub fn set_others(&mut self, others: Vec<reuse::Other>) {
        self.others = others;
    }

    /// Opens the list for `kind`, queueing the folder checks it needs.
    pub(super) fn open_reuse(&mut self, kind: Kind) {
        let (rows, gone) = reuse::gather(&self.others, kind);
        for c in &rows {
            self.checks.want(c);
        }
        self.reuse = Some(Reuse {
            kind,
            rows,
            gone,
            selected: BTreeSet::new(),
            search: String::new(),
            show_all: false,
        });
    }

    /// A folder's check finished.
    pub(crate) fn reuse_checked(&mut self, key: Key, verdict: Verdict) {
        self.checks.finished(key, verdict);
    }

    /// Forgets the checks and checks again.
    fn recheck(&mut self) {
        self.checks.done.clear();
        self.checks.queue.clear();
        if let Some(d) = &self.reuse {
            for c in &d.rows {
                self.checks.want(c);
            }
        }
    }

    /// The dialog, while it is open.
    pub fn reuse_modal(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.reuse.take() else {
            return;
        };
        let (mut close, mut add, mut again) = (false, false, false);
        egui::Modal::new(egui::Id::unique("reuse-dialog")).show(ctx, |ui| {
            ui.set_width(640.0);
            self.reuse_body(ui, &mut d, (&mut close, &mut add, &mut again));
        });
        if again {
            self.reuse = Some(d);
            self.recheck();
            return;
        }
        if add {
            self.add_chosen(&d);
        }
        if close || add {
            self.checks.queue.clear();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            self.reuse = Some(d);
        }
    }

    fn reuse_body(&self, ui: &mut egui::Ui, d: &mut Reuse, out: (&mut bool, &mut bool, &mut bool)) {
        let title = match d.kind {
            Kind::Overlay => "Overlays",
            Kind::Standalone => "Standalone games",
            Kind::AddOn => "Add-ons",
        };
        ui.label(
            RichText::new(format!("Add from your other instances: {title}"))
                .color(theme::sand())
                .strong(),
        );
        help(
            ui,
            "Your files match what these instances list. Author and link come from their \
             recipes and are not checked.",
        );
        ui.horizontal(|ui| {
            ui.label("Search:");
            ui.text_edit_singleline(&mut d.search);
            ui.checkbox(&mut d.show_all, "Show entries that can't be added");
        });
        let needle = d.search.to_lowercase();
        let mut shown = 0;
        let mut blocked = 0;
        egui::ScrollArea::vertical()
            .max_height(320.0)
            .id_salt("reuse-rows")
            .show(ui, |ui| {
                for (i, c) in d.rows.iter().enumerate() {
                    let (text, verified) = status(&self.checks, c);
                    let clash = reuse::clash(c, &self.recipe, &self.draft.folders);
                    let addable = verified && clash == Clash::None;
                    if !addable && clash != Clash::None {
                        blocked += 1;
                    }
                    let hay = format!(
                        "{} {} {} {}",
                        c.entry.id,
                        c.entry.credit,
                        c.folder.display(),
                        c.used_by.join(" ")
                    )
                    .to_lowercase();
                    if !hay.contains(&needle) || !(addable || d.show_all) {
                        continue;
                    }
                    shown += 1;
                    ui.horizontal_wrapped(|ui| {
                        let mut on = d.selected.contains(&i);
                        if ui
                            .add_enabled(addable, egui::Checkbox::new(&mut on, ""))
                            .changed()
                        {
                            if on {
                                d.selected.insert(i);
                            } else {
                                d.selected.remove(&i);
                            }
                        }
                        row_text(ui, c);
                        let col = if verified {
                            theme::text()
                        } else {
                            theme::red()
                        };
                        ui.label(RichText::new(clash.text().unwrap_or(text)).color(col));
                    });
                }
            });
        if shown == 0 {
            ui.label(RichText::new(empty_text(d, blocked)).color(theme::dim()));
        }
        let waiting = d
            .rows
            .iter()
            .filter(|c| status(&self.checks, c).0 == "checking...")
            .count();
        if waiting > 0 {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("Checking {waiting} of {}...", d.rows.len()));
            });
        }
        if d.gone > 0 {
            ui.label(
                RichText::new(format!("{} folders no longer found", d.gone)).color(theme::dim()),
            );
        }
        ui.horizontal(|ui| {
            let n = d.selected.len();
            if ui
                .add_enabled(n > 0, egui::Button::new(format!("Add {n}")))
                .clicked()
            {
                *out.1 = true;
            }
            if ui.button("Check again").clicked() {
                *out.2 = true;
            }
            if ui.button("Close").clicked() {
                *out.0 = true;
            }
        });
    }

    /// The ticked rows added: copied as they are, or pinned again against
    /// this instance's game when the other instance has another base.
    fn add_chosen(&mut self, d: &Reuse) {
        let mut repin = Vec::new();
        let mut added = Vec::new();
        for &i in &d.selected {
            let c = &d.rows[i];
            if reuse::clash(c, &self.recipe, &self.draft.folders) != Clash::None {
                continue;
            }
            if c.needs_repin(&self.recipe) {
                self.pin_meta.insert(c.folder.clone(), c.entry.clone());
                repin.push(c.folder.clone());
                continue;
            }
            match add_entry(&mut self.recipe, c.kind, c.entry.clone()) {
                Ok(()) => {
                    self.draft
                        .folders
                        .insert(c.entry.id.clone(), c.folder.clone());
                    added.push(c.entry.id.clone());
                }
                Err(e) => self.note = Some((format!("Not added: {e}"), theme::red())),
            }
        }
        if !added.is_empty() {
            self.note = Some((format!("Added {}.", added.join(", ")), theme::text()));
        }
        if let Some(kind) = repin.first().map(|_| d.kind) {
            self.queue_pins(kind, repin);
        }
    }
}

fn row_text(ui: &mut egui::Ui, c: &Candidate) {
    let by = if c.entry.credit.is_empty() {
        "credit not given".to_string()
    } else {
        c.entry.credit.clone()
    };
    let id = ui
        .label(RichText::new(&c.entry.id).color(theme::sand()))
        .on_hover_text(format!(
            "{} files{}{}",
            c.entry.files.len(),
            if c.other_ids.is_empty() {
                String::new()
            } else {
                format!("; also listed as {}", c.other_ids.join(", "))
            },
            if c.credit_differs {
                "; the instances disagree on the author or link"
            } else {
                ""
            },
        ));
    drop(id);
    ui.label(RichText::new(by).color(theme::dim()));
    ui.label(
        RichText::new(if c.entry.url.is_empty() {
            "no link".to_string()
        } else {
            c.entry.url.clone()
        })
        .color(theme::dim()),
    );
    if let Some((n, m)) = c.release {
        ui.label(RichText::new(format!("release {n} of {m}")).color(theme::dim()));
    }
    let name = c.folder.file_name().map_or_else(
        || c.folder.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    ui.label(RichText::new(name).color(theme::path()))
        .on_hover_text(c.folder.display().to_string());
    ui.label(RichText::new(format!("used by {}", c.used_by.join(", "))).color(theme::dim()));
}

/// What to say when no row is shown.
pub fn empty_text(d: &Reuse, blocked: usize) -> String {
    if d.rows.is_empty() {
        "No other instance has downloads set up yet. Use Add folders..., or run Fix missing \
         (Options) on an instance."
            .into()
    } else if !d.search.is_empty() {
        "Nothing matches your search.".into()
    } else if blocked == d.rows.len() {
        "Everything found in your other instances is already in this one.".into()
    } else {
        format!(
            "Nothing verified: {} entries have missing or different files.",
            d.rows.len() - blocked
        )
    }
}

/// Folder paths of every pin in flight must not leak into the recipe: only
/// the name hint is kept.
pub(super) fn pin_meta_apply(
    meta: &mut BTreeMap<PathBuf, RecipeMod>,
    dir: &PathBuf,
    entry: &mut RecipeMod,
) {
    if let Some(src) = meta.remove(dir) {
        entry.id = src.id;
        if !src.credit.is_empty() {
            entry.credit = src.credit;
        }
        if !src.url.is_empty() {
            entry.url = src.url;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A verified download of another instance is added without its folder
    /// path reaching the saved recipe; a changed folder is not verified.
    #[test]
    fn verified_entry_is_added_and_the_path_stays_out_of_the_recipe() {
        let t = crate::publish::tests::Temp::new();
        let dl = t.0.join("dl-mod");
        std::fs::create_dir_all(dl.join("HUNTDAT")).unwrap();
        std::fs::write(dl.join("HUNTDAT/X.CAR"), b"synthetic").unwrap();
        let mut m = RecipeMod {
            id: "mod-a".into(),
            ..Default::default()
        };
        m.files
            .insert("HUNTDAT/X.CAR".into(), recipe::sha256(b"synthetic"));
        let mut other = Recipe::default();
        other.recipe.base = "c2".into();
        other.mods.push(m.clone());
        let others = vec![reuse::Other {
            name: "Other".into(),
            recipe: other,
            folders: BTreeMap::from([("mod-a".to_string(), dl.clone())]),
        }];
        let path = t.0.join("target.toml");
        std::fs::write(&path, "[recipe]\nid = 'target'\nbase = 'c2'\n").unwrap();
        let mut e = Editor::open(&path, Draft::default()).unwrap();
        e.set_others(others);
        e.open_reuse(Kind::AddOn);
        let mut jobs = 0;
        while let Some((key, entry)) = e.checks.next() {
            let Ok(crate::jobs::Completion::ReuseChecked(done)) =
                crate::jobs::recipe_edit::verify(key, entry)
            else {
                panic!("verify must deliver a result");
            };
            let (key, verdict) = *done;
            assert_eq!(verdict, Verdict::Verified(1));
            e.reuse_checked(key, verdict);
            jobs += 1;
        }
        assert_eq!(jobs, 1);
        let mut d = e.reuse.take().unwrap();
        assert_eq!(status(&e.checks, &d.rows[0]).0, "verified (1 files)");
        d.selected.insert(0);
        e.add_chosen(&d);
        assert_eq!(e.recipe.mods.len(), 1);
        assert_eq!(e.draft.folders.get("mod-a"), Some(&dl));
        e.save().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("mod-a") && !text.contains("dl-mod"), "{text}");
        // Already here now.
        let c = &d.rows[0];
        assert_eq!(reuse::clash(c, &e.recipe, &e.draft.folders), Clash::Same);
        // A changed file is a problem, not a verified row.
        std::fs::write(dl.join("HUNTDAT/X.CAR"), b"changed").unwrap();
        let Ok(crate::jobs::Completion::ReuseChecked(done)) =
            crate::jobs::recipe_edit::verify(c.key(), c.entry.clone())
        else {
            panic!("verify must deliver a result");
        };
        assert!(matches!(done.1, Verdict::Problem(_)));
    }

    #[test]
    fn empty_states_read_as_designed() {
        let d = Reuse {
            kind: Kind::AddOn,
            rows: Vec::new(),
            gone: 0,
            selected: BTreeSet::new(),
            search: String::new(),
            show_all: false,
        };
        assert!(empty_text(&d, 0).starts_with("No other instance"));
    }
}

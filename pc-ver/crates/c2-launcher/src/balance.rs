//! The balance editor: the chosen game's areas, animals and weapons with
//! their prices and scores (read with `c2-mods`, as `c2-pc balance` does),
//! edited into `balance.toml` in the data folder. Play and the 3DS build
//! pass that file on (`--balance`); only values that differ from the game's
//! are kept in it, by name, so it survives add-ons being reordered.

use std::path::{Path, PathBuf};

use c2_mods::balance::{Balance, Item};
use eframe::egui::{self, RichText};

use crate::app::{help, hover_or_note, panel, phone_size};
use crate::safe_file::{self, Kind};
use crate::theme;
use crate::touch;

pub fn path() -> PathBuf {
    crate::config::data_dir().join("balance.toml")
}

const KIND: Kind = Kind {
    name: "Balance",
    without: "no balance changes are in use",
};

fn parse(text: &str) -> Result<Balance, String> {
    Balance::from_toml(text).map_err(|e| e.to_string())
}

#[derive(Default)]
pub struct Editor {
    /// The player's changes.
    pub edits: Balance,
    filter: String,
    /// The mobile game's values for this game's entries (written by the
    /// APK import, `mobile-values.toml`), offered where they differ.
    pub mobile: Option<Balance>,
}

/// The values a balance item can carry: name, read, write.
type Field = (
    &'static str,
    fn(&Item) -> Option<f64>,
    fn(&mut Item, Option<f64>),
);
const FIELDS: [Field; 7] = [
    (
        "price",
        |i| i.price.map(f64::from),
        |i, v| i.price = v.map(|v| v.round() as i32),
    ),
    (
        "score",
        |i| i.score.map(f64::from),
        |i, v| i.score = v.map(|v| v as f32),
    ),
    (
        "health",
        |i| i.health.map(f64::from),
        |i, v| i.health = v.map(|v| v as f32),
    ),
    (
        "power",
        |i| i.power.map(f64::from),
        |i, v| i.power = v.map(|v| v as f32),
    ),
    (
        "precision",
        |i| i.prec.map(f64::from),
        |i, v| i.prec = v.map(|v| v as f32),
    ),
    (
        "rate",
        |i| i.rate.map(f64::from),
        |i, v| i.rate = v.map(|v| v as f32),
    ),
    (
        "shots",
        |i| i.shots.map(f64::from),
        |i, v| i.shots = v.map(|v| v as f32),
    ),
];

/// An entry where the mobile game differs: its list, name, and per field
/// (index in [`FIELDS`]) the game's and the mobile value.
type Difference = (List, String, Vec<(usize, f64, f64)>);

fn fmt(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.2}").trim_end_matches('0').to_string()
    }
}

/// Which list a row is in.
#[derive(Clone, Copy, PartialEq)]
enum List {
    Areas,
    Animals,
    Weapons,
}

impl Editor {
    /// The saved changes, and what to tell the player when there is a file
    /// that couldn't be used.
    pub fn load() -> (Self, Option<String>) {
        Self::load_from(&path())
    }

    fn load_from(file: &Path) -> (Self, Option<String>) {
        let (edits, told) = safe_file::load(file, &KIND, parse);
        (Self::over(edits.unwrap_or_default()), told)
    }

    /// An editor over `edits` (an instance's own), not tied to the file.
    pub(crate) fn over(edits: Balance) -> Self {
        Self {
            edits,
            ..Default::default()
        }
    }

    /// The balance file to pass on, if it changes anything.
    pub fn file(&self) -> Option<PathBuf> {
        let p = path();
        (!self.edits.is_empty() && p.exists()).then_some(p)
    }

    /// Saves, removing the file when nothing is changed; the message is for
    /// a file set aside to make room.
    pub fn store(&self) -> Result<Option<String>, String> {
        self.store_to(&path())
    }

    fn store_to(&self, file: &Path) -> Result<Option<String>, String> {
        let text = (!self.edits.is_empty()).then(|| self.edits.to_toml());
        let bytes = text.as_ref().map(String::as_bytes);
        safe_file::save(file, &KIND, bytes, parse)
    }

    fn edits_mut(&mut self, list: List) -> &mut Vec<Item> {
        match list {
            List::Areas => &mut self.edits.areas,
            List::Animals => &mut self.edits.animals,
            List::Weapons => &mut self.edits.weapons,
        }
    }

    fn edit_of(&self, list: List, name: &str) -> Option<&Item> {
        let l = match list {
            List::Areas => &self.edits.areas,
            List::Animals => &self.edits.animals,
            List::Weapons => &self.edits.weapons,
        };
        l.iter().find(|i| i.name.eq_ignore_ascii_case(name))
    }

    /// Records a value (`None`: back to the game's), dropping rows that no
    /// longer change anything.
    fn set(
        &mut self,
        list: List,
        name: &str,
        price: Option<Option<i32>>,
        score: Option<Option<f32>>,
    ) {
        let l = self.edits_mut(list);
        let i = match l.iter().position(|i| i.name.eq_ignore_ascii_case(name)) {
            Some(i) => i,
            None => {
                l.push(Item {
                    name: name.to_string(),
                    ..Default::default()
                });
                l.len() - 1
            }
        };
        if let Some(p) = price {
            l[i].price = p;
        }
        if let Some(s) = score {
            l[i].score = s;
        }
        l.retain(Item::changes);
    }

    /// Where the mobile game differs from this game: per entry, the fields
    /// and both values (game, mobile).
    fn differences(&self, game: &Balance) -> Vec<Difference> {
        let Some(m) = &self.mobile else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (list, mine, theirs) in [
            (List::Areas, &game.areas, &m.areas),
            (List::Animals, &game.animals, &m.animals),
            (List::Weapons, &game.weapons, &m.weapons),
        ] {
            for t in theirs {
                let Some(g) = mine.iter().find(|g| g.name.eq_ignore_ascii_case(&t.name)) else {
                    continue;
                };
                let diffs: Vec<(usize, f64, f64)> = FIELDS
                    .iter()
                    .enumerate()
                    .filter_map(|(k, (_, get, _))| {
                        let (a, b) = (get(g)?, get(t)?);
                        ((a - b).abs() > 1e-3).then_some((k, a, b))
                    })
                    .collect();
                if !diffs.is_empty() {
                    out.push((list, t.name.clone(), diffs));
                }
            }
        }
        out
    }

    /// Takes the mobile values of one entry (`true`) or the game's.
    fn choose(&mut self, list: List, name: &str, diffs: &[(usize, f64, f64)], mobile: bool) {
        let l = self.edits_mut(list);
        let i = match l.iter().position(|i| i.name.eq_ignore_ascii_case(name)) {
            Some(i) => i,
            None => {
                l.push(Item {
                    name: name.to_string(),
                    ..Default::default()
                });
                l.len() - 1
            }
        };
        for &(k, _, m) in diffs {
            (FIELDS[k].2)(&mut l[i], mobile.then_some(m));
        }
        l.retain(Item::changes);
    }

    /// Whether an entry has the mobile values.
    fn is_mobile(&self, list: List, name: &str, diffs: &[(usize, f64, f64)]) -> bool {
        self.edit_of(list, name).is_some_and(|e| {
            diffs
                .iter()
                .all(|&(k, _, m)| (FIELDS[k].1)(e).is_some_and(|v| (v - m).abs() < 0.01))
        })
    }

    /// PC or mobile, per entry where they differ (the game's by default).
    fn mobile_ui(&mut self, ui: &mut egui::Ui, game: &Balance) -> bool {
        let diffs = self.differences(game);
        if diffs.is_empty() {
            return false;
        }
        let phone = touch::phone();
        let mut changed = false;
        panel(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("PC or mobile").color(theme::section()));
                help(
                    ui,
                    "where the mobile game's values differ; PC unless you pick mobile",
                );
            });
            ui.horizontal_wrapped(|ui| {
                phone_size(ui, |ui| {
                    if ui.button("All PC").clicked() {
                        for (l, n, d) in &diffs {
                            self.choose(*l, n, d, false);
                        }
                        changed = true;
                    }
                    if ui.button("All mobile").clicked() {
                        for (l, n, d) in &diffs {
                            self.choose(*l, n, d, true);
                        }
                        changed = true;
                    }
                });
            });
            if phone {
                for (list, name, d) in &diffs {
                    let mobile = self.is_mobile(*list, name, d);
                    ui.label(RichText::new(name).color(if mobile {
                        theme::gold()
                    } else {
                        theme::text()
                    }));
                    ui.small(RichText::new(detail(d)).color(theme::dim()));
                    ui.horizontal(|ui| {
                        phone_size(ui, |ui| {
                            if ui.selectable_label(!mobile, "PC").clicked() && mobile {
                                self.choose(*list, name, d, false);
                                changed = true;
                            }
                            if ui.selectable_label(mobile, "Mobile").clicked() && !mobile {
                                self.choose(*list, name, d, true);
                                changed = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
                return;
            }
            egui::Grid::new("pc-or-mobile")
                .striped(true)
                .num_columns(3)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    for (list, name, d) in &diffs {
                        let mobile = self.is_mobile(*list, name, d);
                        ui.label(RichText::new(name).color(if mobile {
                            theme::gold()
                        } else {
                            theme::text()
                        }));
                        ui.label(RichText::new(detail(d)).color(theme::dim()))
                            .on_hover_text("PC / mobile");
                        ui.horizontal(|ui| {
                            if ui.selectable_label(!mobile, "PC").clicked() && mobile {
                                self.choose(*list, name, d, false);
                                changed = true;
                            }
                            if ui.selectable_label(mobile, "Mobile").clicked() && !mobile {
                                self.choose(*list, name, d, true);
                                changed = true;
                            }
                        });
                        ui.end_row();
                    }
                });
        });
        changed
    }

    /// Edits for names this game doesn't have (kept for other games).
    fn elsewhere(&self, v: &Balance) -> usize {
        let has = |l: &[Item], n: &str| l.iter().any(|i| i.name.eq_ignore_ascii_case(n));
        [
            (&self.edits.areas, &v.areas),
            (&self.edits.animals, &v.animals),
            (&self.edits.weapons, &v.weapons),
        ]
        .iter()
        .map(|(e, g)| e.iter().filter(|i| !has(g, &i.name)).count())
        .sum()
    }

    /// The starting points and the lists, over the game's `values`:
    /// whether a value changed. Used by the instance editor
    /// (`recipe_edit`), which keeps the edits in the recipe.
    pub(crate) fn edit_ui(&mut self, ui: &mut egui::Ui, values: &Balance) -> bool {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Find:");
            let width = if touch::phone() { 260.0 } else { 180.0 };
            phone_size(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.filter).desired_width(width))
            });
            let n = [&self.edits.areas, &self.edits.animals, &self.edits.weapons]
                .iter()
                .map(|l| l.len())
                .sum::<usize>()
                + usize::from(self.edits.start.is_some());
            ui.label(RichText::new(format!("{n} changed")).color(if n > 0 {
                theme::gold()
            } else {
                theme::dim()
            }));
            if n > 0 && phone_size(ui, |ui| ui.button("Reset all")).clicked() {
                self.edits = Balance::default();
                changed = true;
            }
        });
        let others = self.elsewhere(values);
        if others > 0 {
            help(
                ui,
                &format!("{others} changes are for entries this game doesn't have (kept for when it does)."),
            );
        }
        ui.add_space(6.0);
        // A new hunter's points.
        let game_start = values.start.unwrap_or(100);
        panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("New hunter's points").color(theme::section()));
                let mut v = self.edits.start.unwrap_or(game_start);
                let r = number(ui, egui::DragValue::new(&mut v).range(0..=1_000_000));
                if r.changed() {
                    self.edits.start = (v != game_start).then_some(v);
                    changed = true;
                }
                if self.edits.start.is_some() {
                    ui.label(RichText::new(format!("game: {game_start}")).color(theme::dim()));
                    if reset_button(ui) {
                        self.edits.start = None;
                        changed = true;
                    }
                }
            });
        });
        ui.add_space(8.0);
        changed |= self.mobile_ui(ui, values);
        for (list, title, items) in [
            (List::Areas, "Areas", &values.areas),
            (List::Animals, "Animals", &values.animals),
            (List::Weapons, "Weapons", &values.weapons),
        ] {
            ui.add_space(8.0);
            changed |= self.list_ui(ui, list, title, items);
        }
        changed
    }

    /// A weapon's ammo (`shots` in `_RES.TXT`): whether it changed.
    fn ammo_ui(&mut self, ui: &mut egui::Ui, it: &Item, edit: Option<&Item>) -> bool {
        let Some(game) = it.shots.map(|v| v.round() as i32) else {
            let r = ui.label(RichText::new("-").color(theme::dim()));
            hover_or_note(ui, r, "The game doesn't set this weapon's ammo.");
            return false;
        };
        let mut v = edit
            .and_then(|e| e.shots)
            .map_or(game, |v| v.round() as i32);
        let r = number(ui, egui::DragValue::new(&mut v).range(1..=999));
        let changed = r.changed();
        hover_or_note(
            ui,
            r,
            &format!("Rounds carried into a hunt; Double Ammo adds a second load. game: {game}"),
        );
        if !changed {
            return false;
        }
        let l = self.edits_mut(List::Weapons);
        let i = match l.iter().position(|e| e.name.eq_ignore_ascii_case(&it.name)) {
            Some(i) => i,
            None => {
                l.push(Item {
                    name: it.name.clone(),
                    ..Default::default()
                });
                l.len() - 1
            }
        };
        l[i].shots = (v != game).then_some(v as f32);
        l.retain(Item::changes);
        true
    }

    /// An item's price: a field, or "-" for an animal that roams (no menu
    /// entry). Whether it changed.
    fn price_cell(
        &mut self,
        ui: &mut egui::Ui,
        list: List,
        it: &Item,
        edit: Option<&Item>,
    ) -> bool {
        let Some(game) = it.price else {
            let r = ui.label(RichText::new("-").color(theme::dim()));
            hover_or_note(
                ui,
                r,
                "Roams (no menu entry): on the 3DS it costs as the menu animal with its AI",
            );
            return false;
        };
        let mut v = edit.and_then(|e| e.price).unwrap_or(game);
        let r = number(ui, egui::DragValue::new(&mut v).range(0..=1_000_000));
        let changed = r.changed();
        hover_or_note(ui, r, &format!("game: {game}"));
        if changed {
            self.set(list, &it.name, Some((v != game).then_some(v)), None);
        }
        changed
    }

    /// An animal's score field. Whether it changed.
    fn score_cell(
        &mut self,
        ui: &mut egui::Ui,
        list: List,
        it: &Item,
        edit: Option<&Item>,
    ) -> bool {
        let Some(game) = it.score else {
            return false;
        };
        let mut v = edit.and_then(|e| e.score).unwrap_or(game);
        let r = number(
            ui,
            egui::DragValue::new(&mut v)
                .range(0.0..=100_000.0)
                .speed(0.1)
                .max_decimals(1),
        );
        let changed = r.changed();
        hover_or_note(ui, r, &format!("game: {game}"));
        if changed {
            self.set(list, &it.name, None, Some((v != game).then_some(v)));
        }
        changed
    }

    /// Drops an item's edits. Always changed.
    fn reset_item(&mut self, list: List, name: &str) -> bool {
        self.edits_mut(list)
            .retain(|i| !i.name.eq_ignore_ascii_case(name));
        true
    }

    /// One item as a card on the phone: its name, labelled price, score or
    /// ammo fields, and a full-width Reset when it is edited. Whether it
    /// changed.
    fn item_card(&mut self, ui: &mut egui::Ui, list: List, it: &Item, edit: Option<&Item>) -> bool {
        let is_edited = edit.is_some();
        let mut changed = false;
        ui.label(RichText::new(&it.name).color(if is_edited {
            theme::gold()
        } else {
            theme::text()
        }));
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Price").color(theme::dim()));
            changed |= self.price_cell(ui, list, it, edit);
        });
        if list == List::Weapons {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Ammo").color(theme::dim()));
                changed |= self.ammo_ui(ui, it, edit);
            });
        } else if it.score.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Score").color(theme::dim()));
                changed |= self.score_cell(ui, list, it, edit);
            });
        }
        if is_edited {
            let full =
                egui::Button::new("Reset").min_size(egui::vec2(ui.available_width(), touch::TOUCH));
            if ui.add(full).clicked() {
                changed |= self.reset_item(list, &it.name);
            }
        }
        changed
    }

    fn list_ui(&mut self, ui: &mut egui::Ui, list: List, title: &str, items: &[Item]) -> bool {
        let f = self.filter.trim().to_ascii_lowercase();
        let shown: Vec<&Item> = items
            .iter()
            .filter(|i| f.is_empty() || i.name.to_ascii_lowercase().contains(&f))
            .collect();
        if shown.is_empty() {
            return false;
        }
        let mut changed = false;
        panel(ui, |ui| {
            ui.label(RichText::new(title).color(theme::section()));
            if touch::phone() {
                for it in shown {
                    let edit = self.edit_of(list, &it.name).cloned();
                    changed |= self.item_card(ui, list, it, edit.as_ref());
                    ui.separator();
                }
                return;
            }
            egui::Grid::new(title)
                .striped(true)
                .num_columns(4)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    ui.label(RichText::new("Name").color(theme::dim()));
                    ui.label(RichText::new("Price").color(theme::dim()));
                    ui.label(
                        RichText::new(match list {
                            List::Animals => "Score",
                            List::Weapons => "Ammo",
                            List::Areas => "",
                        })
                        .color(theme::dim()),
                    );
                    ui.label("");
                    ui.end_row();
                    for it in shown {
                        let edit = self.edit_of(list, &it.name).cloned();
                        let is_edited = edit.is_some();
                        ui.label(RichText::new(&it.name).color(if is_edited {
                            theme::gold()
                        } else {
                            theme::text()
                        }));
                        changed |= self.price_cell(ui, list, it, edit.as_ref());
                        if list == List::Weapons {
                            changed |= self.ammo_ui(ui, it, edit.as_ref());
                        } else if it.score.is_some() {
                            changed |= self.score_cell(ui, list, it, edit.as_ref());
                        } else {
                            ui.label("");
                        }
                        if is_edited {
                            if reset_button(ui) {
                                changed |= self.reset_item(list, &it.name);
                            }
                        } else {
                            ui.label("");
                        }
                        ui.end_row();
                    }
                });
        });
        changed
    }
}

/// The PC-or-mobile detail of an entry: each field's game and mobile values.
fn detail(d: &[(usize, f64, f64)]) -> String {
    d.iter()
        .map(|&(k, a, b)| format!("{} {} / {}", FIELDS[k].0, fmt(a), fmt(b)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A number field: a drag changes it, a tap types it. On the phone it is as
/// tall as a touch button.
fn number(ui: &mut egui::Ui, field: egui::DragValue<'_>) -> egui::Response {
    phone_size(ui, |ui| ui.add(field))
}

/// A Reset for one edit: a full button on the phone, small on the PC.
fn reset_button(ui: &mut egui::Ui) -> bool {
    if touch::phone() {
        ui.add(egui::Button::new("Reset").min_size(egui::vec2(120.0, touch::TOUCH)))
            .clicked()
    } else {
        ui.small_button("Reset").clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safe_file::tests::Temp;

    #[test]
    #[allow(clippy::expect_used)]
    fn a_balance_that_does_not_parse_is_kept_through_later_saves() {
        let t = Temp::new("balance");
        // A hand edit with a mistake in it.
        let mine = "[[animals]]\nname = 'Rex'\nprice = lots\n";
        std::fs::write(t.file(), mine).expect("write");
        let (mut editor, told) = Editor::load_from(&t.file());
        assert!(editor.edits.is_empty());
        assert!(told.is_some_and(|m| m.starts_with("Balance not loaded")));
        // Saving nothing, then something, leaves the kept file alone.
        assert_eq!(editor.store_to(&t.file()), Ok(None));
        editor.edits.start = Some(500);
        assert_eq!(editor.store_to(&t.file()), Ok(None));
        let (back, told) = Editor::load_from(&t.file());
        assert!(back.edits == editor.edits && told.is_none());
        assert_eq!(t.names(), ["settings.toml", "settings.toml.broken"]);
        let kept = std::fs::read_to_string(t.0.join("settings.toml.broken"));
        assert_eq!(kept.expect("kept"), mine);
        // Clearing every change removes the file, as before.
        editor.edits.start = None;
        assert_eq!(editor.store_to(&t.file()), Ok(None));
        assert_eq!(t.names(), ["settings.toml.broken"]);
    }

    #[test]
    fn mobile_values_are_offered_and_chosen_per_entry() {
        let item = |name: &str, price: i32, shots: f32| Item {
            name: name.into(),
            price: Some(price),
            shots: Some(shots),
            ..Default::default()
        };
        let game = Balance {
            weapons: vec![item("Shotgun", 100, 8.0), item("Pistol", 20, 16.0)],
            ..Default::default()
        };
        let mut e = Editor {
            mobile: Some(Balance {
                weapons: vec![item("Shotgun", 40, 10.0), item("Pistol", 20, 16.0)],
                ..Default::default()
            }),
            ..Default::default()
        };
        // Only the shotgun differs, in price and shots.
        let d = e.differences(&game);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].1, "Shotgun");
        assert_eq!(d[0].2.len(), 2);
        assert!(!e.is_mobile(List::Weapons, "Shotgun", &d[0].2));
        e.choose(List::Weapons, "Shotgun", &d[0].2, true);
        assert!(e.is_mobile(List::Weapons, "Shotgun", &d[0].2));
        assert_eq!(e.edits.weapons[0].shots, Some(10.0));
        assert_eq!(e.edits.weapons[0].price, Some(40));
        // Back to PC: nothing left to change.
        e.choose(List::Weapons, "Shotgun", &d[0].2, false);
        assert!(e.edits.weapons.is_empty());
    }
}

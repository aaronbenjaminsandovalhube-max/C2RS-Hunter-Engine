//! The editor's entry lists: pinned overlays (on the Base game page),
//! standalone games and add-ons (the Add-ons page). Each entry shows its
//! credit and download page (editable), the folder the instance takes it
//! from (Browse to change it; Play checks it against the hashes), and for
//! add-ons the load order.

use super::*;
use crate::app::{help, panel};

impl Editor {
    /// The Add-ons page.
    pub fn addons_ui(&mut self, ui: &mut egui::Ui) {
        help(
            ui,
            &format!(
                "Add-ons load over the base game in order, and later ones win where two change the \
                 same thing. Standalone games are combined beside it, and Pick parts keeps only the \
                 parts you want. {}",
                crate::touch::ADDONS_DROP.get()
            ),
        );
        ui.add_space(6.0);
        if self.draft.game.is_none() {
            ui.label(
                RichText::new(
                    "Choose the base game first (Base game page): add-ons are read against it.",
                )
                .color(theme::red()),
            );
            ui.add_space(4.0);
        }
        self.list_ui(ui, Kind::Standalone);
        ui.add_space(6.0);
        self.list_ui(ui, Kind::AddOn);
        let collisions = self.extras.addon_collisions(
            &self.recipe,
            &self.draft.game_dirs(),
            &self.draft.folders,
        );
        if !collisions.is_empty() {
            ui.label(
                RichText::new("Same-name dinosaurs (explicit variants retain both; otherwise the later add-on wins):").color(theme::red()),
            );
            for (source, name) in collisions {
                ui.label(RichText::new(format!("{name} — {source}")).color(theme::red()));
            }
        }
    }

    /// One list of entries, with its "Add" button.
    pub(super) fn list_ui(&mut self, ui: &mut egui::Ui, kind: Kind) {
        let mut remove: Option<String> = None;
        let mut shift: Option<(String, isize)> = None;
        let mut browse: Option<String> = None;
        let mut add = false;
        let mut choose = false;
        let order = add_on_order(&self.recipe);
        let can_add = kind != Kind::AddOn || self.draft.game.is_some();
        let r = &mut self.recipe;
        let folders = &self.draft.folders;
        let extras = &mut self.extras;
        panel(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(kind.label()).color(theme::sand()).strong());
                let hint = RichText::new(kind.hint()).color(theme::dim());
                // The phone keeps the body size: small text is hard to read there.
                ui.label(if crate::touch::phone() {
                    hint
                } else {
                    hint.small()
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(can_add, egui::Button::new("Choose from list..."))
                        .on_hover_text(
                            "Reuse a download another of your instances already has: its folder \
                             is checked against that instance's file list first.",
                        )
                        .clicked()
                    {
                        choose = true;
                    }
                    if ui
                        .add_enabled(can_add, add_button(kind))
                        .on_hover_text("Each folder picked is pinned (its files hashed) and added.")
                        .clicked()
                    {
                        add = true;
                    }
                });
            });
            ui.add_space(4.0);
            if kind == Kind::Standalone {
                if let Some(c) = &mut r.combine {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Ambient animals:");
                        ui.radio_value(
                            &mut c.ambients,
                            "tied".to_string(),
                            "on their own game's maps",
                        );
                        ui.radio_value(&mut c.ambients, "random".to_string(), "on every map");
                    });
                }
            }
            let mut list: Vec<&mut RecipeMod> = match kind {
                Kind::Overlay => r.overlays.iter_mut().collect(),
                Kind::Standalone => r.standalones.iter_mut().collect(),
                Kind::AddOn => {
                    let mut v: Vec<&mut RecipeMod> = r.mods.iter_mut().collect();
                    v.sort_by_key(|m| order.iter().position(|o| *o == m.id).unwrap_or(usize::MAX));
                    v
                }
            };
            if list.is_empty() {
                ui.label(RichText::new(kind.empty()).color(theme::dim()));
                return;
            }
            let n = list.len();
            // Tall enough for the rows wherever the page is scrolled to (by
            // default a nested list shrinks to the space left on screen).
            let rows_h = (n as f32 * 52.0).min(420.0);
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .min_scrolled_height(rows_h)
                .id_salt(("recipe-edit-rows", kind as u8))
                .show(ui, |ui| {
                    for (i, m) in list.iter_mut().enumerate() {
                        let act = entry_row(ui, kind, i, n, m, folders.get(&m.id));
                        match act {
                            Some(RowAct::Remove) => remove = Some(m.id.clone()),
                            Some(RowAct::Shift(by)) => shift = Some((m.id.clone(), by)),
                            Some(RowAct::Browse) => browse = Some(m.id.clone()),
                            None => {}
                        }
                        ui.add_space(3.0);
                    }
                    if kind == Kind::Standalone {
                        extras.parts_ui(ui, &mut list, folders);
                    }
                });
        });
        if let Some(id) = remove {
            self.remove(&id);
        }
        if let Some((id, by)) = shift {
            move_add_on(&mut self.recipe, &id, by);
        }
        if let Some(id) = browse {
            crate::pick::ask(
                crate::pick::Intent::EntryFolder(id),
                crate::pick::Spec::new(crate::pick::Want::Folder),
            );
        }
        if choose {
            self.open_reuse(kind);
        }
        if add {
            crate::pick::ask(
                crate::pick::Intent::Pins(kind),
                crate::pick::Spec::new(crate::pick::Want::Folders),
            );
        }
    }
}

/// The Add folders button: the page's main action on the Add-ons list.
fn add_button(kind: Kind) -> egui::Button<'static> {
    if kind == Kind::AddOn {
        egui::Button::new(RichText::new("+ Add folders...").color(theme::bg()))
            .fill(theme::yellow())
    } else {
        egui::Button::new("+ Add folders...")
    }
}

/// What a row asks for.
enum RowAct {
    Remove,
    Shift(isize),
    Browse,
}

/// One entry as a row: its place in the load order (add-ons), name and
/// credit, where its files come from, and its actions; the credit and
/// download page open for editing under it.
fn entry_row(
    ui: &mut egui::Ui,
    kind: Kind,
    i: usize,
    n: usize,
    m: &mut RecipeMod,
    folder: Option<&PathBuf>,
) -> Option<RowAct> {
    let mut act = None;
    let open_id = ui.make_persistent_id(("entry-details", kind as u8, &m.id));
    let mut open = ui.data(|d| d.get_temp::<bool>(open_id).unwrap_or(false));
    egui::Frame::new()
        .fill(theme::panel_hi())
        .stroke(egui::Stroke::new(1.0, theme::card_line()))
        .corner_radius(theme::corner())
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let right = if kind == Kind::AddOn { 92.0 } else { 40.0 };
                let w = (ui.available_width() - right).max(80.0);
                if kind == Kind::AddOn {
                    ui.add_sized(
                        [20.0, 18.0],
                        egui::Label::new(RichText::new(format!("{}", i + 1)).color(theme::dim())),
                    )
                    .on_hover_text("Load order: later add-ons win");
                }
                ui.vertical(|ui| {
                    ui.set_max_width(w - 28.0);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&m.id).color(theme::text()).strong())
                            .on_hover_text(format!("{} files", m.files.len()));
                        if !m.credit.is_empty() {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("by {}", m.credit)).color(theme::dim()),
                                )
                                .truncate(),
                            );
                        }
                    });
                    folder_cell(ui, folder);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.menu_button("More", |ui| {
                        if ui.button("Choose its folder...").clicked() {
                            act = Some(RowAct::Browse);
                            ui.close();
                        }
                        let edit = if open {
                            "Hide credit and page"
                        } else {
                            "Edit credit and page"
                        };
                        if ui.button(edit).clicked() {
                            open = !open;
                            ui.close();
                        }
                        if !m.url.is_empty() {
                            ui.hyperlink_to("Open download page", &m.url);
                        }
                        ui.separator();
                        if ui
                            .button(RichText::new("Remove").color(theme::red()))
                            .clicked()
                        {
                            act = Some(RowAct::Remove);
                            ui.close();
                        }
                    })
                    .response
                    .on_hover_text("Options");
                    if kind == Kind::AddOn {
                        if ui
                            .add_enabled(i + 1 < n, egui::Button::new("Down").frame(false))
                            .on_hover_text("Load later")
                            .clicked()
                        {
                            act = Some(RowAct::Shift(1));
                        }
                        if ui
                            .add_enabled(i > 0, egui::Button::new("Up").frame(false))
                            .on_hover_text("Load earlier")
                            .clicked()
                        {
                            act = Some(RowAct::Shift(-1));
                        }
                    }
                });
            });
            if open {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_sized([96.0, 20.0], egui::Label::new("Made by"));
                    ui.add(
                        egui::TextEdit::singleline(&mut m.credit)
                            .desired_width(ui.available_width().min(460.0)),
                    );
                });
                ui.horizontal(|ui| {
                    ui.add_sized([96.0, 20.0], egui::Label::new("Download page"));
                    ui.add(
                        egui::TextEdit::singleline(&mut m.url)
                            .desired_width(ui.available_width().min(460.0)),
                    );
                });
            }
        });
    ui.data_mut(|d| d.insert_temp(open_id, open));
    act
}

/// Where an entry's files come from: its folder's name (the path on
/// hover), or a warning when it is unset or gone.
fn folder_cell(ui: &mut egui::Ui, folder: Option<&PathBuf>) {
    let (text, col, hover) = match folder {
        None => ("No folder chosen".to_string(), theme::red(), None),
        Some(f) => {
            let name = f.file_name().map_or_else(
                || f.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            if f.is_dir() {
                (
                    format!("from {name}"),
                    theme::dim(),
                    Some(f.display().to_string()),
                )
            } else {
                (
                    format!("{name} is missing"),
                    theme::red(),
                    Some(f.display().to_string()),
                )
            }
        }
    };
    let r = ui.label(RichText::new(text).color(col));
    if let Some(h) = hover {
        r.on_hover_text(h);
    }
}

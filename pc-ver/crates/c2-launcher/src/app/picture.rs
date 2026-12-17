//! An instance's Picture window (owner, 2026-12-17): the pictures found in
//! its base game and add-ons, as tiles, with Automatic and No picture
//! first. A pick shows on its box at once and is kept in `launcher.toml`.
use super::*;
use crate::instances::art::{self, Choice, Pictures};

/// A tile's picture size (points).
const TILE: egui::Vec2 = egui::vec2(168.0, 94.0);

/// What a tile sets.
#[derive(Clone, PartialEq)]
enum Pick {
    Automatic,
    Choice(Choice),
}

impl Launcher {
    /// The Picture window's contents; true once it is closed.
    pub(super) fn picture_ui(&mut self, ui: &mut egui::Ui, path: &Path) -> bool {
        let Some(it) = self.ui.instances.items.iter().find(|i| i.path == path) else {
            return true;
        };
        let name = crate::instances::display_name(&it.recipe);
        let folders = it.art_folders.clone();
        ui.label(
            RichText::new(format!("Picture for {name}"))
                .color(theme::sand())
                .strong()
                .size(16.0),
        );
        ui.label(
            RichText::new("Found in its base game and add-ons. Nothing is copied.")
                .color(theme::dim()),
        );
        ui.add_space(6.0);
        let pics = &mut self.ui.instances.art;
        pics.allow(6);
        let Some(found) = pics.found(path, &folders).map(|f| f.to_vec()) else {
            ui.ctx().request_repaint();
            ui.spinner();
            return false;
        };
        let now = match self.cfg.card_art.get(path) {
            None => Pick::Automatic,
            Some(c) => Pick::Choice(c.clone()),
        };
        let auto = art::automatic(&found, path).map(|f| f.path.clone());
        let mut tiles: Vec<(Pick, Option<PathBuf>, String, String)> = vec![
            (
                Pick::Automatic,
                auto.clone(),
                "Automatic".into(),
                auto.as_ref().map_or("No picture found".into(), |_| {
                    art::automatic(&found, path)
                        .map(art::Found::label)
                        .unwrap_or_default()
                }),
            ),
            (
                Pick::Choice(Choice::None),
                None,
                "No picture".into(),
                "A plain box".into(),
            ),
        ];
        tiles.extend(found.iter().map(|f| {
            (
                Pick::Choice(Choice::Picture(f.path.clone())),
                Some(f.path.clone()),
                f.name.clone(),
                f.from.clone(),
            )
        }));
        let mut picked = None;
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .show(ui, |ui| {
                let cols = ((ui.available_width() + 8.0) / (TILE.x + 8.0))
                    .floor()
                    .max(1.0) as usize;
                for row in tiles.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (pick, pic, title, from) in row {
                            if tile(ui, pics, pick == &now, pic.as_deref(), title, from) {
                                picked = Some(pick.clone());
                            }
                        }
                    });
                    ui.add_space(8.0);
                }
            });
        if found.is_empty() {
            ui.label(
                RichText::new(
                    "No pictures were found: its game and add-on folders have no menu \
                     pictures, or are not set up on this machine.",
                )
                .color(theme::dim()),
            );
        }
        if pics.waiting() {
            ui.ctx().request_repaint();
        }
        if let Some(p) = picked {
            match p {
                Pick::Automatic => self.cfg.card_art.remove(path),
                Pick::Choice(c) => self.cfg.card_art.insert(path.to_path_buf(), c),
            };
            self.save();
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| ui.button("Done").clicked()).inner
            || ui.input(|i| i.key_pressed(egui::Key::Escape))
    }
}

/// One tile: its picture (or a plain panel), its name and where it is from;
/// true when clicked.
fn tile(
    ui: &mut egui::Ui,
    pics: &mut Pictures,
    on: bool,
    pic: Option<&Path>,
    title: &str,
    from: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(TILE + egui::vec2(0.0, 36.0), egui::Sense::click());
    let img = egui::Rect::from_min_size(rect.min, TILE);
    let p = ui.painter();
    p.rect_filled(img, 6.0, theme::panel());
    if let Some(tex) = pic.and_then(|pic| pics.texture(ui.ctx(), pic)) {
        let uv = art::cover_uv(tex.resolution_vec2(), img);
        egui::Image::from_texture(&tex)
            .uv(uv)
            .corner_radius(6)
            .paint_at(ui, img);
    }
    let line = if on {
        egui::Stroke::new(2.0, theme::gold())
    } else if resp.hovered() {
        egui::Stroke::new(1.0, theme::text())
    } else {
        egui::Stroke::new(1.0, theme::card_line())
    };
    ui.painter()
        .rect_stroke(img, 6.0, line, egui::StrokeKind::Inside);
    let font = egui::FontId::proportional(13.0);
    let small = egui::FontId::proportional(11.5);
    let clip = ui.painter().with_clip_rect(rect);
    clip.text(
        egui::pos2(rect.left() + 2.0, img.bottom() + 4.0),
        egui::Align2::LEFT_TOP,
        title,
        font,
        if on { theme::gold() } else { theme::sand() },
    );
    clip.text(
        egui::pos2(rect.left() + 2.0, img.bottom() + 20.0),
        egui::Align2::LEFT_TOP,
        from,
        small,
        theme::dim(),
    );
    let resp = match pic {
        Some(p) => resp.on_hover_text(p.display().to_string()),
        None => resp,
    };
    resp.clicked()
}

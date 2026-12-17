//! The home screen's grid of instance boxes: as many columns as fit the
//! window (one on a narrow one), every box the same size, so none is cut
//! off. Each box's own area is laid down before its buttons, so the
//! buttons take the clicks and the rest of the box takes the right click
//! (owner's report 2026-11-05: Play, Build and Options did nothing while
//! the box's area was laid over them).

use super::*;
use crate::other_games::OtherGame;

/// The narrowest a box gets, and every box's height (points).
const MIN_W: f32 = 250.0;
const H: f32 = 132.0;
const GAP: f32 = 8.0;

pub(super) fn show(
    ui: &mut egui::Ui,
    items: &[Item],
    others: &[OtherGame],
    in_use: Option<&Path>,
    mode: crate::Mode,
    busy: bool,
    ask: &mut Ask,
) {
    let avail = ui.available_width().max(MIN_W);
    let cols = (((avail + GAP) / (MIN_W + GAP)).floor() as usize).max(1);
    let w = ((avail - GAP * (cols - 1) as f32) / cols as f32).floor();
    let n = items.len() + others.len() + 1;
    for row in 0..n.div_ceil(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for i in row * cols..((row + 1) * cols).min(n) {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, H), egui::Sense::click());
                let using = items
                    .get(i)
                    .is_some_and(|it| Some(it.path.as_path()) == in_use);
                let width = if using { 2.5 } else { 1.5 };
                ui.painter().rect(
                    rect,
                    6.0,
                    theme::panel(),
                    egui::Stroke::new(width, theme::yellow()),
                    egui::StrokeKind::Inside,
                );
                let mut inner = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink(10.0))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                // Inside the box, and inside the scrolled page: never over the
                // panels around it (owner's report 2026-11-05: boxes showed
                // through the log at the bottom of a small window).
                inner.set_clip_rect(rect.shrink(2.0).intersect(ui.clip_rect()));
                let other = i.checked_sub(items.len()).and_then(|k| others.get(k));
                match (items.get(i), other) {
                    (Some(it), _) => {
                        instance_box(&mut inner, it, using, mode, busy, ask);
                        if !busy {
                            resp.context_menu(|ui| options_menu(ui, it, mode, ask));
                        }
                    }
                    (None, Some(g)) => {
                        other_box(&mut inner, g, busy, ask);
                        if !busy {
                            resp.context_menu(|ui| other_menu(ui, g, ask));
                        }
                    }
                    (None, None) => {
                        new_box(&mut inner, mode, busy, ask);
                        if resp.clicked() && !busy {
                            *ask = Ask::New;
                        }
                    }
                }
            }
        });
        ui.add_space(GAP);
    }
}

fn instance_box(
    ui: &mut egui::Ui,
    it: &Item,
    using: bool,
    mode: crate::Mode,
    busy: bool,
    ask: &mut Ask,
) {
    let r = &it.recipe;
    ui.add(
        egui::Label::new(
            RichText::new(display_name(r))
                .size(17.0)
                .color(if using { theme::gold() } else { theme::sand() })
                .strong(),
        )
        .truncate(),
    )
    .on_hover_text(&it.shown);
    let addons = r.mods.len();
    let mut line = format!(
        "{} · {addons} add-on{}",
        it.base,
        if addons == 1 { "" } else { "s" }
    );
    if !r.standalones.is_empty() {
        line += &format!(" · {} standalone", r.standalones.len());
    }
    ui.add(egui::Label::new(RichText::new(line).color(theme::text())).truncate());
    ui.horizontal(|ui| {
        if it.missing > 0 {
            ui.label(RichText::new(format!("⚠ {} missing", it.missing)).color(theme::warn()))
                .on_hover_text(
                    "Its base game or downloads have no folder here (or it moved): Fix missing \
                     in Options looks for them.",
                );
        }
        if it.played == 0 {
            ui.label(RichText::new("Unplayed").color(theme::dim()));
        } else {
            ui.label(RichText::new(played_text(it.played)).color(theme::dim()))
                .on_hover_text("Played from this launcher");
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if mode == crate::Mode::Full
            && ui
                .add_enabled(
                    !busy,
                    egui::Button::new(RichText::new("Play").color(theme::bg()).strong())
                        .fill(theme::yellow()),
                )
                .clicked()
        {
            *ask = Ask::Play(it.path.clone());
        }
        if ui.add_enabled(!busy, egui::Button::new("Build")).clicked() {
            *ask = Ask::Build(it.path.clone());
        }
        ui.add_enabled_ui(!busy, |ui| {
            ui.menu_button("Options", |ui| options_menu(ui, it, mode, ask));
        });
    });
}

/// An instance's Options: the same on its button and on a right click.
fn options_menu(ui: &mut egui::Ui, it: &Item, mode: crate::Mode, ask: &mut Ask) {
    let p = || it.path.clone();
    if mode == crate::Mode::Full {
        let enhanced = !c2_mods::classic::advanced_summary(&it.recipe).is_empty();
        if ui
            .add_enabled(enhanced, egui::Button::new("Play Vanilla"))
            .on_hover_text(crate::app::play_vanilla_hint(&it.recipe))
            .on_disabled_hover_text(crate::app::play_vanilla_hint(&it.recipe))
            .clicked()
        {
            *ask = Ask::PlayVanilla(p());
        }
    }
    if ui.button("Edit").clicked() {
        *ask = Ask::Edit(p());
    }
    if ui.button("Clone").clicked() {
        *ask = Ask::Clone(p());
    }
    if ui
        .button("Fix missing")
        .on_hover_text(
            "Looks for its base game and downloads in the mod and add-on folders (Settings) \
             and keeps what is found.",
        )
        .clicked()
    {
        *ask = Ask::FixMissing(p());
    }
    if ui
        .button("Export...")
        .on_hover_text(
            "The recipe to share (credits, download pages and file hashes; no game or mod \
             files), with its base game's hash list and patches.",
        )
        .clicked()
    {
        *ask = Ask::Export(p());
    }
    if mode == crate::Mode::Full
        && ui
            .button("Play in VR")
            .on_hover_text(
                "A first draft, through OpenXR (start SteamVR, Monado or WiVRn first): it \
                 checks your headset runtime and the game, then shows a test scene. Its report \
                 is in the log.",
            )
            .clicked()
    {
        *ask = Ask::PlayVr(p());
    }
    if mode == crate::Mode::Full
        && ui
            .button("Weapon hands...")
            .on_hover_text(
                "Opens this instance's weapon hands editor: choose which parts of each gun are \
                 the hunter's arms, hidden where the gun is shown alone (the DHC OS armoury, \
                 guns held in VR). What you use is kept in this instance (Save to keep it).",
            )
            .clicked()
    {
        *ask = Ask::WeaponHands(p());
    }
    ui.separator();
    if ui
        .button(RichText::new("Delete").color(theme::red()))
        .clicked()
    {
        *ask = Ask::Delete(p());
    }
}

/// Another game's box: its name, what it runs, the time played, Play and
/// Options (Edit, Open its folder, Delete).
fn other_box(ui: &mut egui::Ui, g: &OtherGame, busy: bool, ask: &mut Ask) {
    ui.add(
        egui::Label::new(
            RichText::new(&g.name)
                .size(17.0)
                .color(theme::sand())
                .strong(),
        )
        .truncate(),
    )
    .on_hover_text(g.program.display().to_string());
    let file = g
        .program
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let mut line = format!("Other game · {file}");
    if let Some(first) = crate::other_games::split_words(&g.prefix)
        .ok()
        .and_then(|w| w.into_iter().find(|w| !w.contains('=')))
    {
        let runner = Path::new(&first)
            .file_name()
            .map_or(first.clone(), |n| n.to_string_lossy().into_owned());
        line += &format!(" · with {runner}");
    }
    ui.add(egui::Label::new(RichText::new(line).color(theme::text())).truncate());
    ui.horizontal(|ui| {
        if let Some(w) = g.warning() {
            ui.label(RichText::new(format!("⚠ {w}")).color(theme::warn()));
        }
        if g.played == 0 {
            ui.label(RichText::new("Unplayed").color(theme::dim()));
        } else {
            ui.label(RichText::new(played_text(g.played)).color(theme::dim()))
                .on_hover_text("Played from this launcher");
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !busy,
                egui::Button::new(RichText::new("Play").color(theme::bg()).strong())
                    .fill(theme::yellow()),
            )
            .clicked()
        {
            *ask = Ask::PlayOther(g.id.clone());
        }
        ui.add_enabled_ui(!busy, |ui| {
            ui.menu_button("Options", |ui| other_menu(ui, g, ask));
        });
    });
}

/// Another game's Options: the same on its button and on a right click.
fn other_menu(ui: &mut egui::Ui, g: &OtherGame, ask: &mut Ask) {
    if ui.button("Edit").clicked() {
        *ask = Ask::EditOther(g.id.clone());
    }
    if ui.button("Open its folder").clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(format!(
            "file://{}",
            g.work_dir().display()
        )));
    }
    ui.separator();
    if ui
        .button(RichText::new("Delete").color(theme::red()))
        .on_hover_text("Takes it off the launcher. Its files are not touched.")
        .clicked()
    {
        *ask = Ask::DeleteOther(g.id.clone());
    }
}

fn new_box(ui: &mut egui::Ui, mode: crate::Mode, busy: bool, ask: &mut Ask) {
    ui.label(
        RichText::new("New instance")
            .size(17.0)
            .color(theme::sand())
            .strong(),
    );
    help(ui, "Start from a base game, then add add-ons.");
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !busy,
                egui::Button::new(RichText::new("+ New").color(theme::gold())).fill(theme::green()),
            )
            .clicked()
        {
            *ask = Ask::New;
        }
        add_other(ui, mode, busy, ask);
    });
}

/// "+ Other game" beside "+ New", in the launcher that plays.
fn add_other(ui: &mut egui::Ui, mode: crate::Mode, busy: bool, ask: &mut Ask) {
    if mode == crate::Mode::Full
        && ui
            .add_enabled(!busy, egui::Button::new("+ Other game"))
            .on_hover_text(
                "Any game on this computer, played from here: a Windows .exe, or a Linux \
                 program (a Windows .exe on Linux through Wine or Proton).",
            )
            .clicked()
    {
        *ask = Ask::AddOther;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> Item {
        let mut recipe = Recipe::default();
        recipe.recipe.name = "Test".into();
        Item {
            path: "test.toml".into(),
            shown: "test.toml".into(),
            recipe,
            base: "c2".into(),
            missing: 2,
            played: 0,
        }
    }

    /// One click at `pos` (press, then release a frame later): what the
    /// home screen asked for, and whether a menu opened.
    fn click(pos: egui::Pos2, button: egui::PointerButton) -> (Option<String>, bool) {
        let ctx = egui::Context::default();
        let items = [item()];
        let others = [crate::other_games::OtherGame {
            id: "c3".into(),
            name: "Carnivores 3".into(),
            program: "c3.exe".into(),
            ..Default::default()
        }];
        let mut got = None;
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let mut ask = Ask::Nothing;
                    show(
                        ui,
                        &items,
                        &others,
                        None,
                        crate::Mode::Full,
                        false,
                        &mut ask,
                    );
                    match ask {
                        Ask::Nothing => {}
                        Ask::Play(_) => got = Some("play".to_string()),
                        Ask::PlayOther(_) => got = Some("play other".to_string()),
                        Ask::AddOther => got = Some("add other".to_string()),
                        Ask::Build(_) => got = Some("build".to_string()),
                        Ask::New => got = Some("new".to_string()),
                        _ => got = Some("other".to_string()),
                    }
                });
            });
            out.textures_delta.clear();
        };
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(pos)]);
        frame(vec![press(true)]);
        frame(vec![press(false)]);
        frame(vec![]);
        let menu = egui::Popup::is_any_open(&ctx);
        (got, menu)
    }

    /// Owner's report 2026-11-05: Play, Build and Options did nothing.
    #[test]
    fn the_box_buttons_take_clicks() {
        let mut found = std::collections::BTreeSet::new();
        let mut menu = false;
        for y in (0..150).step_by(8) {
            for x in (0..780).step_by(12) {
                let pos = egui::pos2(x as f32 + 8.0, y as f32 + 8.0);
                if let (Some(a), _) = click(pos, egui::PointerButton::Primary) {
                    found.insert(a);
                }
            }
        }
        // A right click on the box (its title row) opens Options.
        for y in (0..40).step_by(4) {
            menu |= click(
                egui::pos2(200.0, y as f32 + 8.0),
                egui::PointerButton::Secondary,
            )
            .1;
        }
        assert!(found.contains("play"), "{found:?}");
        // Another game's box (the second) and + Other game (the third).
        assert!(found.contains("play other"), "{found:?}");
        assert!(found.contains("add other"), "{found:?}");
        assert!(found.contains("new"), "{found:?}");
        assert!(found.contains("build"), "{found:?}");
        assert!(menu, "right click opens Options");
    }

    /// Owner's report 2026-11-05: in a small window the boxes past the
    /// scrolled page drew over the log panel under it.
    #[test]
    fn boxes_stay_inside_the_scrolled_page() {
        let ctx = egui::Context::default();
        let items: Vec<Item> = (0..8).map(|_| item()).collect();
        let mut view = egui::Rect::NOTHING;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(150.0)
                    .show(ui, |ui| {
                        view = ui.clip_rect();
                        let mut ask = Ask::Nothing;
                        show(ui, &items, &[], None, crate::Mode::Full, false, &mut ask);
                    });
            });
        });
        out.textures_delta.clear();
        assert!(view.height() <= 151.0, "{view:?}");
        for s in &out.shapes {
            let c = s.clip_rect;
            if c.height() > 0.0 && c.min.y >= view.min.y - 1.0 {
                assert!(c.max.y <= view.max.y + 1.0, "{c:?} past {view:?}");
            }
        }
    }
}

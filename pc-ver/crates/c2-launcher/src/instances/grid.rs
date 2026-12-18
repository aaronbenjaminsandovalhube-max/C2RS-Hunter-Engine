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
/// A phone's box is taller: its buttons are finger-sized.
const PHONE_H: f32 = 200.0;
const GAP: f32 = 8.0;
/// A finger-sized target (points).
const TOUCH: f32 = 48.0;

/// A button on an instance's box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CardButton {
    Play,
    Build,
    /// The desktop's Options menu.
    Options,
    /// The phone's menu of the other actions.
    More,
}

/// The buttons an instance's box shows. The phone has Play and More and
/// nothing to build for.
pub(super) fn card_buttons(mode: crate::Mode) -> Vec<CardButton> {
    if mode == crate::Mode::Phone {
        return vec![CardButton::Play, CardButton::More];
    }
    let mut v = Vec::new();
    if mode.plays() {
        v.push(CardButton::Play);
    }
    if !super::Destination::builds(mode).is_empty() {
        v.push(CardButton::Build);
    }
    v.push(CardButton::Options);
    v
}

/// An entry of the phone's More menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MoreEntry {
    PlayVanilla,
    Edit,
    Duplicate,
    FixMissing,
    Delete,
}

impl MoreEntry {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::PlayVanilla => "Play Vanilla",
            Self::Edit => "Edit",
            Self::Duplicate => "Duplicate",
            Self::FixMissing => "Fix missing",
            Self::Delete => "Delete",
        }
    }

    fn ask(self, path: PathBuf) -> Ask {
        match self {
            Self::PlayVanilla => Ask::PlayVanilla(path),
            Self::Edit => Ask::Edit(path),
            Self::Duplicate => Ask::Clone(path),
            Self::FixMissing => Ask::FixMissing(path),
            Self::Delete => Ask::Delete(path),
        }
    }
}

/// What the More menu lists: what works on a phone (no file dialogs to
/// export with, no VR, nothing to build).
pub(super) fn more_entries(it: &Item) -> Vec<MoreEntry> {
    let mut v = Vec::new();
    if !c2_mods::classic::advanced_summary(&it.recipe).is_empty() {
        v.push(MoreEntry::PlayVanilla);
    }
    v.extend([
        MoreEntry::Edit,
        MoreEntry::Duplicate,
        MoreEntry::FixMissing,
        MoreEntry::Delete,
    ]);
    v
}

/// The More menu: a full-width, finger-sized button per entry.
pub(crate) fn more_menu(ui: &mut egui::Ui, it: &Item, ask: &mut Ask) {
    for e in more_entries(it) {
        let text = if e == MoreEntry::Delete {
            RichText::new(e.label()).color(theme::red())
        } else {
            RichText::new(e.label())
        };
        let b =
            egui::Button::new(text.size(18.0)).min_size(egui::vec2(ui.available_width(), TOUCH));
        if ui.add(b).clicked() {
            *ask = e.ask(it.path.clone());
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show(
    ui: &mut egui::Ui,
    items: &[Item],
    others: &[OtherGame],
    art: &mut art::Pictures,
    choices: &std::collections::BTreeMap<PathBuf, art::Choice>,
    in_use: Option<&Path>,
    mode: crate::Mode,
    busy: bool,
    ask: &mut Ask,
) {
    let avail = ui.available_width().max(MIN_W);
    let cols = (((avail + GAP) / (MIN_W + GAP)).floor() as usize).max(1);
    let w = ((avail - GAP * (cols - 1) as f32) / cols as f32).floor();
    // The New box only where there is nothing else (New is above the grid).
    let n = (items.len() + others.len()).max(1);
    let h = if mode == crate::Mode::Phone {
        PHONE_H
    } else {
        H
    };
    art.begin_frame();
    for row in 0..n.div_ceil(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for i in row * cols..((row + 1) * cols).min(n) {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
                let using = items
                    .get(i)
                    .is_some_and(|it| Some(it.path.as_path()) == in_use);
                let (width, line) = if using {
                    (2.0, theme::gold())
                } else {
                    (1.0, theme::card_line())
                };
                ui.painter().rect_filled(rect, 6.0, theme::panel());
                // Only a box that shows on screen reads its folders.
                if let Some(it) = items.get(i).filter(|_| ui.is_rect_visible(rect)) {
                    let picture = art
                        .found(&it.path, &it.art_folders)
                        .and_then(|f| art::Pictures::chosen(f, &it.path, choices.get(&it.path)))
                        .map(Path::to_path_buf);
                    if let Some(tex) = picture.and_then(|p| art.texture(ui.ctx(), &p)) {
                        art::paint(ui, rect.shrink(1.0), 6, &tex);
                    }
                }
                ui.painter().rect_stroke(
                    rect,
                    6.0,
                    egui::Stroke::new(width, line),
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
    if art.waiting() {
        ui.ctx().request_repaint();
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
    if it.played > 0 {
        line += &format!(" · {} played", played_text(it.played));
    }
    ui.add(egui::Label::new(RichText::new(line).color(theme::text())).truncate());
    if it.missing > 0 {
        let fix = ui
            .add_enabled(
                !busy,
                egui::Button::new(
                    RichText::new(format!("⚠ {} missing · Fix", it.missing)).color(theme::warn()),
                )
                .frame(false),
            )
            .on_hover_text(
                "Its base game or downloads have no folder here (or it moved). Fix looks for \
                 them in the mod and add-on folders (Settings).",
            );
        if fix.clicked() {
            *ask = Ask::FixMissing(it.path.clone());
        }
    }
    buttons_row(ui, |ui| {
        for b in card_buttons(mode) {
            match b {
                CardButton::Play => {
                    if play_button(ui, busy, mode) {
                        *ask = Ask::Play(it.path.clone());
                    }
                }
                CardButton::Build => {
                    if ui
                        .add_enabled(!busy, egui::Button::new("Build"))
                        .on_hover_text("Make it for Windows, Android, 3DS or Wii U.")
                        .clicked()
                    {
                        *ask = Ask::Build(it.path.clone());
                    }
                }
                CardButton::Options => {
                    more_button(ui, busy, |ui| options_menu(ui, it, mode, ask));
                }
                CardButton::More => {
                    let button = egui::Button::new("More").min_size(egui::vec2(96.0, TOUCH));
                    if ui.add_enabled(!busy, button).clicked() {
                        *ask = Ask::More(it.path.clone());
                    }
                }
            }
        }
    });
}

/// A box's buttons, on its bottom edge whatever is above them.
fn buttons_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
        ui.horizontal(add);
    });
}

fn play_button(ui: &mut egui::Ui, busy: bool, mode: crate::Mode) -> bool {
    let mut button = egui::Button::new(RichText::new("  Play  ").color(theme::bg()).strong())
        .fill(theme::yellow());
    if mode == crate::Mode::Phone {
        button = button.min_size(egui::vec2(120.0, TOUCH));
    }
    ui.add_enabled(!busy, button).clicked()
}

/// The `⋯` at a box's right end: its options.
fn more_button(ui: &mut egui::Ui, busy: bool, menu: impl FnOnce(&mut egui::Ui)) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.add_enabled_ui(!busy, |ui| {
            ui.menu_button("⋯", menu)
                .response
                .on_hover_text("Options (or right click the box)");
        });
    });
}

/// An instance's Options: the same on its button and on a right click.
fn options_menu(ui: &mut egui::Ui, it: &Item, mode: crate::Mode, ask: &mut Ask) {
    let p = || it.path.clone();
    if mode.plays() {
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
        .button("Picture...")
        .on_hover_text("The picture behind this box, from its base game and add-ons.")
        .clicked()
    {
        *ask = Ask::Picture(p());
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
    if cfg!(feature = "hands-editor")
        && mode == crate::Mode::Full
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

/// Another game's box, laid out as an instance's: its name, what it runs
/// and the time played, Play and `⋯` (Edit, Open its folder, Delete). It
/// has no picture: there are no game folders here to take one from.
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
    if g.played > 0 {
        line += &format!(" · {} played", played_text(g.played));
    }
    ui.add(egui::Label::new(RichText::new(line).color(theme::text())).truncate());
    if let Some(w) = g.warning() {
        let fix = ui
            .add_enabled(
                !busy,
                egui::Button::new(RichText::new(format!("⚠ Fix: {w}")).color(theme::warn()))
                    .frame(false)
                    .truncate(),
            )
            .on_hover_text(format!("{w}. Fix opens Edit."));
        if fix.clicked() {
            *ask = Ask::EditOther(g.id.clone());
        }
    }
    buttons_row(ui, |ui| {
        if play_button(ui, busy, crate::Mode::Full) {
            *ask = Ask::PlayOther(g.id.clone());
        }
        more_button(ui, busy, |ui| other_menu(ui, g, ask));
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

/// "+ Other game" beside "+ New" (above the grid and in the New box), in
/// the launcher that plays.
pub(super) fn add_other(ui: &mut egui::Ui, mode: crate::Mode, busy: bool, ask: &mut Ask) {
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
            art_folders: Vec::new(),
        }
    }

    /// One click at `pos` (press, then release a frame later): what the
    /// home screen asked for, and whether a menu opened.
    fn click(
        items: &[Item],
        others: &[OtherGame],
        pos: egui::Pos2,
        button: egui::PointerButton,
    ) -> (Option<String>, bool) {
        let ctx = egui::Context::default();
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
                        items,
                        others,
                        &mut art::Pictures::default(),
                        &Default::default(),
                        None,
                        crate::Mode::Full,
                        false,
                        &mut ask,
                    );
                    match ask {
                        Ask::Nothing => {}
                        Ask::Play(_) => got = Some("play".to_string()),
                        Ask::PlayOther(_) => got = Some("play other".to_string()),
                        Ask::EditOther(_) => got = Some("fix other".to_string()),
                        Ask::FixMissing(_) => got = Some("fix".to_string()),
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

    /// Everything a left click across the grid's first row asks for.
    fn clicked(items: &[Item], others: &[OtherGame]) -> std::collections::BTreeSet<String> {
        let mut found = std::collections::BTreeSet::new();
        for y in (0..150).step_by(8) {
            for x in (0..780).step_by(12) {
                let pos = egui::pos2(x as f32 + 8.0, y as f32 + 8.0);
                if let (Some(a), _) = click(items, others, pos, egui::PointerButton::Primary) {
                    found.insert(a);
                }
            }
        }
        found
    }

    /// Owner's report 2026-11-05: Play, Build and Options did nothing.
    #[test]
    fn the_box_buttons_take_clicks() {
        let items = [item()];
        // A program that is not there, so its box has a Fix link.
        let others = [OtherGame {
            id: "c3".into(),
            name: "Carnivores 3".into(),
            program: "no-such-c3.exe".into(),
            ..Default::default()
        }];
        let found = clicked(&items, &others);
        for want in ["play", "build", "fix", "play other", "fix other"] {
            assert!(found.contains(want), "{want}: {found:?}");
        }
        // The New box only where there is nothing else.
        assert!(!found.contains("new"), "{found:?}");
        let empty = clicked(&[], &[]);
        assert!(empty.contains("new"), "{empty:?}");
        assert!(empty.contains("add other"), "{empty:?}");
        // A right click on a box (its title row) opens its options.
        let menu = (0..40).step_by(4).any(|y| {
            let pos = egui::pos2(200.0, y as f32 + 8.0);
            click(&items, &others, pos, egui::PointerButton::Secondary).1
        });
        assert!(menu, "right click opens Options");
    }

    #[test]
    fn the_phone_card_has_play_and_more() {
        assert_eq!(
            card_buttons(crate::Mode::Phone),
            [CardButton::Play, CardButton::More]
        );
    }

    #[test]
    fn the_desktop_card_is_unchanged() {
        assert_eq!(
            card_buttons(crate::Mode::Full),
            [CardButton::Play, CardButton::Build, CardButton::Options]
        );
        assert_eq!(
            card_buttons(crate::Mode::ThreeDs),
            [CardButton::Build, CardButton::Options]
        );
    }

    #[test]
    fn the_more_menu_edits_and_builds_nothing() {
        let labels: Vec<_> = more_entries(&item()).iter().map(|e| e.label()).collect();
        assert!(labels.contains(&"Edit"), "{labels:?}");
        assert!(labels.contains(&"Delete"), "{labels:?}");
        for l in &labels {
            let l = l.to_lowercase();
            assert!(!l.contains("build") && !l.contains("export"), "{l}");
        }
        let ask = MoreEntry::Edit.ask("x.toml".into());
        assert!(matches!(ask, Ask::Edit(_)));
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
                        show(
                            ui,
                            &items,
                            &[],
                            &mut art::Pictures::default(),
                            &Default::default(),
                            None,
                            crate::Mode::Full,
                            false,
                            &mut ask,
                        );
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

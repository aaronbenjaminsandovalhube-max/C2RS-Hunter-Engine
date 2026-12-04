//! The weapon hands editor's window, inside the launcher
//! (`hands_session` holds its state): the guns, the model in 3D with the
//! parts gun-only views hide tinted red, and the buttons. A click on a
//! mesh piece hides or shows it; drag turns the model, the wheel zooms.
//! The picture is drawn in software (`c2_formats::portrait::render_view`),
//! which also says which face is under the pointer.

use c2_formats::portrait::{render_view, Tint, View, NO_FACE};
use c2_mods::hands::ModelHands;
use eframe::egui::{self, Color32, Key, Modifiers, RichText};

use super::hands_session::{Next, Session, Status};
use crate::theme;

/// The largest picture, pixels a side: software drawing stays quick.
const MAX_PIXELS: f32 = 900.0;
const HIDDEN: [f32; 3] = [128.0, 0.0, 0.0];
const HOVER: [f32; 3] = [128.0, 112.0, 0.0];
const DIGITS: [Key; 10] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
    Key::Num0,
];

/// What the picture was drawn for; it is drawn again when this changes.
#[derive(Clone, PartialEq)]
struct Drawn {
    size: [usize; 2],
    model: usize,
    revision: u64,
    camera: [u32; 5],
    hover: Option<u32>,
    gun_only: bool,
}

struct Picture {
    key: Drawn,
    /// Per pixel, the mesh face drawn there.
    face: Vec<u32>,
    texture: egui::TextureHandle,
}

/// What a frame of the editor asks the page to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    Stay,
    Close,
}

pub(super) struct Editor {
    pub session: Session,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    pan: [f32; 2],
    picture: Option<Picture>,
    hover: Option<u32>,
    /// The guns changed and not used, asked about on Close.
    confirm: Option<Vec<String>>,
    /// The selection just changed (the list scrolls to it).
    moved: bool,
    /// Where the picture was last drawn.
    area: egui::Rect,
}

impl Editor {
    pub fn new(session: Session) -> Self {
        Editor {
            session,
            yaw: 0.6,
            pitch: 0.25,
            zoom: 1.0,
            pan: [0.0; 2],
            picture: None,
            hover: None,
            confirm: None,
            moved: true,
            area: egui::Rect::NOTHING,
        }
    }

    /// Selects the first gun whose model is `id`.
    pub fn select_model(&mut self, id: &str) {
        let at = self.session.guns.iter().position(|g| {
            g.model
                .is_some_and(|m| self.session.models[m].id.eq_ignore_ascii_case(id))
        });
        if let Some(n) = at {
            self.session.select(n);
            self.moved = true;
        }
    }

    /// The editor's keys. The launcher takes them while it is open, but
    /// not from a text field.
    fn keys(&mut self, ctx: &egui::Context, list: &mut Vec<ModelHands>) -> Outcome {
        if self.confirm.is_some() || ctx.egui_wants_keyboard_input() {
            return Outcome::Stay;
        }
        let before = self.session.current;
        let (mut press, mut undo) = (false, false);
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                self.session.step(-1);
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowRight) {
                self.session.step(1);
            }
            for (n, key) in DIGITS.into_iter().enumerate() {
                // Shift first: a plain pattern also matches a shifted key.
                if i.consume_key(Modifiers::SHIFT, key) {
                    self.session.select(10 + n);
                } else if i.consume_key(Modifiers::NONE, key) {
                    self.session.select(n);
                }
            }
            press = i.consume_key(Modifiers::NONE, Key::Enter);
            undo = i.consume_key(Modifiers::COMMAND, Key::Z);
        });
        self.moved |= self.session.current != before;
        if undo {
            self.session.undo();
        }
        if press && self.session.press(list) {
            return Outcome::Close;
        }
        Outcome::Stay
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, list: &mut Vec<ModelHands>) -> Outcome {
        let mut out = self.keys(&ui.ctx().clone(), list);
        egui::Panel::left("hands-guns")
            .resizable(false)
            .exact_size(230.0)
            .show(ui, |ui| self.guns_ui(ui, list));
        egui::Panel::bottom("hands-actions").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .button("Close")
                    .on_hover_text("Back to the Advanced page.")
                    .clicked()
                {
                    let unused: Vec<String> = self
                        .session
                        .unused()
                        .into_iter()
                        .map(String::from)
                        .collect();
                    if unused.is_empty() {
                        out = Outcome::Close;
                    } else {
                        self.confirm = Some(unused);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.main_button(ui, list) {
                        out = Outcome::Close;
                    }
                });
            });
            ui.add_space(4.0);
        });
        egui::CentralPanel::default().show(ui, |ui| self.view_ui(ui));
        self.close_dialog(ui.ctx(), &mut out);
        out
    }

    /// **Use this one**, **Next gun** or **Done**. True when it is Done.
    fn main_button(&mut self, ui: &mut egui::Ui, list: &mut Vec<ModelHands>) -> bool {
        let (label, tip) = match self.session.next_state() {
            Next::Use => (
                "Use this one",
                "Write this gun's hands to the instance (Save keeps them). Enter does it too.",
            ),
            Next::Advance => ("Next gun", "Go on to the next gun. Enter does it too."),
            Next::Done => ("Done", "All guns are set: back to the Advanced page."),
        };
        let b = egui::Button::new(
            RichText::new(label)
                .size(16.0)
                .color(theme::gold())
                .strong(),
        )
        .fill(theme::green())
        .min_size(egui::vec2(150.0, 32.0));
        ui.add(b).on_hover_text(tip).clicked() && self.session.press(list)
    }

    fn guns_ui(&mut self, ui: &mut egui::Ui, list: &[ModelHands]) {
        ui.add_space(4.0);
        ui.label(RichText::new("Guns").color(theme::sand()).strong());
        let mut pick = None;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for (n, g) in self.session.guns.iter().enumerate() {
                    let (tag, col) = match self.session.status(n, list) {
                        Status::InRecipe => ("in recipe", theme::text()),
                        Status::Changed => ("changed, not used", theme::gold()),
                        Status::NothingRecognised => ("nothing recognised", theme::dim()),
                        Status::Plain => ("", theme::dim()),
                    };
                    let here = n == self.session.current;
                    let text = if tag.is_empty() {
                        format!("{}. {}", n + 1, g.name)
                    } else {
                        format!("{}. {}  ({tag})", n + 1, g.name)
                    };
                    let r = ui.selectable_label(here, RichText::new(text).color(col));
                    if here && self.moved {
                        r.scroll_to_me(None);
                    }
                    if r.clicked() {
                        pick = Some(n);
                    }
                }
            });
        self.moved = false;
        if let Some(n) = pick {
            self.session.select(n);
        }
    }

    fn view_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.session.can_undo(), egui::Button::new("Undo"))
                .on_hover_text("Take back the last change to this gun (Ctrl+Z).")
                .clicked()
            {
                self.session.undo();
            }
            if ui
                .button("Reset")
                .on_hover_text("Back to the game's own rules for this gun's model.")
                .clicked()
            {
                self.session.reset();
            }
            ui.checkbox(&mut self.session.gun_only, "Gun only")
                .on_hover_text("Leave the hidden parts out, as the armoury and VR draw the gun.");
            let mut art = self.session.menu_art();
            if ui
                .checkbox(&mut art, "Use gun menu art instead in DHC")
                .on_hover_text(
                    "The DHC OS armoury shows this gun's menu picture instead of its 3D model, as \
                     it already does for scoped guns. Off keeps the engine's own choice.",
                )
                .changed()
            {
                self.session.set_menu_art(art);
            }
            if let Some(m) = self.session.model() {
                ui.label(
                    RichText::new(format!("{} faces hidden", m.mask().hidden_faces()))
                        .color(theme::dim()),
                );
            }
        });
        let sharing = self.session.sharing();
        if !sharing.is_empty() {
            ui.label(
                RichText::new(format!(
                    "Shares its model file with {}: they change together.",
                    sharing.join(", ")
                ))
                .color(theme::gold()),
            );
        }
        let side = ui.available_size().max(egui::vec2(160.0, 120.0));
        let (rect, resp) = ui.allocate_exact_size(side, egui::Sense::click_and_drag());
        if self.session.model().is_none() {
            ui.painter()
                .rect_filled(rect, 4.0, Color32::from_rgb(16, 22, 15));
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "The game has no model file for this weapon.",
                egui::FontId::proportional(14.0),
                theme::dim(),
            );
            return;
        }
        self.area = rect;
        self.camera(&resp, ui);
        self.draw(ui.ctx(), rect, &resp);
        ui.painter()
            .rect_filled(rect, 4.0, Color32::from_rgb(16, 22, 15));
        if let Some(p) = &self.picture {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(p.texture.id(), rect, uv, Color32::WHITE);
        }
        ui.painter().text(
            rect.left_top() + egui::vec2(6.0, 4.0),
            egui::Align2::LEFT_TOP,
            "Click a part to hide or show it. Drag to turn, right-drag to move, wheel to zoom. \
             Left/Right: gun. 1-0: guns 1-10, Shift+1-0: 11-20. Enter: the button.",
            egui::FontId::proportional(11.0),
            theme::dim(),
        );
        // Hidden parts are red, the part under the pointer yellow.
        if resp.clicked() {
            if let Some(piece) = self.hover {
                self.session.toggle(piece);
                ui.ctx().request_repaint();
            }
        }
    }

    fn camera(&mut self, resp: &egui::Response, ui: &egui::Ui) {
        let d = resp.drag_delta();
        if resp.dragged_by(egui::PointerButton::Primary) {
            self.yaw -= d.x * 0.01;
            self.pitch = (self.pitch + d.y * 0.01).clamp(-1.4, 1.4);
        } else if resp.dragged_by(egui::PointerButton::Secondary) {
            let ppp = ui.ctx().pixels_per_point();
            self.pan = [self.pan[0] + d.x * ppp, self.pan[1] + d.y * ppp];
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.zoom = (self.zoom * (scroll * 0.002).exp()).clamp(0.3, 8.0);
            }
        }
    }

    /// Draws the model again if anything it shows changed, and finds the
    /// piece under the pointer.
    fn draw(&mut self, ctx: &egui::Context, rect: egui::Rect, resp: &egui::Response) {
        let ppp = ctx.pixels_per_point();
        let px = |v: f32| (v * ppp).clamp(32.0, MAX_PIXELS) as usize;
        let size = [px(rect.width()), px(rect.height())];
        let Some(model_at) = self.session.guns[self.session.current].model else {
            return;
        };
        let key = |hover| Drawn {
            size,
            model: model_at,
            revision: self.session.models[model_at].revision,
            camera: [
                self.yaw.to_bits(),
                self.pitch.to_bits(),
                self.zoom.to_bits(),
                self.pan[0].to_bits(),
                self.pan[1].to_bits(),
            ],
            hover,
            gun_only: self.session.gun_only,
        };
        // The pointer's face, from the picture last drawn.
        self.hover = self.picture.as_ref().and_then(|p| {
            let at = resp.hover_pos()?;
            let (x, y) = (
                ((at.x - rect.min.x) / rect.width() * size[0] as f32) as usize,
                ((at.y - rect.min.y) / rect.height() * size[1] as f32) as usize,
            );
            let face = *p
                .face
                .get(y * p.key.size[0] + x)
                .filter(|_| p.key.size == size)?;
            let m = &self.session.models[model_at];
            (face != NO_FACE).then(|| m.piece_of.get(face as usize).copied())?
        });
        let wanted = key(self.hover);
        if self.picture.as_ref().is_some_and(|p| p.key == wanted) {
            return;
        }
        let m = &self.session.models[model_at];
        let (hover, gun_only) = (self.hover, self.session.gun_only);
        let tint = |k: usize| {
            if gun_only && m.mask().hides(k) {
                Tint::Skip
            } else if hover.is_some() && m.piece_of.get(k).copied() == hover {
                Tint::Add(HOVER)
            } else if m.mask().hides(k) {
                Tint::Add(HIDDEN)
            } else {
                Tint::None
            }
        };
        let view = View {
            yaw: self.yaw,
            pitch: self.pitch,
            zoom: self.zoom,
            pan: self.pan,
            steady: true,
            cutout: true,
            tint: Some(&tint),
        };
        let Some(r) = render_view(&m.car.mesh, size[0], size[1], 0.8, &view) else {
            self.picture = None;
            return;
        };
        let image = egui::ColorImage::from_rgba_unmultiplied(size, &r.rgba);
        match &mut self.picture {
            Some(p) => {
                p.texture.set(image, egui::TextureOptions::LINEAR);
                p.key = wanted;
                p.face = r.face;
            }
            None => {
                let texture = ctx.load_texture("hands-view", image, egui::TextureOptions::LINEAR);
                self.picture = Some(Picture {
                    key: wanted,
                    face: r.face,
                    texture,
                });
            }
        }
        // The pointer moved over a new piece: draw once more at once.
        ctx.request_repaint();
    }

    /// Asks before leaving with changes that were not used.
    fn close_dialog(&mut self, ctx: &egui::Context, out: &mut Outcome) {
        let Some(names) = &self.confirm else {
            return;
        };
        let mut answer = None;
        egui::Window::new("Changes not used")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(format!(
                    "These guns were changed and not used, so the instance does not have the \
                     changes: {}.",
                    names.join(", ")
                ));
                ui.horizontal(|ui| {
                    if ui.button("Go back").clicked() {
                        answer = Some(false);
                    }
                    if ui.button("Close without using").clicked() {
                        answer = Some(true);
                    }
                });
            });
        match answer {
            Some(true) => {
                self.confirm = None;
                *out = Outcome::Close;
            }
            Some(false) => self.confirm = None,
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe_edit::hands_session::tests::guns;
    use c2_formats::hands::Hands;

    fn key(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// One frame of the editor with `events`.
    fn frame(
        ctx: &egui::Context,
        ed: &mut Editor,
        list: &mut Vec<ModelHands>,
        events: Vec<egui::Event>,
    ) -> Outcome {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut out = Outcome::Stay;
        let mut output = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| out = ed.ui(ui, list));
        });
        output.textures_delta.clear();
        out
    }

    #[test]
    fn keys_pick_guns_and_enter_presses_the_button() {
        let ctx = egui::Context::default();
        let mut ed = Editor::new(Session::new(&guns(), &[], &Hands::default()));
        let mut list = Vec::new();
        let none = Modifiers::NONE;
        frame(&ctx, &mut ed, &mut list, vec![]);
        assert!(ed.picture.is_some(), "the model is drawn");
        frame(&ctx, &mut ed, &mut list, vec![key(Key::ArrowRight, none)]);
        assert_eq!(ed.session.current, 1);
        frame(&ctx, &mut ed, &mut list, vec![key(Key::Num3, none)]);
        assert_eq!(ed.session.current, 2);
        frame(
            &ctx,
            &mut ed,
            &mut list,
            vec![key(Key::Num1, Modifiers::SHIFT)],
        );
        assert_eq!(ed.session.current, 2, "there is no gun 11");
        frame(&ctx, &mut ed, &mut list, vec![key(Key::Num0, none)]);
        assert_eq!(ed.session.current, 2, "nor a gun 10");
        frame(&ctx, &mut ed, &mut list, vec![key(Key::ArrowLeft, none)]);
        assert_eq!(ed.session.current, 1);
        // Use this one, then Next gun; on the last gun, Use then Done.
        assert_eq!(ed.session.next_state(), Next::Use);
        frame(&ctx, &mut ed, &mut list, vec![key(Key::Enter, none)]);
        assert_eq!(ed.session.next_state(), Next::Advance);
        frame(&ctx, &mut ed, &mut list, vec![key(Key::Enter, none)]);
        assert_eq!(ed.session.current, 2);
        frame(&ctx, &mut ed, &mut list, vec![key(Key::Enter, none)]);
        let out = frame(&ctx, &mut ed, &mut list, vec![key(Key::Enter, none)]);
        assert_eq!(out, Outcome::Close);
    }

    #[test]
    fn a_text_field_keeps_its_keys() {
        let ctx = egui::Context::default();
        let mut ed = Editor::new(Session::new(&guns(), &[], &Hands::default()));
        let mut list = Vec::new();
        // A text field with focus wants the keyboard.
        let id = egui::Id::unique("field");
        let mut text = String::new();
        let input = egui::RawInput {
            events: vec![key(Key::ArrowRight, Modifiers::NONE)],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            ui.memory_mut(|m| m.request_focus(id));
            egui::CentralPanel::default().show(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut text).id(id));
            });
        });
        output.textures_delta.clear();
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![key(Key::ArrowRight, Modifiers::NONE)],
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut text).id(id));
                    ed.keys(&ui.ctx().clone(), &mut list);
                });
            },
        );
        output.textures_delta.clear();
        assert_eq!(ed.session.current, 0);
    }

    #[test]
    fn a_click_on_a_part_hides_it() {
        let ctx = egui::Context::default();
        let mut ed = Editor::new(Session::new(&guns(), &[], &Hands::default()));
        let mut list = Vec::new();
        frame(&ctx, &mut ed, &mut list, vec![]);
        // A point on the drawing: where a face was drawn.
        let at = {
            let p = ed.picture.as_ref().expect("drawn");
            let i = p.face.iter().position(|&f| f != NO_FACE).expect("a face");
            let (x, y) = (i % p.key.size[0], i / p.key.size[0]);
            ed.area.min
                + egui::vec2(
                    (x as f32 + 0.5) / p.key.size[0] as f32 * ed.area.width(),
                    (y as f32 + 0.5) / p.key.size[1] as f32 * ed.area.height(),
                )
        };
        frame(
            &ctx,
            &mut ed,
            &mut list,
            vec![egui::Event::PointerMoved(at)],
        );
        frame(&ctx, &mut ed, &mut list, vec![]);
        assert!(ed.hover.is_some(), "the piece under the pointer is found");
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(&ctx, &mut ed, &mut list, vec![button(true)]);
        frame(&ctx, &mut ed, &mut list, vec![button(false)]);
        let before = ed.session.model().map(|m| m.mask().hidden_faces());
        assert_eq!(before, Some(1), "one piece of two hidden");
        assert!(ed.session.can_undo());
    }

    #[test]
    fn close_asks_about_unused_changes() {
        let ctx = egui::Context::default();
        let mut ed = Editor::new(Session::new(&guns(), &[], &Hands::default()));
        let mut list = Vec::new();
        ed.session.toggle(0);
        assert_eq!(ed.session.unused(), ["Rifle"]);
        ed.session.press(&mut list);
        assert!(ed.session.unused().is_empty());
        ed.session.toggle(1);
        ed.confirm = Some(vec!["Rifle".into()]);
        let out = frame(&ctx, &mut ed, &mut list, vec![]);
        assert_eq!(out, Outcome::Stay, "the question is open");
        assert!(!list.is_empty());
    }
}

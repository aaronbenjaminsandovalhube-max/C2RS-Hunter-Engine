//! The mission editor's map: the mission's area with the player starts and
//! extraction points drawn there ([`super::world`]), on which the points the
//! mission uses are picked, and new ones can be added. A start or extraction
//! point drawn here is the same one the map editor shows; the mission keeps
//! which of them are its entries and exits.

use c2_mods::mission::Mission;
use c2_mods::world::{Marker, World};
use eframe::egui::{self, Color32, Stroke};

use super::pick;
use super::world::{State, Tool};
use super::world_edit::{self as edit, Grip, Target, View};
use super::world_map::{paint_picture, EXIT, START};
use crate::theme;

const REACH: f32 = 9.0;
const MAX_SIDE: f32 = 480.0;

/// The mission map's tools, in the editor's own words.
const TOOLS: [(Tool, &str, &str); 3] = [
    (
        Tool::Select,
        "Pick points",
        "Click a player start to make it an entry of this mission, or an extraction point an \
         exit; click again to take it out.",
    ),
    (
        Tool::Start,
        "New entry point",
        "Click where the hunter may begin this mission. Adds a player start to the map too.",
    ),
    (
        Tool::Extraction,
        "New exit point",
        "Click where the hunter may leave this mission. Adds an extraction point to the map too.",
    ),
];

/// The id of the point `g` names, and whether it is a start.
fn point_of(w: &World, g: Grip) -> Option<(String, bool)> {
    let get = |l: &[Marker], i: usize| l.get(i).map(|m| m.id.trim().to_string());
    match g {
        Grip::Spawn(i) => get(&w.spawns, i).map(|id| (id, true)),
        Grip::Extraction(i) => get(&w.extractions, i).map(|id| (id, false)),
        _ => None,
    }
}

/// What a click at cell `at` does to mission `m` of `w` on `area`: picks or
/// drops the point under it, or (the new-point tools) adds one. Returns the
/// point's id when something changed.
pub(super) fn click(
    w: &mut World,
    m: &mut Mission,
    tool: Tool,
    area: &str,
    at: [f64; 2],
    reach: f64,
) -> Option<String> {
    match tool {
        Tool::Select => {
            let (id, start) = point_of(w, edit::nearest_point(w, area, at, reach)?)?;
            let list = if start { &mut m.entries } else { &mut m.exits };
            let has = list.iter().any(|x| x.trim().eq_ignore_ascii_case(&id));
            pick::set(list, &id, !has);
            Some(id)
        }
        Tool::Start | Tool::Extraction => {
            let start = tool == Tool::Start;
            let t = edit::add_marker(w, area, at, start);
            let (Target::Spawn(i) | Target::Extraction(i)) = t else {
                return None;
            };
            let list = if start { &w.spawns } else { &w.extractions };
            let id = list.get(i)?.id.trim().to_string();
            pick::set(if start { &mut m.entries } else { &mut m.exits }, &id, true);
            Some(id)
        }
        _ => None,
    }
}

/// The map of mission `m` (on `area`), drawn and clicked.
pub(super) fn mission_map_ui(ui: &mut egui::Ui, s: &mut State, w: &mut World, m: &mut Mission) {
    s.area = m.area.clone();
    if !TOOLS.iter().any(|t| t.0 == s.tool) {
        s.tool = Tool::Select;
    }
    ui.horizontal_wrapped(|ui| {
        for (tool, name, tip) in TOOLS {
            ui.selectable_value(&mut s.tool, tool, name)
                .on_hover_text(tip);
        }
    });
    let side = ui.available_width().clamp(128.0, MAX_SIDE);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click());
    let view = View {
        min: [rect.min.x, rect.min.y],
        side,
    };
    let painter = ui.painter_at(rect);
    paint_picture(&painter, rect, s);
    if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.clicked()) {
        let at = view.to_cell([p.x, p.y]);
        click(w, m, s.tool, &s.area.clone(), at, view.cells(REACH));
    }
    draw(&painter, s, w, m, view);
    ui.label(
        egui::RichText::new("Bright points are this mission's; dim ones are on the map only.")
            .color(theme::dim()),
    );
}

fn draw(painter: &egui::Painter, s: &State, w: &World, m: &Mission, view: View) {
    let pos = |c: [f64; 2]| {
        let p = view.to_screen(c);
        egui::pos2(p[0], p[1])
    };
    for z in w.zones.iter().filter(|z| edit::same_area(&z.area, &s.area)) {
        let stroke = Stroke::new(1.0, theme::gold().gamma_multiply(0.5));
        if let (Some(c), Some(r)) = (z.center, z.radius) {
            painter.circle_stroke(pos(c), view.points(r), stroke);
        } else if z.points.len() > 2 {
            let pts = z.points.iter().map(|p| pos(*p)).collect();
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
    }
    for (list, mine, base) in [
        (&w.spawns, &m.entries, START),
        (&w.extractions, &m.exits, EXIT),
    ] {
        for p in list.iter().filter(|p| edit::same_area(&p.area, &s.area)) {
            let Some(at) = p.at else { continue };
            let used = mine
                .iter()
                .any(|x| x.trim().eq_ignore_ascii_case(p.id.trim()));
            let (fill, ring) = if used {
                (base, Color32::WHITE)
            } else {
                (base.gamma_multiply(0.3), Color32::from_gray(60))
            };
            painter.circle(
                pos(at),
                if used { 6.0 } else { 4.0 },
                fill,
                Stroke::new(1.5, ring),
            );
            painter.text(
                pos(at) + egui::vec2(7.0, -7.0),
                egui::Align2::LEFT_BOTTOM,
                p.id.trim(),
                egui::FontId::proportional(12.0),
                fill,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        let marker = |id: &str, x: f64| Marker {
            id: id.into(),
            area: "Ravan".into(),
            at: Some([x, 100.0]),
        };
        World {
            spawns: vec![marker("beach", 100.0), marker("gate", 400.0)],
            extractions: vec![marker("pad", 700.0)],
            ..World::default()
        }
    }

    fn mission() -> Mission {
        Mission {
            id: "m".into(),
            area: "Ravan".into(),
            ..Mission::default()
        }
    }

    #[test]
    fn a_click_picks_and_drops_the_point_under_it() {
        let (mut w, mut m) = (world(), mission());
        let by = |w: &mut World, m: &mut Mission, x: f64| {
            click(w, m, Tool::Select, "Ravan", [x, 103.0], 6.0)
        };
        assert_eq!(by(&mut w, &mut m, 101.0).as_deref(), Some("beach"));
        assert_eq!(m.entries, ["beach"]);
        assert_eq!(by(&mut w, &mut m, 701.0).as_deref(), Some("pad"));
        assert_eq!(m.exits, ["pad"]);
        assert_eq!(by(&mut w, &mut m, 100.0).as_deref(), Some("beach"));
        assert!(m.entries.is_empty(), "a second click drops it");
        assert!(by(&mut w, &mut m, 250.0).is_none(), "nothing there");
    }

    #[test]
    fn the_new_point_tools_add_to_the_map_and_the_mission() {
        let (mut w, mut m) = (world(), mission());
        let id = click(&mut w, &mut m, Tool::Start, "Ravan", [50.0, 60.0], 6.0);
        assert!(id.is_some() && w.spawns.len() == 3);
        assert_eq!(m.entries.len(), 1);
        assert_eq!(m.entries[0], w.spawns[2].id);
        click(&mut w, &mut m, Tool::Extraction, "Ravan", [60.0, 70.0], 6.0);
        assert_eq!((w.extractions.len(), m.exits.len()), (2, 1));
    }

    #[test]
    fn the_map_is_laid_out_in_a_headless_frame() {
        let (mut w, mut m) = (world(), mission());
        let mut s = State::default();
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            mission_map_ui(ui, &mut s, &mut w, &mut m)
        });
        out.textures_delta.clear();
        assert_eq!(s.area, "Ravan");
        assert_eq!(s.tool, Tool::Select);
    }
}

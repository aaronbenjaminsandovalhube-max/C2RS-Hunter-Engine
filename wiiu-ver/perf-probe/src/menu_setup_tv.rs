//! The DHC OS setup pages on the TV (`Surface::Tv`). The GamePad keeps the
//! lists and the taps (`Menu::items`); the TV shows the focused row's picture
//! and file text large, beside a read-only echo of the picks (a window of the
//! same lists, the times and the gear), and the summary with its earnings
//! below (`setup_foot`). The echo follows the focus, so a TV-only player can
//! do everything from the buttons.

use alloc::vec::Vec;

use super::{rect, Id, Mark, Menu, Page, Rect, EQUIPMENT, TIMES};
use crate::ui::Canvas;

/// The focused row's picture and text.
pub const TV_INFO: Rect = rect(40.0, 96.0, 780.0, 524.0);
/// The echo of the lists.
pub const TV_PICKS: Rect = rect(850.0, 96.0, 390.0, 524.0);
const HEAD: f32 = 44.0;
const LIST_ROW: f32 = 36.0;
const GEAR_ROW: f32 = 30.0;
const GAP: f32 = 14.0;

/// The first of `rows` shown from a list of `count` whose own scroll is
/// `scroll`, moved just far enough to show the row at `focus`.
pub fn window(scroll: usize, rows: usize, count: usize, focus: Option<usize>) -> usize {
    let mut first = scroll.min(count.saturating_sub(rows));
    if let Some(f) = focus {
        if f < first {
            first = f;
        } else if f >= first + rows {
            first = f + 1 - rows;
        }
    }
    first.min(count.saturating_sub(rows))
}

impl Menu {
    /// The TV's echo rows of the page: (item, rect) in `TV_PICKS`, no touch
    /// targets. Empty when the page is not a DHC OS list page.
    pub fn tv_rows(&self) -> Vec<(Id, Rect)> {
        let mut v = Vec::new();
        let Some((kind, _, _, _)) = self.list_geometry() else {
            return v;
        };
        // The page's list: a window of its rows, at most `max` tall.
        let max = match self.page {
            Page::Area => 8,
            Page::Animals => 12,
            _ => 6,
        };
        let shown = self.rows(kind);
        let focus = Self::list_index(self.focus)
            .filter(|&(k, _)| k == kind)
            .and_then(|(_, i)| shown.iter().position(|&j| j == i));
        let first = window(self.scroll[kind], max, shown.len(), focus);
        let mut y = TV_PICKS.y + HEAD;
        for &i in shown.iter().skip(first).take(max) {
            let id = match kind {
                0 => Id::Area(i),
                1 => Id::Animal(i),
                _ => Id::Weapon(i),
            };
            v.push((id, rect(TV_PICKS.x, y, TV_PICKS.w, LIST_ROW - 4.0)));
            y += LIST_ROW;
        }
        y += GAP;
        match self.page {
            Page::Area => {
                for i in (0..3).filter(|&i| self.time_offered(i)) {
                    v.push((Id::Time(i), rect(TV_PICKS.x, y, TV_PICKS.w, LIST_ROW - 4.0)));
                    y += LIST_ROW;
                }
            }
            Page::Gear => {
                let mut gear = alloc::vec![
                    Id::Equip(0),
                    Id::Equip(1),
                    Id::Equip(2),
                    Id::Equip(3),
                    Id::Tranq,
                    Id::Observer
                ];
                if self.choice.dynamic_time != 0 {
                    gear.extend([Id::Equip(4), Id::Equip(5)]);
                }
                for id in gear {
                    v.push((id, rect(TV_PICKS.x, y, TV_PICKS.w, GEAR_ROW - 3.0)));
                    y += GEAR_ROW;
                }
            }
            _ => {}
        }
        v
    }

    /// The page's TV layout: the file, then the echo of the picks.
    pub(super) fn draw_setup_tv(&self, c: &mut Canvas) {
        let t = self.theme();
        let ch = &self.choice;
        self.draw_info(c, TV_INFO, 300.0, 24.0);
        let (heading, kind) = match self.page {
            Page::Area => ("AREAS", 0),
            Page::Animals => ("TARGETS", 1),
            _ => ("ARMS & GEAR", 2),
        };
        let total = self.rows(kind).len();
        c.text(
            &self.font,
            TV_PICKS.x,
            TV_PICKS.y + 6.0,
            26.0,
            t.gold,
            heading,
        );
        let n = alloc::format!("{total}");
        let w = super::measure(&self.font, 22.0, &n);
        c.text(
            &self.font,
            TV_PICKS.x + TV_PICKS.w - w,
            TV_PICKS.y + 8.0,
            22.0,
            t.dim,
            &n,
        );
        for (id, r) in self.tv_rows() {
            let (focused, enabled) = (self.focus == id, self.enabled(id));
            match id {
                Id::Area(i) => self.list_row(
                    c,
                    r,
                    self.area_name(i),
                    Mark::Radio,
                    ch.area == i as u32,
                    focused,
                    true,
                ),
                Id::Animal(i) => self.list_row(
                    c,
                    r,
                    self.animal_name(i),
                    Mark::Check,
                    ch.animals.has(i) && enabled,
                    focused,
                    enabled,
                ),
                Id::Weapon(i) => self.list_row(
                    c,
                    r,
                    self.weapon_name(i),
                    Mark::Check,
                    ch.weapons.has(i),
                    focused,
                    enabled,
                ),
                Id::Time(i) => self.list_row(
                    c,
                    r,
                    TIMES[i],
                    Mark::Radio,
                    ch.time == i as u32,
                    focused,
                    true,
                ),
                Id::Equip(i) => {
                    let on = [
                        ch.camo,
                        ch.radar,
                        ch.scent,
                        ch.double_ammo,
                        ch.night_vision,
                        ch.flashlight,
                    ][i] != 0;
                    self.list_row(c, r, EQUIPMENT[i], Mark::Check, on, focused, enabled)
                }
                Id::Tranq => self.list_row(
                    c,
                    r,
                    if ch.half_tranq() {
                        "Tranquilizer (half)"
                    } else {
                        "Tranquilizer"
                    },
                    Mark::Check,
                    ch.tranq != 0 && enabled,
                    focused,
                    enabled,
                ),
                Id::Observer => self.list_row(
                    c,
                    r,
                    "Observer mode",
                    Mark::Check,
                    ch.observer != 0,
                    focused,
                    enabled,
                ),
                _ => {}
            }
        }
    }
}

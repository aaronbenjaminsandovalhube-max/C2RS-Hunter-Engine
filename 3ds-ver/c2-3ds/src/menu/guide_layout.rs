//! The Field Guide's places on the bottom screen and the file's text
//! layout on the top screen.
//!
//! One set of rectangles serves the draw and the taps, so a tap always
//! resolves against what was drawn. Pure (no GPU, no pack), so `c2-cook`
//! runs its tests on the host.

/// The tabs: the animals' files and the areas' surveys.
pub const TABS: [[f32; 4]; 2] = [[148.0, 1.0, 84.0, 14.0], [234.0, 1.0, 84.0, 14.0]];
/// The filters (animals only): kind, status, map.
pub const CHIPS: [[f32; 4]; 3] = [
    [2.0, 19.0, 104.0, 15.0],
    [108.0, 19.0, 104.0, 15.0],
    [214.0, 19.0, 104.0, 15.0],
];
/// The list: its top, row height and rows per page.
pub const LIST_Y: f32 = 38.0;
pub const ROW: f32 = 16.0;
pub const ROWS: usize = 10;
/// The bar: Back, the middle button, the tab switch.
pub const BACK: [f32; 4] = [4.0, 212.0, 76.0, 24.0];
pub const MID: [f32; 4] = [86.0, 212.0, 148.0, 24.0];
pub const SWITCH: [f32; 4] = [240.0, 212.0, 76.0, 24.0];

/// The top screen's picture (the menu pictures' 357:208).
pub const PIC: [f32; 4] = [8.0, 22.0, 160.0, 93.0];
/// The file's text: its top, line height, lines shown and characters per
/// line.
pub const FILE_Y: f32 = 122.0;
pub const FILE_LINE: f32 = 10.0;
pub const FILE_LINES: usize = 11;
pub const FILE_CHARS: usize = 48;

/// What a tap on the bottom screen hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Tab(usize),
    Chip(usize),
    /// A row, by its place in the whole list.
    Row(usize),
    Back,
    Mid,
    Switch,
}

pub fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}

/// The first row of the page holding row `focus`.
pub fn first_row(focus: usize) -> usize {
    (focus / ROWS) * ROWS
}

/// The place under a tap at (x, y): `chips` when the filters show, `rows`
/// rows listed, `focus` the focused one (its page is shown).
pub fn hit(x: f32, y: f32, chips: bool, rows: usize, focus: usize) -> Option<Hit> {
    if let Some(t) = TABS.iter().position(|&r| inside(r, x, y)) {
        return Some(Hit::Tab(t));
    }
    if chips {
        if let Some(c) = CHIPS.iter().position(|&r| inside(r, x, y)) {
            return Some(Hit::Chip(c));
        }
    }
    for (r, h) in [(BACK, Hit::Back), (MID, Hit::Mid), (SWITCH, Hit::Switch)] {
        if inside(r, x, y) {
            return Some(h);
        }
    }
    if (LIST_Y..LIST_Y + ROWS as f32 * ROW).contains(&y) && (2.0..318.0).contains(&x) {
        let row = first_row(focus) + ((y - LIST_Y) / ROW) as usize;
        return (row < rows).then_some(Hit::Row(row));
    }
    None
}

/// A file's lines `(text, heading)` broken at spaces to `n` characters,
/// a wrapped line keeping its indent.
pub fn wrap(lines: &[(String, bool)], n: usize) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for (l, head) in lines {
        if l.chars().count() <= n {
            out.push((l.clone(), *head));
            continue;
        }
        let indent: String = l.chars().take_while(|c| *c == ' ').collect();
        let room = n.saturating_sub(indent.len()).max(8);
        let mut cur = String::new();
        for w in l.split_whitespace() {
            let w: String = w.chars().take(room).collect();
            if !cur.is_empty() && cur.chars().count() + 1 + w.chars().count() > room {
                out.push((format!("{indent}{cur}"), *head));
                cur.clear();
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(&w);
        }
        out.push((format!("{indent}{cur}"), *head));
    }
    out
}

/// The first line shown after scrolling by `d` from `top`, for a file of
/// `len` lines: never past its last page.
pub fn scroll(top: usize, d: i32, len: usize) -> usize {
    let last = len.saturating_sub(FILE_LINES);
    (top as i32 + d).clamp(0, last as i32) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_do_not_overlap_and_fit_the_screen() {
        let mut all: Vec<[f32; 4]> = TABS.to_vec();
        all.extend(CHIPS);
        all.extend([BACK, MID, SWITCH]);
        all.push([2.0, LIST_Y, 316.0, ROWS as f32 * ROW]);
        for (i, a) in all.iter().enumerate() {
            assert!(a[0] >= 0.0 && a[1] >= 0.0 && a[0] + a[2] <= 320.0 && a[1] + a[3] <= 240.0);
            for b in &all[i + 1..] {
                let apart = a[0] + a[2] <= b[0]
                    || b[0] + b[2] <= a[0]
                    || a[1] + a[3] <= b[1]
                    || b[1] + b[3] <= a[1];
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
        // The file's lines end above the screen's bottom.
        assert!(FILE_Y + FILE_LINES as f32 * FILE_LINE <= 240.0);
        const { assert!(FILE_CHARS * 8 <= 392) };
    }

    #[test]
    fn taps_hit_what_is_drawn() {
        let c = |r: [f32; 4]| (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        let (x, y) = c(TABS[1]);
        assert_eq!(hit(x, y, true, 0, 0), Some(Hit::Tab(1)));
        let (x, y) = c(CHIPS[2]);
        assert_eq!(hit(x, y, true, 0, 0), Some(Hit::Chip(2)));
        // No filters on the areas' tab.
        assert_eq!(hit(x, y, false, 0, 0), None);
        for (r, h) in [(BACK, Hit::Back), (MID, Hit::Mid), (SWITCH, Hit::Switch)] {
            let (x, y) = c(r);
            assert_eq!(hit(x, y, true, 0, 0), Some(h));
        }
        // Rows on the focused one's page; past the list's end, nothing.
        let y3 = LIST_Y + 3.0 * ROW + 4.0;
        assert_eq!(hit(160.0, y3, true, 25, 0), Some(Hit::Row(3)));
        assert_eq!(hit(160.0, y3, true, 25, 12), Some(Hit::Row(13)));
        assert_eq!(hit(160.0, y3, true, 22, 21), None);
    }

    #[test]
    fn wrap_keeps_headings_and_indents() {
        let lines = vec![
            ("RECORDS".to_string(), true),
            (
                "  FERN VALLEY, RAVAN, JUNGLE PEAK, THE NORTHERN WASTES".to_string(),
                false,
            ),
        ];
        let w = wrap(&lines, 24);
        assert_eq!(w[0], ("RECORDS".to_string(), true));
        assert!(w.len() > 2, "{w:?}");
        assert!(w[1..]
            .iter()
            .all(|(l, h)| !h && l.starts_with("  ") && l.len() <= 24));
    }

    #[test]
    fn scroll_stops_at_the_last_page() {
        assert_eq!(scroll(0, -1, 30), 0);
        assert_eq!(scroll(0, 5, 30), 5);
        assert_eq!(scroll(18, 5, 30), 30 - FILE_LINES);
        assert_eq!(scroll(0, 3, 4), 0);
    }
}

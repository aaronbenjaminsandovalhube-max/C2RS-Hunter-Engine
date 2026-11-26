//! The `areaN` / `charN` words of `overwrite` and `addition` headers as
//! games are combined: moved with their game's maps and menu, or made inert
//! where they name nothing of its own.

use c2_formats::res_txt::Block;

use super::{is_condition, Moves};

/// Renumbers `areaN` / `charN` words of a conditional header.
///
/// A word its game has nothing for (an area it has no listed map for, a
/// huntable slot past its characters) never held in a hunt there, and must
/// not start to when the numbers move: left as written it would name
/// whichever area or slot another game has at that number. It is rewritten
/// to `area_unmappedN` / `char_unmappedN`: no number, so no hunt matches it,
/// while the block stays whole for what applies every condition (the trophy
/// room). Each such word as written (`area44`) is added to `unmapped`.
pub(super) fn header(
    h: &str,
    area: &dyn Fn(u32) -> Option<u32>,
    slot: &dyn Fn(u32) -> Option<u32>,
    unmapped: &mut Vec<String>,
) -> String {
    h.split_whitespace()
        .map(|w| {
            let l = w.to_ascii_lowercase();
            let num = |p: &str| l.strip_prefix(p).and_then(|d| d.parse::<u32>().ok());
            if let Some(n) = num("area") {
                // The engine's `area0` is area 10.
                let to = area(if n == 0 { 10 } else { n });
                return to.map_or_else(|| inert(w, "area", unmapped), |g| format!("area{g}"));
            }
            if let Some(n) = num("char") {
                return slot(n).map_or_else(|| inert(w, "char", unmapped), |g| format!("char{g}"));
            }
            w.to_string()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `areaN` as `area_unmappedN` (likewise `char`), noting the word.
fn inert(w: &str, kind: &str, unmapped: &mut Vec<String>) -> String {
    unmapped.push(w.to_ascii_lowercase());
    format!("{kind}_unmapped{}", &w[kind.len()..])
}

/// Makes inert the words of `b`'s condition headers that name an area past
/// `areas` or a huntable slot past `slots`, at any depth: they hold nowhere
/// in the game `b` was written for, and must not name another game's ([`header`]).
/// A header with no such word stays as written. Returns those words.
pub(crate) fn bound_conditions(b: &mut Block, areas: u32, slots: Option<u32>) -> Vec<String> {
    let mut out = Vec::new();
    for s in &mut b.subs {
        if is_condition(&s.name) {
            let mut stray = Vec::new();
            let name = header(
                &s.name,
                &|n| (n <= areas).then_some(n),
                &|n| slots.is_none_or(|count| n < count).then_some(n),
                &mut stray,
            );
            if !stray.is_empty() {
                s.name = name;
                out.append(&mut stray);
            }
        }
        out.extend(bound_conditions(&mut s.block, areas, slots));
    }
    out
}

/// `words` sorted, each once.
pub(super) fn sorted(words: &[String]) -> Vec<String> {
    let mut out = words.to_vec();
    out.sort();
    out.dedup();
    out
}

/// Where a weapon's conditions can hold, which decides whether a same-named
/// weapon with the same model can stand for another game's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Conditions {
    None,
    /// Each names a map, so none holds on another game's.
    OwnMaps,
    /// One names no map (a time or a pick): it holds on every map.
    Anywhere,
}

impl Conditions {
    pub(super) fn of(b: &Block) -> Self {
        let mut all = b.subs.iter().filter(|s| is_condition(&s.name)).peekable();
        if all.peek().is_none() {
            Self::None
        } else if all.all(|s| s.name.contains("area")) {
            Self::OwnMaps
        } else {
            Self::Anywhere
        }
    }
}

impl Moves<'_> {
    /// Moves the `areaN` / `charN` words of `b`'s condition headers, at any
    /// depth: all a weapon has that names another part of its game.
    pub(super) fn conditions(&self, b: &mut Block) {
        for s in &mut b.subs {
            if is_condition(&s.name) {
                s.name = header(
                    &s.name,
                    self.area,
                    self.slot,
                    &mut self.unmapped.borrow_mut(),
                );
            }
            self.conditions(&mut s.block);
        }
    }
}

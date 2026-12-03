//! Radar dots chosen in the recipe (`[[settings.species.radar]]`): the
//! colour of a skin's map dot, no dot at all, and dinosaurs that stay on
//! the radar when the hunter carries none. They are written into the built
//! game's `_RES.TXT` as three keys of this rewrite, which the original
//! engine ignores: `radarDotR/G/B`, `radarHide = TRUE` and
//! `radarAlways = TRUE` (read by `c2_core::game::radar`). The authored
//! `radar` mark is never touched: for a roaming animal it also names a
//! hunt-menu category.
//!
//! An answer names a skin (a variant ID) or, for `always`, a species ID,
//! which stands for all its skins. Only skins with an entry of their own in
//! the built game can differ from their dinosaur; a model-only skin spawns
//! as its dinosaur's entry and shares its dot.

use c2_formats::res_txt::{Block, Entry, ResTxt};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::packed::Packed;
use super::settings::SpeciesSettings;

/// What a skin's map dot looks like, when not left as its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dot {
    /// No dot at all, whatever else is set or whether the radar is on.
    None,
    /// This colour, wherever the skin would have a dot.
    Color([u8; 3]),
}

impl Dot {
    /// `none` or `#rrggbb`.
    pub fn parse(s: &str) -> Option<Dot> {
        let s = s.trim();
        if s.eq_ignore_ascii_case("none") {
            return Some(Dot::None);
        }
        let hex = s.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(hex, 16).ok()?;
        Some(Dot::Color([(v >> 16) as u8, (v >> 8) as u8, v as u8]))
    }

    pub fn word(self) -> String {
        match self {
            Dot::None => "none".into(),
            Dot::Color([r, g, b]) => format!("#{r:02x}{g:02x}{b:02x}"),
        }
    }
}

impl Serialize for Dot {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.word())
    }
}

impl<'de> Deserialize<'de> for Dot {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Dot, D::Error> {
        let w = String::deserialize(d)?;
        Dot::parse(&w).ok_or_else(|| {
            serde::de::Error::custom(format!("dot '{w}': \"none\" or a colour like \"#f064f0\""))
        })
    }
}

/// One answer: a skin's variant ID or a species ID.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RadarChoice {
    pub id: String,
    /// A skin's dot; none: its own. Ignored on a species ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dot: Option<Dot>,
    /// On the radar even when the hunter carries none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub always: bool,
}

impl RadarChoice {
    fn is_empty(&self) -> bool {
        self.dot.is_none() && !self.always
    }
}

impl SpeciesSettings {
    /// The answer for `id`, if any.
    pub fn radar_of(&self, id: &str) -> Option<&RadarChoice> {
        self.radar.iter().find(|c| c.id == id)
    }

    /// The dot chosen for skin `id` (none: its own).
    pub fn radar_dot_of(&self, id: &str) -> Option<Dot> {
        self.radar_of(id).and_then(|c| c.dot)
    }

    /// Whether `id` (a skin or a species) is set to stay on the radar.
    pub fn radar_always_of(&self, id: &str) -> bool {
        self.radar_of(id).is_some_and(|c| c.always)
    }

    fn edit_radar(&mut self, id: &str, f: impl FnOnce(&mut RadarChoice)) {
        let at = self.radar.iter().position(|c| c.id == id);
        let mut c = at.map_or_else(
            || RadarChoice {
                id: id.into(),
                ..Default::default()
            },
            |i| self.radar.remove(i),
        );
        f(&mut c);
        if !c.is_empty() {
            let at = at.unwrap_or(self.radar.len()).min(self.radar.len());
            self.radar.insert(at, c);
        }
    }

    /// Sets skin `id`'s dot (`None`: its own again).
    pub fn set_radar_dot(&mut self, id: &str, dot: Option<Dot>) {
        self.edit_radar(id, |c| c.dot = dot);
    }

    /// Sets whether `id` stays on the radar without the radar equipment.
    pub fn set_radar_always(&mut self, id: &str, always: bool) {
        self.edit_radar(id, |c| c.always = always);
    }
}

/// One character the build marked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub id: String,
    pub index: usize,
}

/// Applies `choices` to `res` (the built game) through `packed`. Returns
/// the characters marked and a note for each answer that matches nothing.
pub fn apply(
    packed: &Packed,
    choices: &[RadarChoice],
    res: &mut ResTxt,
) -> (Vec<Written>, Vec<String>) {
    let mut written = Vec::new();
    let mut notes = Vec::new();
    let Some(chars) = res
        .sections
        .iter_mut()
        .find(|s| s.name.eq_ignore_ascii_case("characters"))
    else {
        return (written, notes);
    };
    let species: Vec<_> = packed.sources.iter().flat_map(|s| &s.species).collect();
    let variants = |sp: &super::packed::PackedSpecies| {
        sp.morphs
            .iter()
            .flat_map(|m| m.variants.iter())
            .map(|v| (v.id.0.clone(), v.index))
            .collect::<Vec<_>>()
    };
    for c in choices.iter().filter(|c| !c.is_empty()) {
        let targets: Vec<(String, usize)> = match species.iter().find(|s| s.id.0 == c.id) {
            Some(sp) => variants(sp),
            None => species
                .iter()
                .flat_map(|sp| variants(sp))
                .filter(|(id, _)| *id == c.id)
                .collect(),
        };
        if targets.is_empty() {
            notes.push(format!("radar of '{}': not in the game", c.id));
            continue;
        }
        let is_species = species.iter().any(|s| s.id.0 == c.id);
        for (id, index) in targets {
            let Some(b) = chars.blocks.get_mut(index) else {
                continue;
            };
            mark(b, if is_species { None } else { c.dot }, c.always);
            written.push(Written { id, index });
        }
    }
    (written, notes)
}

/// Writes what the answer sets and leaves the rest: a species' `always`
/// and a skin's dot are separate answers on the same block.
fn mark(b: &mut Block, dot: Option<Dot>, always: bool) {
    let mut put = |keys: &[&str], values: &[String]| {
        b.entries
            .retain(|e| !keys.iter().any(|k| e.key.eq_ignore_ascii_case(k)));
        for (k, v) in keys.iter().zip(values) {
            b.entries.push(Entry {
                key: (*k).into(),
                value: v.clone(),
            });
        }
    };
    match dot {
        Some(Dot::None) => {
            put(&["radarDotR", "radarDotG", "radarDotB"], &[]);
            put(&["radarHide"], &["TRUE".into()]);
        }
        Some(Dot::Color(rgb)) => {
            put(&["radarHide"], &[]);
            put(
                &["radarDotR", "radarDotG", "radarDotB"],
                &rgb.map(|v| v.to_string()),
            );
        }
        None => {}
    }
    if always {
        put(&["radarAlways"], &["TRUE".into()]);
    }
}

#[cfg(test)]
mod tests;

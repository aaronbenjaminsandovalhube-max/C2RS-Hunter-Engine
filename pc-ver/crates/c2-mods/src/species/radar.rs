//! Radar dots chosen in the recipe (`[[settings.species.radar]]`): the
//! colour of a skin's map dot, no dot at all, and dinosaurs that stay on
//! the radar when the hunter carries none, and species whose skins all
//! share one colour. They are written into the built game's `_RES.TXT` as
//! keys of this rewrite, which the original engine ignores:
//! `radarDotR/G/B`, `radarHide = TRUE`, `radarAlways = TRUE` and
//! `radarColorOf = N` (read by `c2_core::game::radar`). The authored
//! `radar` mark is never touched: for a roaming animal it also names a
//! hunt-menu category.
//!
//! An answer names a skin (a variant ID) or, for `always` and
//! `same_color`, a species ID, which stands for all its skins. Only skins
//! with an entry of their own in the built game can differ from their
//! dinosaur; a model-only skin spawns as its dinosaur's entry and shares
//! its dot.
//!
//! `same_color` marks every other skin of the species with the character
//! index of its default skin (`radarColorOf`): in the hunt such a skin's
//! dot is drawn in the colour the default skin's data gives (its authored
//! colour, its own dot answer, or its kind's colour), while whether it
//! shows, and its "?", stay its own.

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
    /// On a species ID: all its skins have the radar colour of its default
    /// skin, instead of their own. Ignored on a skin.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub same_color: bool,
}

impl RadarChoice {
    fn is_empty(&self) -> bool {
        self.dot.is_none() && !self.always && !self.same_color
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

    /// Whether species `id`'s skins all share its default skin's colour.
    pub fn radar_same_color_of(&self, id: &str) -> bool {
        self.radar_of(id).is_some_and(|c| c.same_color)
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

    /// Sets whether species `id`'s skins all share its default skin's
    /// radar colour.
    pub fn set_radar_same_color(&mut self, id: &str, same: bool) {
        self.edit_radar(id, |c| c.same_color = same);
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
        let sp = species.iter().find(|s| s.id.0 == c.id);
        let targets: Vec<(String, usize)> = match sp {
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
        if c.dot.is_some() || c.always {
            for (id, index) in &targets {
                let Some(b) = chars.blocks.get_mut(*index) else {
                    continue;
                };
                mark(b, if sp.is_some() { None } else { c.dot }, c.always);
                written.push(Written {
                    id: id.clone(),
                    index: *index,
                });
            }
        }
        if !c.same_color {
            continue;
        }
        let Some(sp) = sp else {
            notes.push(format!(
                "same radar colour of '{}': a skin, not a dinosaur; ignored",
                c.id
            ));
            continue;
        };
        let Some(&(_, default)) = targets.iter().find(|(id, _)| *id == sp.default.0) else {
            notes.push(format!(
                "same radar colour of '{}': its default skin is not in the game",
                c.id
            ));
            continue;
        };
        for (id, index) in targets.into_iter().filter(|(_, i)| *i != default) {
            if choices
                .iter()
                .any(|o| o.id == id && matches!(o.dot, Some(Dot::Color(_))))
            {
                notes.push(format!(
                    "radar colour of '{id}': its dinosaur's skins share one colour; ignored"
                ));
            }
            let Some(b) = chars.blocks.get_mut(index) else {
                continue;
            };
            b.entries
                .retain(|e| !e.key.eq_ignore_ascii_case("radarColorOf"));
            b.entries.push(Entry {
                key: "radarColorOf".into(),
                value: default.to_string(),
            });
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

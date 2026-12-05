//! Radar classification shared by the PC, 3DS and Wii U maps.
//!
//! The original Modder's Edition draws a character on the radar only when
//! its resolved `radar` flag is `TRUE` (`RenderSoft.cpp: onRadar`), in its
//! `radR/G/B` colour, as a "?" when `Mystery` is set; a tracker hit
//! overrides the colour. It has no "picked" or "huntable" colour. This
//! rewrite adds green for the hunt's picked animals and blue for huntable
//! animals nothing marks, and keeps both. [`classify`] decides which dot an
//! animal gets, and is pure so that every front end and its tests share it.
//!
//! Precedence, first match wins: tracker hit; picked animal; authored
//! `radar = TRUE`; unmarked huntable (the "Show secret dinosaurs on radar" setting);
//! swimmer (a setting). Three data marks of this rewrite (`radarHide`,
//! `radarAlways`, `radarDotR/G/B`, written by the species registry's radar
//! choices) act around that order: hidden beats everything (no dot, not even
//! a tracker's); always adds a dot where none results; a dot colour replaces
//! the colour of any dot but a tracker's. A picked animal that also carries an authored mark
//! keeps the author's colour and "?". A fourth mark, `radarColorOf`, makes a
//! skin take its species' colour ([`in_species_colour`]).

use crate::dino::Character;
use crate::game::Hunt;

/// Why an animal is on the radar; front ends pick the default colour of a
/// kind that has no colour of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadarKind {
    /// Hit by a tracker (carries the tracker's colour).
    Tracked,
    /// One of the hunt's picked animals (green by default).
    Picked,
    /// Marked by its own data (`radar = TRUE`).
    Authored,
    /// A huntable animal nothing marks (blue by default).
    Secret,
    /// A fish or Mosasaurus kind shown by the water setting (cyan).
    Water,
}

/// One radar dot: what to draw for an animal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RadarDot {
    pub kind: RadarKind,
    /// The colour its data or tracker gives; `None`: the kind's default.
    pub rgb: Option<[u8; 3]>,
    /// Drawn as a "?" ([`MYSTERY_PIXELS`]) instead of a box.
    pub mystery: bool,
}

/// The facts [`classify`] reads about one animal.
#[derive(Debug, Clone, Copy, Default)]
pub struct RadarInput {
    pub tracked: Option<[u8; 3]>,
    pub picked: bool,
    /// The resolved `radar` flag: `None` when the data does not say.
    pub authored: Option<bool>,
    pub rgb: Option<[u8; 3]>,
    pub mystery: bool,
    pub huntable: bool,
    pub swimmer: bool,
    /// The water setting.
    pub water: bool,
    /// `radarHide`: no dot at all, before every other rule.
    pub hidden: bool,
    /// `radarAlways`: a dot even where no other rule gives one.
    pub always: bool,
    /// `radarDotR/G/B`: the colour of whatever dot results (not a
    /// tracker's).
    pub dot_rgb: Option<[u8; 3]>,
}

/// The "Show secret dinosaurs on radar" setting (a lock, `_RULES.TXT`
/// `secret_radar`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RadarPolicy {
    /// Off (the default): the original's visibility. On: a huntable animal nothing marks, and one the data
    /// marks `radar = FALSE` (picked or not), shows blue.
    /// Off: those stay hidden, a picked animal with no
    /// flag stays green, and authored `radar = TRUE` animals keep their
    /// colour and "?" in both.
    pub secret_dinos: bool,
}

impl RadarPolicy {
    pub const ON: Self = Self { secret_dinos: true };
    pub const OFF: Self = Self {
        secret_dinos: false,
    };
}

impl Default for RadarPolicy {
    fn default() -> Self {
        Self::OFF
    }
}

/// The dot an animal gets, or `None` when it is not on the radar.
pub fn classify(i: &RadarInput, policy: RadarPolicy) -> Option<RadarDot> {
    if i.hidden {
        return None;
    }
    let mut d = classify_kind(i, policy).or_else(|| {
        i.always.then_some(RadarDot {
            kind: RadarKind::Authored,
            rgb: i.rgb,
            mystery: i.mystery,
        })
    })?;
    if d.kind != RadarKind::Tracked && i.dot_rgb.is_some() {
        d.rgb = i.dot_rgb;
    }
    Some(d)
}

/// The dot of a skin whose species shares one radar colour (`radarColorOf`):
/// `own` decides whether and how the skin shows (its visibility and "?"),
/// `species` is the dot its species' default skin would get in the same
/// place, and gives the colour. A tracker's dot keeps the tracker's colour.
/// Where the default would get no dot, the skin's own colour is dropped
/// and its kind's default colour is drawn.
pub fn in_species_colour(own: Option<RadarDot>, species: Option<RadarDot>) -> Option<RadarDot> {
    let mut d = own?;
    if d.kind == RadarKind::Tracked {
        return Some(d);
    }
    match species.filter(|s| s.kind != RadarKind::Tracked) {
        Some(s) => (d.kind, d.rgb) = (s.kind, s.rgb),
        None => d.rgb = None,
    }
    Some(d)
}

fn classify_kind(i: &RadarInput, policy: RadarPolicy) -> Option<RadarDot> {
    let dot = |kind, rgb, mystery| Some(RadarDot { kind, rgb, mystery });
    if let Some(rgb) = i.tracked {
        return dot(RadarKind::Tracked, Some(rgb), false);
    }
    if i.picked {
        return match i.authored {
            // Picked but marked hidden: blue, so it reads apart from the
            // targets that show normally.
            Some(false) if policy.secret_dinos => dot(RadarKind::Secret, None, false),
            Some(false) => None,
            Some(true) => dot(RadarKind::Picked, i.rgb, i.mystery),
            None => dot(RadarKind::Picked, None, false),
        };
    }
    if i.authored == Some(true) {
        return dot(RadarKind::Authored, i.rgb, i.mystery);
    }
    if i.huntable && policy.secret_dinos {
        return dot(RadarKind::Secret, None, false);
    }
    if i.swimmer && i.water {
        return dot(RadarKind::Water, None, false);
    }
    None
}

/// The original's "?" (`DrawBoxMystery`): offsets from the animal's pixel,
/// seven rows tall with a gap above the dot.
pub const MYSTERY_PIXELS: [(i32, i32); 9] = [
    (1, -3),
    (2, -3),
    (0, -2),
    (3, -2),
    (3, -1),
    (1, 0),
    (2, 0),
    (1, 1),
    (1, 3),
];

impl crate::game::HuntOptions {
    /// The radar policy these options select.
    pub fn radar_policy(&self) -> RadarPolicy {
        RadarPolicy {
            secret_dinos: self.secret_radar,
        }
    }
}

impl Hunt {
    /// The radar dot for `c`, or `None`. `water` is the front end's water
    /// setting. A tracked animal is drawn even without the radar equipment
    /// and even when dead; every other kind needs `opts.radar` and a live
    /// animal, which the caller checks.
    pub fn radar_dot(&self, c: &Character, water: bool) -> Option<RadarDot> {
        let tuning = self.herd.species.get(c.ctype).map(|s| &s.tuning);
        let policy = self.opts.radar_policy();
        // What the animal is and where; the data marks come from a tuning.
        let (picked, huntable, swimmer) =
            (self.is_target(c), self.is_huntable(c), self.is_swimmer(c));
        let input = |t: Option<&crate::dino::Tuning>| RadarInput {
            tracked: c.tracked.map(|(rgb, _)| rgb),
            picked,
            authored: t.and_then(|t| t.radar),
            rgb: t.and_then(|t| t.radar_rgb),
            mystery: t.is_some_and(|t| t.mystery),
            huntable,
            swimmer,
            water,
            hidden: t.is_some_and(|t| t.radar_hide),
            always: t.is_some_and(|t| t.radar_always),
            dot_rgb: t.and_then(|t| t.radar_dot_rgb),
        };
        let own = classify(&input(tuning), policy);
        // A skin of a species whose skins share one colour: the colour its
        // default skin's data would give it here.
        let species = tuning
            .and_then(|t| t.radar_color_of)
            .filter(|&i| i != c.ctype)
            .and_then(|i| self.herd.species.get(i));
        match species {
            Some(s) => in_species_colour(own, classify(&input(Some(&s.tuning)), policy)),
            None => own,
        }
    }

    /// Whether `c` is drawn on the radar without the radar equipment
    /// (`radarAlways`); the caller still skips a dead animal.
    pub fn radar_always(&self, c: &Character) -> bool {
        self.herd
            .species
            .get(c.ctype)
            .is_some_and(|s| s.tuning.radar_always && !s.tuning.radar_hide)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PURPLE: [u8; 3] = [240, 100, 240];
    const ON: RadarPolicy = RadarPolicy::ON;
    const OFF: RadarPolicy = RadarPolicy::OFF;

    fn dot(kind: RadarKind, rgb: Option<[u8; 3]>, mystery: bool) -> Option<RadarDot> {
        Some(RadarDot { kind, rgb, mystery })
    }

    fn huntable() -> RadarInput {
        RadarInput {
            huntable: true,
            ..Default::default()
        }
    }

    #[test]
    fn the_setting_defaults_off_and_blue_dots_follow_it() {
        assert_eq!(RadarPolicy::default(), OFF);
        // Blue is the `Secret` kind: unmarked huntable, not picked.
        let secret = RadarInput {
            huntable: true,
            ..Default::default()
        };
        assert_eq!(classify(&secret, OFF), None);
        assert_eq!(
            classify(&secret, ON),
            Some(RadarDot {
                kind: RadarKind::Secret,
                rgb: None,
                mystery: false
            })
        );
        // Any other kind is unaffected by the setting.
        let green = RadarInput {
            picked: true,
            ..Default::default()
        };
        let tracked = RadarInput {
            tracked: Some([9, 8, 7]),
            huntable: true,
            ..Default::default()
        };
        for p in [ON, OFF] {
            assert_eq!(classify(&green, p).map(|d| d.kind), Some(RadarKind::Picked));
            assert_eq!(
                classify(&tracked, p).map(|d| d.kind),
                Some(RadarKind::Tracked)
            );
        }
        // A mod's `radarAlways` still draws a dot with the setting off.
        let always = RadarInput {
            huntable: true,
            always: true,
            dot_rgb: Some([1, 2, 3]),
            ..Default::default()
        };
        assert_eq!(
            classify(&always, OFF).map(|d| (d.kind, d.rgb)),
            Some((RadarKind::Authored, Some([1, 2, 3])))
        );
    }

    #[test]
    fn a_boss_with_authored_colour_and_mystery_shows_in_both_modes() {
        // Fallen Kings Mother Tartaurus / Prognathodon: radar, purple, "?".
        let boss = RadarInput {
            authored: Some(true),
            rgb: Some(PURPLE),
            mystery: true,
            ..Default::default()
        };
        for p in [ON, OFF] {
            assert_eq!(
                classify(&boss, p),
                dot(RadarKind::Authored, Some(PURPLE), true)
            );
        }
    }

    #[test]
    fn aquatic_visibility_follows_the_mark_and_the_water_setting() {
        let boss = RadarInput {
            authored: Some(true),
            rgb: Some(PURPLE),
            swimmer: true,
            ..Default::default()
        };
        for p in [ON, OFF] {
            assert_eq!(
                classify(&boss, p).map(|d| d.kind),
                Some(RadarKind::Authored)
            );
        }
        let fish = RadarInput {
            swimmer: true,
            ..Default::default()
        };
        assert_eq!(classify(&fish, ON), None);
        let shown = RadarInput {
            water: true,
            ..fish
        };
        for p in [ON, OFF] {
            assert_eq!(classify(&shown, p), dot(RadarKind::Water, None, false));
        }
    }

    #[test]
    fn an_unmarked_roamer_is_blue_on_and_hidden_off() {
        assert_eq!(
            classify(&huntable(), ON),
            dot(RadarKind::Secret, None, false)
        );
        assert_eq!(classify(&huntable(), OFF), None);
        assert_eq!(classify(&RadarInput::default(), ON), None);
    }

    #[test]
    fn a_picked_animal_without_a_flag_is_green_in_both_modes() {
        let plain = RadarInput {
            picked: true,
            ..huntable()
        };
        for p in [ON, OFF] {
            assert_eq!(classify(&plain, p), dot(RadarKind::Picked, None, false));
        }
    }

    #[test]
    fn an_authored_pick_keeps_its_colour_and_mystery_in_both_modes() {
        let marked = RadarInput {
            picked: true,
            authored: Some(true),
            rgb: Some([0, 0, 240]),
            mystery: true,
            ..huntable()
        };
        let no_colour = RadarInput {
            rgb: None,
            mystery: false,
            ..marked
        };
        for p in [ON, OFF] {
            assert_eq!(
                classify(&marked, p),
                dot(RadarKind::Picked, Some([0, 0, 240]), true)
            );
            // `radar = TRUE` with no colour: the kind's default colour.
            assert_eq!(classify(&no_colour, p), dot(RadarKind::Picked, None, false));
        }
    }

    #[test]
    fn a_picked_animal_marked_false_is_blue_on_and_hidden_off() {
        // Callovosaurus (Fallen Kings `char5`), Bilewaters' Hornet.
        let hornet = RadarInput {
            picked: true,
            authored: Some(false),
            rgb: Some([0, 240, 0]),
            ..huntable()
        };
        assert_eq!(classify(&hornet, ON), dot(RadarKind::Secret, None, false));
        assert_eq!(classify(&hornet, OFF), None);
        // Unpicked with an explicit FALSE: a hidden huntable the same way.
        let hidden = RadarInput {
            picked: false,
            ..hornet
        };
        assert_eq!(classify(&hidden, ON), dot(RadarKind::Secret, None, false));
        assert_eq!(classify(&hidden, OFF), None);
    }

    #[test]
    fn a_tracker_hit_overrides_every_other_presentation() {
        let hit = RadarInput {
            tracked: Some([1, 2, 3]),
            picked: true,
            authored: Some(false),
            rgb: Some(PURPLE),
            mystery: true,
            ..huntable()
        };
        let want = dot(RadarKind::Tracked, Some([1, 2, 3]), false);
        for p in [ON, OFF] {
            assert_eq!(classify(&hit, p), want);
            let unmarked = RadarInput {
                authored: None,
                ..hit
            };
            assert_eq!(classify(&unmarked, p), want);
        }
    }

    #[test]
    fn a_hidden_animal_has_no_dot_whatever_else_says() {
        let all = RadarInput {
            tracked: Some([1, 2, 3]),
            picked: true,
            authored: Some(true),
            rgb: Some(PURPLE),
            always: true,
            hidden: true,
            ..huntable()
        };
        for p in [ON, OFF] {
            assert_eq!(classify(&all, p), None);
        }
    }

    #[test]
    fn a_dot_colour_replaces_the_colour_of_any_dot_but_a_trackers() {
        let skin = RadarInput {
            authored: Some(true),
            rgb: Some(PURPLE),
            mystery: true,
            dot_rgb: Some([0, 200, 0]),
            ..Default::default()
        };
        assert_eq!(
            classify(&skin, ON),
            dot(RadarKind::Authored, Some([0, 200, 0]), true)
        );
        let secret = RadarInput {
            authored: None,
            ..skin
        };
        assert_eq!(
            classify(
                &RadarInput {
                    huntable: true,
                    ..secret
                },
                ON
            ),
            dot(RadarKind::Secret, Some([0, 200, 0]), false)
        );
        let tracked = RadarInput {
            tracked: Some([1, 2, 3]),
            ..skin
        };
        assert_eq!(
            classify(&tracked, ON),
            dot(RadarKind::Tracked, Some([1, 2, 3]), false)
        );
    }

    #[test]
    fn always_gives_a_dot_where_no_rule_does_and_keeps_the_others() {
        let plain = RadarInput {
            always: true,
            ..Default::default()
        };
        for p in [ON, OFF] {
            assert_eq!(classify(&plain, p), dot(RadarKind::Authored, None, false));
        }
        let picked = RadarInput {
            picked: true,
            ..plain
        };
        assert_eq!(classify(&picked, ON), dot(RadarKind::Picked, None, false));
    }

    #[test]
    fn a_skin_in_its_species_colour_keeps_its_visibility_and_mark() {
        // Anachronous's albino Aerosteon: marked purple; its species'
        // default skin is unmarked.
        let albino = RadarInput {
            authored: Some(true),
            rgb: Some(PURPLE),
            mystery: true,
            ..huntable()
        };
        let normal = huntable();
        for p in [ON, OFF] {
            let d = in_species_colour(classify(&albino, p), classify(&normal, p));
            // Shown as before, with its "?", but not purple: blue where
            // the default shows (secret dinos on), the kind's colour else.
            let want = if p == ON {
                dot(RadarKind::Secret, None, true)
            } else {
                dot(RadarKind::Authored, None, true)
            };
            assert_eq!(d, want);
        }
        // Picked: both green, the albino's colour gone.
        let picked = |i: RadarInput| RadarInput { picked: true, ..i };
        assert_eq!(
            in_species_colour(classify(&picked(albino), ON), classify(&picked(normal), ON)),
            dot(RadarKind::Picked, None, true)
        );
        // A default with a colour of its own (or one set in the recipe)
        // gives it to every skin.
        let coloured = RadarInput {
            dot_rgb: Some([0, 200, 0]),
            ..normal
        };
        assert_eq!(
            in_species_colour(classify(&albino, ON), classify(&coloured, ON)),
            dot(RadarKind::Secret, Some([0, 200, 0]), true)
        );
    }

    #[test]
    fn a_skin_in_its_species_colour_stays_hidden_or_tracked() {
        let normal = RadarInput {
            dot_rgb: Some([0, 200, 0]),
            ..huntable()
        };
        let hidden = RadarInput {
            hidden: true,
            ..huntable()
        };
        assert_eq!(
            in_species_colour(classify(&hidden, ON), classify(&normal, ON)),
            None
        );
        let tracked = RadarInput {
            tracked: Some([1, 2, 3]),
            ..huntable()
        };
        let both = RadarInput {
            tracked: Some([1, 2, 3]),
            ..normal
        };
        assert_eq!(
            in_species_colour(classify(&tracked, ON), classify(&both, ON)),
            dot(RadarKind::Tracked, Some([1, 2, 3]), false)
        );
        // The skin's own dot colour gives way to the species' colour.
        let own = RadarInput {
            dot_rgb: Some([9, 9, 9]),
            ..huntable()
        };
        assert_eq!(
            in_species_colour(classify(&own, ON), classify(&normal, ON)),
            dot(RadarKind::Secret, Some([0, 200, 0]), false)
        );
    }

    #[test]
    fn the_question_mark_has_the_originals_nine_pixels() {
        let mut p = MYSTERY_PIXELS.to_vec();
        p.sort_unstable();
        p.dedup();
        assert_eq!(p.len(), 9);
    }
}

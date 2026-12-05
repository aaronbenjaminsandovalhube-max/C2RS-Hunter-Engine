//! The species registry at hunt load (docs/SPECIES-VARIANTS.md P5-P9,
//! P11), the same on every platform: each named character's identity in
//! the hunter's record and trophies, then the registry's skin groups
//! (generated skin entries, custom rarity, cross-mod links), whose draws use
//! the herd's skin stream so placement is unchanged. Groups apply in order;
//! a later one replaces an earlier one's members. A default already in a
//! recipe `[[variants]]` card is left to the card.
#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};

use c2_formats::species_reg::{GroupKind, Registry};

use super::variants::{RecordAs, TrophyId, Variant};
use super::Species;

/// What [`apply`] did, for the hunt log.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Applied {
    /// Characters named for the record and trophies.
    pub named: usize,
    /// Skin groups with generated skin entries.
    pub skins: usize,
    /// Species with custom rarity.
    pub rarity: usize,
    /// Links applied: `(link ID, skins in it)`.
    pub links: Vec<(String, usize)>,
    /// Characters the recipe left out (never spawned).
    pub unused: usize,
    /// Characters whose context made them another animal than their base:
    /// the registry's record name was withheld (P4).
    pub guarded: usize,
}

/// A character's broad AI class, as the Field Guide sorts it: 1 an ambient
/// or aquatic wild animal, 2 a huntable, 0 neither (the player and
/// scenery).
fn ai_class(ai: i32) -> u8 {
    match ai {
        1..=9 | 30..=34 => 1,
        10..=29 => 2,
        _ => 0,
    }
}

fn same_name(a: &str, b: &str) -> bool {
    let n = |s: &str| s.trim().trim_matches('\'').trim().to_ascii_lowercase();
    n(a) == n(b)
}

/// Withholds the record identity of each character the hunt's context made
/// a different animal than its block's base: another canonical name or AI
/// class. Its trophy ID, skins and everything else stay. A model-only
/// change (same name and class) and a character with no known base are
/// untouched.
fn guard_records(species: &mut [Species], reg: &Registry) -> usize {
    let mut n = 0;
    for c in &reg.characters {
        let (Some(base), Some(s)) = (&c.base, species.get_mut(c.index)) else {
            continue;
        };
        let ai = s.mee.as_ref().map_or(s.info.ai, |m| m.ai);
        let changed = !same_name(&base.name, &s.info.name)
            || base.ai.is_some_and(|b| ai_class(b) != ai_class(ai));
        if changed {
            s.record_as = None;
            s.record_guarded = true;
            n += 1;
        }
    }
    n
}

/// Applies `reg` to the hunt's characters; `area` is the hunt's map number
/// (for a group's per-map weights).
pub fn apply(species: &mut [Species], reg: &Registry, area: Option<u32>) -> Applied {
    let mut out = Applied::default();
    for c in &reg.characters {
        let Some(s) = species.get_mut(c.index).filter(|s| s.variant.is_none()) else {
            continue;
        };
        s.record_as = Some(RecordAs {
            animal: c.animal.clone(),
            skin: c.skin.clone(),
        });
        s.trophy_id = Some(TrophyId {
            token: c.token,
            aliases: c.aliases.clone(),
        });
        out.named += 1;
    }
    for g in &reg.groups {
        // A recipe card's own group wins.
        if species
            .get(g.owner)
            .is_none_or(|s| s.variant.as_ref().is_some_and(|v| !v.registry))
        {
            continue;
        }
        let slot = species[g.owner].tuning.menu_slot;
        let weights = g.weights_on(area);
        let total: f64 = weights.iter().map(|w| w.1).sum();
        let choices: Vec<(usize, f64)> = weights
            .iter()
            .filter(|(i, w)| *i < species.len() && *w > 0.0 && total > 0.0)
            .map(|(i, w)| (*i, w / total))
            .collect();
        for m in &g.members {
            let Some(s) = species.get_mut(m.index) else {
                continue;
            };
            if m.identity {
                s.record_as = Some(RecordAs {
                    animal: g.animal.clone(),
                    skin: m.skin.clone(),
                });
                s.trophy_id = Some(TrophyId {
                    token: m.token,
                    aliases: Vec::new(),
                });
            }
            s.variant = Some(Variant {
                owner: g.owner,
                token: m.token,
                skin: m.skin.clone(),
                choices: if m.index == g.owner {
                    choices.clone()
                } else {
                    Vec::new()
                },
                registry: true,
                own_spawns: m.own_spawns,
            });
            if m.take_slot {
                s.tuning.menu_slot = slot;
            }
        }
        match g.kind {
            GroupKind::Skins => out.skins += 1,
            GroupKind::Rarity => out.rarity += 1,
            GroupKind::Link => out.links.push((g.label.clone(), g.members.len())),
            GroupKind::Unused => out.unused += 1,
        }
    }
    out.guarded = guard_records(species, reg);
    out
}

/// Keeps only the choices whose character is loaded (`loaded(index)`), so
/// a platform that loads part of the characters (the 3DS memory plan)
/// never draws one without a model. A group left with none spawns its
/// owner as the owner; a group that had none (a character the recipe left
/// out) keeps none.
pub fn keep_loaded(species: &mut [Species], loaded: impl Fn(usize) -> bool) {
    for (ct, s) in species.iter_mut().enumerate() {
        let Some(v) = s
            .variant
            .as_mut()
            .filter(|v| v.registry && v.owner == ct && !v.choices.is_empty())
        else {
            continue;
        };
        v.choices.retain(|(i, _)| loaded(*i));
        let total: f64 = v.choices.iter().map(|c| c.1).sum();
        if total > 0.0 {
            for c in &mut v.choices {
                c.1 /= total;
            }
        }
        if v.choices.is_empty() {
            v.choices.push((ct, 1.0));
        }
    }
}

/// Trophies taken with a registry token find their character in `reg`
/// (its token, an alias, or a generated skin entry's), so they follow
/// their animal when a rebuilt pack moves it; one whose animal left the
/// pack is kept with `ctype` -1 (hidden). Index-based trophies keep their
/// index. For platforms that load the room before the characters (the
/// consoles); the PC game uses [`super::variants::remap_trophies`].
pub fn remap_room(reg: &Registry, room: &mut c2_formats::sav::Save) {
    for t in &mut room.bodies {
        let token = t.variant_token();
        if token == 0 || !t.token_from_registry() {
            continue;
        }
        let found = reg
            .characters
            .iter()
            .find(|c| c.token == token || c.aliases.contains(&token))
            .map(|c| c.index)
            .or_else(|| {
                reg.groups
                    .iter()
                    .flat_map(|g| &g.members)
                    .find(|m| m.identity && m.token == token)
                    .map(|m| m.index)
            });
        t.ctype = found.map_or(-1, |i| i as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(feature = "std"))]
    use alloc::{format, vec};
    use c2_formats::species_reg::{Character, Group, Member};

    fn species(n: usize) -> Vec<Species> {
        let car = c2_formats::car::Car {
            name_raw: [0; 32],
            mesh: Default::default(),
            animations: Vec::new(),
            sounds: Vec::new(),
            anim_sounds: None,
            trailing: Vec::new(),
        };
        (0..n)
            .map(|_| Species::new(super::super::DinoInfo::from_def(&Default::default()), &car))
            .collect()
    }

    fn reg() -> Registry {
        Registry {
            characters: vec![Character {
                index: 1,
                token: 11,
                aliases: vec![99],
                animal: "Raptor".into(),
                skin: String::new(),
                base: None,
                guide: None,
            }],
            skin_sets: Vec::new(),
            groups: vec![Group {
                kind: GroupKind::Skins,
                owner: 1,
                label: "base:menu:raptor".into(),
                animal: "Raptor".into(),
                members: vec![
                    Member {
                        index: 1,
                        token: 11,
                        skin: "base:raptor.car".into(),
                        ..Default::default()
                    },
                    Member {
                        index: 3,
                        token: 33,
                        skin: "base:raptor2.car".into(),
                        identity: true,
                        ..Default::default()
                    },
                ],
                weights: vec![(1, 1.0), (3, 1.0)],
                maps: vec![(2, vec![(3, 1.0)])],
            }],
        }
    }

    #[test]
    fn groups_draw_by_the_maps_weights_and_only_loaded_characters() {
        let mut sp = species(4);
        let a = apply(&mut sp, &reg(), Some(1));
        assert_eq!((a.named, a.skins), (1, 1));
        assert_eq!(
            sp[1].variant.as_ref().map(|v| v.choices.clone()),
            Some(vec![(1, 0.5), (3, 0.5)])
        );
        assert_eq!(
            sp[3].record_as.as_ref().map(|r| r.skin.as_str()),
            Some("base:raptor2.car")
        );
        assert!(sp[3]
            .variant
            .as_ref()
            .is_some_and(|v| !v.own_spawns && v.registry));
        let mut on2 = species(4);
        apply(&mut on2, &reg(), Some(2));
        assert_eq!(
            on2[1].variant.as_ref().map(|v| v.choices.clone()),
            Some(vec![(3, 1.0)])
        );
        keep_loaded(&mut sp, |i| i != 3);
        assert_eq!(
            sp[1].variant.as_ref().map(|v| v.choices.clone()),
            Some(vec![(1, 1.0)])
        );
        keep_loaded(&mut on2, |i| i != 3);
        assert_eq!(
            on2[1].variant.as_ref().map(|v| v.choices.clone()),
            Some(vec![(1, 1.0)])
        );
    }

    /// A registry with one named character `P` (AI 13) at index 1.
    fn guarded_reg(base: Option<c2_formats::species_reg::Base>) -> Registry {
        let mut r = reg();
        r.groups.clear();
        r.characters[0].base = base;
        r
    }

    fn base(name: &str, ai: Option<i32>) -> Option<c2_formats::species_reg::Base> {
        Some(c2_formats::species_reg::Base {
            name: name.into(),
            ai,
        })
    }

    /// Applies the guard registry to species 1 resolved as `name` / `ai`.
    fn resolved(base_of: Option<c2_formats::species_reg::Base>, name: &str, ai: i32) -> Species {
        let mut sp = species(3);
        sp[1].info.name = name.into();
        sp[1].info.ai = ai;
        apply(&mut sp, &guarded_reg(base_of), Some(1));
        sp.swap_remove(1)
    }

    #[test]
    fn a_context_that_changes_the_name_or_ai_class_withholds_the_registry_name() {
        // Another canonical name (a huntable under a new name).
        let s = resolved(base("P", Some(13)), "J", 17);
        assert!(s.record_guarded && s.record_as.is_none());
        // The trophy identity is the host's, untouched.
        assert_eq!(s.trophy_id.as_ref().map(|t| t.token), Some(11));
        assert_eq!(
            s.trophy_id.as_ref().map(|t| t.aliases.clone()),
            Some(vec![99])
        );
        // An ambient (AI 1) that is a huntable in context, same name.
        assert!(resolved(base("G", Some(1)), "G", 17).record_guarded);
        // A name-only change.
        assert!(resolved(base("Juravenator", Some(1)), "Roaming Jura", 1).record_guarded);
        // Counted for the log.
        let mut sp = species(3);
        sp[1].info.name = "J".into();
        let a = apply(&mut sp, &guarded_reg(base("P", Some(13))), Some(1));
        assert_eq!((a.named, a.guarded), (1, 1));
    }

    #[test]
    fn an_unchanged_context_keeps_the_registry_identity() {
        let kept = |s: &Species| {
            !s.record_guarded && s.record_as.as_ref().is_some_and(|r| r.animal == "Raptor")
        };
        // The base animal itself.
        assert!(kept(&resolved(base("P", Some(13)), "P", 13)));
        // Names compare as the recipe's do: case and quotes.
        assert!(kept(&resolved(base("'P'", Some(13)), " p ", 13)));
        // A model-only context change (another file, same name and AI).
        let mut sp = species(3);
        sp[1].info.name = "P".into();
        sp[1].info.ai = 13;
        sp[1].info.file = "alt_skin.car".into();
        let a = apply(&mut sp, &guarded_reg(base("P", Some(13))), Some(1));
        assert_eq!(a.guarded, 0);
        assert!(kept(&sp[1]));
        // Another AI number in the same broad class (huntable).
        assert!(kept(&resolved(base("P", Some(13)), "P", 17)));
        // No base recorded (an older build): nothing is guarded.
        assert!(kept(&resolved(None, "Whatever", 1)));
        // A base with no AI compares the name only.
        assert!(kept(&resolved(base("P", None), "P", 1)));
        assert!(resolved(base("P", None), "Q", 1).record_guarded);
    }

    #[test]
    fn the_guard_changes_only_the_record_name() {
        // The same hunt with and without a base to compare: everything the
        // game plays by (species data, skin groups, trophies, tuning) is
        // identical but the record name and its flag.
        let build = |base: Option<c2_formats::species_reg::Base>| {
            let mut sp = species(4);
            sp[1].info.name = "Juvi".into();
            sp[1].info.ai = 17;
            sp[1].tuning.menu_slot = Some(2);
            let mut r = reg();
            r.characters[0].base = base;
            let a = apply(&mut sp, &r, Some(1));
            (sp, a)
        };
        let (plain, a) = build(None);
        assert_eq!(a.guarded, 0);
        let (mut guarded, a) = build(base("Raptor", Some(13)));
        assert_eq!(a.guarded, 1);
        assert!(guarded[1].record_guarded && guarded[1].record_as.is_none());
        guarded[1].record_guarded = false;
        guarded[1].record_as = plain[1].record_as.clone();
        assert_eq!(format!("{plain:?}"), format!("{guarded:?}"));
    }

    #[test]
    fn a_character_the_recipe_left_out_never_spawns_even_when_loaded() {
        let mut sp = species(3);
        let reg = Registry {
            groups: vec![Group {
                kind: GroupKind::Unused,
                owner: 2,
                label: "base:unused:raptor2.car".into(),
                animal: String::new(),
                members: vec![Member {
                    index: 2,
                    token: 22,
                    skin: "base:raptor2.car".into(),
                    ..Default::default()
                }],
                weights: Vec::new(),
                maps: Vec::new(),
            }],
            ..Default::default()
        };
        let a = apply(&mut sp, &reg, Some(1));
        assert_eq!(a.unused, 1);
        let v = sp[2].variant.as_ref().expect("marked");
        assert!(v.choices.is_empty() && !v.own_spawns && v.owner == 2);
        // The consoles' memory filter must not give it its own spawns back.
        keep_loaded(&mut sp, |_| true);
        assert!(sp[2].variant.as_ref().is_some_and(|v| v.choices.is_empty()));
    }

    #[test]
    fn registry_trophies_follow_their_animal() {
        let mut room = c2_formats::sav::Save {
            player_name_raw: [0; 128],
            reg_number: 0,
            score: 0,
            rank: 0,
            last: Default::default(),
            total: Default::default(),
            bodies: [Default::default(); 24],
            options: Default::default(),
        };
        for (n, token) in [11, 99, 33, 7].into_iter().enumerate() {
            room.bodies[n].ctype = 9;
            room.bodies[n].set_registry_token(token);
        }
        room.bodies[4].ctype = 5;
        remap_room(&reg(), &mut room);
        let got: Vec<i32> = room.bodies[..5].iter().map(|t| t.ctype).collect();
        assert_eq!(got, [1, 1, 3, -1, 5]);
    }
}

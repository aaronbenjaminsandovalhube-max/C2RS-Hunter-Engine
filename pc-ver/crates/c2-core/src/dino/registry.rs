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
    use alloc::vec;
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

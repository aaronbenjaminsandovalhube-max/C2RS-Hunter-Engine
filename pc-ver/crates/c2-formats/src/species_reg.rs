//! `HUNTDAT/_SPECIES.TXT`: the species registry as play needs it
//! (docs/SPECIES-VARIANTS.md P11). The PC game cooks it in memory from an
//! active build's `SPECIES.TOML`; `c2-cook` writes it into console packs.
//! `c2_core::dino::registry::apply` acts on it at hunt load, the same on
//! every platform.
//!
//! One record per line, fields separated by tabs; `;` at the start of a line
//! starts a comment. Names come last, so they may hold spaces.
//!
//! ```text
//! version 1
//! char    <index> <token> <aliases: a,b or -> <animal> <skin or empty> [<base name> <base ai or empty> [guide=<class>]]
//! group   <skins|rarity|link|unused> <owner index> <label> <animal>
//! member  <index> <token> <flags: o s i, or -> <skin>
//! weights <index>:<weight> ...
//! map     <area> <index>:<weight> ...
//! skins   <animal>
//! skin    <id> <aliases: a|b or -> <model file> <name> [secret] [menu=<slot>]
//! ```
//!
//! `char` names a character for the hunter's record and its trophies;
//! `guide=<aquatic|water_ambient|ambient>` is the Field Guide class the
//! recipe set for its species ([`GuideClass`]; empty base fields come before
//! it when the base is unknown). Readers before it read the line's first
//! eight fields only and ignore it.
//! `group` starts a skin group: each spawn of the owner draws one of the
//! members by the weights (a map's own, else the group's) from the herd's
//! skin stream. Member flags: `o` it also spawns by its own rules, `s` it
//! takes the owner's menu slot, `i` the record and trophies name it by the
//! group's animal and its skin. `skins` starts the Field Guide's skin set
//! of a species with two or more skins (its `skin` lines in order); a skin
//! never spawned by its source is listed too (it stays `???`); a `secret`
//! skin is left out of the set until found; `menu=<slot>` names the hunt
//! menu slot whose picture (`MENU/PICS/DINO<slot + 1>.TGA`) was drawn for
//! the skin's model (D56). Readers before it ignore the field. An `unused` group is a
//! character the recipe left out (D53): its owner never spawns (no weights,
//! no member with `o`).

#[cfg(not(feature = "std"))]
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

pub use crate::guide_class::GuideClass;

pub const PATH: &str = "HUNTDAT/_SPECIES.TXT";
pub const VERSION: u32 = 1;

/// Where a built game keeps the Field Guide pictures modders supply for
/// their models (D56), one per model: [`picture_path`].
pub const PICTURES: &str = "HUNTDAT/MENU/PICS/SKINS";

/// The supplied picture of the model `file` (`_RES.TXT`'s `file`, under
/// `HUNTDAT/`) in a built game, by its model key.
pub fn picture_path(file: &str) -> String {
    format!("{PICTURES}/{}.TGA", crate::cooked::model_key(file))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Registry {
    pub characters: Vec<Character>,
    pub groups: Vec<Group>,
    /// The Field Guide's skin sets.
    pub skin_sets: Vec<SkinSet>,
}

/// A species' skins as the Field Guide lists them, under the record's name
/// for it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SkinSet {
    pub animal: String,
    pub skins: Vec<Skin>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Skin {
    /// Its variant ID, as the record keeps it.
    pub id: String,
    /// IDs it replaced (a rebind): a kill under one finds it.
    pub aliases: Vec<String>,
    /// Its model, under `HUNTDAT/`.
    pub file: String,
    pub name: String,
    /// Left out of the Field Guide's set until the hunter finds it (D53).
    pub secret: bool,
    /// The hunt menu slot whose picture was drawn for this skin's model
    /// (D56): the default variant of that menu entry.
    pub menu: Option<usize>,
}

/// A character's identity in the hunter's saves.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Character {
    pub index: usize,
    pub token: u64,
    /// Other trophy tokens that are this character's (rebound IDs, a
    /// converted variant card's members).
    pub aliases: Vec<u64>,
    pub animal: String,
    /// Its variant ID when its species has two or more skins, else empty.
    pub skin: String,
    /// The block's own name and AI with no area, time or pick applied (the
    /// P4 record guard's base). `None`: unknown, so the guard is skipped.
    pub base: Option<Base>,
    /// The Field Guide class the recipe set for its species
    /// (`_GUIDE.TXT`, [`crate::guide_class`]). `None`: the guide's own
    /// rule.
    pub guide: Option<GuideClass>,
}

impl Registry {
    /// Fills every character's [`Base`] from the written game's `_RES.TXT`:
    /// the top-level `name` and `ai` of the block at its index, which is its
    /// identity after the combine, the add-on merges and the recipe, before
    /// any conditional block (`overwrite area1 { ... }`) applies. The same
    /// code runs for the PC game's hunt load and the consoles' cook. A
    /// character with no block there gets none (its record is never
    /// guarded).
    pub fn set_bases(&mut self, res: &crate::res_txt::ResTxt) {
        let blocks = res.section("characters").map_or(&[][..], |s| &s.blocks);
        for c in &mut self.characters {
            c.base = blocks.get(c.index).and_then(base_of);
        }
    }
}

/// A character block's own name and AI (top-level keys only), read as the
/// game reads them; `None` for a block with no name.
pub fn base_of(block: &crate::res_txt::Block) -> Option<Base> {
    let def = crate::res_txt::CharacterDef::from_block(block);
    let name = def.name?.trim().to_string();
    (!name.is_empty()).then_some(Base { name, ai: def.ai })
}

/// A character's identity before any context: what the record guard
/// compares the hunt's resolved animal with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Base {
    /// The block's top-level `name`.
    pub name: String,
    /// Its top-level `ai`; `None` when unknown (only the name is compared).
    pub ai: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    /// A species' default and its model-only skins' entries (D44).
    Skins,
    /// Custom rarity (P7).
    Rarity,
    /// A cross-mod link (P9).
    Link,
    /// A character the recipe left out (D53): never spawned.
    Unused,
}

impl GroupKind {
    fn word(self) -> &'static str {
        match self {
            GroupKind::Skins => "skins",
            GroupKind::Rarity => "rarity",
            GroupKind::Link => "link",
            GroupKind::Unused => "unused",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub kind: GroupKind,
    pub owner: usize,
    /// A link's ID, else the species' ID (for logs).
    pub label: String,
    /// The record's name for members with `identity`.
    pub animal: String,
    pub members: Vec<Member>,
    pub weights: Vec<(usize, f64)>,
    /// Maps with their own weights, by the game's map number.
    pub maps: Vec<(u32, Vec<(usize, f64)>)>,
}

impl Group {
    /// The weights on map `area`: its own, else the group's.
    pub fn weights_on(&self, area: Option<u32>) -> &[(usize, f64)] {
        area.and_then(|a| self.maps.iter().find(|(m, _)| *m == a))
            .map_or(&self.weights[..], |(_, w)| &w[..])
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Member {
    pub index: usize,
    pub token: u64,
    pub skin: String,
    pub own_spawns: bool,
    pub take_slot: bool,
    pub identity: bool,
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn weights_text(w: &[(usize, f64)]) -> String {
    w.iter()
        .map(|(i, w)| format!("\t{i}:{w}"))
        .collect::<Vec<_>>()
        .concat()
}

impl Registry {
    pub fn is_empty(&self) -> bool {
        self.characters.is_empty() && self.groups.is_empty() && self.skin_sets.is_empty()
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from("; the species registry (docs/SPECIES-VARIANTS.md P11)\n");
        out.push_str(&format!("version\t{VERSION}\n"));
        for c in &self.characters {
            let aliases = if c.aliases.is_empty() {
                "-".to_string()
            } else {
                c.aliases
                    .iter()
                    .map(|a| a.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let mut base = c.base.as_ref().map_or(String::new(), |b| {
                format!(
                    "\t{}\t{}",
                    clean(&b.name),
                    b.ai.map_or(String::new(), |a| a.to_string())
                )
            });
            if let Some(class) = c.guide {
                if base.is_empty() {
                    base.push_str("\t\t");
                }
                base.push_str(&format!("\tguide={}", class.word()));
            }
            out.push_str(&format!(
                "char\t{}\t{}\t{aliases}\t{}\t{}{base}\n",
                c.index,
                c.token,
                clean(&c.animal),
                clean(&c.skin)
            ));
        }
        for g in &self.groups {
            out.push_str(&format!(
                "group\t{}\t{}\t{}\t{}\n",
                g.kind.word(),
                g.owner,
                clean(&g.label),
                clean(&g.animal)
            ));
            for m in &g.members {
                let mut flags = String::new();
                for (on, f) in [(m.own_spawns, 'o'), (m.take_slot, 's'), (m.identity, 'i')] {
                    if on {
                        flags.push(f);
                    }
                }
                if flags.is_empty() {
                    flags.push('-');
                }
                out.push_str(&format!(
                    "member\t{}\t{}\t{flags}\t{}\n",
                    m.index,
                    m.token,
                    clean(&m.skin)
                ));
            }
            out.push_str(&format!("weights{}\n", weights_text(&g.weights)));
            for (area, w) in &g.maps {
                out.push_str(&format!("map\t{area}{}\n", weights_text(w)));
            }
        }
        for set in &self.skin_sets {
            out.push_str(&format!("skins\t{}\n", clean(&set.animal)));
            for s in &set.skins {
                let aliases = if s.aliases.is_empty() {
                    "-".to_string()
                } else {
                    s.aliases
                        .iter()
                        .map(|a| clean(a))
                        .collect::<Vec<_>>()
                        .join("|")
                };
                let menu = s.menu.map_or(String::new(), |k| format!("\tmenu={k}"));
                out.push_str(&format!(
                    "skin\t{}\t{aliases}\t{}\t{}{}{menu}\n",
                    clean(&s.id),
                    clean(&s.file),
                    clean(&s.name),
                    if s.secret { "\tsecret" } else { "" }
                ));
            }
        }
        out
    }

    /// Reads [`Registry::to_text`]'s form. A line it cannot read is an
    /// error naming the line: a half-read registry would misname kills.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut out = Registry::default();
        let mut version = None;
        for (n, line) in text.lines().enumerate() {
            let line = line.trim_end_matches('\r');
            if line.trim().is_empty() || line.starts_with(';') {
                continue;
            }
            let bad = || format!("{PATH} line {}: '{line}'", n + 1);
            let f: Vec<&str> = line.split('\t').collect();
            let num = |i: usize| {
                f.get(i)
                    .and_then(|s| s.parse::<usize>().ok())
                    .ok_or_else(bad)
            };
            let token = |i: usize| f.get(i).and_then(|s| s.parse::<u64>().ok()).ok_or_else(bad);
            let text = |i: usize| f.get(i).map_or(String::new(), |s| s.to_string());
            let weights = |from: usize| -> Result<Vec<(usize, f64)>, String> {
                f[from..]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .map(|p| {
                        let (i, w) = p.split_once(':').ok_or_else(bad)?;
                        Ok((i.parse().map_err(|_| bad())?, w.parse().map_err(|_| bad())?))
                    })
                    .collect()
            };
            match f[0] {
                "version" => {
                    let v = num(1)?;
                    if v != VERSION as usize {
                        return Err(format!("{PATH}: version {v} (this build reads {VERSION})"));
                    }
                    version = Some(v);
                }
                "char" => {
                    let aliases = match f.get(3) {
                        Some(&"-") | None => Vec::new(),
                        Some(a) => a
                            .split(',')
                            .map(|t| t.parse::<u64>().map_err(|_| bad()))
                            .collect::<Result<_, _>>()?,
                    };
                    let guide = f
                        .get(8..)
                        .unwrap_or_default()
                        .iter()
                        .find_map(|t| t.strip_prefix("guide="))
                        .map(|w| GuideClass::from_word(w).ok_or_else(bad))
                        .transpose()?;
                    out.characters.push(Character {
                        guide,
                        index: num(1)?,
                        token: token(2)?,
                        aliases,
                        animal: text(4),
                        skin: text(5),
                        base: Some(text(6)).filter(|n| !n.is_empty()).map(|name| Base {
                            name,
                            ai: f.get(7).and_then(|a| a.parse().ok()),
                        }),
                    });
                }
                "group" => {
                    let kind = match f.get(1) {
                        Some(&"skins") => GroupKind::Skins,
                        Some(&"rarity") => GroupKind::Rarity,
                        Some(&"link") => GroupKind::Link,
                        Some(&"unused") => GroupKind::Unused,
                        _ => return Err(bad()),
                    };
                    out.groups.push(Group {
                        kind,
                        owner: num(2)?,
                        label: text(3),
                        animal: text(4),
                        members: Vec::new(),
                        weights: Vec::new(),
                        maps: Vec::new(),
                    });
                }
                "skins" => out.skin_sets.push(SkinSet {
                    animal: text(1),
                    skins: Vec::new(),
                }),
                "skin" => {
                    let set = out.skin_sets.last_mut().ok_or_else(bad)?;
                    let aliases = match f.get(2) {
                        Some(&"-") | None => Vec::new(),
                        Some(a) => a.split('|').map(str::to_string).collect(),
                    };
                    let flags = f.get(5..).unwrap_or_default();
                    let menu = flags
                        .iter()
                        .find_map(|t| t.strip_prefix("menu="))
                        .map(|k| k.parse::<usize>().map_err(|_| bad()))
                        .transpose()?;
                    set.skins.push(Skin {
                        id: text(1),
                        aliases,
                        file: text(3),
                        name: text(4),
                        secret: flags.contains(&"secret"),
                        menu,
                    });
                }
                "member" | "weights" | "map" => {
                    let g = out.groups.last_mut().ok_or_else(bad)?;
                    match f[0] {
                        "member" => {
                            let flags = f.get(3).copied().unwrap_or("-");
                            g.members.push(Member {
                                index: num(1)?,
                                token: token(2)?,
                                skin: text(4),
                                own_spawns: flags.contains('o'),
                                take_slot: flags.contains('s'),
                                identity: flags.contains('i'),
                            });
                        }
                        "weights" => g.weights = weights(1)?,
                        _ => {
                            let area = f
                                .get(1)
                                .and_then(|s| s.parse::<u32>().ok())
                                .ok_or_else(bad)?;
                            g.maps.push((area, weights(2)?));
                        }
                    }
                }
                _ => return Err(bad()),
            }
        }
        if version.is_none() && !out.is_empty() {
            return Err(format!("{PATH}: no version line"));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bases_come_from_each_characters_top_level_keys_by_index() {
        let res = crate::res_txt::ResTxt::parse(
            "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
             {\n name = 'Raptor'\n ai = 15\n overwrite area1 {\n  name = 'Juvi'\n  ai = 1\n }\n}\n\
             {\n file = 'nameless.car'\n}\n}\n",
        )
        .expect("parse");
        let at = |index| Character {
            index,
            ..Default::default()
        };
        let mut r = Registry {
            characters: vec![at(1), at(2), at(9)],
            ..Default::default()
        };
        r.set_bases(&res);
        // The top-level identity, not the context's; none for a nameless
        // block or an index the file lacks.
        assert_eq!(
            r.characters[0].base,
            Some(Base {
                name: "Raptor".into(),
                ai: Some(15)
            })
        );
        assert_eq!(r.characters[1].base, None);
        assert_eq!(r.characters[2].base, None);
    }

    #[test]
    fn a_char_line_without_a_base_reads_as_unknown_and_a_base_reads_back() {
        let r = Registry::parse(
            "version\t1\nchar\t1\t5\t-\tRaptor\t\nchar\t2\t6\t-\tRaptor\t\tJuvi\t17\nchar\t3\t7\t-\tX\t\tY\t\n",
        )
        .expect("parses");
        assert_eq!(r.characters[0].base, None);
        assert_eq!(
            r.characters[1].base,
            Some(Base {
                name: "Juvi".into(),
                ai: Some(17)
            })
        );
        assert_eq!(r.characters[2].base.as_ref().map(|b| b.ai), Some(None));
    }

    #[test]
    fn a_guide_class_reads_back_with_or_without_a_base() {
        let with = |base: Option<Base>, guide| Character {
            index: 1,
            animal: "Fish".into(),
            base,
            guide,
            ..Default::default()
        };
        let base = Base {
            name: "Fish".into(),
            ai: None,
        };
        let r = Registry {
            characters: vec![
                with(None, Some(GuideClass::Aquatic)),
                with(Some(base.clone()), Some(GuideClass::WaterAmbient)),
                with(Some(base.clone()), Some(GuideClass::Ambient)),
            ],
            ..Default::default()
        };
        assert_eq!(Registry::parse(&r.to_text()), Ok(r));
        // Without a class the line is as before.
        let plain = Registry {
            characters: vec![with(None, None), with(Some(base), None)],
            ..Default::default()
        };
        let text = plain.to_text();
        assert!(text.contains("char\t1\t0\t-\tFish\t\n"), "{text}");
        assert!(text.contains("char\t1\t0\t-\tFish\t\tFish\t\n"), "{text}");
        assert!(Registry::parse("version\t1\nchar\t1\t5\t-\tX\t\t\t\tguide=fish\n").is_err());
    }

    /// Console apps from before the field read a `char` line's fields by
    /// place, the first eight at most: with a class those are what they were,
    /// absent base fields being empty.
    #[test]
    fn a_guide_class_leaves_the_fields_older_readers_take() {
        let base = Some(Base {
            name: "Fish".into(),
            ai: Some(31),
        });
        for base in [None, base] {
            let mut r = Registry {
                characters: vec![Character {
                    index: 3,
                    token: 7,
                    aliases: vec![8],
                    animal: "Fish".into(),
                    skin: "base:fish.car".into(),
                    base,
                    guide: None,
                }],
                ..Default::default()
            };
            let fields = |r: &Registry| -> Vec<String> {
                let text = r.to_text();
                let line = text.lines().find(|l| l.starts_with("char")).unwrap_or("");
                let mut f: Vec<String> = line.split('\t').map(str::to_string).collect();
                f.resize(f.len().max(8), String::new());
                f
            };
            let before = fields(&r);
            r.characters[0].guide = Some(GuideClass::Aquatic);
            let after = fields(&r);
            assert_eq!(before.len(), 8);
            assert_eq!(after[..8], before[..]);
            assert_eq!(after[8..], ["guide=aquatic".to_string()]);
        }
    }

    #[test]
    fn the_text_form_round_trips() {
        let r = Registry {
            characters: vec![Character {
                index: 9,
                token: 1_115_238_424_013_946_084,
                aliases: vec![7, 8],
                animal: "Stegosaurus".into(),
                skin: "base:models/main_hunt/stego f.car".into(),
                base: Some(Base {
                    name: "Stegosaurus (F)".into(),
                    ai: Some(10),
                }),
                guide: None,
            }],
            groups: vec![
                Group {
                    kind: GroupKind::Link,
                    owner: 15,
                    label: "link:t-rex".into(),
                    animal: "T-Rex".into(),
                    members: vec![
                        Member {
                            index: 15,
                            token: 3,
                            skin: "base:tirex.car".into(),
                            own_spawns: true,
                            ..Default::default()
                        },
                        Member {
                            index: 170,
                            token: 4,
                            skin: "genesis:tirex_old1.car".into(),
                            take_slot: true,
                            identity: true,
                            ..Default::default()
                        },
                    ],
                    weights: vec![(15, 70.0), (170, 30.5)],
                    maps: vec![(3, vec![(15, 100.0)])],
                },
                Group {
                    kind: GroupKind::Unused,
                    owner: 21,
                    label: "genesis:unused:troo_jadem.car".into(),
                    animal: String::new(),
                    members: vec![Member {
                        index: 21,
                        token: 5,
                        skin: "genesis:troo_jadem.car".into(),
                        ..Default::default()
                    }],
                    weights: Vec::new(),
                    maps: Vec::new(),
                },
            ],
            skin_sets: vec![SkinSet {
                animal: "Stegosaurus".into(),
                skins: vec![
                    Skin {
                        id: "base:stego_f.car".into(),
                        aliases: vec!["base:old_f.car".into(), "base:older.car".into()],
                        file: "stego_f.car".into(),
                        name: "stego (F)".into(),
                        secret: false,
                        menu: Some(4),
                    },
                    Skin {
                        id: "base:stego_m.car".into(),
                        file: "stego_m.car".into(),
                        name: "stego (M)".into(),
                        secret: true,
                        menu: Some(11),
                        ..Default::default()
                    },
                ],
            }],
        };
        let text = r.to_text();
        assert_eq!(Registry::parse(&text), Ok(r.clone()));
        assert_eq!(r.groups[0].weights_on(Some(3)), &[(15, 100.0)]);
        assert_eq!(r.groups[0].weights_on(Some(1)).len(), 2);
        assert_eq!(r.groups[0].weights_on(None).len(), 2);
    }

    #[test]
    fn a_skins_menu_slot_is_optional_and_after_its_name() {
        let r = Registry::parse(
            "version\t1\nskins\tRaptor\n\
             skin\ta:v.car\t-\tv.car\tRaptor one\n\
             skin\ta:w.car\t-\tw.car\tRaptor two\tmenu=3\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let skins = &r.skin_sets[0].skins;
        assert_eq!((skins[0].menu, skins[0].secret), (None, false));
        assert_eq!((skins[1].menu, skins[1].secret), (Some(3), false));
        assert_eq!(skins[1].name, "Raptor two");
        assert!(Registry::parse("version\t1\nskins\tR\nskin\ta\t-\tv\tR\tmenu=x\n").is_err());
        assert_eq!(
            picture_path("DINOS\\Velo_Alb.car"),
            "HUNTDAT/MENU/PICS/SKINS/DINOS_VELO_ALB.TGA"
        );
    }

    #[test]
    fn a_bad_line_or_version_is_refused() {
        assert!(Registry::parse("version\t2\n").is_err());
        assert!(Registry::parse("version\t1\nmember\t1\t2\t-\tx\n").is_err());
        assert!(Registry::parse("version\t1\nchar\tx\t1\t-\ta\t\n").is_err());
        assert_eq!(Registry::parse(""), Ok(Registry::default()));
    }
}

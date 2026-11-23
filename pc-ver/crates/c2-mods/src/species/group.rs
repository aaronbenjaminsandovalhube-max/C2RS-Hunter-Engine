//! Grouping inside one source (docs/SPECIES-VARIANTS.md §3.4).
//!
//! - S1 menu binding and S2 slot condition make menu species.
//! - S3 shared selection groups the remaining (roaming) characters.
//! - Same name and AI without S1-S3 is only a probable candidate.
//! - A different name or AI is never grouped.

use std::collections::BTreeMap;

use c2_formats::res_txt::{c_atoi, write_block, Block};

use super::facts::{links, LinkKind, SourceLink};
use super::ids::model_key;
use super::morph::{split_sex, Sex};
use super::{ai_of, CharacterInfo, Evidence, Kind, Support, HUNTABLE};
use crate::variants::canonical;

/// What grouping reads of one character.
#[derive(Debug, Clone)]
pub(crate) struct Char {
    pub index: usize,
    /// As written, unquoted.
    pub name: String,
    pub canon: String,
    /// The canonical name without a recognised sex suffix.
    pub base: String,
    pub sex: Option<Sex>,
    pub ai: i32,
    /// `menuSlot`, else `callNo`, when 0 or more.
    pub slot: Option<usize>,
    /// The slot its `overwrite charN { radar = TRUE }` marks give a
    /// huntable with no `menuSlot` or `callNo` of its own (a category
    /// menu: `callNo = -5`), as `c2_formats::mee::menu_slot` reads it.
    pub category: Option<usize>,
    /// The N of its `overwrite`/`addition charN` blocks.
    pub cond_slots: Vec<usize>,
    pub file: String,
    pub key: String,
    pub area_model: Option<String>,
    pub links: Vec<SourceLink>,
}

impl Char {
    pub fn read(index: usize, b: &Block) -> Self {
        let name = b.get(&["name"]).map(unquote).unwrap_or_default();
        let canon = canonical(&name);
        let (base, sex) = split_sex(&canon);
        let file = b.get(&["file"]).map(unquote).unwrap_or_default();
        let slot = b
            .get(&["menuSlot"])
            .or_else(|| b.get(&["callNo"]))
            .map(c_atoi)
            .and_then(|n| usize::try_from(n).ok());
        let category = if slot.is_none() {
            c2_formats::mee::menu_slot(Some(b), b)
        } else {
            None
        };
        Self {
            index,
            category,
            key: model_key(&file),
            area_model: area_model(b),
            cond_slots: c2_formats::mee::picked_by(b),
            links: links(b),
            ai: ai_of(b),
            name,
            canon,
            base,
            sex,
            slot,
            file,
        }
    }

    fn huntable(&self) -> bool {
        HUNTABLE.contains(&self.ai)
    }

    /// The links S3 compares: global groups (inline ones are the
    /// character's own). A pack membership counts whatever its ratio (a
    /// pack's first member leads it at ratio 0 too).
    fn shared(&self) -> impl Iterator<Item = (LinkKind, usize, &str)> {
        self.links.iter().filter_map(|l| match (l.kind, l.group) {
            (LinkKind::Pack, Some(g)) => Some((l.kind, g, l.condition.as_str())),
            (LinkKind::Spawn, Some(g)) if l.ratio > 0.0 => Some((l.kind, g, l.condition.as_str())),
            _ => None,
        })
    }
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches('\'').trim().to_string()
}

/// The model key of a block's first per-area model.
fn area_model(b: &Block) -> Option<String> {
    b.subs.iter().find_map(|s| {
        let conditional = s.name.contains("overwrite") || s.name.contains("addition");
        (conditional && s.name.contains("area"))
            .then(|| s.block.get(&["file"]).map(model_key))
            .flatten()
            .filter(|k| !k.is_empty())
    })
}

/// A species before its facts are read: its kind, name and members with
/// their binding evidence, in source order.
#[derive(Debug, Clone)]
pub(crate) struct Draft {
    pub kind: Kind,
    pub display_name: String,
    pub members: Vec<(usize, Vec<Evidence>)>,
    /// A roamer's source-declared category slot (see [`Char::category`]).
    pub category: Option<usize>,
}

/// A same-name, same-AI character left out of `species` (an index into
/// [`Grouped::species`]).
#[derive(Debug, Clone)]
pub(crate) struct Probable {
    pub species: usize,
    pub character: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Grouped {
    pub species: Vec<Draft>,
    pub probable: Vec<Probable>,
    pub unbound_menu: Vec<(usize, String)>,
}

pub(crate) fn group(chars: &[Char], menu: &[String]) -> Grouped {
    let mut bound: Vec<Option<usize>> = vec![None; chars.len()];
    let mut out = Grouped::default();
    let menu_canon: Vec<String> = menu.iter().map(|n| canonical(n)).collect();
    let hunt: Vec<&Char> = chars.iter().filter(|c| c.huntable()).collect();

    // S1 for every slot first, so a later slot's binding is never taken by
    // an earlier slot's fallback.
    for (k, name) in menu_canon.iter().enumerate() {
        let members: Vec<(usize, Vec<Evidence>)> = hunt
            .iter()
            .filter(|c| c.slot == Some(k) && c.base == *name)
            .map(|c| (c.index, vec![Evidence::MenuBinding { slot: k }]))
            .collect();
        for (i, _) in &members {
            bound[*i] = Some(out.species.len());
        }
        out.species.push(Draft {
            kind: Kind::Menu { slot: k },
            display_name: menu[k].trim().to_string(),
            members,
            category: None,
        });
    }
    // S2: a slot condition on a slot S1 binds, same name.
    for (k, name) in menu_canon.iter().enumerate() {
        if out.species[k].members.is_empty() {
            continue;
        }
        for c in &hunt {
            if bound[c.index].is_none() && c.base == *name && c.cond_slots.contains(&k) {
                bound[c.index] = Some(k);
                out.species[k]
                    .members
                    .push((c.index, vec![Evidence::SlotCondition { slot: k }]));
            }
        }
        out.species[k].members.sort_by_key(|(i, _)| *i);
    }
    // Name only: the one unbound character with the menu name, where no
    // character declares the slot (original-engine games).
    for (k, name) in menu_canon.iter().enumerate() {
        if !out.species[k].members.is_empty() {
            continue;
        }
        let named: Vec<&&Char> = hunt
            .iter()
            .filter(|c| bound[c.index].is_none() && c.base == *name)
            .collect();
        if let [only] = named.as_slice() {
            bound[only.index] = Some(k);
            out.species[k]
                .members
                .push((only.index, vec![Evidence::NameOnly]));
        }
    }
    let unbound: Vec<usize> = (0..menu.len())
        .filter(|&k| out.species[k].members.is_empty())
        .collect();
    out.unbound_menu = unbound.iter().map(|&k| (k, menu[k].clone())).collect();

    // Roamers: S3 joins same-name, same-AI characters sharing a selection.
    let roamers: Vec<&Char> = hunt
        .iter()
        .copied()
        .filter(|c| bound[c.index].is_none())
        .collect();
    let first_roamer = out.species.len();
    cluster(&roamers, Kind::Roaming, &mut out);
    // A category slot: a menu entry no character is named after, declared
    // by every member's own marks. Identity only; species stay per animal.
    for d in &mut out.species[first_roamer..] {
        let mut slots = d.members.iter().map(|&(i, _)| chars[i].category);
        d.category = slots
            .next()
            .flatten()
            .filter(|k| slots.all(|s| s == Some(*k)))
            .filter(|k| unbound.contains(k));
    }
    // Ambient and aquatic animals (P12), by the same rule; never a menu
    // slot (their AI keeps the two apart).
    for w in [super::Wild::Ambient, super::Wild::Aquatic] {
        let wild: Vec<&Char> = chars
            .iter()
            .filter(|c| super::Wild::of(c.ai) == Some(w))
            .collect();
        cluster(&wild, Kind::Wild(w), &mut out);
    }
    // Probable: a roaming species with the name and AI of an earlier
    // species it was not grouped with. Shown, never applied.
    let menu_count = menu.len();
    for s in menu_count..out.species.len() {
        let Some(&(first, _)) = out.species[s].members.first() else {
            continue;
        };
        let c = &chars[first];
        let earlier = (0..s).find(|&t| {
            out.species[t]
                .members
                .first()
                .is_some_and(|&(o, _)| chars[o].base == c.base && chars[o].ai == c.ai)
        });
        if let Some(t) = earlier {
            for &(i, _) in &out.species[s].members {
                out.probable.push(Probable {
                    species: t,
                    character: i,
                });
            }
        }
    }
    // Menu entries no character binds stay out of the registry's species.
    let mut kept = Vec::new();
    let mut remap = vec![usize::MAX; out.species.len()];
    for (i, d) in out.species.drain(..).enumerate() {
        if !d.members.is_empty() {
            remap[i] = kept.len();
            kept.push(d);
        }
    }
    out.species = kept;
    for p in &mut out.probable {
        p.species = remap[p.species];
    }
    out
}

/// Keys left out when comparing two blocks for [`Support::SameRulesApartFromSkin`].
const SKIN_KEYS: [&str; 7] = ["name", "file", "basescore", "radr", "radg", "radb", "radar"];

fn without_skin(b: &Block) -> Block {
    let mut out = b.clone();
    strip(&mut out);
    out
}

fn strip(b: &mut Block) {
    b.entries.retain(|e| {
        !SKIN_KEYS
            .iter()
            .any(|k| e.key.trim().eq_ignore_ascii_case(k))
    });
    for s in &mut b.subs {
        strip(&mut s.block);
    }
}

fn purple(b: &Block) -> bool {
    let get = |k: &str| b.get(&[k]).map(c_atoi);
    (get("radR"), get("radG"), get("radB")) == (Some(165), Some(0), Some(200))
        || b.subs.iter().any(|s| purple(&s.block))
}

fn stem(key: &str) -> &str {
    let file = key.rsplit('/').next().unwrap_or(key);
    file.rsplit_once('.').map_or(file, |(s, _)| s)
}

/// Supporting evidence for `other` against `default` (both character
/// indices in `blocks`).
pub(crate) fn support(
    chars: &[Char],
    info: &[CharacterInfo],
    blocks: &[Block],
    default: usize,
    other: usize,
) -> Vec<Support> {
    let mut out = Vec::new();
    let (d, o) = (&blocks[default], &blocks[other]);
    if write_block(&without_skin(d)) == write_block(&without_skin(o)) {
        out.push(Support::SameRulesApartFromSkin);
    }
    let (sd, so) = (stem(&chars[default].key), stem(&chars[other].key));
    let trimmed = |s: &str| s.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
    if !sd.is_empty()
        && !so.is_empty()
        && (so.starts_with(sd) || sd.starts_with(so) || trimmed(sd) == trimmed(so))
    {
        out.push(Support::FilePattern);
    }
    if purple(o) && !purple(d) {
        out.push(Support::RareRadar);
    }
    if let (Some(a), Some(b)) = (info[default].rig, info[other].rig) {
        if a == b {
            out.push(Support::SameRig);
        }
    }
    out
}

/// S3 over `roamers`: same-name, same-AI characters sharing a selection
/// join one species of `kind`; each other character is its own.
fn cluster(roamers: &[&Char], kind: Kind, out: &mut Grouped) {
    let mut parent: Vec<usize> = (0..roamers.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut why: BTreeMap<usize, Vec<Evidence>> = BTreeMap::new();
    for a in 0..roamers.len() {
        for b in a + 1..roamers.len() {
            let (ca, cb) = (roamers[a], roamers[b]);
            if ca.base != cb.base || ca.ai != cb.ai {
                continue;
            }
            let shared = ca.shared().find(|l| cb.shared().any(|m| m == *l)).map(
                |(kind, group, condition)| Evidence::SharedSelection {
                    kind,
                    group,
                    condition: condition.to_string(),
                },
            );
            if let Some(e) = shared {
                for i in [ca.index, cb.index] {
                    let list = why.entry(i).or_default();
                    if !list.contains(&e) {
                        list.push(e.clone());
                    }
                }
                let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                parent[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    let mut components: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..roamers.len() {
        let r = root(&mut parent, i);
        components.entry(r).or_default().push(i);
    }
    for (_, members) in components {
        let first = roamers[members[0]];
        out.species.push(Draft {
            kind,
            display_name: first.name.clone(),
            members: members
                .iter()
                .map(|&m| {
                    let c = roamers[m];
                    (c.index, why.get(&c.index).cloned().unwrap_or_default())
                })
                .collect(),
            category: None,
        });
    }
}

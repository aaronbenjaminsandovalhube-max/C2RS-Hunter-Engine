//! An add-on's `_MENU.TXT`, merged by what it changes (C1).
//!
//! An add-on is written against the base game (ADDON-FULLRES), and many
//! ship a whole copy of its `_MENU.TXT` with a few edits (Map Ambient Demo
//! 2: the Modder's Edition menu plus one weapon). Laid over a combined game
//! as a file, such a copy replaced the combined menu, and every standalone's
//! huntable entries (Fallen Kings' grouped licences such as "Small
//! Herbivores"), maps and weapons left the hunt menu. A menu file's presence
//! is not an intent to replace the menu.
//!
//! Here the add-on's menu is compared with the base game's own menu (the
//! `baseline`), position by position, as the engine reads it: huntable slot
//! `i` is the `i`-th `ai >= 10` block of `characters` (bit `char<i>`),
//! weapon `n` the `n`-th `weapons` block, `prices` lines by key and
//! occurrence. The combined menu starts with the baseline, in the same
//! positions (the combine appends each game after the base), so:
//!
//! - a changed base entry is applied to the same position of the combined
//!   menu, after checking that the combined menu still holds the base's
//!   entry there;
//! - an added huntable or map is appended only where it lands on the number
//!   it was made for, a slot still free. Elsewhere the add-on's characters
//!   or map files would point at another source's slot, so the entry is
//!   reported and left out (renumbering those is not done here);
//! - an added weapon is appended where the merge appends its `_RES.TXT`
//!   block (C2, `crate::weapon_merge`, which moves its menu files there
//!   too), so menu weapon n stays the game's weapon n; one whose block is
//!   not appended, or not next, is reported and left out;
//! - entries the add-on's menu lacks are never removed (slots would shift
//!   under every later licence and `char<i>` condition);
//! - a section whose differences look like a reordering (an edited entry
//!   carries another base entry's name) is reported and not applied.
//!
//! Names never decide identity: two sources' same-named entries are told
//! apart by position. Saves are unaffected: they hold trophies by character
//! index and registry token, and the PC's "remember last hunt" by name; no
//! licence is stored.

use c2_formats::res_txt::{c_atof, c_atoi, Block, Entry, ResTxt, Section};

/// One add-on's planned menu edits.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Edits {
    pub id: String,
    /// Base huntable slot -> the add-on's entry (merged into the base's).
    pub huntables: Vec<(usize, Block)>,
    /// Base weapon position -> the add-on's entry.
    pub weapons: Vec<(usize, Block)>,
    /// `(key, occurrence, value)` of `prices` lines for base entries, and
    /// of `start`, `survival_start` and `acces` lines.
    pub prices: Vec<(String, usize, String)>,
    /// `accessories` entries the add-on sets.
    pub accessories: Vec<Entry>,
    /// Huntables appended at their own slot: `(slot, entry, price)`.
    pub add_huntables: Vec<(usize, Block, Option<String>)>,
    /// Weapons appended at their own position: `(position, entry, price)`.
    pub add_weapons: Vec<(usize, Block, Option<String>)>,
    /// Maps appended at their own number: `(index from 0, price)`.
    pub add_areas: Vec<(usize, String)>,
}

/// Every add-on's edits, in load order, and the menu's lengths after them.
#[derive(Debug, Clone, Default)]
pub(crate) struct Plan {
    pub edits: Vec<Edits>,
    /// Huntables of the base game's own menu (slots below this are the
    /// base's in the combined game too).
    pub base_huntables: usize,
    /// Huntables and weapons of the combined menu with the additions:
    /// loose add-ons' slots (`pack::assign_slots`) come after these.
    pub huntables: usize,
    pub weapons: usize,
}

impl Plan {
    /// Whether add-on `id`'s characters answering `slot` (their own game's
    /// numbering) answer the same slot in the merged game: a base slot, or
    /// one the add-on's menu added at its own number.
    pub fn keeps_slot(&self, id: &str, slot: usize) -> bool {
        slot < self.base_huntables
            || self
                .edits
                .iter()
                .filter(|e| e.id == id)
                .any(|e| e.add_huntables.iter().any(|(k, _, _)| *k == slot))
    }
}

fn blocks<'a>(res: &'a ResTxt, name: &str) -> &'a [Block] {
    res.section(name).map_or(&[][..], |s| &s.blocks[..])
}

fn ai(b: &Block) -> i32 {
    b.get(&["ai"]).map_or(0, c_atoi)
}

/// The menu's huntables (`ai >= 10`), in slot order.
fn huntables(res: &ResTxt) -> Vec<&Block> {
    blocks(res, "characters")
        .iter()
        .filter(|b| ai(b) >= 10)
        .collect()
}

/// The `prices` values of `key`, in order.
fn prices<'a>(res: &'a ResTxt, key: &str) -> Vec<&'a str> {
    res.section("prices").map_or_else(Vec::new, |s| {
        s.entries
            .iter()
            .filter(|e| e.key.eq_ignore_ascii_case(key))
            .map(|e| e.value.as_str())
            .collect()
    })
}

fn unquote(v: &str) -> String {
    v.trim().trim_matches('\'').trim().to_ascii_lowercase()
}

fn same_value(a: &str, b: &str) -> bool {
    let numeric = |v: &str| {
        let v = v.trim();
        !v.is_empty() && v.parse::<f64>().is_ok()
    };
    if numeric(a) && numeric(b) {
        (c_atof(a) - c_atof(b)).abs() < 1e-4
    } else {
        unquote(a) == unquote(b)
    }
}

/// Whether `edited` changes nothing `reference` has: every key `edited`
/// gives has the same value in `reference` (case and quotes ignored,
/// numbers by value). A key only `reference` has is no change: a menu file
/// lists fewer keys than a `_RES.TXT` block.
///
/// `ai` is not compared: both entries are huntables (the lists hold
/// `ai >= 10` blocks only), and past that a menu entry's `ai` is a label
/// (a menu file writes 10, 11, ... by slot; a `_RES.TXT` menu has the
/// animal's own AI), not what a hunt picks by.
fn unchanged(reference: &Block, edited: &Block) -> bool {
    edited
        .entries
        .iter()
        .filter(|e| !e.key.eq_ignore_ascii_case("ai"))
        .all(|e| {
            reference
                .get(&[e.key.as_str()])
                .is_some_and(|v| same_value(v, &e.value))
        })
}

/// A block's name, for comparing (lower case).
fn name(b: &Block) -> String {
    b.get(&["name"]).map(unquote).unwrap_or_default()
}

/// A block's name as written, for notes.
fn label(b: &Block) -> String {
    b.get(&["name"])
        .map(|v| v.trim().trim_matches('\'').trim().to_string())
        .unwrap_or_default()
}

/// The positions `edited` changes in `base`, and the entries past its end.
/// `None` when the changes look like a reordering: an edited entry carries
/// the name of another base entry (an insertion or a move, which positions
/// cannot follow).
fn positional(base: &[&Block], edited: &[&Block]) -> Option<(Vec<usize>, Vec<usize>)> {
    let mut changed = Vec::new();
    for (i, e) in edited.iter().enumerate().take(base.len()) {
        if unchanged(base[i], e) {
            continue;
        }
        let n = name(e);
        if !n.is_empty()
            && n != name(base[i])
            && base.iter().enumerate().any(|(j, b)| j != i && name(b) == n)
        {
            return None;
        }
        changed.push(i);
    }
    Some((changed, (base.len()..edited.len()).collect()))
}

/// Plans the add-ons' menu edits (`addons`: id and `_MENU.TXT`, in load
/// order) against `baseline` (the base game's own menu) for the menu
/// `combined` (the bases' menu, starting with the baseline). `weapon_at`
/// gives where the merge appends an add-on's `_RES.TXT` weapon of that
/// index (its own, from 0), if it adds it as a new weapon. Every decision
/// not to apply something is in `notes`.
pub(crate) fn plan(
    combined: &ResTxt,
    baseline: &ResTxt,
    addons: &[(String, ResTxt)],
    weapon_at: &dyn Fn(&str, usize) -> Option<usize>,
    notes: &mut Vec<String>,
) -> Plan {
    let (b_hunt, c_hunt) = (huntables(baseline), huntables(combined));
    let (b_weap, c_weap): (Vec<&Block>, Vec<&Block>) = (
        blocks(baseline, "weapons").iter().collect(),
        blocks(combined, "weapons").iter().collect(),
    );
    let mut out = Plan {
        base_huntables: b_hunt.len(),
        huntables: c_hunt.len(),
        weapons: c_weap.len(),
        ..Default::default()
    };
    let mut areas = prices(combined, "area").len();
    // Weapons the add-ons' menus appended: two add-ons adding one weapon
    // (one name: one `_RES.TXT` block) share its entry.
    let mut appended: Vec<usize> = Vec::new();
    // Base entries the combined menu no longer holds where the baseline has
    // them (another layer changed them): edits there are not applied.
    let intact = |b: &[&Block], c: &[&Block], i: usize| {
        c.get(i).is_some_and(|c| b[i] == *c || unchanged(c, b[i]))
    };
    for (id, menu) in addons {
        let mut e = Edits {
            id: id.clone(),
            ..Default::default()
        };
        let say = |notes: &mut Vec<String>, s: String| notes.push(format!("`{id}` _MENU.TXT: {s}"));
        let a_hunt = huntables(menu);
        let a_dino = prices(menu, "dino");
        match positional(&b_hunt, &a_hunt) {
            None => say(
                notes,
                "its huntables are reordered against the base game's; not applied (slots are positions)".into(),
            ),
            Some((changed, added)) => {
                for i in changed {
                    if intact(&b_hunt, &c_hunt, i) {
                        e.huntables.push((i, a_hunt[i].clone()));
                    } else {
                        say(notes, format!("huntable slot {} is no longer the base's here; its change is not applied", i + 1));
                    }
                }
                for i in added {
                    let price = a_dino.get(i).map(|v| v.to_string());
                    if i == out.huntables {
                        e.add_huntables.push((i, a_hunt[i].clone(), price));
                        out.huntables += 1;
                    } else {
                        say(notes, format!(
                            "'{}' (its huntable slot {}) not added: slot {} is another source's licence here, and its characters and menu files are not renumbered",
                            label(a_hunt[i]), i + 1, i + 1
                        ));
                    }
                }
            }
        }
        if a_hunt.len() < b_hunt.len() {
            say(
                notes,
                format!(
                    "{} base huntable(s) missing from it are kept",
                    b_hunt.len() - a_hunt.len()
                ),
            );
        }
        let a_weap: Vec<&Block> = blocks(menu, "weapons").iter().collect();
        let a_wprice = prices(menu, "weapon");
        match positional(&b_weap, &a_weap) {
            None => say(
                notes,
                "its weapons are reordered against the base game's; not applied".into(),
            ),
            Some((changed, added)) => {
                for i in changed {
                    if intact(&b_weap, &c_weap, i) {
                        e.weapons.push((i, a_weap[i].clone()));
                    } else {
                        say(
                            notes,
                            format!(
                                "weapon {} is no longer the base's here; its change is not applied",
                                i + 1
                            ),
                        );
                    }
                }
                for i in added {
                    let n = label(a_weap[i]);
                    let price = a_wprice.get(i).map(|v| v.to_string());
                    match weapon_at(id, i) {
                        None => say(notes, format!(
                            "weapon '{n}' (its weapon {}) not added: its `_RES.TXT` does not add it as a new weapon",
                            i + 1
                        )),
                        Some(at) if at == out.weapons => {
                            if at != i {
                                say(notes, format!("weapon '{n}' (its weapon {}) added as weapon {}", i + 1, at + 1));
                            }
                            e.add_weapons.push((at, a_weap[i].clone(), price));
                            appended.push(at);
                            out.weapons += 1;
                        }
                        Some(at) if appended.contains(&at) => {
                            // Another add-on's addition of this weapon: the
                            // merge keeps the later block there, and its entry.
                            e.weapons.push((at, a_weap[i].clone()));
                            if let Some(p) = price {
                                e.prices.push(("weapon".into(), at, p));
                            }
                        }
                        Some(at) => say(notes, format!(
                            "weapon '{n}' (its weapon {}) not added: its `_RES.TXT` block is weapon {} here, and the menu's next is {}",
                            i + 1, at + 1, out.weapons + 1
                        )),
                    }
                }
            }
        }
        if a_weap.len() < b_weap.len() {
            say(
                notes,
                format!(
                    "{} base weapon(s) missing from it are kept",
                    b_weap.len() - a_weap.len()
                ),
            );
        }
        // Prices of base entries, and the single and accessory lines.
        for key in ["start", "survival_start", "area", "dino", "weapon", "acces"] {
            let (b, c, a) = (
                prices(baseline, key),
                prices(combined, key),
                prices(menu, key),
            );
            for (n, v) in a.iter().enumerate() {
                match b.get(n) {
                    Some(bv) if same_value(bv, v) => {}
                    Some(bv) => {
                        if c.get(n).is_some_and(|cv| same_value(cv, bv)) {
                            e.prices.push((key.into(), n, v.to_string()));
                        } else {
                            say(notes, format!("{key} #{} is no longer the base's here; its price is not applied", n + 1));
                        }
                    }
                    // Additions: huntables and weapons above, maps here.
                    None if key == "area" => {
                        if n == areas {
                            e.add_areas.push((n, v.to_string()));
                            areas += 1;
                        } else {
                            say(notes, format!(
                                "map {} not added: map {} is another source's here, and its map files are not renumbered",
                                n + 1, n + 1
                            ));
                        }
                    }
                    None if key == "acces" || key == "start" || key == "survival_start" => {
                        e.prices.push((key.into(), n, v.to_string()));
                    }
                    None => {}
                }
            }
            if key == "area" && a.len() < b.len() {
                say(
                    notes,
                    format!("{} base map(s) missing from it are kept", b.len() - a.len()),
                );
            }
        }
        if let Some(acc) = menu.section("accessories") {
            for en in &acc.entries {
                let base = baseline.section("accessories").and_then(|s| {
                    s.entries
                        .iter()
                        .find(|b| b.key.eq_ignore_ascii_case(&en.key))
                });
                if !base.is_some_and(|b| same_value(&b.value, &en.value)) {
                    e.accessories.push(en.clone());
                }
            }
        }
        for s in &menu.sections {
            let known = ["characters", "weapons", "prices", "accessories"];
            if !known.iter().any(|k| s.name.eq_ignore_ascii_case(k)) {
                say(
                    notes,
                    format!("section `{}` is not a menu section; ignored", s.name),
                );
            }
        }
        let applied = e.huntables.len()
            + e.weapons.len()
            + e.prices.len()
            + e.accessories.len()
            + e.add_huntables.len()
            + e.add_weapons.len()
            + e.add_areas.len();
        say(notes, format!(
            "merged by its changes against the base game's menu ({applied} applied); the combined menu's other entries are kept"
        ));
        out.edits.push(e);
    }
    out
}

fn section_mut<'a>(res: &'a mut ResTxt, name: &str) -> &'a mut Section {
    let i = match res
        .sections
        .iter()
        .position(|s| s.name.eq_ignore_ascii_case(name))
    {
        Some(i) => i,
        None => {
            res.sections.push(Section {
                name: name.into(),
                blocks: Vec::new(),
                entries: Vec::new(),
                subs: Vec::new(),
            });
            res.sections.len() - 1
        }
    };
    &mut res.sections[i]
}

/// `into` with `from`'s entries set (keys `into` has are replaced in place,
/// others appended): the base entry keeps any key the add-on's lacks, and
/// its own `ai` (see [`unchanged`]).
fn overlay(into: &mut Block, from: &Block) {
    for e in from
        .entries
        .iter()
        .filter(|e| !e.key.eq_ignore_ascii_case("ai"))
    {
        match into
            .entries
            .iter_mut()
            .rev()
            .find(|x| x.key.eq_ignore_ascii_case(&e.key))
        {
            Some(x) => x.value = e.value.clone(),
            None => into.entries.push(e.clone()),
        }
    }
}

/// Sets the `n`-th `key` line of `prices` (appended after the last `key`
/// line, or at the end, when there are fewer).
fn set_price(menu: &mut ResTxt, key: &str, n: usize, value: &str) {
    let s = section_mut(menu, "prices");
    let at: Vec<usize> = s
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.key.eq_ignore_ascii_case(key))
        .map(|(i, _)| i)
        .collect();
    match at.get(n) {
        Some(&i) => s.entries[i].value = value.into(),
        None => {
            let i = at.last().map_or(s.entries.len(), |&i| i + 1);
            s.entries.insert(
                i,
                Entry {
                    key: key.into(),
                    value: value.into(),
                },
            );
        }
    }
}

/// Applies `plan` to `menu` (the combined menu it was planned for).
pub(crate) fn apply(plan: &Plan, menu: &mut ResTxt) {
    for e in &plan.edits {
        // Block positions of the huntables (ambients may sit between them
        // when the menu is a `_RES.TXT`).
        let slots: Vec<usize> = blocks(menu, "characters")
            .iter()
            .enumerate()
            .filter(|(_, b)| ai(b) >= 10)
            .map(|(i, _)| i)
            .collect();
        for (slot, b) in &e.huntables {
            if let Some(&at) = slots.get(*slot) {
                overlay(&mut section_mut(menu, "characters").blocks[at], b);
            }
        }
        for (n, b) in &e.weapons {
            if let Some(w) = section_mut(menu, "weapons").blocks.get_mut(*n) {
                overlay(w, b);
            }
        }
        for (key, n, v) in &e.prices {
            set_price(menu, key, *n, v);
        }
        for a in &e.accessories {
            let s = section_mut(menu, "accessories");
            match s
                .entries
                .iter_mut()
                .find(|x| x.key.eq_ignore_ascii_case(&a.key))
            {
                Some(x) => x.value = a.value.clone(),
                None => s.entries.push(a.clone()),
            }
        }
        for (slot, b, price) in &e.add_huntables {
            section_mut(menu, "characters").blocks.push(b.clone());
            if let Some(p) = price {
                set_price(menu, "dino", *slot, p);
            }
        }
        for (n, b, price) in &e.add_weapons {
            section_mut(menu, "weapons").blocks.push(b.clone());
            if let Some(p) = price {
                set_price(menu, "weapon", *n, p);
            }
        }
        for (n, p) in &e.add_areas {
            set_price(menu, "area", *n, p);
        }
    }
}

#[cfg(test)]
#[path = "menu_merge_tests.rs"]
mod tests;

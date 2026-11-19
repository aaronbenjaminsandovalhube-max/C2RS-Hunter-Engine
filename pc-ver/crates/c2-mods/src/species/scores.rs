//! Score scaling in builds (docs/SPECIES-VARIANTS.md §3.7, D16, P6): the
//! recipe's species scores (`[[settings.species.score]]`) written into the
//! built game's `_RES.TXT`, each variant's `basescore` and its conditional
//! scores. Everything is computed from the sources' own values
//! ([`super::score::scale`]), so a recipe's legacy name-keyed score for the
//! same animal is replaced, and repeated builds never drift. Stats are
//! never written.

use c2_formats::res_txt::{Block, ResTxt};

use super::packed::Packed;
use super::score::{scale, Origin, Rounding, Settings, VariantScore};
use super::settings::ScoreChoice;
use super::{Registry, VariantId};

/// One variant's score as the build writes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub species: String,
    pub variant: VariantId,
    pub index: usize,
    pub before: f64,
    pub score: f64,
    pub origin: Origin,
}

/// Applies `choices` to `res` (the built game) through `packed` (the
/// registry mapped onto it). Returns what was written and a note for each
/// choice or pin it could not apply.
pub fn apply(
    packed: &Packed,
    registries: &[&Registry],
    choices: &[ScoreChoice],
    res: &mut ResTxt,
) -> (Vec<Written>, Vec<String>) {
    let rounding = Rounding::for_game(c2_formats::mee::is_dialect(res));
    let mut written = Vec::new();
    let mut notes = Vec::new();
    let Some(chars) = res
        .sections
        .iter_mut()
        .find(|s| s.name.eq_ignore_ascii_case("characters"))
    else {
        return (written, notes);
    };
    for c in choices.iter().filter(|c| !c.is_empty()) {
        let Some(sp) = registries
            .iter()
            .flat_map(|r| &r.species)
            .find(|s| s.id.0 == c.species)
        else {
            notes.push(format!("score of '{}': no such species", c.species));
            continue;
        };
        let variants: Vec<VariantScore> = sp
            .variants()
            .map(|v| VariantScore {
                id: v.id.clone(),
                source: v.score.base,
                contexts: v.score.conditional.iter().map(|(_, s)| *s).collect(),
            })
            .collect();
        let default_source = sp
            .variants()
            .find(|v| v.id == sp.default)
            .map_or(0.0, |v| v.score.base);
        let mut settings = Settings {
            target: c.target,
            policy: c.policy,
            pins: Default::default(),
        };
        for (id, score) in &c.pins {
            if variants.iter().any(|v| v.id.0 == *id) {
                settings.pins.insert(VariantId(id.clone()), *score);
            } else {
                notes.push(format!(
                    "score of '{}': pinned '{id}' is not one of its variants",
                    c.species
                ));
            }
        }
        let out = scale(default_source, &variants, &settings, rounding);
        if let Some(n) = out.notice {
            notes.push(format!(
                "score of '{}': {n:?}, so fixed difference is used",
                c.species
            ));
        }
        for s in out.variants.iter().filter(|s| s.origin != Origin::Original) {
            let Some(index) = packed
                .sources
                .iter()
                .flat_map(|ps| &ps.species)
                .flat_map(|ps| ps.morphs.iter().flat_map(|m| &m.variants))
                .find(|v| v.id == s.id)
                .map(|v| v.index)
            else {
                continue;
            };
            let Some(b) = chars.blocks.get_mut(index) else {
                continue;
            };
            let before = b
                .get(&["basescore"])
                .map_or(0.0, |v| f64::from(c2_formats::res_txt::c_atof(v)));
            set(b, "basescore", s.score);
            let mut subs = Vec::new();
            scored_subs(b, &mut subs);
            if subs.len() == s.contexts.len() {
                for (path, v) in subs.iter().zip(&s.contexts) {
                    if let Some(sb) = sub_at(b, path) {
                        set(sb, "basescore", *v);
                    }
                }
            } else if !subs.is_empty() {
                // The combined block's conditions differ from the source's
                // (the combine dropped a left-out area's): keep each one's
                // proportion to the new score.
                let src = variants
                    .iter()
                    .find(|v| v.id == s.id)
                    .map_or(0.0, |v| v.source);
                let k = if src != 0.0 { s.score / src } else { 1.0 };
                for path in &subs {
                    if let Some(sb) = sub_at(b, path) {
                        let v = sb
                            .get(&["basescore"])
                            .map_or(0.0, |v| f64::from(c2_formats::res_txt::c_atof(v)));
                        set(sb, "basescore", round(v * k, rounding));
                    }
                }
            }
            written.push(Written {
                species: c.species.clone(),
                variant: s.id.clone(),
                index,
                before,
                score: s.score,
                origin: s.origin,
            });
        }
    }
    (written, notes)
}

fn round(v: f64, r: Rounding) -> f64 {
    match r {
        Rounding::Half => (v * 2.0).round() / 2.0,
        Rounding::Whole => v.round(),
    }
}

fn set(b: &mut Block, key: &str, v: f64) {
    crate::balance::set_number(&mut b.entries, key, v as f32);
}

/// The paths (sub indices) of `b`'s conditional blocks that set a
/// `basescore`, in the order `facts::conditional_scores` reads them.
fn scored_subs(b: &Block, out: &mut Vec<Vec<usize>>) {
    fn walk(b: &Block, at: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        for (i, s) in b.subs.iter().enumerate() {
            if !(s.name.contains("overwrite") || s.name.contains("addition")) {
                continue;
            }
            at.push(i);
            if s.block.get(&["basescore"]).is_some() {
                out.push(at.clone());
            }
            walk(&s.block, at, out);
            at.pop();
        }
    }
    walk(b, &mut Vec::new(), out);
}

fn sub_at<'a>(b: &'a mut Block, path: &[usize]) -> Option<&'a mut Block> {
    let mut cur = b;
    for &i in path {
        cur = &mut cur.subs.get_mut(i)?.block;
    }
    Some(cur)
}

#[cfg(test)]
mod tests;

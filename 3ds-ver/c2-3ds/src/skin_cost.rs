//! What loading a model takes on top of the skins already loaded. Variant
//! skins of a body share its `.CAR` and sound clips (`bodies`), so a body is
//! charged once and each further skin only its own texture and world mesh.
//! Every memory sum goes through [`added`], so they cannot drift apart. No
//! console code here: `c2-cook`'s tests build this file too.

use crate::budget::{Kb, INST_LINEAR_KB};
use crate::pack_info::PackInfo;

/// What model `key` takes loaded on its own: all of its body and its skin.
pub fn model_kb(info: &PackInfo, key: &str) -> Kb {
    let m = format!("m:{key}");
    Kb {
        linear: info.cost(&m),
        heap: info.heap(&m),
    }
}

/// What skin `key` takes on top of its body. Linear: its figure without the
/// body's sounds (its texture), and its index buffer. Main memory: what its
/// figure has over the body's (nothing, for a pack as cooked), and its world
/// mesh. The pack has no figure for the last two: both are bounded from
/// `inst.m:`, which is 24 bytes a face corner (`Vertex`). The index buffer is
/// 2 bytes a corner; the prepared mesh and the indexed corners come to under
/// 38 bytes a corner, taken as 48.
fn extra_kb(info: &PackInfo, key: &str, body: (usize, usize)) -> Kb {
    let full = model_kb(info, key);
    let (body_heap, body_sounds) = body;
    let inst = info
        .insts
        .get(&format!("m:{key}"))
        .copied()
        .unwrap_or(INST_LINEAR_KB);
    Kb {
        linear: full.linear.saturating_sub(body_sounds) + inst.div_ceil(12),
        heap: full.heap.saturating_sub(body_heap) + inst * 2,
    }
}

/// What loading `key` adds: `linear` are the keys whose linear memory is
/// charged already, `heap` those whose main memory is. A body one of them
/// has is not charged again. A pack without `body.m:` lines shares nothing:
/// every model takes all of [`model_kb`]. Callers that load a key once
/// check that themselves.
pub fn added(info: &PackInfo, key: &str, linear: &[&str], heap: &[&str]) -> Kb {
    let full = model_kb(info, key);
    let body = info.body_of(key);
    let Some(&figures) = info.bodies.get(body) else {
        return full;
    };
    let has = |keys: &[&str]| keys.iter().any(|k| info.body_of(k) == body);
    let extra = extra_kb(info, key, figures);
    Kb {
        linear: if has(linear) {
            extra.linear
        } else {
            full.linear
        },
        heap: if has(heap) { extra.heap } else { full.heap },
    }
}

/// The trophy room's figures: linear memory of the `hunters`' models, and
/// what each of the `shown` species adds in turn (`None`: the pack has no
/// model for it). `keys` is each character's model key.
pub fn room(
    info: &PackInfo,
    keys: &[String],
    hunters: impl IntoIterator<Item = usize>,
    shown: &[usize],
) -> (usize, Vec<(usize, Option<Kb>)>) {
    let mut linear: Vec<&str> = Vec::new();
    let mut hunter_linear = 0;
    for key in hunters.into_iter().filter_map(|c| keys.get(c)) {
        hunter_linear += added(info, key, &linear, &[]).linear;
        linear.push(key);
    }
    let mut heap: Vec<&str> = Vec::new();
    let costs = shown
        .iter()
        .map(|&c| {
            let key = keys
                .get(c)
                .filter(|k| info.costs.contains_key(&format!("m:{k}")));
            let cost = key.map(|key| {
                let kb = added(info, key, &linear, &heap);
                linear.push(key);
                heap.push(key);
                kb
            });
            (c, cost)
        })
        .collect();
    (hunter_linear, costs)
}

#[cfg(test)]
#[path = "skin_cost_tests.rs"]
mod tests;

//! Model bodies. Variant skins of an animal usually differ by their texture
//! alone: with the texture and sound samples taken out, their `.CAR` files
//! and their sounds (`C2RS/SND/M/{key}/`) are the same bytes. Such a body is
//! stored once, each model's entries pointing at it. Textures stay per model.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

/// One cooked model: its key and its `.CAR` entry.
pub struct Model<'a> {
    pub key: &'a str,
    pub car: String,
}

/// The models' bodies.
pub struct Bodies {
    /// The `body.m:*` and `skin.m:*` lines of `C2RS/INFO.TXT`.
    pub info: String,
    /// The models' `.CAR` entries.
    cars: BTreeSet<String>,
}

impl Bodies {
    /// Whether `entry` is part of a model's body: its bytes may be stored
    /// with an earlier entry's.
    pub fn shares_data(&self, entry: &str) -> bool {
        entry.starts_with("C2RS/SND/M/") || self.cars.contains(entry)
    }
}

/// Groups `models` by the content of their entries. A body is named after
/// the first of its models: `body.m:KEY = HEAP,SOUNDS` (KiB of main memory
/// the model takes and of linear memory its sounds take, from `heap` and
/// `linear`), and `skin.m:KEY = BODY` for every model.
pub fn find(
    entries: &[(String, Vec<u8>)],
    models: &[Model],
    heap: &BTreeMap<String, usize>,
    linear: &BTreeMap<String, BTreeMap<&'static str, usize>>,
) -> Bodies {
    let data: BTreeMap<&str, &[u8]> = entries
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    // By content (the model, then each sound by number): the body's name.
    let mut bodies = BTreeMap::new();
    let mut info = String::new();
    let mut cars = BTreeSet::new();
    for m in models {
        let Some(&car) = data.get(m.car.as_str()) else {
            continue;
        };
        let dir = format!("C2RS/SND/M/{}/", m.key);
        let sounds: Vec<(&str, &[u8])> = data
            .range::<str, _>((Bound::Included(dir.as_str()), Bound::Unbounded))
            .map_while(|(n, d)| Some((n.strip_prefix(&dir)?, *d)))
            .collect();
        cars.insert(m.car.clone());
        let body = *bodies.entry((car, sounds)).or_insert_with(|| {
            let scope = format!("m:{}", m.key);
            info += &format!(
                "body.{scope} = {},{}\n",
                heap.get(&scope).copied().unwrap_or(0),
                linear
                    .get(&scope)
                    .and_then(|kinds| kinds.get("sounds"))
                    .copied()
                    .unwrap_or(0)
            );
            m.key
        });
        info += &format!("skin.m:{} = {body}\n", m.key);
    }
    Bodies { info, cars }
}

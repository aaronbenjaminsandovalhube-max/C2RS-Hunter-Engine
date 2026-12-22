//! Variant skins share one body (the `.CAR` and its sound clips), which the
//! pack names in `skin.m:` lines (`pack_info`): it is loaded once and every
//! skin refers to it. Textures stay per skin. No console code here: `c2-cook`
//! builds this file too, for its tests.

use std::collections::HashMap;
use std::rc::Rc;

use c2_core::dino::Species;
use c2_core::load;
use c2_formats::car::Car;
use c2_formats::res_txt::ResData;
use c2_vfs::Vfs;

use crate::pack_info::PackInfo;

/// What has been loaded for each body.
pub struct PerBody<'a, T> {
    info: &'a PackInfo,
    loaded: HashMap<String, T>,
}

impl<'a, T: Clone> PerBody<'a, T> {
    pub fn new(info: &'a PackInfo) -> Self {
        Self {
            info,
            loaded: HashMap::new(),
        }
    }

    /// What model `key`'s body holds; `load` is called for the first of its
    /// skins (again for the next one if it gave nothing).
    pub fn get(&mut self, key: &str, load: impl FnOnce() -> Option<T>) -> Option<T> {
        let body = self.info.body_of(key);
        if let Some(v) = self.loaded.get(body) {
            return Some(v.clone());
        }
        let v = load()?;
        self.loaded.insert(body.to_string(), v.clone());
        Some(v)
    }
}

/// `load::species_with`, with one `.CAR` for all the characters of a body.
/// `keys` is each character's model key. The `.CAR`s come without texture
/// and sound samples: the pack has both apart.
pub fn species(
    vfs: &Vfs,
    res: &ResData,
    info: &PackInfo,
    keys: &[String],
    keep: &dyn Fn(usize) -> bool,
) -> (Vec<Species>, Vec<Option<Rc<Car>>>) {
    let mut cars = PerBody::new(info);
    load::species_from(res, |i, dino| {
        if !keep(i) {
            return None;
        }
        let read = || {
            let mut car = load::character_car(vfs, dino)?;
            car.mesh.texture = Vec::new();
            for s in &mut car.sounds {
                s.pcm = Vec::new();
            }
            Some(Rc::new(car))
        };
        match keys.get(i) {
            Some(key) => cars.get(key, read),
            None => read(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: [&str; 3] = ["ALPHA", "BETA", "REX"];

    /// Which keys were loaded, and what each skin got.
    fn load_all(info: &PackInfo) -> (Vec<&'static str>, Vec<Rc<String>>) {
        let mut bodies = PerBody::new(info);
        let mut loads = Vec::new();
        let got = KEYS
            .iter()
            .filter_map(|&k| {
                bodies.get(k, || {
                    loads.push(k);
                    Some(Rc::new(k.to_string()))
                })
            })
            .collect();
        (loads, got)
    }

    #[test]
    fn skins_of_a_body_load_it_once() {
        let info = PackInfo::parse(
            "body.m:ALPHA = 10,20\nskin.m:ALPHA = ALPHA\nskin.m:BETA = ALPHA\n\
             body.m:REX = 10,20\nskin.m:REX = REX\n",
        );
        assert_eq!(KEYS.map(|k| info.body_of(k)), ["ALPHA", "ALPHA", "REX"]);
        let (loads, got) = load_all(&info);
        assert_eq!(loads, ["ALPHA", "REX"]);
        assert!(Rc::ptr_eq(&got[0], &got[1]));
        assert!(!Rc::ptr_eq(&got[0], &got[2]));
    }

    #[test]
    fn an_older_pack_loads_each_model() {
        let info = PackInfo::parse("pack = 5\ncost.m:ALPHA = 5\n");
        assert_eq!(KEYS.map(|k| info.body_of(k)), KEYS);
        assert_eq!(load_all(&info).0, KEYS);
    }

    #[test]
    fn a_skin_that_loads_nothing_leaves_the_body_to_the_next() {
        let info = PackInfo::parse("skin.m:BETA = ALPHA\n");
        let mut bodies = PerBody::new(&info);
        assert_eq!(bodies.get("ALPHA", || None::<u8>), None);
        assert_eq!(bodies.get("BETA", || Some(1)), Some(1));
    }
}

//! D2: judging a kill by the animation data the hunt resolves to, not by
//! file names or counts. The same function reads a source game and a
//! combined game, so the two are compared on what the engine would play.
#![allow(clippy::expect_used, dead_code)]

use std::path::Path;

use c2_formats::bits::Bits;
use c2_formats::car::{self, Animation, Car};
use c2_formats::mee::{Hunt, Tables};
use c2_formats::model::{Mesh, Vertex};
use c2_formats::res_txt::{c_atoi, ResTxt};

/// A hunter model with one vertex and these animations (name, data tag):
/// two models with the same names and different tags differ in data only.
pub fn hunter_car(anims: &[(&str, i16)]) -> Vec<u8> {
    car::write(&Car {
        name_raw: [0; 32],
        mesh: Mesh {
            vertices: vec![Vertex {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                owner: 0,
                hide: 0,
            }],
            faces: vec![],
            texture: vec![],
        },
        animations: anims
            .iter()
            .map(|(n, tag)| {
                let mut name_raw = [0u8; 32];
                name_raw[..n.len()].copy_from_slice(n.as_bytes());
                Animation {
                    name_raw,
                    kps: 2,
                    frames: 1,
                    data: vec![*tag; 3],
                }
            })
            .collect(),
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    })
}

/// What a kill plays: the model's file name, and the animation's name and
/// data (`None` when the model has no animation at that number, or no
/// file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kill {
    pub model: String,
    pub anim: Option<(String, Vec<i16>)>,
}

fn base_name(f: &str) -> String {
    let f = f.trim().trim_matches('\'');
    f.rsplit(['/', '\\']).next().unwrap_or(f).to_string()
}

type Reader<'a> = Box<dyn Fn(&str) -> Option<Vec<u8>> + 'a>;
type Parsed = Option<std::rc::Rc<Car>>;

/// Parsed models, by `HUNTDAT/` path, read once.
pub struct Cars<'a> {
    read: Reader<'a>,
    cache: std::cell::RefCell<std::collections::HashMap<String, Parsed>>,
}

impl<'a> Cars<'a> {
    pub fn new(read: impl Fn(&str) -> Option<Vec<u8>> + 'a) -> Self {
        Cars {
            read: Box::new(read),
            cache: Default::default(),
        }
    }

    pub fn get(&self, path: &str) -> Option<std::rc::Rc<Car>> {
        self.cache
            .borrow_mut()
            .entry(path.to_ascii_lowercase())
            .or_insert_with(|| {
                (self.read)(path)
                    .and_then(|d| car::parse(&d).ok())
                    .map(std::rc::Rc::new)
            })
            .clone()
    }
}

/// The kill `animal`'s `which` (`hunterAnim` or `hunterCarryAnim`) plays in
/// the hunt `h` of `res`, its models read from `HUNTDAT/`. The hunter is
/// the one the animal names (`hunterFile`, matched on the model the hunt
/// gives it, as the engine does), else the first AI 0 character.
pub fn kill(res: &ResTxt, cars: &Cars, animal: &str, which: &str, h: &Hunt) -> Option<Kill> {
    let t = Tables::read(res, h);
    let at = t.characters.iter().position(|c| {
        c.block
            .get(&["name"])
            .is_some_and(|n| n.trim().trim_matches('\'') == animal)
    })?;
    kill_in(&t, cars, at, which)
}

/// [`kill`] for the character at `at` of the hunt's `t`.
pub fn kill_in(t: &Tables, cars: &Cars, at: usize, which: &str) -> Option<Kill> {
    let a = &t.characters.get(at)?.block;
    let anim = a
        .subs
        .iter()
        .find(|s| s.name.trim().eq_ignore_ascii_case("killtype"))?
        .block
        .get(&[which])
        .map(c_atoi)?;
    let hunters = || {
        t.characters
            .iter()
            .filter(|c| c.block.get(&["ai"]).map(c_atoi) == Some(0))
    };
    let own = a
        .get(&["hunterFile"])
        .map(|f| f.trim().trim_matches('\'').to_string());
    let hunter = own
        .and_then(|f| {
            hunters().find(|c| {
                c.block
                    .get(&["file"])
                    .is_some_and(|x| x.trim().trim_matches('\'').eq_ignore_ascii_case(&f))
            })
        })
        .or_else(|| hunters().next())?;
    let file = hunter
        .block
        .get(&["file"])?
        .trim()
        .trim_matches('\'')
        .to_string();
    let anim = cars
        .get(&format!("HUNTDAT/{file}"))
        .and_then(|c| c.animations.get(usize::try_from(anim).ok()?).cloned())
        .map(|a| (a.name(), a.data));
    Some(Kill {
        model: base_name(&file),
        anim,
    })
}

/// The same read from a game on disk.
pub fn kill_on_disk(
    root: &Path,
    res: &ResTxt,
    animal: &str,
    which: &str,
    h: &Hunt,
) -> Option<Kill> {
    let root = root.to_path_buf();
    kill(
        res,
        &Cars::new(move |p| std::fs::read(root.join(p)).ok()),
        animal,
        which,
        h,
    )
}

pub fn hunt(area: u32, time: u8, picked: Bits) -> Hunt {
    Hunt {
        area: Some(area),
        time,
        picked,
    }
}

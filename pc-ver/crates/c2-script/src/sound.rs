//! `sound`: a mod's own WAV files and the game's sounds, for the hunter or
//! at a point of the world, and the map's ambient sounds' volume.
//!
//! A file is found by name: first in the playing mod's folder (any
//! subfolder, the name spelt the same), then in the other script mods',
//! then among the game's own sounds. Only files inside a mod's folder are
//! read, as for `mod.read`.

use std::rc::Rc;

use mlua::{Lua, MultiValue, Table, Value};

use crate::host::SoundPlay;
use crate::runtime::{script_error, Shared};
use crate::world::{within, MAP_SIZE};

/// The largest sound file read (as `mod.read`'s limit).
const MAX_FILE: u64 = 16 << 20;

/// How far a sound carries by default (units).
const RADIUS: f64 = 8000.0;

impl Shared {
    /// The bytes of `name` from mod `m`'s folder, or another script mod's;
    /// `None` when no mod has it.
    fn mod_sound(&self, m: usize, name: &str) -> Option<Rc<[u8]>> {
        let key = (m, name.to_string());
        if let Some(found) = self.sounds.borrow().get(&key) {
            return found.clone();
        }
        let dirs: Vec<std::path::PathBuf> = {
            let mods = self.mods.borrow();
            let own = mods.get(m).map(|s| s.info.dir.clone());
            own.into_iter()
                .chain(
                    mods.iter()
                        .enumerate()
                        .filter(|(i, _)| *i != m)
                        .map(|(_, s)| s.info.dir.clone()),
                )
                .collect()
        };
        let found = dirs.iter().find_map(|dir| find(dir, name));
        self.sounds.borrow_mut().insert(key, found.clone());
        found
    }

    /// The ambient sounds as the game plays them (the scripts unload).
    pub(crate) fn ambience_undo(&self) -> mlua::Result<()> {
        if self.ambience.take().is_some() {
            self.host(|h| h.set_ambience(1.0))?;
        }
        Ok(())
    }
}

/// `name` in the folder `dir`: the path itself, or a file of that name in
/// any subfolder.
fn find(dir: &std::path::Path, name: &str) -> Option<Rc<[u8]>> {
    let path = crate::paths::existing(dir, name).or_else(|| {
        crate::paths::list_all(dir)
            .into_iter()
            .find(|p| p.rsplit('/').next() == Some(name))
            .and_then(|p| crate::paths::existing(dir, &p))
    })?;
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    std::fs::read(path).ok().map(Rc::from)
}

fn is_wav(name: &str) -> bool {
    name.len() > 4 && name[name.len() - 4..].eq_ignore_ascii_case(".wav")
}

fn volume(v: Option<f64>) -> f64 {
    v.filter(|v| v.is_finite()).unwrap_or(1.0).clamp(0.0, 1.0)
}

/// Plays `name` for mod `m`; whether it plays.
fn play(
    sh: &Shared,
    m: usize,
    name: String,
    at: Option<[f64; 3]>,
    volume: f64,
    radius: f64,
) -> mlua::Result<bool> {
    if !is_wav(&name) {
        return Ok(false);
    }
    let wav = sh.mod_sound(m, &name);
    let sound = SoundPlay {
        name,
        wav,
        at,
        volume,
        radius,
    };
    sh.host(move |h| h.play_sound(&sound))
}

pub(crate) fn install(lua: &Lua, sh: &Rc<Shared>, m: usize, env: &Table) -> mlua::Result<()> {
    let t = lua.create_table()?;
    let s = Rc::clone(sh);
    t.raw_set(
        "play",
        lua.create_function(move |_, (file, vol): (String, Option<f64>)| {
            play(&s, m, file, None, volume(vol), RADIUS)
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "playAt",
        lua.create_function(
            move |_,
                  (file, x, y, z, vol, radius): (
                String,
                f64,
                f64,
                f64,
                Option<f64>,
                Option<f64>,
            )| {
                let radius = radius
                    .filter(|r| r.is_finite() && *r > 0.0)
                    .unwrap_or(RADIUS)
                    .min(MAP_SIZE);
                let at = [x, y, z].map(|v| within(v, -MAP_SIZE * 4.0, MAP_SIZE * 4.0));
                play(&s, m, file, Some(at), volume(vol), radius)
            },
        )?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "ambience",
        lua.create_function(move |lua, args: MultiValue| {
            match args.front() {
                None => {}
                Some(Value::Nil) => {
                    s.ambience_undo()?;
                }
                Some(v) => {
                    let f = match v {
                        Value::Integer(n) => *n as f64,
                        Value::Number(n) if n.is_finite() => *n,
                        other => {
                            return Err(script_error(
                                lua,
                                format!(
                                    "sound.ambience takes a number, not a {}",
                                    other.type_name()
                                ),
                            ))
                        }
                    }
                    .clamp(0.0, 1.0);
                    s.ambience.set(Some(f));
                    s.host(move |h| h.set_ambience(f))?;
                }
            }
            Ok(s.ambience.get().unwrap_or(1.0))
        })?,
    )?;
    env.raw_set("sound", t)?;
    Ok(())
}

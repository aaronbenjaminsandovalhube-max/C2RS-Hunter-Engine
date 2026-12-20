//! The touch buttons' pictures: one [`TouchTheme`] the hunt asks for each
//! control's art, whichever way the game gets it:
//!
//! - `Apk`: the phone game's own art (a game built from the player's APK);
//! - `Sheet`: a theme's sprite sheet (`c2_formats::touch_theme`), a region
//!   left blank falling back to the drawn button;
//! - `Drawn`: buttons drawn in code, labelled with text, for a PC-origin
//!   game on Android that has no APK art.
//!
//! The layout (`touch_geom`) and the hit areas are the same for all three:
//! every source draws into the same circles, so what is drawn is what
//! answers a touch. The theme's choice is the `touch_theme` setting of the
//! instance, else the default for all instances, else the game's own.

use crate::gpu::Gpu;
use crate::hud::Hud;
use crate::hunt_kit::TouchArt;
use c2_formats::touch_theme::{self as ct, drawn, Choice, Ctl};
use std::path::{Path, PathBuf};

/// The longest id kept in a setting.
const KEY_MAX: usize = ct::load::ID_MAX;

/// The `touch_theme` setting: a theme id, `default`, or empty (unset). Fixed
/// size so the settings stay `Copy`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ThemeKey {
    len: u8,
    bytes: [u8; KEY_MAX],
}

impl Default for ThemeKey {
    fn default() -> Self {
        Self {
            len: 0,
            bytes: [0; KEY_MAX],
        }
    }
}

impl ThemeKey {
    /// From a settings value; anything that is not a legal id (or `default`)
    /// is unset.
    pub fn parse(text: &str) -> Self {
        let t = text.trim();
        Self::of(t)
    }

    pub fn of(id: &str) -> Self {
        let mut k = Self::default();
        if id == "default" || ct::valid_id(id) {
            k.len = id.len() as u8;
            k.bytes[..id.len()].copy_from_slice(id.as_bytes());
        }
        k
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
    }

    /// The `c2rs.cfg` line (none when unset).
    pub fn to_text(self) -> String {
        if self.len == 0 {
            String::new()
        } else {
            format!("touch_theme = {}\n", self.as_str())
        }
    }
}

/// The folder all themes are installed in, shared by every instance: beside
/// the `instances` folder when this run's data folder is an instance's.
pub fn themes_root() -> PathBuf {
    let data = crate::save::data_dir();
    let shared = data
        .parent()
        .filter(|p| p.file_name().is_some_and(|n| n == "instances"))
        .and_then(Path::parent)
        .unwrap_or(&data);
    shared.join(ct::FOLDER)
}

/// The theme the launcher set as the default for all instances: a theme id
/// or `default` in `default.txt` of the themes folder (empty when unset).
pub fn global_default(root: &Path) -> String {
    std::fs::read_to_string(root.join("default.txt"))
        .map(|t| t.trim().to_string())
        .unwrap_or_default()
}

/// The theme this game uses: the instance's setting, else the global
/// default, else the game's own.
pub fn choose(setting: ThemeKey, root: &Path) -> Choice {
    ct::resolve(
        setting.as_str(),
        &global_default(root),
        &ct::installed_ids(root),
    )
}

#[cfg(test)]
thread_local! {
    static KITLESS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test seam: play the touch hunt without the phone's art off Android (for
/// the calling test's thread alone).
#[cfg(all(test, unix))]
pub fn force_kitless(on: bool) {
    KITLESS.with(|k| k.set(on));
}

/// Whether a game with no APK art gets the touch hunt (drawn buttons): on
/// Android always; elsewhere only in tests.
pub fn kitless_touch() -> bool {
    #[cfg(test)]
    if KITLESS.with(std::cell::Cell::get) {
        return true;
    }
    cfg!(target_os = "android")
}

/// Where a control's picture comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Drawn,
    Apk,
    Sheet,
}

/// A control's picture to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Art {
    pub image: usize,
    /// It is our drawn button: the control's word is drawn over it.
    pub drawn: bool,
    /// The translucency the picture wants at rest (the APK's back is already
    /// translucent; ours is darker).
    pub back_alpha: f32,
}

/// The pictures for the hunt's touch controls.
pub struct TouchTheme {
    pub source: Source,
    normal: [Option<(usize, bool)>; 8],
    pressed: [Option<usize>; 8],
    /// One per weapon (the APK's).
    weapons: Vec<Option<usize>>,
    /// The hexagon cell and the picked one's ring (our drawing).
    pub cell: usize,
    pub active: usize,
}

/// How much of the back shows: the APK's picture is a quarter dark at its
/// edge already; the drawn one is darker.
const APK_BACK: f32 = 0.35;
const DRAWN_BACK: f32 = 0.6;

/// The picture size for the hexagon cell (the pickers' cell, 0.223 x 0.25 of
/// the screen's height, at 720 high).
pub const CELL: (usize, usize) = (160, 180);

impl TouchTheme {
    /// Loads the art for the game's choice. `apk`: the phone art of a game
    /// built from the APK.
    pub fn load(
        gpu: &Gpu,
        hud: &mut Hud,
        choice: &Choice,
        root: &Path,
        apk: Option<&TouchArt>,
    ) -> Self {
        let theme = match choice {
            Choice::Theme(id) => ct::validate(&root.join(id))
                .map_err(|e| tracing::warn!("touch theme {id}: {e}"))
                .ok(),
            Choice::Default => None,
        };
        let up = |pic: &ct::Pic, hud: &mut Hud| {
            hud.add_image_filtered(gpu, pic.w as u32, pic.h as u32, &pic.px, true)
        };
        let mut normal = [None; 8];
        let mut pressed = [None; 8];
        let mut weapons = Vec::new();
        let source = if let Some(t) = &theme {
            for c in Ctl::ALL {
                let i = c.index();
                match t.picture(c, false) {
                    Some(p) => normal[i] = Some((up(&p, hud), false)),
                    None => normal[i] = Some((up(&fallback(c, false), hud), true)),
                }
                pressed[i] = match t.picture(c, true) {
                    Some(p) => Some(up(&p, hud)),
                    None if spec_has_pressed(c) && normal[i].is_some_and(|n| n.1) => {
                        Some(up(&fallback(c, true), hud))
                    }
                    None => None,
                };
            }
            Source::Sheet
        } else if let Some(a) = apk {
            let pick = |c: Ctl| match c {
                Ctl::Stick => a.stick,
                Ctl::Knob => a.knob,
                Ctl::Fire => a.fire,
                Ctl::Binoculars => a.binoculars,
                Ctl::Call => a.call,
                Ctl::CallCircle => a.call_circle,
                Ctl::Back => a.back,
                Ctl::Weapon => None,
            };
            for c in Ctl::ALL {
                normal[c.index()] = pick(c).map(|id| (id, false));
            }
            weapons = a.weapons.clone();
            Source::Apk
        } else {
            for c in Ctl::ALL {
                let i = c.index();
                normal[i] = Some((up(&fallback(c, false), hud), true));
                if spec_has_pressed(c) {
                    pressed[i] = Some(up(&fallback(c, true), hud));
                }
            }
            Source::Drawn
        };
        let cell = up(&drawn::hex_cell(CELL.0, CELL.1, false), hud);
        let active = up(&drawn::hex_cell(CELL.0, CELL.1, true), hud);
        Self {
            source,
            normal,
            pressed,
            weapons,
            cell,
            active,
        }
    }

    /// The control's picture: the pressed one while `held` when the source
    /// has one, else the normal one.
    pub fn art(&self, ctl: Ctl, held: bool) -> Option<Art> {
        let i = ctl.index();
        let (id, drawn) = self.normal[i]?;
        let back_alpha = if self.source == Source::Apk {
            APK_BACK
        } else {
            DRAWN_BACK
        };
        let image = if held {
            self.pressed[i].unwrap_or(id)
        } else {
            id
        };
        Some(Art {
            image,
            drawn,
            back_alpha,
        })
    }

    /// Test seam: forgets a control's picture (as an APK without it).
    #[cfg(all(test, unix))]
    pub fn drop_art(&mut self, ctl: Ctl) {
        self.normal[ctl.index()] = None;
    }

    /// The APK's weapon picture for weapon `w` (none for a sheet or the
    /// drawn source, which show the number).
    pub fn weapon_picture(&self, w: usize) -> Option<usize> {
        self.weapons.get(w).copied().flatten()
    }
}

fn spec_has_pressed(c: Ctl) -> bool {
    ct::spec::region(c).pressed.is_some()
}

/// Our drawn button at twice the region's size (clean when scaled down).
fn fallback(c: Ctl, pressed: bool) -> ct::Pic {
    let w = ct::spec::region(c).rect.2 as usize * 2;
    drawn::render(c, pressed, w, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_keeps_legal_ids_only() {
        assert_eq!(ThemeKey::parse(" my-theme ").as_str(), "my-theme");
        assert_eq!(ThemeKey::parse("default").as_str(), "default");
        assert_eq!(ThemeKey::parse("Bad Id").as_str(), "");
        assert_eq!(ThemeKey::parse("").to_text(), "");
        assert_eq!(ThemeKey::of("a-1").to_text(), "touch_theme = a-1\n");
    }

    #[test]
    fn the_setting_round_trips_through_the_config() {
        use crate::settings::PcSettings;
        let s = PcSettings {
            touch_theme: ThemeKey::of("neon"),
            ..PcSettings::default()
        };
        assert_eq!(PcSettings::parse(&s.to_text()).touch_theme.as_str(), "neon");
        assert_eq!(PcSettings::parse("").touch_theme.as_str(), "");
        assert_eq!(
            PcSettings::parse("touch_theme = x y\n")
                .touch_theme
                .as_str(),
            ""
        );
    }

    #[test]
    fn choice_reads_instance_then_global_default() {
        let root = std::env::temp_dir().join(format!("c2-tt-root-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for id in ["one", "two"] {
            ct::template::write_template(&root.join(id)).unwrap();
        }
        assert_eq!(choose(ThemeKey::default(), &root), Choice::Default);
        std::fs::write(root.join("default.txt"), "two\n").unwrap();
        assert_eq!(
            choose(ThemeKey::default(), &root),
            Choice::Theme("two".into())
        );
        assert_eq!(
            choose(ThemeKey::of("one"), &root),
            Choice::Theme("one".into())
        );
        assert_eq!(choose(ThemeKey::of("default"), &root), Choice::Default);
        assert_eq!(
            choose(ThemeKey::of("gone"), &root),
            Choice::Theme("two".into())
        );
    }
}

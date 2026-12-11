//! What a game offers the scripts: [`Host`], and the plain values it
//! answers with.
//!
//! Everything a script sees is in the shared world frame of the Herbivores
//! specs (ASSETS section 5): `x` from 0 to 262144, `z` from 0 to -262144,
//! `y` up, 128 units to a metre, headings in degrees with 0 looking along
//! -z and 90 along +x. The game converts its own frame when it answers.

/// Facts about the running game that do not change while scripts run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GameInfo {
    /// The base game's id (MOD-FORMAT section 5): `c2`, `iceage-pc`,
    /// `dinohunter-apk` ...
    pub id: String,
    /// The engine's version.
    pub version: String,
    /// `linux`, `windows`, `macos` or `android`.
    pub platform: String,
    /// The game's language, as a two-letter code.
    pub language: String,
}

/// Which screen the game is on (`game.stage()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    #[default]
    MenuMain,
    MenuHunt,
    MenuOptions,
    MenuAbout,
    Loading,
    Hunt,
    /// Anything else (a viewer, the trophy room).
    Other,
}

impl Stage {
    /// The name scripts get.
    pub fn name(self) -> &'static str {
        match self {
            Stage::MenuMain => "menu_main",
            Stage::MenuHunt => "menu_hunt",
            Stage::MenuOptions => "menu_options",
            Stage::MenuAbout => "menu_about",
            Stage::Loading => "loading",
            Stage::Hunt => "hunt",
            Stage::Other => "none",
        }
    }
}

/// A species the game can spawn (`world.species()`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpeciesInfo {
    /// The namespaced content id (`c2:t-rex`).
    pub id: String,
    /// Its type number: the game's own index of the species.
    pub kind: i64,
    pub name: String,
    pub predator: bool,
    pub huntable: bool,
    pub dangerous: bool,
    pub flyer: bool,
    /// Its model is loaded (it can be spawned).
    pub loaded: bool,
    /// Full health of a new one, in the game's units.
    pub health: f64,
    pub anim_count: i64,
    pub sound_count: i64,
}

/// The hunter in a hunt.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerInfo {
    /// His feet.
    pub pos: [f64; 3],
    /// His eyes (the camera).
    pub eye: [f64; 3],
    /// Heading, degrees 0-360.
    pub yaw: f64,
    /// Degrees, + up.
    pub pitch: f64,
    /// Health, 0 to [`Self::max_health`].
    pub health: f64,
    pub max_health: f64,
    pub alive: bool,
    /// The weapon slot in hand, -1 = none.
    pub weapon: i64,
    /// The ammunition of each weapon slot: (left, loaded), `None` for
    /// one that has none (the photo camera) or is not carried.
    pub ammo: Vec<Option<(i64, i64)>>,
    pub swimming: bool,
    pub underwater: bool,
    pub in_water: bool,
}

/// A change a script makes to the hunter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerChange {
    /// To `x`, `z`; on the ground there when `y` is `None`.
    Pos {
        x: f64,
        y: Option<f64>,
        z: f64,
    },
    Yaw(f64),
    Pitch(f64),
    Health(f64),
}

/// One creature of the hunt.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CreatureInfo {
    /// Unique while the scripts run; never reused.
    pub id: u32,
    /// Its slot in the game's list of characters.
    pub index: usize,
    /// Its species: an index into [`Host::species`].
    pub species: usize,
    pub alive: bool,
    /// Its feet.
    pub pos: [f64; 3],
    /// Heading, degrees 0-360.
    pub yaw: f64,
    pub health: f64,
    pub max_health: f64,
    pub scale: f64,
    /// Its AI's state number.
    pub state: i64,
    /// Its AI's fear timer, seconds.
    pub afraid: f64,
    /// Where its AI walks to.
    pub target: (f64, f64),
    /// The animation playing (0 = its model's first).
    pub anim: i64,
    pub anim_count: i64,
    /// Seconds into the animation playing.
    pub anim_time: f64,
    pub swimming: bool,
    /// Seconds of bleeding left.
    pub bleeding: f64,
}

/// A change a script makes to a creature.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CreatureChange {
    /// It dies (no killer, no trophy): its death animation and a body.
    Kill,
    /// It disappears.
    Remove,
    /// To `x`, `z`; on the ground there when `y` is `None`.
    Pos {
        x: f64,
        y: Option<f64>,
        z: f64,
    },
    Yaw(f64),
    /// Above 0; 0 is [`CreatureChange::Kill`].
    Health(f64),
    Scale(f64),
    Target {
        x: f64,
        z: f64,
    },
    Afraid(f64),
    State(i64),
}

/// The game, as the scripts reach it. Methods for things that exist only
/// in a hunt have defaults for the menus.
pub trait Host {
    fn game(&self) -> GameInfo;
    fn stage(&self) -> Stage;
    /// The game menu (pause) is open.
    fn paused(&self) -> bool {
        false
    }
    /// The map chosen in the hunt menu, from 0.
    fn area(&self) -> Option<i64> {
        None
    }
    /// The game's time step of the last frame, seconds (0 while paused).
    fn dt(&self) -> f64 {
        0.0
    }
    /// The window, in UI units.
    fn screen(&self) -> (f64, f64) {
        (0.0, 0.0)
    }
    /// A short message on the screen.
    fn message(&mut self, text: &str, seconds: f64);
    /// Every species this game can spawn.
    fn species(&self) -> Vec<SpeciesInfo>;
    /// One of [`Self::species`].
    fn species_at(&self, i: usize) -> Option<SpeciesInfo> {
        self.species().into_iter().nth(i)
    }
    /// The player's credits.
    fn credits(&self) -> i64 {
        0
    }
    /// The hunt's shots fired and shots that hit.
    fn shots(&self) -> (i64, i64) {
        (0, 0)
    }
    /// The hunter, in a hunt.
    fn player(&self) -> Option<PlayerInfo> {
        None
    }
    /// Whether the change was made (outside a hunt it is not).
    fn set_player(&mut self, _change: PlayerChange) -> bool {
        false
    }
    /// The ground's height at a point, in a hunt.
    fn ground(&self, _x: f64, _z: f64) -> Option<f64> {
        None
    }
    /// The water surface's height at a point, if there is water.
    fn water(&self, _x: f64, _z: f64) -> Option<f64> {
        None
    }
    /// The loaded map's time of day: `dawn`, `day` or `night`.
    fn time_of_day(&self) -> Option<&'static str> {
        None
    }
    /// Every creature of the hunt, living and dead, in the game's order.
    fn creatures(&self) -> Vec<CreatureInfo> {
        Vec::new()
    }
    fn creature(&self, _id: u32) -> Option<CreatureInfo> {
        None
    }
    /// Adds a creature of `species` (an index into [`Self::species`]),
    /// standing on the ground at `x`, `z` and facing `yaw` degrees. Its
    /// id, or `None` when it could not be added.
    fn spawn(&mut self, _species: usize, _x: f64, _z: f64, _yaw: f64) -> Option<u32> {
        None
    }
    /// Whether the change was made (the creature exists, and for
    /// [`CreatureChange::Kill`] was alive).
    fn change_creature(&mut self, _id: u32, _change: CreatureChange) -> bool {
        false
    }
}

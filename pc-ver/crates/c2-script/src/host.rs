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
    /// Tons.
    pub mass: f64,
    /// Metres (the trophy's length).
    pub size: f64,
    /// Body radius, units.
    pub radius: f64,
    /// Trophy points.
    pub score: f64,
    /// How well it smells, sees and hears the hunter (1 = normal).
    pub smell: f64,
    pub sight: f64,
    pub hearing: f64,
    /// Sizes of new ones: from `scale_min` to `scale_min + scale_range`.
    pub scale_min: f64,
    pub scale_range: f64,
    /// On the radar: always, never, or `None` by the game's rule.
    pub radar: Option<bool>,
    /// The binoculars show it.
    pub scannable: bool,
}

/// A change a script makes to a species ([`Host::set_species`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpeciesChange {
    Health(f64),
    Mass(f64),
    Size(f64),
    Radius(f64),
    Score(f64),
    Smell(f64),
    Sight(f64),
    Hearing(f64),
    ScaleMin(f64),
    ScaleRange(f64),
    Dangerous(bool),
    Radar(Option<bool>),
    Scannable(bool),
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
    /// Body pitch and roll, degrees.
    pub pitch: f64,
    pub roll: f64,
    /// The heading its AI turns to, degrees.
    pub target_yaw: f64,
    /// Units per second forward; degrees per second turning.
    pub velocity: f64,
    pub turn_rate: f64,
    /// Its blocked-path counter.
    pub stuck: i64,
    /// Seconds on its walk target.
    pub target_time: f64,
    /// Seconds the animation playing lasts.
    pub anim_length: f64,
    /// The animation it blends from: (animation, its time, the blend's
    /// time), seconds.
    pub blend: (i64, f64, f64),
    /// The skid after a hard turn: seconds, and its direction.
    pub skid: (f64, f64, f64),
    /// It knows about the hunter; it chases him.
    pub alerted: bool,
    pub hunting_player: bool,
    /// Creature fights: its team, the creature it goes for, whether it
    /// attacks or flees right now.
    pub team: i64,
    pub chasing: Option<u32>,
    pub attacking: bool,
    pub fleeing: bool,
    /// Creature fights: its kills, the damage it dealt and took.
    pub kills: i64,
    pub damage_dealt: f64,
    pub damage_taken: f64,
    /// The share of every damage it takes (1 = all).
    pub armor: f64,
    /// Its attacks on the hunter kill him.
    pub can_kill_hunter: bool,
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
    /// Plays animation `n` (blending into it).
    Anim(i64),
    /// Seconds into the animation playing.
    AnimTime(f64),
    TargetTime(f64),
    /// Its team for creature fights (0 = none).
    Team(i64),
    /// It goes after creature `id` (creature fights), or stops.
    Chase(Option<u32>),
    /// It notices danger for that many seconds (flees or attacks).
    Alert(f64),
    /// It is calm again: no fear, unaware of the hunter.
    Calm,
    /// It takes `damage` as from a shot: unless `calm` the alarm, if
    /// `bleed` a blood trail; at 0 health the death path (the hunter's
    /// kill when `by_hunter`).
    Hurt {
        damage: f64,
        calm: bool,
        bleed: bool,
        by_hunter: bool,
    },
    /// It dies through the game's path as the hunter's kill: score,
    /// trophy and the drop ship.
    DieByHunter,
    /// The share of every damage it takes (1 = all).
    Armor(f64),
    /// Whether its attacks on the hunter kill him.
    CanKillHunter(bool),
}

/// The hunt's counters a script reads (`hunt.*`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HuntInfo {
    /// Credits earned this hunt.
    pub credits: i64,
    /// Seconds before the next relocation (teleport).
    pub relocate_cooldown: f64,
    pub resupplies: i64,
    /// `None`: not counted.
    pub relocations: Option<i64>,
    /// The species the call imitates (an index into [`Host::species`]).
    pub call: Option<usize>,
    pub call_cooldown: f64,
    pub trophies: Vec<TrophyInfo>,
    pub stats: HuntStats,
    /// The species licensed for this hunt.
    pub licensed: Vec<usize>,
    pub ship: ShipInfo,
    /// The waves of a survival, when it is one.
    pub survive: Option<SurviveInfo>,
}

/// A trophy of this hunt.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrophyInfo {
    pub species: usize,
    pub weapon: i64,
    pub pose: i64,
    pub points: i64,
    pub scale: f64,
    /// Units.
    pub distance: f64,
}

/// This hunt's statistics.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HuntStats {
    pub shots: i64,
    pub hits: i64,
    pub hunted: i64,
    pub map_opened: i64,
    pub binoculars: i64,
    pub calls: i64,
    pub relocations: i64,
    pub resupplies: i64,
    /// Seconds.
    pub time_alive: f64,
    /// Units.
    pub distance_walked: f64,
    pub distance_swum: f64,
    /// Per weapon slot: (shots, hits).
    pub weapons: Vec<(i64, i64)>,
    /// Kills per species (an index into [`Host::species`]).
    pub by_species: Vec<(usize, i64)>,
}

/// The trophy drop ship.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShipInfo {
    /// `idle`, `approaching`, `lowering`, `lifting` or `leaving`.
    pub state: &'static str,
    pub carrying: Option<u32>,
    pub queue: i64,
    pub pos: [f64; 3],
}

/// A survival's waves.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SurviveInfo {
    pub wave: i64,
    pub score: i64,
    pub kills: i64,
    pub time: f64,
}

/// A change a script makes to the hunt's counters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HuntChange {
    Credits(i64),
    RelocateCooldown(f64),
    Resupplies(i64),
    Relocations(i64),
    /// The call imitates this species (an index into [`Host::species`]).
    Call(usize),
    CallCooldown(f64),
}

/// The session's rules (`hunt.rules`), in the API's units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    pub relocate_delay: f64,
    pub evacuate_delay: f64,
    pub resupply_threshold: f64,
    pub resupply_in_water: bool,
    pub score_multiplier: f64,
    pub unlicensed_score: f64,
    pub combo_bonus: f64,
    pub flyer_credits: i64,
    /// Score bonuses in percent.
    pub bonus_camouflage: f64,
    pub bonus_scent: f64,
    pub bonus_tranquilizer: f64,
    pub bonus_no_radar: f64,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            relocate_delay: 60.0,
            evacuate_delay: 4.0,
            resupply_threshold: 0.67,
            resupply_in_water: false,
            score_multiplier: 1.0,
            unlicensed_score: 0.5,
            combo_bonus: 0.1,
            flyer_credits: 0,
            bonus_camouflage: 0.0,
            bonus_scent: 0.0,
            bonus_tranquilizer: 0.0,
            bonus_no_radar: 0.0,
        }
    }
}

/// A moment inside the hunt's tick that scripts may change or cancel
/// ([`crate::Runtime::hook`]), in the API's terms. Writable fields are read
/// back after the handlers.
#[derive(Debug, Clone, PartialEq)]
pub enum TickEvent {
    Shot {
        weapon: i64,
    },
    Hit {
        creature: u32,
        weapon: i64,
        damage: f64,
        mortal: bool,
    },
    CreatureDamage {
        creature: u32,
        attacker: u32,
        damage: f64,
    },
    PlayerDamage {
        amount: f64,
        /// `fog`, `drowning` or `creature`.
        cause: &'static str,
    },
    PlayerDeath {
        killer: Option<u32>,
    },
    WeaponChange {
        from: i64,
        to: i64,
    },
    Trophy {
        creature: u32,
        points: i64,
    },
    Call {
        species: String,
    },
    Noise {
        pos: [f64; 3],
        radius: f64,
    },
}

impl TickEvent {
    /// Its event's name.
    pub fn name(&self) -> &'static str {
        match self {
            TickEvent::Shot { .. } => "shot",
            TickEvent::Hit { .. } => "hit",
            TickEvent::CreatureDamage { .. } => "creature_damage",
            TickEvent::PlayerDamage { .. } => "player_damage",
            TickEvent::PlayerDeath { .. } => "player_death",
            TickEvent::WeaponChange { .. } => "weapon_change",
            TickEvent::Trophy { .. } => "trophy",
            TickEvent::Call { .. } => "call",
            TickEvent::Noise { .. } => "noise",
        }
    }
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
    /// The hunt's counters, in a hunt.
    fn hunt(&self) -> Option<HuntInfo> {
        None
    }
    /// Whether the change was made (outside a hunt it is not).
    fn set_hunt(&mut self, _change: HuntChange) -> bool {
        false
    }
    /// The session's rules, and the game's own.
    fn rules(&self) -> Rules {
        Rules::default()
    }
    fn game_rules(&self) -> Rules {
        Rules::default()
    }
    /// Sets the session's rules (the running hunt's too).
    fn set_rules(&mut self, _rules: Rules) {}
    /// Gives (or takes) the player credits, kept with the game's save; his
    /// credits after, `None` when there is no player to give them to.
    fn add_credits(&mut self, _n: i64) -> Option<i64> {
        None
    }
    /// Sets the hunter's full health (from the next hunt on, and in this
    /// one); whether it was set.
    fn set_max_health(&mut self, _health: f64) -> bool {
        false
    }
    /// Changes species `i` (this session's: later hunts keep it); whether
    /// it was changed.
    fn set_species(&mut self, _i: usize, _change: SpeciesChange) -> bool {
        false
    }
    /// The game's values again for everything scripts changed on species
    /// `i`.
    fn reset_species(&mut self, _i: usize) {}
    /// The living creatures of species `i` take its current health and
    /// size; how many.
    fn apply_species(&mut self, _i: usize) -> i64 {
        0
    }
    /// Creature fights: whether they are on; `on` turns them on or off.
    fn fights(&mut self, _on: Option<bool>) -> bool {
        false
    }
    /// God mode: the hunter takes no damage and cannot die.
    fn god(&mut self, _on: Option<bool>) -> bool {
        false
    }
}

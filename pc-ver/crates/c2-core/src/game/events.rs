//! Frontend events and hunt kill records.

#[cfg(not(feature = "std"))]
use alloc::string::String;

use crate::dino::DinoEvent;
use crate::player::PlayerEvent;
use crate::ship::ShipEvent;
use crate::trace::Hit;

/// The `weapon` of a [`GameEvent::PuppetHit`] from the hardcore knife (no
/// firearm has this index).
pub const KNIFE_WEAPON: usize = usize::MAX;

/// Things the frontend should present (sounds, effects, messages).
#[derive(Debug, Clone, PartialEq)]
pub enum GameEvent {
    /// A sound of weapon `weapon`'s model (its number there).
    WeaponSound {
        weapon: usize,
        sound: usize,
    },
    /// The dialect's empty click (`CLICKn.WAV`, 0..3) and a round picked
    /// up (`COLLECTn.WAV`).
    Click(usize),
    Collect(usize),
    Player(PlayerEvent),
    Dino(DinoEvent),
    /// A round hit the puppet numbered `uid` ([`crate::dino::Character::uid`];
    /// a character another machine drives): no damage was done here;
    /// `damage` is what a hit of its weapon does (`mortal`: a deadly spot),
    /// for the one whose simulation owns it. A number, not a herd index,
    /// because a removal later in the same tick moves the indices.
    PuppetHit {
        uid: u32,
        /// The firearm's index in the weapon table, or [`KNIFE_WEAPON`]
        /// for the hardcore knife's stab.
        weapon: usize,
        damage: f32,
        mortal: bool,
        dart: bool,
    },
    /// A bullet impact (`AddElements`).
    Impact {
        hit: Hit,
        pos: [f32; 3],
    },
    /// An animal died; `trophy` = huntable species (`AI >= 10`).
    Killed {
        index: usize,
        trophy: bool,
    },
    /// A creature killed a remote hunter of a hosted hunt: `other` is its
    /// place in the `others` the tick was given, `killer` the character.
    RemoteHunterKilled {
        other: usize,
        killer: usize,
        kind: i32,
    },
    HunterDied {
        kind: i32,
        /// The hunter screams (a dialect kill type may say not to).
        scream: bool,
    },
    Ship(ShipEvent),
    /// The looping ambience changed: `zone` = RSC ambient index, `None` =
    /// underwater loop. `volume` is `AVolume` (0..=256).
    Ambient {
        zone: Option<usize>,
        volume: i32,
    },
    /// A one-off RSC random sound (`RandSound[sound]`) near the hunter.
    /// A hunting call: `call` is the target AI (10..), `variant` 0..=2 picks
    /// `CALL{call-9}_A/B/C.WAV`; `pos = None` is the hunter's own call.
    Call {
        call: i32,
        variant: usize,
        pos: Option<[f32; 3]>,
    },
    RandomSound {
        sound: usize,
        pos: [f32; 3],
        volume: i32,
    },
    /// A trophy was registered (slot in the trophy room).
    Trophy {
        slot: usize,
        score: i32,
    },
    /// A kill added `score` to the account (species `ctype`); also with the
    /// tranquilizer, where no trophy is kept.
    Scored {
        ctype: usize,
        score: i32,
        /// Distance of the kill, metres (the trophy's "range").
        range: f32,
        tranq: bool,
        /// Night bonus actually awarded, in percent (0, 10 or 20).
        night_bonus: u8,
    },
    Message(String),
}

/// A kill this hunt (the frontends name its parts for the record).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HuntKill {
    pub ctype: usize,
    pub score: i32,
    /// Metres.
    pub range: f32,
    pub weapon: usize,
    /// The animal's size (`Character::scale`), for the record.
    pub scale: f32,
    /// Asleep, not dead (the tranquilizer or a dart).
    pub tranq: bool,
    /// Scored as an animal that was not a target (the original halves it).
    pub off_target: bool,
    /// What became of its trophy.
    pub trophy: TrophyFate,
}

/// What became of a kill's trophy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrophyFate {
    /// None is kept: tranquilized, a weapon that keeps none, or a survival.
    #[default]
    Unkept,
    /// Put on this stand (0-based), which was free.
    Stand(u8),
    /// Put on this stand in place of another trophy: the room is full.
    Replaced(u8),
    /// The room had no stand for it.
    NoStand,
    /// A later kill of the same hunt took its stand (summaries only).
    Overwritten,
}

impl TrophyFate {
    /// The stand it was put on.
    pub fn stand(self) -> Option<u8> {
        match self {
            TrophyFate::Stand(t) | TrophyFate::Replaced(t) => Some(t),
            _ => None,
        }
    }
}

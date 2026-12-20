//! Choosing whom a dead hunter watches.
//!
//! A dead hunter (while the host's respawn delay runs, or for good when respawning is off) follows the
//! living hunters one at a time and cycles through them.

use hnet_proto::types::Life;

use crate::hunter::RemoteHunter;

/// Whether `h` is worth watching: in the field and not dead.
pub fn watchable(h: &RemoteHunter) -> bool {
    matches!(h.life, Life::Alive | Life::Arriving | Life::Evacuating)
}

/// The hunter being watched.
#[derive(Debug, Default, Clone)]
pub struct Spectate {
    target: Option<u8>,
}

impl Spectate {
    /// The hunter to watch now: the chosen one while it is watchable, else the next watchable
    /// one after it (by player number), else none.
    pub fn current<'a>(&mut self, hunters: &'a [RemoteHunter]) -> Option<&'a RemoteHunter> {
        if let Some(t) = self.target {
            if let Some(h) = hunters.iter().find(|h| h.player == t && watchable(h)) {
                return Some(h);
            }
        }
        let found = self.next_of(hunters, 1);
        self.target = found.map(|h| h.player);
        found
    }

    /// Moves to the next (`dir` > 0) or previous watchable hunter, wrapping.
    pub fn cycle<'a>(&mut self, hunters: &'a [RemoteHunter], dir: i32) -> Option<&'a RemoteHunter> {
        let found = self.next_of(hunters, dir);
        self.target = found.map(|h| h.player);
        found
    }

    /// Stops watching (the hunter is back in the field).
    pub fn clear(&mut self) {
        self.target = None;
    }

    fn next_of<'a>(&self, hunters: &'a [RemoteHunter], dir: i32) -> Option<&'a RemoteHunter> {
        let mut list: Vec<&RemoteHunter> = hunters.iter().filter(|h| watchable(h)).collect();
        list.sort_by_key(|h| h.player);
        if list.is_empty() {
            return None;
        }
        let at = self
            .target
            .and_then(|t| list.iter().position(|h| h.player == t));
        let n = list.len() as i32;
        let i = match at {
            Some(i) => (i as i32 + dir.signum()).rem_euclid(n),
            None if dir < 0 => n - 1,
            None => 0,
        };
        Some(list[i as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hnet_proto::types::{Gear, Ref, Stance, WeaponState};

    fn hunter(player: u8, life: Life) -> RemoteHunter {
        RemoteHunter {
            player,
            name: String::new(),
            pos: [0.0; 3],
            alpha: 0.0,
            beta: 0.0,
            stance: Stance::Stand,
            life,
            health: 100,
            weapon: Ref::NONE,
            weapon_state: WeaponState::None,
            gear: Gear::default(),
            speed: 0,
            figure: None,
        }
    }

    #[test]
    fn picks_the_first_living_hunter_and_skips_the_dead() {
        let hs = [
            hunter(3, Life::Dead),
            hunter(5, Life::Alive),
            hunter(2, Life::Alive),
        ];
        let mut s = Spectate::default();
        assert_eq!(s.current(&hs).map(|h| h.player), Some(2));
    }

    #[test]
    fn cycles_both_ways_and_wraps() {
        let hs = [
            hunter(1, Life::Alive),
            hunter(4, Life::Alive),
            hunter(7, Life::Alive),
        ];
        let mut s = Spectate::default();
        assert_eq!(s.current(&hs).map(|h| h.player), Some(1));
        assert_eq!(s.cycle(&hs, 1).map(|h| h.player), Some(4));
        assert_eq!(s.cycle(&hs, 1).map(|h| h.player), Some(7));
        assert_eq!(s.cycle(&hs, 1).map(|h| h.player), Some(1));
        assert_eq!(s.cycle(&hs, -1).map(|h| h.player), Some(7));
    }

    #[test]
    fn moves_on_when_the_watched_hunter_dies_or_nobody_lives() {
        let mut hs = vec![hunter(1, Life::Alive), hunter(4, Life::Alive)];
        let mut s = Spectate::default();
        s.current(&hs);
        hs[0].life = Life::Dead;
        assert_eq!(s.current(&hs).map(|h| h.player), Some(4));
        hs[1].life = Life::Evacuated;
        assert!(s.current(&hs).is_none());
        assert!(s.cycle(&hs, 1).is_none());
    }
}

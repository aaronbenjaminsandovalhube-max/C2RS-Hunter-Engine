//! What a session shows the player of the others: the kill feed, the
//! scoreboard and the hunt's results.
//!
//! The host and hunter adapters both turn what `hnet` reports into
//! [`SessionEvent`]s; the view feeds them to a [`KillFeed`] and reads rows
//! with [`scoreboard`] and [`HuntResults`]. Nothing here touches the network
//! or the renderer, so it is tested on plain values.

use hnet_proto::msg::{
    Action, Call, Collect, HuntEnd, HuntEndReason, HunterAction, HunterKilled, HunterLife, Kill,
    PlayerInfo, SupplyDrop, NO_KILLER,
};
use hnet_proto::types::{Life, Ref};

/// How long a feed line stays, seconds.
pub const LINE_SECONDS: f32 = 9.0;
/// How many lines the feed keeps.
pub const MAX_LINES: usize = 6;

/// Something another player or the host's authority did, as the view needs it.
#[derive(Clone, Debug)]
pub enum SessionEvent {
    /// A creature died.
    Kill(Kill),
    /// A creature killed a hunter.
    HunterKilled(HunterKilled),
    /// A hunter's life changed.
    HunterLife(HunterLife),
    /// A hunter called.
    Call(Call),
    /// A hunter's action.
    Action(HunterAction),
    /// A supply bag was called.
    SupplyDrop(SupplyDrop),
    /// A body is collected by the helicopter.
    Collect(Collect),
    /// A player joined or left (`true`: joined).
    Roster {
        /// The player.
        player: u8,
        /// Joined or left.
        joined: bool,
    },
    /// The hunt ended.
    HuntEnd(HuntEnd),
}

/// What kind of line this is, for its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedKind {
    /// A kill.
    Kill,
    /// A death.
    Death,
    /// Extraction.
    Extract,
    /// A call or supply.
    Call,
    /// Someone came or went.
    Roster,
}

/// One line of the feed.
#[derive(Clone, Debug, PartialEq)]
pub struct FeedLine {
    /// The text.
    pub text: String,
    /// Its kind.
    pub kind: FeedKind,
    /// Seconds left.
    pub ttl: f32,
}

/// Names for ids on the wire.
pub struct Names<'a> {
    /// The local player id, if any.
    pub local: Option<u8>,
    /// A player's display name.
    pub player: &'a dyn Fn(u8) -> String,
    /// A species ref's display name.
    pub species: &'a dyn Fn(Ref) -> String,
}

impl Names<'_> {
    fn who(&self, player: u8) -> String {
        if Some(player) == self.local {
            "You".to_owned()
        } else {
            (self.player)(player)
        }
    }
}

/// The in-hunt list of recent events.
#[derive(Clone, Debug, Default)]
pub struct KillFeed {
    lines: Vec<FeedLine>,
}

impl KillFeed {
    /// The lines, oldest first.
    pub fn lines(&self) -> &[FeedLine] {
        &self.lines
    }

    /// Ages the lines and drops the expired.
    pub fn tick(&mut self, dt: f32) {
        for l in &mut self.lines {
            l.ttl -= dt;
        }
        self.lines.retain(|l| l.ttl > 0.0);
    }

    /// Adds a line.
    pub fn push(&mut self, kind: FeedKind, text: String) {
        self.lines.push(FeedLine {
            text,
            kind,
            ttl: LINE_SECONDS,
        });
        if self.lines.len() > MAX_LINES {
            self.lines.remove(0);
        }
    }

    /// Forgets everything (a new hunt).
    pub fn clear(&mut self) {
        self.lines.clear();
    }

    /// Adds the line `event` makes, if it makes one.
    pub fn ingest(&mut self, event: &SessionEvent, names: &Names<'_>) {
        if let Some((kind, text)) = describe(event, names) {
            self.push(kind, text);
        }
    }
}

/// The feed line for `event`.
pub fn describe(event: &SessionEvent, names: &Names<'_>) -> Option<(FeedKind, String)> {
    Some(match event {
        SessionEvent::Kill(k) if k.killer != NO_KILLER => {
            let verb = if k.flags.has(hnet_proto::msg::KillFlags::ASLEEP) {
                "darted"
            } else {
                "killed"
            };
            (
                FeedKind::Kill,
                format!(
                    "{} {verb} {} (+{})",
                    names.who(k.killer),
                    (names.species)(k.species),
                    k.score
                ),
            )
        }
        SessionEvent::Kill(_) => return None,
        SessionEvent::HunterKilled(h) => (
            FeedKind::Death,
            format!("{} was killed by a creature", names.who(h.victim)),
        ),
        SessionEvent::HunterLife(l) => match l.state {
            Life::Evacuating => (
                FeedKind::Extract,
                format!("{} is evacuating", names.who(l.player)),
            ),
            Life::Evacuated => (
                FeedKind::Extract,
                format!("{} was evacuated", names.who(l.player)),
            ),
            // A death is told by `HunterKilled` when a creature did it.
            Life::Dead if l.cause != hnet_proto::msg::LifeCause::Creature => {
                (FeedKind::Death, format!("{} died", names.who(l.player)))
            }
            _ => return None,
        },
        SessionEvent::Call(c) => (
            FeedKind::Call,
            format!(
                "{} called a {}",
                names.who(c.player),
                (names.species)(c.call)
            ),
        ),
        SessionEvent::SupplyDrop(s) => (
            FeedKind::Call,
            format!("{} called a supply drop", names.who(s.player)),
        ),
        SessionEvent::Action(a) if a.action == Action::SupplyPickedUp => (
            FeedKind::Call,
            format!("{} picked up the supply bag", names.who(a.player)),
        ),
        SessionEvent::Action(_) => return None,
        SessionEvent::Collect(_) => (FeedKind::Call, "A body is being collected".to_owned()),
        SessionEvent::Roster { player, joined } => (
            FeedKind::Roster,
            format!(
                "{} {}",
                names.who(*player),
                if *joined { "joined" } else { "left" }
            ),
        ),
        SessionEvent::HuntEnd(_) => return None,
    })
}

/// One row of the scoreboard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoreRow {
    /// The player id.
    pub player: u8,
    /// The name.
    pub name: String,
    /// This hunt's score.
    pub score: u32,
    /// This hunt's trophies.
    pub trophies: u16,
    /// The session's score before this hunt.
    pub session_score: u32,
    /// The life.
    pub life: Life,
    /// Round trip to the host, ms.
    pub ping: u16,
    /// This is the local player.
    pub local: bool,
}

/// The scoreboard from the roster: players in the hunt, best score first
/// (ties by trophies, then id).
pub fn scoreboard(roster: &[PlayerInfo], local: Option<u8>) -> Vec<ScoreRow> {
    let mut rows: Vec<ScoreRow> = roster
        .iter()
        .filter(|p| p.life != Life::None)
        .map(|p| ScoreRow {
            player: p.player,
            name: p.name.clone(),
            score: p.hunt_score,
            trophies: p.hunt_trophies,
            session_score: p.session_score,
            life: p.life,
            ping: p.ping,
            local: Some(p.player) == local,
        })
        .collect();
    rows.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then(b.trophies.cmp(&a.trophies))
            .then(a.player.cmp(&b.player))
    });
    rows
}

/// A finished hunt's results, as the host announced them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HuntResults {
    /// Why the hunt ended.
    pub reason: HuntEndReason,
    /// Its length, ms.
    pub hunt_time_ms: u32,
    /// Players, best first.
    pub rows: Vec<ScoreRow>,
}

impl HuntResults {
    /// The results of `end`, names from `name` and the local player.
    pub fn from_end(end: &HuntEnd, local: Option<u8>, name: &dyn Fn(u8) -> String) -> Self {
        let mut rows: Vec<ScoreRow> = end
            .results
            .iter()
            .map(|r| ScoreRow {
                player: r.player,
                name: name(r.player),
                score: r.score,
                trophies: r.trophies,
                session_score: 0,
                life: Life::None,
                ping: 0,
                local: Some(r.player) == local,
            })
            .collect();
        rows.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then(b.trophies.cmp(&a.trophies))
                .then(a.player.cmp(&b.player))
        });
        Self {
            reason: end.reason,
            hunt_time_ms: end.hunt_time,
            rows,
        }
    }

    /// Why the hunt ended, in words.
    pub fn reason_text(&self) -> &'static str {
        match self.reason {
            HuntEndReason::HostEnded => "The host ended the hunt",
            HuntEndReason::TimeLimit => "Time is up",
            HuntEndReason::NoHunterLeft => "No hunter is left",
        }
    }

    /// The hunt's length as `m:ss`.
    pub fn time_text(&self) -> String {
        let s = self.hunt_time_ms / 1000;
        format!("{}:{:02}", s / 60, s % 60)
    }

    /// The winner's player id: the best score, when it is above zero.
    pub fn winner(&self) -> Option<u8> {
        self.rows.first().filter(|r| r.score > 0).map(|r| r.player)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hnet_proto::msg::{HuntResult, KillFlags, LifeCause};
    use hnet_proto::types::{Heading, Pos, Scale};

    fn names(local: Option<u8>) -> Names<'static> {
        Names {
            local,
            player: &|p| format!("P{p}"),
            species: &|r| format!("S{}", r.0),
        }
    }

    fn kill(killer: u8, flags: KillFlags) -> Kill {
        Kill {
            hunt: 1,
            creature: 3,
            species: Ref(4),
            killer,
            shot: 1,
            weapon: Ref(2),
            flags,
            scale: Scale::from_f32(1.0),
            weight: 100,
            score: 55,
            distance: 0,
            at: Pos::from_units(0.0, 0.0, 0.0),
            time: 0,
        }
    }

    #[test]
    fn a_kill_names_the_killer_and_the_animal() {
        let mut feed = KillFeed::default();
        feed.ingest(
            &SessionEvent::Kill(kill(2, KillFlags::default())),
            &names(None),
        );
        feed.ingest(
            &SessionEvent::Kill(kill(1, KillFlags::default())),
            &names(Some(1)),
        );
        feed.ingest(
            &SessionEvent::Kill(kill(NO_KILLER, KillFlags::default())),
            &names(None),
        );
        let text: Vec<&str> = feed.lines().iter().map(|l| l.text.as_str()).collect();
        assert_eq!(text, ["P2 killed S4 (+55)", "You killed S4 (+55)"]);
    }

    #[test]
    fn lines_expire_and_the_feed_keeps_the_newest() {
        let mut feed = KillFeed::default();
        for i in 0..10 {
            feed.push(FeedKind::Kill, format!("k{i}"));
        }
        assert_eq!(feed.lines().len(), MAX_LINES);
        assert_eq!(feed.lines()[0].text, "k4");
        feed.tick(LINE_SECONDS + 0.1);
        assert!(feed.lines().is_empty());
    }

    #[test]
    fn extraction_and_deaths_are_told_once() {
        let life = |state, cause| {
            SessionEvent::HunterLife(HunterLife {
                hunt: 1,
                player: 3,
                state,
                cause,
                pos: Pos::from_units(0.0, 0.0, 0.0),
                heading: Heading::from_degrees(0.0),
                time: 0,
            })
        };
        let n = names(None);
        let mut feed = KillFeed::default();
        feed.ingest(&life(Life::Evacuating, LifeCause::Survived), &n);
        feed.ingest(&life(Life::Evacuated, LifeCause::Survived), &n);
        feed.ingest(&life(Life::Dead, LifeCause::Creature), &n);
        feed.ingest(&life(Life::Dead, LifeCause::Fell), &n);
        feed.ingest(&life(Life::Alive, LifeCause::None), &n);
        let text: Vec<&str> = feed.lines().iter().map(|l| l.text.as_str()).collect();
        assert_eq!(text, ["P3 is evacuating", "P3 was evacuated", "P3 died"]);
    }

    fn info(player: u8, score: u32, trophies: u16, life: Life) -> PlayerInfo {
        PlayerInfo {
            player,
            name: format!("P{player}"),
            engine: hnet_proto::types::Engine::Classic,
            flags: Default::default(),
            preparing: 255,
            life,
            weapons: Vec::new(),
            equipment: Vec::new(),
            hunt_score: score,
            hunt_trophies: trophies,
            session_score: 0,
            ping: 0,
        }
    }

    #[test]
    fn the_scoreboard_ranks_players_in_the_hunt() {
        let roster = [
            info(0, 10, 1, Life::Alive),
            info(1, 90, 2, Life::Dead),
            info(2, 90, 3, Life::Alive),
            info(3, 500, 9, Life::None),
        ];
        let rows = scoreboard(&roster, Some(0));
        let order: Vec<u8> = rows.iter().map(|r| r.player).collect();
        assert_eq!(order, [2, 1, 0]);
        assert!(rows[2].local);
    }

    #[test]
    fn results_rank_and_name_a_winner() {
        let end = HuntEnd {
            hunt: 1,
            reason: HuntEndReason::NoHunterLeft,
            hunt_time: 125_000,
            results: vec![
                HuntResult {
                    player: 0,
                    score: 0,
                    trophies: 0,
                },
                HuntResult {
                    player: 4,
                    score: 70,
                    trophies: 1,
                },
            ],
        };
        let r = HuntResults::from_end(&end, Some(0), &|p| format!("P{p}"));
        assert_eq!(r.winner(), Some(4));
        assert_eq!(r.time_text(), "2:05");
        assert_eq!(r.reason_text(), "No hunter is left");
        assert!(r.rows[1].local);
        let none = HuntResults::from_end(
            &HuntEnd {
                results: vec![HuntResult {
                    player: 0,
                    score: 0,
                    trophies: 0,
                }],
                ..end
            },
            None,
            &|p| format!("P{p}"),
        );
        assert_eq!(none.winner(), None);
    }
}

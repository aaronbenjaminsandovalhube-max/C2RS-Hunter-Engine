//! The host's player controls: mute, kick and ban.
//!
//! [`Moderation`] holds the panel's state (open, which row, a pending
//! confirmation) and decides what a request does; kicking and banning ask twice
//! so a stray key or tap does nothing. The hnet host does the rest.

use hnet::clock::Clock;
use hnet::socket::DatagramSocket;

use crate::host::HostAdapter;
use crate::Error;

/// What the host asks of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModAction {
    /// Mute the player's chat, or let it speak again.
    ToggleMute(u8),
    /// Remove the player.
    Kick(u8),
    /// Remove the player and refuse its address for the rest of the session.
    Ban(u8),
}

/// The panel's state.
#[derive(Debug, Default, Clone)]
pub struct Moderation {
    /// The panel is showing.
    pub open: bool,
    row: usize,
    pending: Option<ModAction>,
}

impl Moderation {
    /// Opens or closes the panel.
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.pending = None;
    }

    /// The highlighted row among `rows` players, kept in range.
    pub fn row(&self, rows: usize) -> usize {
        self.row.min(rows.saturating_sub(1))
    }

    /// Moves the highlight by `delta` among `rows` players, wrapping.
    pub fn select(&mut self, delta: i32, rows: usize) {
        self.pending = None;
        if rows == 0 {
            self.row = 0;
            return;
        }
        self.row = (self.row(rows) as i32 + delta).rem_euclid(rows as i32) as usize;
    }

    /// Highlights row `row` (a tap).
    pub fn set_row(&mut self, row: usize) {
        if row != self.row {
            self.pending = None;
        }
        self.row = row;
    }

    /// The kick or ban waiting for its second request.
    pub fn pending(&self) -> Option<ModAction> {
        self.pending
    }

    /// A request: a mute goes through at once, a kick or ban the second time it is asked.
    pub fn request(&mut self, action: ModAction) -> Option<ModAction> {
        match action {
            ModAction::ToggleMute(_) => {
                self.pending = None;
                Some(action)
            }
            _ if self.pending == Some(action) => {
                self.pending = None;
                Some(action)
            }
            _ => {
                self.pending = Some(action);
                None
            }
        }
    }
}

impl<S: DatagramSocket, C: Clock> HostAdapter<S, C> {
    /// Removes `player`; with `ban`, refuses its address for the rest of the session.
    pub fn kick(&mut self, player: u8, ban: bool) -> Result<(), Error> {
        self.session_mut()
            .kick(player, ban)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Whether `player`'s chat is muted.
    pub fn is_muted(&self, player: u8) -> bool {
        self.session().is_muted(player)
    }

    /// Carries out `action`, returning the line to tell the host.
    pub fn moderate(&mut self, action: ModAction, name: &str) -> Result<String, Error> {
        match action {
            ModAction::ToggleMute(p) => {
                let muted = !self.is_muted(p);
                self.mute(p, muted)?;
                Ok(format!(
                    "{name} {}",
                    if muted { "muted" } else { "unmuted" }
                ))
            }
            ModAction::Kick(p) => self.kick(p, false).map(|()| format!("{name} kicked")),
            ModAction::Ban(p) => self.kick(p, true).map(|()| format!("{name} banned")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::tests::{connect_virtual_hunter, pump_host_and_clients, test_id_table};
    use crate::host::HostAdapterConfig;
    use crate::hunter::HunterState;
    use crate::sim::{SimClock, VirtualNet};
    use crate::synthetic::{SyntheticBase, SYNTHETIC_SPECIES};
    use hnet_proto::types::{Engine, Reason, Ref};

    #[test]
    fn kicks_and_bans_ask_twice_and_mutes_do_not() {
        let mut m = Moderation::default();
        assert_eq!(m.request(ModAction::Kick(3)), None);
        assert_eq!(m.pending(), Some(ModAction::Kick(3)));
        assert_eq!(m.request(ModAction::Kick(3)), Some(ModAction::Kick(3)));
        assert_eq!(m.request(ModAction::Kick(3)), None, "asks again");
        assert_eq!(
            m.request(ModAction::Ban(3)),
            None,
            "another action restarts it"
        );
        m.select(1, 4);
        assert_eq!(m.pending(), None, "moving the highlight cancels");
        assert_eq!(
            m.request(ModAction::ToggleMute(2)),
            Some(ModAction::ToggleMute(2))
        );
    }

    #[test]
    fn the_highlight_wraps_and_stays_in_range() {
        let mut m = Moderation::default();
        m.select(-1, 3);
        assert_eq!(m.row(3), 2);
        m.select(1, 3);
        assert_eq!(m.row(3), 0);
        m.set_row(9);
        assert_eq!(m.row(2), 1, "a shrunken list keeps the row valid");
        m.select(1, 0);
        assert_eq!(m.row(0), 0);
    }

    struct Rig {
        clock: SimClock,
        net: VirtualNet,
        host: HostAdapter<crate::sim::VirtualSocket, SimClock>,
        base: SyntheticBase,
        host_addr: std::net::SocketAddr,
        w_ref: Ref,
    }

    fn rig(port: u16) -> Rig {
        let clock = SimClock::new();
        let net = VirtualNet::new();
        let host_addr: std::net::SocketAddr = format!("127.0.0.1:{port}").parse().expect("addr");
        let host_sock = net.bind(host_addr).expect("bind host");
        let base = SyntheticBase::new().expect("synthetic base");
        let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
        let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);
        let cfg = HostAdapterConfig::classic("Mod", "Host", "0.11.0", [6u8; 32], ids);
        let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
        host.set_ground(Box::new(base.terrain.clone()));
        Rig {
            clock,
            net,
            host,
            base,
            host_addr,
            w_ref,
        }
    }

    fn join(
        r: &Rig,
        port: u16,
        name: &str,
    ) -> crate::hunter::HunterClient<crate::sim::VirtualSocket, SimClock> {
        let a = format!("127.0.0.1:{port}").parse().expect("addr");
        connect_virtual_hunter(
            &r.net,
            &r.clock,
            r.host_addr,
            a,
            name,
            Engine::Classic,
            "c2",
            [6u8; 32],
        )
    }

    fn pump(
        r: &mut Rig,
        c: &mut crate::hunter::HunterClient<crate::sim::VirtualSocket, SimClock>,
        herd: &mut c2_core::dino::Herd,
        n: usize,
    ) {
        let ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();
        pump_host_and_clients(
            &mut r.host,
            &mut [(c, herd)],
            &mut r.base.hunt,
            &r.base.area,
            &r.base.terrain,
            &ids,
            &[r.w_ref],
            &r.clock,
            n,
        );
    }

    #[test]
    fn a_kicked_client_is_removed_and_a_banned_one_cannot_return() {
        let mut r = rig(29250);
        let mut herd = c2_core::dino::Herd::default();
        let mut a = join(&r, 40250, "Kicked");
        pump(&mut r, &mut a, &mut herd, 40);
        assert_eq!(*a.state(), HunterState::Lobby);
        let p = a.player().expect("player");
        let line = r.host.moderate(ModAction::Kick(p), "Kicked").expect("kick");
        assert_eq!(line, "Kicked kicked");
        pump(&mut r, &mut a, &mut herd, 20);
        assert!(
            matches!(a.state(), HunterState::Ended(Reason::Kicked, _)),
            "{:?}",
            a.state()
        );

        // A kick leaves the door open; a ban closes it.
        let mut b = join(&r, 40251, "Banned");
        pump(&mut r, &mut b, &mut herd, 40);
        assert_eq!(*b.state(), HunterState::Lobby);
        let pb = b.player().expect("player");
        r.host.moderate(ModAction::Ban(pb), "Banned").expect("ban");
        pump(&mut r, &mut b, &mut herd, 20);
        assert!(
            matches!(b.state(), HunterState::Ended(Reason::Banned, _)),
            "{:?}",
            b.state()
        );
        let mut again = join(&r, 40253, "Banned");
        pump(&mut r, &mut again, &mut herd, 60);
        assert_ne!(
            *again.state(),
            HunterState::Lobby,
            "the banned address is refused"
        );
        assert!(r.host.kick(99, false).is_err(), "no such player");
    }

    #[test]
    fn a_muted_player_chat_reaches_no_one() {
        let mut r = rig(29251);
        let mut herd = c2_core::dino::Herd::default();
        let mut a = join(&r, 40252, "Talker");
        pump(&mut r, &mut a, &mut herd, 40);
        let p = a.player().expect("player");
        assert_eq!(
            r.host.moderate(ModAction::ToggleMute(p), "Talker").unwrap(),
            "Talker muted"
        );
        assert!(r.host.is_muted(p));
        a.chat("hello").expect("chat");
        let outs = {
            let ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();
            pump_host_and_clients(
                &mut r.host,
                &mut [(&mut a, &mut herd)],
                &mut r.base.hunt,
                &r.base.area,
                &r.base.terrain,
                &ids,
                &[r.w_ref],
                &r.clock,
                20,
            )
        };
        assert!(
            outs.iter().all(|o| o.chat.is_empty()),
            "the host sees no line"
        );
        assert_eq!(
            r.host.moderate(ModAction::ToggleMute(p), "Talker").unwrap(),
            "Talker unmuted"
        );
    }
}

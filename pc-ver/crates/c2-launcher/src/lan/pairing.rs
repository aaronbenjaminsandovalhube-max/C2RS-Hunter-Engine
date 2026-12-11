//! Who may download. A device pairs by proving it knows the 4-digit code the
//! launcher is showing, without sending it (`c2_formats::net::lan::pake`),
//! and both ends come away with a key. The launcher keeps each device's key,
//! so its file is as private as a password. Wrong codes are counted per
//! device and kept on disk: the fifth blocks the device until someone removes
//! the block by hand, closes pairing and retires the code, since a blocked
//! device can come back under another address.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use c2_formats::net::lan::auth::{same, Side, Tag};
use c2_formats::net::lan::pake::{Agreed, Pairing, Share};
use c2_formats::net::lan::{ClientId, ErrorCode, Key, CODE_LEN, MAX_NAME};
use serde::{Deserialize, Serialize};

/// How long a code is shown.
pub const CODE_LIFETIME: Duration = Duration::from_secs(5 * 60);
/// Wrong codes from one device before it is blocked.
pub const DEVICE_TRIES: u8 = 5;
/// Wrong codes, from anyone, before a code is retired. A device that changes
/// its address and name between tries stays under [`DEVICE_TRIES`], so this
/// is what limits it: 10 guesses in 10000 each time someone starts pairing.
pub const CODE_TRIES: u8 = 10;
/// Devices remembered as paired, and as having failed; the oldest go first.
const MAX_PAIRED: usize = 32;
const MAX_FAILURES: usize = 128;

/// A paired device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    id: String,
    /// What pairing agreed on. Empty for a device paired by a launcher that
    /// kept something else: it has to pair again.
    #[serde(default)]
    key: String,
}

/// A blocked device: matched by address or by its own ID.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Blocked {
    pub name: String,
    pub address: IpAddr,
    id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Failure {
    /// An address, or `id:` and a device's ID.
    who: String,
    count: u8,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Saved {
    paired: Vec<Device>,
    blocked: Vec<Blocked>,
    failures: Vec<Failure>,
}

struct Open {
    code: [u8; CODE_LEN],
    until: Instant,
    wrong: u8,
}

/// A device half way through pairing: it has sent its share and has this long
/// to show that it used the code.
pub struct Attempt {
    client: ClientId,
    name: String,
    /// The code it is an attempt at.
    code: [u8; CODE_LEN],
    agreed: Agreed,
}

/// What last happened to pairing, for the person at the launcher.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Paired(String),
    Blocked(String),
    /// [`CODE_TRIES`] wrong codes.
    TooManyTries,
}

/// A refusal and, for a wrong code, the tries the device has left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    pub code: ErrorCode,
    pub attempts_left: u8,
}

impl From<ErrorCode> for Refusal {
    fn from(code: ErrorCode) -> Self {
        Self {
            code,
            attempts_left: 0,
        }
    }
}

pub struct Gate {
    file: PathBuf,
    saved: Saved,
    open: Option<Open>,
    /// The code last shown, never shown twice running.
    last: Option<[u8; CODE_LEN]>,
    event: Option<Event>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Key> {
    let mut out = Key::default();
    if text.len() != 2 * out.len() || !text.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

pub(super) fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut out = [0; N];
    getrandom::fill(&mut out).map_err(|e| format!("no random numbers: {e}"))?;
    Ok(out)
}

/// Four digits, each of the 10000 codes equally likely.
fn random_code() -> Result<[u8; CODE_LEN], String> {
    loop {
        let n = u32::from_le_bytes(random()?);
        if n < u32::MAX - u32::MAX % 10_000 {
            let digits = format!("{:04}", n % 10_000);
            if let Ok(code) = digits.as_bytes().try_into() {
                return Ok(code);
            }
        }
    }
}

/// A device's name as it is shown: no control characters, and never empty.
fn clean_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > MAX_NAME {
            break;
        }
        out.push(c);
    }
    match out.trim() {
        "" => "Unnamed device".into(),
        n => n.into(),
    }
}

impl Gate {
    /// The devices in `file`; none if there is no file. A file that cannot be
    /// read is an error and is left as it is.
    pub fn load(file: &Path) -> Result<Self, String> {
        let broken = |e: String| {
            format!(
                "The list of paired and blocked devices could not be read, so sharing is off. \
                 Correct or delete {}.\n{e}",
                file.display()
            )
        };
        let saved = match std::fs::read_to_string(file) {
            Ok(text) => toml::from_str(&text).map_err(|e| broken(e.to_string()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Saved::default(),
            Err(e) => return Err(broken(e.to_string())),
        };
        Ok(Self {
            file: file.to_path_buf(),
            saved,
            open: None,
            last: None,
            event: None,
        })
    }

    fn store(&self) -> Result<(), String> {
        let text = toml::to_string_pretty(&self.saved).map_err(|e| e.to_string())?;
        crate::safe_file::replace_private(&self.file, text.as_bytes())
            .map_err(|e| format!("{}: {e}", self.file.display()))
    }

    /// Starts pairing with a new code.
    pub fn open(&mut self, now: Instant) -> Result<(), String> {
        let code = loop {
            let code = random_code()?;
            if Some(code) != self.last {
                break code;
            }
        };
        self.last = Some(code);
        self.event = None;
        self.open = Some(Open {
            code,
            until: now + CODE_LIFETIME,
            wrong: 0,
        });
        Ok(())
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    /// The code to show and how long it has left, while pairing is open.
    pub fn showing(&self, now: Instant) -> Option<(String, Duration)> {
        let open = self.open.as_ref().filter(|o| now < o.until)?;
        Some((
            String::from_utf8_lossy(&open.code).into_owned(),
            open.until - now,
        ))
    }

    pub fn event(&self) -> Option<&Event> {
        self.event.as_ref()
    }

    pub fn paired(&self) -> &[Device] {
        &self.saved.paired
    }

    pub fn blocked(&self) -> &[Blocked] {
        &self.saved.blocked
    }

    fn is_blocked(&self, address: IpAddr, id: &str) -> bool {
        self.saved
            .blocked
            .iter()
            .any(|b| b.address == address || b.id == id)
    }

    /// The first half of pairing: a device sends its share and gets the
    /// launcher's. Nothing in it says whether the device used the right code.
    pub fn start_pairing(
        &mut self,
        now: Instant,
        address: IpAddr,
        client: ClientId,
        name: &str,
        share: &Share,
    ) -> Result<(Attempt, Share), Refusal> {
        if self.is_blocked(address, &hex(&client)) {
            return Err(ErrorCode::Banned.into());
        }
        let code = self.open_code(now)?;
        let random = random().map_err(|_| ErrorCode::Failed)?;
        let mine =
            Pairing::start(Side::Launcher, code, &client, &random).ok_or(ErrorCode::Failed)?;
        let answer = mine.share();
        let agreed = mine
            .finish(share, &client, name)
            .ok_or(ErrorCode::Malformed)?;
        let attempt = Attempt {
            client,
            name: clean_name(name),
            code,
            agreed,
        };
        Ok((attempt, answer))
    }

    /// The second half: `confirm` shows whether the device used the code. On
    /// success it is paired, and the answer shows it the launcher did too.
    pub fn confirm_pairing(
        &mut self,
        now: Instant,
        address: IpAddr,
        attempt: Attempt,
        confirm: &Tag,
    ) -> Result<Tag, Refusal> {
        let id = hex(&attempt.client);
        if self.is_blocked(address, &id) {
            return Err(ErrorCode::Banned.into());
        }
        // The code may have expired, been used or been replaced since.
        if self.open_code(now)? != attempt.code {
            return Err(ErrorCode::PairingClosed.into());
        }
        let name = attempt.name;
        if !same(confirm, &attempt.agreed.device_confirm) {
            let worn_out = self.open.as_mut().is_some_and(|o| {
                o.wrong += 1;
                o.wrong >= CODE_TRIES
            });
            return Err(self.wrong_code(address, id, name, worn_out));
        }
        let before = self.saved.clone();
        self.forget_failures(address, &id);
        self.saved.paired.retain(|d| d.id != id);
        self.saved.paired.push(Device {
            name: name.clone(),
            id,
            key: hex(&attempt.agreed.key),
        });
        let excess = self.saved.paired.len().saturating_sub(MAX_PAIRED);
        self.saved.paired.drain(..excess);
        if self.store().is_err() {
            self.saved = before;
            return Err(ErrorCode::Failed.into());
        }
        // A code pairs one device.
        self.open = None;
        self.event = Some(Event::Paired(name));
        Ok(attempt.agreed.launcher_confirm)
    }

    /// The code being shown. An expired code is no code: nothing to guess,
    /// nothing to count.
    fn open_code(&mut self, now: Instant) -> Result<[u8; CODE_LEN], ErrorCode> {
        match &self.open {
            Some(o) if now < o.until => Ok(o.code),
            _ => {
                self.open = None;
                Err(ErrorCode::PairingClosed)
            }
        }
    }

    fn wrong_code(&mut self, address: IpAddr, id: String, name: String, worn_out: bool) -> Refusal {
        let count = [address.to_string(), format!("id:{id}")]
            .into_iter()
            .map(|who| self.count_failure(who))
            .max()
            .unwrap_or(DEVICE_TRIES);
        let blocked = count >= DEVICE_TRIES;
        if blocked {
            self.saved.paired.retain(|d| d.id != id);
            self.saved.blocked.push(Blocked {
                name: name.clone(),
                address,
                id,
            });
            self.open = None;
            self.event = Some(Event::Blocked(name));
        } else if worn_out {
            self.open = None;
            self.event = Some(Event::TooManyTries);
        }
        // A count that cannot be kept would be forgotten at the next start:
        // stop pairing rather than hand out free tries.
        if self.store().is_err() {
            self.open = None;
        }
        if blocked {
            ErrorCode::Banned.into()
        } else {
            Refusal {
                code: ErrorCode::WrongCode,
                attempts_left: DEVICE_TRIES - count,
            }
        }
    }

    fn count_failure(&mut self, who: String) -> u8 {
        let list = &mut self.saved.failures;
        if let Some(f) = list.iter_mut().find(|f| f.who == who) {
            f.count = f.count.saturating_add(1);
            return f.count;
        }
        if list.len() >= MAX_FAILURES {
            list.remove(0);
        }
        list.push(Failure { who, count: 1 });
        1
    }

    fn forget_failures(&mut self, address: IpAddr, id: &str) {
        let (address, id) = (address.to_string(), format!("id:{id}"));
        self.saved
            .failures
            .retain(|f| f.who != address && f.who != id);
    }

    /// The key a paired device at `address` has to prove it holds.
    pub fn key_for(&self, address: IpAddr, client: &ClientId) -> Result<Key, ErrorCode> {
        let id = hex(client);
        if self.is_blocked(address, &id) {
            return Err(ErrorCode::Banned);
        }
        self.saved
            .paired
            .iter()
            .find(|d| d.id == id)
            .and_then(|d| unhex(&d.key))
            .ok_or(ErrorCode::Unauthorized)
    }

    /// Removes paired device number `index`: it has to pair again.
    pub fn forget(&mut self, index: usize) -> Result<(), String> {
        if index < self.saved.paired.len() {
            self.saved.paired.remove(index);
            self.store()?;
        }
        Ok(())
    }

    /// Lifts block number `index`, with the device's count of wrong codes.
    pub fn unblock(&mut self, index: usize) -> Result<(), String> {
        if index < self.saved.blocked.len() {
            let b = self.saved.blocked.remove(index);
            self.forget_failures(b.address, &b.id);
            self.event = None;
            self.store()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::*;
    use crate::safe_file::tests::Temp;

    fn address(n: u8) -> IpAddr {
        IpAddr::from([10, 0, 0, n])
    }

    fn gate(t: &Temp) -> Gate {
        Gate::load(&t.file()).expect("load")
    }

    /// Opens pairing; the code shown.
    fn open(g: &mut Gate, now: Instant) -> [u8; 4] {
        g.open(now).expect("open");
        let (code, _) = g.showing(now).expect("showing");
        code.as_bytes().try_into().expect("four digits")
    }

    /// A device pairing with `code`: both halves, as the server runs them.
    impl Gate {
        fn pair(
            &mut self,
            now: Instant,
            address: IpAddr,
            client: ClientId,
            name: &str,
            code: [u8; 4],
        ) -> Result<Key, Refusal> {
            let device = Pairing::start(Side::Device, code, &client, &random().expect("random"))
                .expect("start");
            let share = device.share();
            let (attempt, theirs) = self.start_pairing(now, address, client, name, &share)?;
            let agreed = device.finish(&theirs, &client, name).expect("finish");
            let confirm = self.confirm_pairing(now, address, attempt, &agreed.device_confirm)?;
            assert_eq!(confirm, agreed.launcher_confirm);
            Ok(agreed.key)
        }
    }

    fn other(code: [u8; 4]) -> [u8; 4] {
        let mut c = code;
        c[0] = if c[0] == b'9' { b'0' } else { c[0] + 1 };
        c
    }

    #[test]
    fn the_code_pairs_one_device_and_both_get_the_same_key() {
        let t = Temp::new("pair");
        let mut g = gate(&t);
        let now = Instant::now();
        let code = open(&mut g, now);
        assert!(code.iter().all(u8::is_ascii_digit));
        let key = g
            .pair(now, address(1), [1; 16], "My 3DS", code)
            .expect("pairs");
        assert_eq!(g.key_for(address(1), &[1; 16]), Ok(key));
        // The address may change; the key is what counts.
        assert_eq!(g.key_for(address(9), &[1; 16]), Ok(key));
        assert_eq!(
            g.key_for(address(1), &[2; 16]),
            Err(ErrorCode::Unauthorized)
        );
        assert_eq!(
            g.pair(now, address(2), [2; 16], "Another", code),
            Err(ErrorCode::PairingClosed.into())
        );
        // It is remembered, in a file only this user can read.
        assert!(std::fs::read_to_string(t.file())
            .expect("read")
            .contains("My 3DS"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(t.file()).expect("meta").permissions();
            assert_eq!(mode.mode() & 0o777, 0o600);
        }
        let mut g = gate(&t);
        assert_eq!(g.key_for(address(1), &[1; 16]), Ok(key));
        g.forget(0).expect("forget");
        for g in [&g, &gate(&t)] {
            assert_eq!(
                g.key_for(address(1), &[1; 16]),
                Err(ErrorCode::Unauthorized)
            );
        }
    }

    #[test]
    fn an_attempt_is_only_good_for_the_code_it_was_made_with() {
        let t = Temp::new("stale-attempt");
        let mut g = gate(&t);
        let now = Instant::now();
        let code = open(&mut g, now);
        let device = Pairing::start(Side::Device, code, &[1; 16], &[7; 64]).expect("start");
        let share = device.share();
        let (attempt, theirs) = g
            .start_pairing(now, address(1), [1; 16], "x", &share)
            .expect("starts");
        let agreed = device.finish(&theirs, &[1; 16], "x").expect("finish");
        // A new code is shown before the device answers.
        open(&mut g, now);
        assert_eq!(
            g.confirm_pairing(now, address(1), attempt, &agreed.device_confirm),
            Err(ErrorCode::PairingClosed.into())
        );
        assert!(g.paired().is_empty());
    }

    #[test]
    fn a_device_from_before_keys_has_to_pair_again() {
        let t = Temp::new("old-gate");
        let text = format!(
            "[[paired]]\nname = \"Old\"\nid = \"{}\"\ntoken = \"abcd\"\n",
            hex(&[1; 16])
        );
        std::fs::write(t.file(), text).expect("write");
        assert_eq!(
            gate(&t).key_for(address(1), &[1; 16]),
            Err(ErrorCode::Unauthorized)
        );
    }

    #[test]
    fn a_code_expires() {
        let t = Temp::new("expiry");
        let mut g = gate(&t);
        let now = Instant::now();
        let code = open(&mut g, now);
        let late = now + CODE_LIFETIME;
        assert!(g.showing(late - Duration::from_secs(1)).is_some());
        assert_eq!(g.showing(late), None);
        for _ in 0..20 {
            assert_eq!(
                g.pair(late, address(1), [1; 16], "x", code),
                Err(ErrorCode::PairingClosed.into())
            );
        }
        assert!(g.blocked().is_empty());
    }

    #[test]
    fn five_wrong_codes_block_for_good_and_retire_the_code() {
        let t = Temp::new("ban");
        let mut g = gate(&t);
        let now = Instant::now();
        let code = open(&mut g, now);
        for left in (1..DEVICE_TRIES).rev() {
            assert_eq!(
                g.pair(now, address(1), [1; 16], "Guesser", other(code)),
                Err(Refusal {
                    code: ErrorCode::WrongCode,
                    attempts_left: left
                })
            );
        }
        assert_eq!(
            g.pair(now, address(1), [1; 16], "Guesser", other(code)),
            Err(ErrorCode::Banned.into())
        );
        assert_eq!(g.showing(now), None, "pairing closes");
        assert_eq!(g.event(), Some(&Event::Blocked("Guesser".into())));
        // The next code is a new one, and the old one is worth nothing.
        let next = open(&mut g, now);
        assert_ne!(next, code);
        // Blocked under a new address, or a new ID at the old address.
        for (a, id) in [(1, [1; 16]), (7, [1; 16]), (1, [7; 16])] {
            assert_eq!(
                g.pair(now, address(a), id, "Guesser", next),
                Err(ErrorCode::Banned.into())
            );
        }
        // Still so after a restart, and a month later.
        let mut g = gate(&t);
        let later = now + Duration::from_secs(30 * 24 * 3600);
        let code = open(&mut g, later);
        assert_eq!(
            g.pair(later, address(1), [1; 16], "Guesser", code),
            Err(ErrorCode::Banned.into())
        );
        assert_eq!(g.blocked().len(), 1);
        // Until lifted by hand.
        g.unblock(0).expect("unblock");
        assert!(gate(&t).blocked().is_empty());
        assert!(g.pair(later, address(1), [1; 16], "Guesser", code).is_ok());
    }

    #[test]
    fn tries_are_counted_across_codes_and_restarts() {
        let t = Temp::new("count");
        let now = Instant::now();
        for left in (1..DEVICE_TRIES).rev() {
            let mut g = gate(&t);
            let code = open(&mut g, now);
            let refused = g.pair(now, address(1), [1; 16], "x", other(code));
            assert_eq!(refused.map_err(|r| r.attempts_left), Err(left));
        }
        let mut g = gate(&t);
        let code = open(&mut g, now);
        assert_eq!(
            g.pair(now, address(1), [1; 16], "x", other(code)),
            Err(ErrorCode::Banned.into())
        );
    }

    #[test]
    fn changing_address_and_id_does_not_buy_more_guesses() {
        let t = Temp::new("hop");
        let mut g = gate(&t);
        let now = Instant::now();
        let code = open(&mut g, now);
        for n in 0..CODE_TRIES {
            assert!(g.pair(now, address(n), [n; 16], "x", other(code)).is_err());
        }
        assert_eq!(g.showing(now), None);
        assert_eq!(g.event(), Some(&Event::TooManyTries));
        assert_eq!(
            g.pair(now, address(99), [99; 16], "x", code),
            Err(ErrorCode::PairingClosed.into())
        );
    }

    #[test]
    fn a_blocked_device_loses_its_pairing() {
        let t = Temp::new("lose");
        let mut g = gate(&t);
        let now = Instant::now();
        let code = open(&mut g, now);
        g.pair(now, address(1), [1; 16], "x", code).expect("pairs");
        let code = open(&mut g, now);
        for _ in 0..DEVICE_TRIES {
            let _ = g.pair(now, address(1), [1; 16], "x", other(code));
        }
        assert_eq!(g.key_for(address(1), &[1; 16]), Err(ErrorCode::Banned));
        assert!(g.paired().is_empty());
    }

    #[test]
    fn a_broken_file_turns_nobody_loose() {
        let t = Temp::new("broken-gate");
        for text in ["[[blocked", "blocked = 3", "unheard_of = true"] {
            std::fs::write(t.file(), text).expect("write");
            assert!(Gate::load(&t.file()).is_err(), "{text}");
            assert_eq!(std::fs::read_to_string(t.file()).expect("kept"), text);
        }
    }

    #[test]
    fn names_are_shown_clean_and_short() {
        assert_eq!(clean_name("a\u{1b}[2Jb\n"), "a[2Jb");
        assert_eq!(clean_name("  "), "Unnamed device");
        assert!(clean_name(&"é".repeat(40)).len() <= MAX_NAME);
    }
}

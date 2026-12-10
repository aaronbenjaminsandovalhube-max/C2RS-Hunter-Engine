//! Who may download. A device pairs by sending the 4-digit code the launcher
//! is showing and gets a random token; the launcher keeps only the token's
//! hash. Wrong codes are counted per device and kept on disk: the fifth
//! blocks the device until someone removes the block by hand, closes pairing
//! and retires the code, since a blocked device can come back under another
//! address.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use c2_formats::net::lan::{ClientId, ErrorCode, Token, CODE_LEN, MAX_NAME};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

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
    /// SHA-256 of its token.
    token: String,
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

fn token_hash(token: &Token) -> String {
    hex(&Sha256::digest(token))
}

fn random<const N: usize>() -> Result<[u8; N], String> {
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
        crate::safe_file::replace(&self.file, text.as_bytes())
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

    /// A device sends a code.
    pub fn pair(
        &mut self,
        now: Instant,
        address: IpAddr,
        client: ClientId,
        name: &str,
        code: [u8; CODE_LEN],
    ) -> Result<Token, Refusal> {
        let id = hex(&client);
        if self.is_blocked(address, &id) {
            return Err(ErrorCode::Banned.into());
        }
        // An expired code is no code: nothing to guess, nothing to count.
        let Some(open) = self.open.as_mut().filter(|o| now < o.until) else {
            self.open = None;
            return Err(ErrorCode::PairingClosed.into());
        };
        let name = clean_name(name);
        if open.code != code {
            open.wrong += 1;
            let worn_out = open.wrong >= CODE_TRIES;
            return Err(self.wrong_code(address, id, name, worn_out));
        }
        let token: Token = random().map_err(|_| ErrorCode::Failed)?;
        let before = self.saved.clone();
        self.forget_failures(address, &id);
        self.saved.paired.retain(|d| d.id != id);
        self.saved.paired.push(Device {
            name: name.clone(),
            id,
            token: token_hash(&token),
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
        Ok(token)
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

    /// Whether a request carrying `token` from `address` may be answered.
    pub fn check(&self, address: IpAddr, token: &Token) -> Result<(), ErrorCode> {
        let hash = token_hash(token);
        let device = self.saved.paired.iter().find(|d| d.token == hash);
        if self.is_blocked(address, device.map_or("", |d| &d.id)) {
            return Err(ErrorCode::Banned);
        }
        device.map(|_| ()).ok_or(ErrorCode::Unauthorized)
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

    fn other(code: [u8; 4]) -> [u8; 4] {
        let mut c = code;
        c[0] = if c[0] == b'9' { b'0' } else { c[0] + 1 };
        c
    }

    #[test]
    fn the_code_pairs_one_device_and_the_token_is_not_stored() {
        let t = Temp::new("pair");
        let mut g = gate(&t);
        let now = Instant::now();
        let code = open(&mut g, now);
        assert!(code.iter().all(u8::is_ascii_digit));
        let token = g
            .pair(now, address(1), [1; 16], "My 3DS", code)
            .expect("pairs");
        assert_eq!(g.check(address(1), &token), Ok(()));
        // The address may change; the token is what counts.
        assert_eq!(g.check(address(9), &token), Ok(()));
        assert_eq!(g.check(address(1), &[0; 32]), Err(ErrorCode::Unauthorized));
        assert_eq!(
            g.pair(now, address(2), [2; 16], "Another", code),
            Err(ErrorCode::PairingClosed.into())
        );
        // It is remembered, by the hash only.
        let text = std::fs::read_to_string(t.file()).expect("read");
        assert!(text.contains("My 3DS") && !text.contains(&hex(&token)));
        let mut g = gate(&t);
        assert_eq!(g.check(address(1), &token), Ok(()));
        g.forget(0).expect("forget");
        assert_eq!(g.check(address(1), &token), Err(ErrorCode::Unauthorized));
        assert_eq!(
            gate(&t).check(address(1), &token),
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
        let token = g.pair(now, address(1), [1; 16], "x", code).expect("pairs");
        let code = open(&mut g, now);
        for _ in 0..DEVICE_TRIES {
            let _ = g.pair(now, address(1), [1; 16], "x", other(code));
        }
        assert_eq!(g.check(address(1), &token), Err(ErrorCode::Banned));
        assert_eq!(g.check(address(2), &token), Err(ErrorCode::Unauthorized));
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

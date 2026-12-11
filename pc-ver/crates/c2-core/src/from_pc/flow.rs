//! The screens: no pack, find the PC, pair, choose a build, install it (or
//! update the app itself, `flow/app.rs`).

use alloc::{boxed::Box, format, string::String, vec::Vec};

use c2_formats::net::lan::pake::RANDOM_LEN;
use c2_formats::net::lan::{Client, ErrorCode, Nonce, PackageKind, CODE_LEN, MAX_REPLY};
use c2_formats::net::PROTOCOL_VERSION;

use super::pairing::{Address, Pairing};
use super::remote::{self, mb, Build, Credentials, Fail, MAX_FILES};
use super::target::{join, Target};
use super::view::{Act, View};
use super::{Found, Platform, RunningApp};

mod app;
mod transfer;

/// Another game the app could play instead.
#[derive(Debug, Clone)]
pub struct Other {
    pub label: String,
    /// What the app knows it by.
    pub id: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub target: Target,
    /// What the launcher calls this device.
    pub device: &'static str,
    /// Where the pairing is kept, from the card's root.
    pub pairing_file: String,
    /// The first screen: why the player is here.
    pub heading: String,
    pub detail: Vec<String>,
    /// "Play something else" is offered if there is anything.
    pub others: Vec<Other>,
    /// The running app, if the PC's app for this install can replace it.
    pub app: Option<RunningApp>,
    /// The app cannot open a downloaded game without being started again.
    pub restart_to_play: bool,
}

/// A build now on the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub title: String,
    /// The install's folder, from the card's root (empty on Android).
    pub folder: String,
    /// The folder's own name, as the PC had it.
    pub name: String,
    /// A 3DS pack's file, from the card's root.
    pub pack: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Back,
    /// The system wants the app gone.
    Closed,
    /// Play this one of [`Config::others`] instead.
    Other(String),
    Installed(Installed),
    /// The app was replaced: close it.
    Updated,
}

const BACK: &str = "Back";
const RETRY: &str = "Try again";
const OTHER: &str = "Play something else";
const PAIR_AGAIN: &str = "Pair again";
const NO_RANDOM: &str = "This device could not make a secure random number.";

/// Waits for the player to press a button; `None` for Back, or when the app
/// is closing.
fn choose<P: Platform>(p: &mut P, view: &mut View) -> Option<usize> {
    while !p.closing() {
        match p.frame(view).and_then(|input| view.steer(input)) {
            Some(Act::Chose(i)) => return Some(i),
            Some(Act::Back) => return None,
            None => {}
        }
    }
    None
}

/// A message and some buttons; the chosen one's label.
fn ask<P: Platform>(p: &mut P, title: &str, lines: &[String], buttons: &[&str]) -> Option<String> {
    let mut view = View::new(title);
    view.lines = lines.to_vec();
    for b in buttons {
        view = view.button(*b);
    }
    choose(p, &mut view).map(|i| view.items[i].label.clone())
}

/// Shows the flow until the player leaves it or a build is installed.
pub fn run<P: Platform>(p: &mut P, config: &Config) -> Outcome {
    // On Android there is nowhere to go back to: leaving closes the app.
    let (connect, leave) = match config.target {
        Target::Android => ("Get from PC", "Close"),
        _ => ("Connect to PC", "Go back"),
    };
    loop {
        let mut view = View::new(config.heading.as_str());
        view.lines = config.detail.clone();
        view = view.button(connect);
        if !config.others.is_empty() {
            view = view.button(OTHER);
        }
        view = view.button(leave);
        let chosen = choose(p, &mut view).map(|i| view.items[i].label.clone());
        match chosen.as_deref() {
            Some(label) if label == connect => {
                if let Some(done) = from_pc(p, config) {
                    return done;
                }
            }
            Some(OTHER) => {
                let mut view = View::new(OTHER);
                for o in &config.others {
                    view = view.button(o.label.as_str());
                }
                view = view.button(BACK);
                if let Some(other) = choose(p, &mut view).and_then(|i| config.others.get(i)) {
                    return Outcome::Other(other.id.clone());
                }
            }
            _ => {
                return if p.closing() {
                    Outcome::Closed
                } else {
                    Outcome::Back
                }
            }
        }
        if p.closing() {
            return Outcome::Closed;
        }
    }
}

/// From choosing a PC to an installed build or app; `None` if the player
/// backs out.
fn from_pc<P: Platform>(p: &mut P, config: &Config) -> Option<Outcome> {
    let mut random = [0; 16];
    if !p.random(&mut random) {
        ask(p, "Not connected", &[NO_RANDOM.into()], &[BACK]);
        return None;
    }
    let mut pairing = Pairing::load(p.card(), &config.pairing_file, |id| {
        for (to, from) in id.iter_mut().zip(random) {
            *to = from;
        }
    });
    while !p.closing() {
        let at = pick_pc(p, pairing.address)?;
        if let Some(done) = with_pc(p, config, &mut pairing, at) {
            return Some(done);
        }
    }
    None
}

/// Searches the network, with typing an address as the other way.
fn pick_pc<P: Platform>(p: &mut P, last: Option<Address>) -> Option<Address> {
    const AGAIN: &str = "Search again";
    const TYPE: &str = "Type the address";
    loop {
        p.working(&View::new("Looking for your PC..."));
        let found: Vec<Found> = p.discover();
        if p.closing() {
            return None;
        }
        let mut view = View::new("Choose your PC");
        if found.is_empty() {
            view = view
                .line("No PC found.")
                .line("In the launcher: Settings > Send games to consoles > Share on my network.");
        }
        let mut addresses = Vec::new();
        for f in &found {
            view = view.button(format!("{} ({})", f.name, f.address.short()));
            addresses.push(f.address);
        }
        if let Some(a) = last.filter(|a| !addresses.contains(a)) {
            view = view.button(format!("Last used: {}", a.short()));
            addresses.push(a);
        }
        view = view.button(AGAIN).button(TYPE).button(BACK);
        let i = choose(p, &mut view)?;
        if let Some(&a) = addresses.get(i) {
            return Some(a);
        }
        match view.items[i].label.as_str() {
            AGAIN => {}
            TYPE => {
                if let Some(a) = type_address(p, last) {
                    return Some(a);
                }
            }
            _ => return None,
        }
    }
}

const DELETE: &str = "Delete";
const CLEAR: &str = "Clear";

fn type_address<P: Platform>(p: &mut P, last: Option<Address>) -> Option<Address> {
    const CONNECT_NOW: &str = "Connect";
    let mut text = last.map(|a| a.short()).unwrap_or_default();
    let mut focus = 0;
    loop {
        let mut view = View::new("The PC's address")
            .line("The launcher shows it under \"Share on my network\".")
            .keypad(&[
                "1", "2", "3", "4", "5", "6", "7", "8", "9", ".", "0", DELETE,
            ])
            .item(CONNECT_NOW, Address::parse(&text).is_some())
            .button(CLEAR)
            .button(BACK);
        view.entry = Some(text.clone());
        view.focus = focus;
        let i = choose(p, &mut view)?;
        focus = i;
        match view.items[i].label.as_str() {
            CONNECT_NOW => return Address::parse(&text),
            DELETE => {
                text.pop();
            }
            CLEAR => text.clear(),
            BACK => return None,
            key => {
                if text.len() < 21 {
                    text.push_str(key);
                }
            }
        }
    }
}

fn type_code<P: Platform>(p: &mut P, message: &str) -> Option<[u8; CODE_LEN]> {
    const PAIR: &str = "Pair";
    let mut text = String::new();
    let mut focus = 0;
    loop {
        let mut view = View::new("Enter the code")
            .line("On the PC, press \"Pair a console\" and type the 4 digits it shows.");
        if !message.is_empty() {
            view = view.line(message);
        }
        view = view
            .keypad(&[
                "1", "2", "3", "4", "5", "6", "7", "8", "9", CLEAR, "0", DELETE,
            ])
            .item(PAIR, text.len() == CODE_LEN)
            .button(BACK);
        view.entry = Some(format!("{text:_<4}"));
        view.focus = focus;
        let i = choose(p, &mut view)?;
        focus = i;
        match view.items[i].label.as_str() {
            PAIR => return text.as_bytes().try_into().ok(),
            DELETE => {
                text.pop();
            }
            CLEAR => text.clear(),
            BACK => return None,
            key => {
                if text.len() < CODE_LEN {
                    text.push_str(key);
                }
                // On to "Pair" with the last digit.
                if text.len() == CODE_LEN {
                    focus = view.keys;
                }
            }
        }
    }
}

/// One new connection and what is asked over it.
fn connected<P: Platform, T>(
    p: &mut P,
    at: Address,
    waiting: &str,
    ask: impl FnOnce(&mut P, &mut Client<P::Link>) -> Result<T, Fail>,
) -> Result<T, Fail> {
    let view = View::new(waiting).line(at.short());
    p.working(&view);
    let result = p.connect(at).map_err(|_| Fail::Lost).and_then(|link| {
        let mut buf = Box::new([0; MAX_REPLY]);
        let mut client = Client::new(link, &mut buf);
        ask(p, &mut client)
    });
    // A read the player cancelled looks like a lost connection.
    match result {
        Err(_) if !p.working(&view) => Err(Fail::Cancelled),
        r => r,
    }
}

/// A new connection to a PC that has proved it is the paired one.
fn signed_in<P: Platform, T>(
    p: &mut P,
    at: Address,
    who: Credentials,
    waiting: &str,
    ask: impl FnOnce(&mut P, &mut Client<P::Link>) -> Result<T, Fail>,
) -> Result<T, Fail> {
    let nonce = nonce(p)?;
    connected(p, at, waiting, |p, c| {
        c.authenticate(who.client, &who.key, nonce)?;
        ask(p, c)
    })
}

fn nonce<P: Platform>(p: &mut P) -> Result<Nonce, Fail> {
    let mut nonce = Nonce::default();
    if p.random(&mut nonce) {
        Ok(nonce)
    } else {
        Err(Fail::Unusable(NO_RANDOM.into()))
    }
}

/// Pairs if need be, then lists and installs. `None`: choose a PC again.
fn with_pc<P: Platform>(
    p: &mut P,
    config: &Config,
    pairing: &mut Pairing,
    at: Address,
) -> Option<Outcome> {
    let mut note = String::new();
    while !p.closing() {
        let Some(key) = pairing.key else {
            let code = type_code(p, &note)?;
            let (client_id, name) = (pairing.client, config.device);
            let mut random = [0; RANDOM_LEN];
            if !p.random(&mut random) {
                ask(p, "Not paired", &[NO_RANDOM.into()], &[BACK]);
                return None;
            }
            let paired = connected(p, at, "Pairing...", |_, c| {
                Ok(c.pair(client_id, name, code, &random)?)
            });
            match paired {
                Ok(key) => {
                    pairing.key = Some(key);
                    pairing.address = Some(at);
                    remember(p, config, pairing);
                    note.clear();
                }
                Err(Fail::Refused {
                    code: ErrorCode::WrongCode,
                    attempts_left,
                }) => note = format!("Wrong code. Tries left: {attempts_left}."),
                Err(e @ Fail::Refused { .. }) => {
                    ask(p, "Not paired", &[e.text()], &[BACK]);
                    return None;
                }
                Err(e) => {
                    if ask(p, "Not paired", &[e.text()], &[RETRY, BACK]).as_deref() != Some(RETRY) {
                        return None;
                    }
                }
            }
            continue;
        };
        let who = Credentials {
            client: pairing.client,
            key,
        };
        let kind = config.target.kind();
        let wanted =
            |b: &Build| b.kind == kind || config.app.as_ref().is_some_and(|a| a.offered(b));
        let listed = signed_in(p, at, who, "Asking the PC...", |_, c| {
            remote::builds(c, &wanted)
        });
        let builds = match listed {
            Ok(builds) => builds,
            Err(Fail::Refused {
                code: ErrorCode::Unauthorized,
                ..
            }) => {
                pairing.key = None;
                note = "This device has to pair again.".into();
                continue;
            }
            // Another PC, or this one after the device paired elsewhere. A
            // new pairing needs the code that PC is showing.
            Err(e @ Fail::Unproven) => {
                if ask(p, "Not your PC?", &[e.text()], &[PAIR_AGAIN, BACK]).as_deref()
                    != Some(PAIR_AGAIN)
                {
                    return None;
                }
                pairing.key = None;
                note.clear();
                continue;
            }
            Err(e) => {
                if ask(p, "No list", &[e.text()], &[RETRY, BACK]).as_deref() != Some(RETRY) {
                    return None;
                }
                continue;
            }
        };
        if pairing.address != Some(at) {
            pairing.address = Some(at);
            remember(p, config, pairing);
        }
        match pick_build(p, config, &builds)? {
            None => {}
            Some(build) if build.kind == PackageKind::ConsoleApp => {
                let updated = config
                    .app
                    .as_ref()
                    .is_some_and(|a| app::update(p, a, who, at, &build));
                if updated {
                    return Some(Outcome::Updated);
                }
            }
            Some(build) => {
                if let Some(done) = install(p, config, who, at, &build) {
                    return Some(Outcome::Installed(done));
                }
            }
        }
    }
    None
}

fn remember<P: Platform>(p: &mut P, config: &Config, pairing: &Pairing) {
    if let Err(e) = pairing.save(p.card(), &config.pairing_file) {
        ask(
            p,
            "Pairing not saved",
            &[e, "You will have to pair again next time.".into()],
            &["OK"],
        );
    }
}

/// `Some(None)`: list again. `None`: back.
fn pick_build<P: Platform>(p: &mut P, config: &Config, builds: &[Build]) -> Option<Option<Build>> {
    const REFRESH: &str = "Refresh";
    let mut view = View::new("Choose a game");
    if let Some(running) = &config.app {
        view = view.line(format!("This app: version {}.", running.version));
        if !builds.iter().any(|b| running.offered(b)) {
            view = view.line("The PC has no app for this install (build it again to send one).");
        }
    }
    if builds.is_empty() {
        view = view.line("The PC has nothing for this device. Build it in the launcher first.");
    }
    // The app first, then the games.
    let mut listed: Vec<&Build> = builds.iter().collect();
    listed.sort_by_key(|b| b.kind != PackageKind::ConsoleApp);
    for b in &listed {
        if let (PackageKind::ConsoleApp, Some(running)) = (b.kind, &config.app) {
            view = view.button(app::label(running, b));
            continue;
        }
        let refused = config.target.refuses(b);
        let installed = config.target.installed(p.card(), b);
        let mark = match refused {
            Some(why) => format!(" - {why}"),
            None if installed => " - installed".into(),
            None => String::new(),
        };
        view = view.item(
            format!("{} ({}){mark}", b.title, mb(b.bytes)),
            refused.is_none(),
        );
    }
    view = view.button(REFRESH).button(BACK);
    let i = choose(p, &mut view)?;
    match listed.get(i) {
        Some(&b) => Some(Some(b.clone())),
        None if view.items[i].label == REFRESH => Some(None),
        None => None,
    }
}

/// Shows why a download stopped; `true` to try again.
fn stopped<P: Platform>(p: &mut P, e: &Fail) -> bool {
    let mut lines = alloc::vec![e.text()];
    if matches!(e, Fail::Cancelled | Fail::Lost) {
        lines.push("What arrived is kept; trying again continues from there.".into());
    }
    let title = if *e == Fail::Cancelled {
        "Stopped"
    } else {
        "Not installed"
    };
    // Trying again cannot help when the list itself is stale.
    let again = !matches!(e, Fail::Refused { .. } | Fail::Unproven);
    let buttons: &[&str] = if again { &[RETRY, BACK] } else { &[BACK] };
    ask(p, title, &lines, buttons).as_deref() == Some(RETRY)
}

fn place(config: &Config, build: &Build) -> String {
    match &config.target {
        Target::Android => "the app's game folder".into(),
        t => format!("{}/", t.base(build)),
    }
}

/// Confirms, downloads and installs; `None` goes back to the list.
fn install<P: Platform>(
    p: &mut P,
    config: &Config,
    who: Credentials,
    at: Address,
    build: &Build,
) -> Option<Installed> {
    const DOWNLOAD: &str = "Download";
    let mut lines = alloc::vec![
        format!("Size: {}", mb(build.bytes)),
        format!("To: {}", place(config, build)),
    ];
    if let Some(free) = p.card().free() {
        lines.push(format!("Free on the card: {}", mb(free)));
    }
    if config.target.installed(p.card(), build) {
        lines.push("This build is already installed.".into());
    }
    if build
        .identity
        .is_some_and(|i| i.protocol != PROTOCOL_VERSION)
    {
        lines.push("Made by another version of the launcher; update both if it fails.".into());
    }
    lines.push("An installed copy is replaced only when the whole download is good.".into());
    lines.push("Saves are kept.".into());
    if ask(p, &build.title, &lines, &[DOWNLOAD, BACK]).as_deref() != Some(DOWNLOAD) {
        return None;
    }
    loop {
        let limit = match config.target {
            Target::N3ds { .. } => 1,
            _ => MAX_FILES,
        };
        match transfer::install(p, &config.target, who, at, build, limit) {
            Ok(pack) => {
                let folder = config.target.base(build);
                let done = Installed {
                    title: build.title.clone(),
                    pack: pack.map(|name| join(&folder, &name)),
                    folder,
                    name: build.folder.clone(),
                };
                let mut lines = alloc::vec![format!("{} is installed.", done.title)];
                if config.restart_to_play {
                    lines.push("Open the app again to play.".into());
                }
                ask(p, "Done", &lines, &["Continue"]);
                return Some(done);
            }
            Err(e) => {
                if !stopped(p, &e) {
                    return None;
                }
            }
        }
    }
}

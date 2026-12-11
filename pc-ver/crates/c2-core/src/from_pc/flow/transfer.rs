//! Getting a build's files from the PC onto the card, with progress, a way to
//! stop, and reconnecting when the network drops.

use alloc::{boxed::Box, format, string::String, vec::Vec};

use c2_formats::net::lan::{Client, ClientError, FileCheck, Link, MAX_REPLY};

use super::super::install::{self, Fetch, Plan, Work};
use super::super::pairing::Address;
use super::super::remote::{self, file_len, mb, Build, Credentials, Fail};
use super::super::target::Target;
use super::super::view::View;
use super::super::{Card, Platform};
use super::{nonce, signed_in};

/// What a download and a hash read at a time: small enough for an Old 3DS.
const CHUNK: usize = 32 << 10;
/// Drops in a row without a byte arriving before giving up.
const TRIES: u32 = 3;
const STOP: &str = "Stop";

/// The progress screen, as the install engine sees it.
struct Screen<'a, P> {
    p: &'a mut P,
    title: &'a str,
}

fn progress_view(title: &str, what: &str, done: u64, total: u64) -> View {
    let mut view = View::new(title).line(what).button(STOP);
    if total > 0 {
        view = view.line(format!("{} of {}", mb(done), mb(total)));
        view.progress = Some((done, total));
    }
    view
}

impl<P: Platform> Work for Screen<'_, P> {
    fn card(&mut self) -> &mut dyn Card {
        self.p.card()
    }

    fn step(&mut self, what: &str, done: u64, total: u64) -> bool {
        self.p
            .working(&progress_view(self.title, what, done, total))
    }
}

/// Lists, downloads, checks and installs `build`; the name of a 3DS pack.
pub(super) fn install<P: Platform>(
    p: &mut P,
    target: &Target,
    who: Credentials,
    at: Address,
    build: &Build,
    limit: usize,
) -> Result<Option<String>, Fail> {
    // The launcher hashes the files before it first lists them.
    let waiting = "The PC is checking the files...";
    let mut files = signed_in(p, at, who, waiting, |p, c| {
        remote::files(c, build, limit, &mut |_| {
            p.working(&View::new(waiting).button(STOP))
        })
    })?;
    if let Target::App(app) = target {
        app.rename_listed(build, &mut files)?;
    }
    let mut buf: Vec<u8> = alloc::vec![0; CHUNK];
    let title = build.title.as_str();
    let plan = install::plan(&mut Screen { p, title }, target, build, &files, &mut buf)?;
    download(&mut Screen { p, title }, at, who, build, &plan, &mut buf)?;
    // No stopping from here: the moves are quick, and finished by `recover`
    // if the power goes.
    p.working(&View::new(title).line("Installing..."));
    install::commit(p.card(), target, build, &plan)?;
    Ok(match target {
        Target::N3ds { .. } => files.first().map(|f| f.path.clone()),
        _ => None,
    })
}

/// How much of a file is already here, hashed so it can be continued.
fn on_card<P: Platform>(
    w: &mut Screen<P>,
    plan: &Plan,
    file: &Fetch,
    (done, total): (u64, u64),
    buf: &mut [u8],
) -> Result<FileCheck, Fail> {
    let part = file.part(&plan.stage);
    let len = file_len(w.card().kind(&part).map_err(Fail::card)?).min(file.size);
    let mut check = FileCheck::new();
    while check.len() < len {
        let n = w
            .card()
            .read_at(&part, check.len(), buf)
            .map_err(Fail::card)?;
        if n == 0 {
            break;
        }
        check.update(&buf[..n.min(buf.len())]);
        if !w.step("Checking what already arrived", done + check.len(), total) {
            return Err(Fail::Cancelled);
        }
    }
    Ok(check)
}

fn download<P: Platform>(
    w: &mut Screen<P>,
    at: Address,
    who: Credentials,
    build: &Build,
    plan: &Plan,
    buf: &mut [u8],
) -> Result<(), Fail> {
    let mut message = Box::new([0; MAX_REPLY]);
    let mut next = 0;
    // Bytes of the files that are finished, those of an earlier try included
    // so the total stays the same when a download is continued.
    let mut done = plan.ready;
    let total = plan.ready + plan.bytes;
    let mut drops = 0;
    let mut damaged = None;
    let mut ready = None;
    while let Some(file) = plan.fetch.get(next) {
        // Read the part first: the launcher does not wait long for a new
        // connection's request.
        let check = match ready.take() {
            Some(c) => c,
            None => on_card(w, plan, file, (done, total), buf)?,
        };
        let before = check.len();
        let link = match w.p.connect(at) {
            Ok(link) => link,
            Err(_) => {
                drops += 1;
                if !w.step("Connecting again...", done + before, total) {
                    return Err(Fail::Cancelled);
                }
                if drops >= TRIES {
                    return Err(Fail::Lost);
                }
                continue;
            }
        };
        let mut client = Client::new(link, &mut message);
        let nonce = nonce(w.p)?;
        if let Err(e) = client.authenticate(who.client, &who.key, nonce) {
            let e = Fail::from(e);
            if !w.step("Connecting again...", done + before, total) {
                return Err(Fail::Cancelled);
            }
            drops += 1;
            if e != Fail::Lost || drops >= TRIES {
                return Err(e);
            }
            ready = Some(check);
            continue;
        }
        let mut check = Some(check);
        // As many files as the connection lasts for.
        while let (Some(have), Some(file)) = (check.take(), plan.fetch.get(next)) {
            let at = (done, total);
            match receive(w, &mut client, build, plan, file, have, at, buf) {
                Ok(()) => {
                    done += file.size;
                    next += 1;
                    drops = 0;
                    if let Some(file) = plan.fetch.get(next) {
                        let have = on_card(w, plan, file, (done, total), buf)?;
                        if have.is_empty() {
                            check = Some(have);
                        } else {
                            ready = Some(have);
                        }
                    }
                }
                Err(Fail::Lost) => {
                    let part = file.part(&plan.stage);
                    let arrived = file_len(w.card().kind(&part).map_err(Fail::card)?);
                    drops = if arrived > before { 1 } else { drops + 1 };
                    if !w.step("Connection lost; trying again...", done + arrived, total) {
                        return Err(Fail::Cancelled);
                    }
                    if drops >= TRIES {
                        return Err(Fail::Lost);
                    }
                }
                // A bad part is deleted; one fresh try.
                Err(e @ Fail::Unusable(_)) if damaged != Some(next) => {
                    damaged = Some(next);
                    if !w.step(&e.text(), done, total) {
                        return Err(Fail::Cancelled);
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}

/// One file, from where `have` ends, into its place in the download folder.
#[allow(clippy::too_many_arguments)] // the parts of one transfer
fn receive<P: Platform, L: Link>(
    w: &mut Screen<P>,
    client: &mut Client<L>,
    build: &Build,
    plan: &Plan,
    file: &Fetch,
    have: FileCheck,
    (done, total): (u64, u64),
    buf: &mut [u8],
) -> Result<(), Fail> {
    const WHAT: &str = "Downloading";
    let part = file.part(&plan.stage);
    let resume = !have.is_empty();
    let stopped = |w: &mut Screen<P>, e: Fail| {
        // A read the player cancelled looks like a lost connection.
        if w.step(WHAT, done, total) {
            e
        } else {
            Fail::Cancelled
        }
    };
    let started = client.download(build.id, file.number, file.size, file.sha256, have);
    let mut download = match started {
        Ok(d) => d,
        Err(e) => return Err(stopped(w, e.into())),
    };
    w.card().create(&part, resume).map_err(Fail::card)?;
    let mut filled = 0;
    let result = loop {
        let n = match download.read(&mut buf[filled..]) {
            Ok(n) => n,
            Err(e) => break Err(Fail::from(e)),
        };
        filled += n;
        if n == 0 || filled == buf.len() {
            if let Err(e) = w.card().write(&buf[..filled]) {
                filled = 0;
                break Err(Fail::Card(e));
            }
            filled = 0;
        }
        if n == 0 {
            break Ok(());
        }
        if !w.step(WHAT, done + download.received(), total) {
            break Err(Fail::Cancelled);
        }
    };
    // Keep what arrived, whatever happened next.
    let flushed = if filled > 0 {
        w.card().write(&buf[..filled])
    } else {
        Ok(())
    };
    let closed = w.card().close().and(flushed).map_err(Fail::card);
    match result {
        Ok(()) => closed?,
        Err(Fail::Lost) => return Err(stopped(w, Fail::Lost)),
        Err(e) => return Err(e),
    }
    match download.finish() {
        Ok(()) => {}
        Err(e @ ClientError::HashMismatch) => {
            w.card().remove(&part).map_err(Fail::card)?;
            return Err(e.into());
        }
        Err(e) => return Err(e.into()),
    }
    let arrived = file.ready(&plan.stage);
    let card = w.card();
    card.remove(&arrived).map_err(Fail::card)?;
    card.rename(&part, &arrived).map_err(Fail::card)
}

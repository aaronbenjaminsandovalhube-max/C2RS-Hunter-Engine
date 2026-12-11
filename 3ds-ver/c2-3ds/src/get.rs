//! Getting a pack, or a newer app, from the PC launcher over Wi-Fi: the shared screens
//! (`c2_core::from_pc`) on the bottom screen's text console, with the D-Pad,
//! A and B, or touch. The console's text is the one thing that can be drawn
//! without a pack.

use std::cell::Cell;
use std::io::Read;
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
use std::os::fd::FromRawFd;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use c2_core::from_pc::{
    self, wrap, Address, Card, Config, Found, Input, Other, Outcome, Platform, PollLink,
    RunningApp, StdCard, Target, View, KEY_COLUMNS,
};
use c2_formats::net::app::{AppForm, STAMP_3DS};
use c2_formats::net::lan::DISCOVERY_PORT;
use ctru::prelude::*;
use ctru::services::soc::Soc;

use crate::pack_info::{PACK_OLDEST, PACK_VERSION};

const SD: &str = "sdmc:/";
/// Shared by every install of the app, so a console pairs once.
const PAIRING_FILE: &str = "3ds/c2rs-link.txt";
/// The bottom screen's text console, in 8-pixel characters.
const COLUMNS: usize = 40;
const ROWS: usize = 30;
const KEY_WIDTH: usize = 12;

/// The app's folder, from the card's root.
fn app_folder() -> String {
    crate::dir().trim_start_matches(SD).to_string()
}

fn new_model() -> bool {
    let mut yes = false;
    // A failed call leaves it an Old 3DS.
    let _ = unsafe { ctru_sys::APT_CheckNew3DS(&mut yes) };
    yes
}

fn target() -> Target {
    Target::N3ds {
        dir: app_folder(),
        new_model: new_model(),
        oldest: PACK_OLDEST,
        newest: PACK_VERSION,
    }
}

/// This app, for updating it: the `.3dsx` it was started from, or the
/// installed title. `None` if it was sent over the network (`3dslink`).
fn running_app() -> Option<RunningApp> {
    let folder = app_folder();
    let name = folder.rsplit('/').next().unwrap_or("");
    let started = std::env::args().next().unwrap_or_default();
    if started.to_ascii_lowercase().ends_with(".3dsx") {
        let path = started.replace('\\', "/");
        let path = path
            .strip_prefix("sdmc:")
            .unwrap_or(&path)
            .strip_prefix('/')?;
        let (dir, file) = path.rsplit_once('/')?;
        return Some(RunningApp::from_file(
            AppForm::Threedsx,
            STAMP_3DS,
            name,
            dir,
            file,
        ));
    }
    if unsafe { ctru_sys::envIsHomebrew() } {
        return None;
    }
    let mut title = 0;
    let rc = unsafe { ctru_sys::APT_GetProgramID(&mut title) };
    (rc >= 0).then(|| RunningApp::title(STAMP_3DS, name, &folder, title))
}

/// This version started and drew its menu: an update to it is done.
pub fn confirm() {
    if let Some(app) = running_app() {
        from_pc::confirm(&mut StdCard::new(SD, free_space), &app);
    }
}

/// Installs the `.cia` at `path` over this title. The system keeps the
/// installed title until the new one is complete, so a failure or a power cut
/// leaves the app as it was.
fn install_cia(path: &Path) -> Result<(), String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut piece = vec![0; 32 << 10];
    let failed = |what: &str, rc: ctru_sys::Result| format!("{what}: error 0x{:08X}", rc as u32);
    let rc = unsafe { ctru_sys::amInit() };
    if rc < 0 {
        return Err(failed("no access to installing", rc));
    }
    let mut install = || {
        let mut title = 0;
        let rc = unsafe { ctru_sys::AM_StartCiaInstall(ctru_sys::MEDIATYPE_SD, &mut title) };
        if rc < 0 {
            return Err(failed("could not start", rc));
        }
        let mut at = 0u64;
        let sent = loop {
            let n = match file.read(&mut piece) {
                Ok(0) => break Ok(()),
                Ok(n) => n,
                Err(e) => break Err(e.to_string()),
            };
            let mut wrote = 0;
            let rc = unsafe {
                ctru_sys::FSFILE_Write(
                    title,
                    &mut wrote,
                    at,
                    piece.as_ptr().cast(),
                    n as u32,
                    u32::from(ctru_sys::FS_WRITE_FLUSH),
                )
            };
            if rc < 0 || wrote as usize != n {
                break Err(failed("writing", rc));
            }
            at += n as u64;
        };
        if let Err(e) = sent {
            // Nothing to do if even this fails: the old title is untouched.
            let _ = unsafe { ctru_sys::AM_CancelCIAInstall(title) };
            return Err(e);
        }
        let rc = unsafe { ctru_sys::AM_FinishCiaInstall(title) };
        if rc < 0 {
            return Err(failed("could not finish", rc));
        }
        Ok(())
    };
    // Leaving half way would only waste the download, but let it finish.
    unsafe { ctru_sys::aptSetHomeAllowed(false) };
    let done = install();
    unsafe {
        ctru_sys::aptSetHomeAllowed(true);
        ctru_sys::amExit();
    }
    done
}

fn free_space(_: &Path) -> Option<u64> {
    let mut card = unsafe { std::mem::zeroed::<ctru_sys::FS_ArchiveResource>() };
    let rc = unsafe { ctru_sys::FSUSER_GetSdmcArchiveResource(&mut card) };
    (rc >= 0).then(|| u64::from(card.clusterSize) * u64::from(card.freeClusters))
}

/// Finishes an install that the power or the HOME menu cut short. Call before
/// looking for packs.
pub fn recover() {
    let mut card = StdCard::new(SD, free_space);
    if let Err(e) = from_pc::recover(&mut card, &target()) {
        println!("An unfinished download could not be installed:\n{e}");
    }
    if let Some(app) = running_app() {
        if let Err(e) = from_pc::recover_app(&mut card, &app) {
            println!("An unfinished update could not be finished:\n{e}");
        }
    }
}

/// Which character cells a button covers.
#[derive(Clone, Copy)]
struct Area {
    rows: (usize, usize),
    columns: (usize, usize),
    item: usize,
}

impl Area {
    fn holds(&self, (x, y): (u16, u16)) -> bool {
        let (column, row) = (usize::from(x) / 8, usize::from(y) / 8);
        (self.rows.0..self.rows.1).contains(&row)
            && (self.columns.0..self.columns.1).contains(&column)
    }
}

/// What a wait can be stopped by, shared with the connection.
#[derive(Default)]
struct Stop {
    asked: Cell<bool>,
    closing: Cell<bool>,
    /// The "Stop" button on the screen.
    button: Cell<Option<Area>>,
}

impl Stop {
    /// Reads the buttons: B, or the "Stop" button, or the HOME menu's Close.
    fn poll(&self) -> bool {
        if !self.closing.get() && !unsafe { ctru_sys::aptMainLoop() } {
            self.closing.set(true);
        }
        unsafe { ctru_sys::hidScanInput() };
        let down = unsafe { ctru_sys::hidKeysDown() };
        let mut touch = ctru_sys::touchPosition { px: 0, py: 0 };
        let touched = down & ctru_sys::KEY_TOUCH != 0 && {
            unsafe { ctru_sys::hidTouchRead(&mut touch) };
            self.button
                .get()
                .is_some_and(|a| a.holds((touch.px, touch.py)))
        };
        if down & ctru_sys::KEY_B != 0 || touched {
            self.asked.set(true);
        }
        self.asked.get() || self.closing.get()
    }
}

struct Console3ds<'a> {
    card: StdCard,
    soc: Soc,
    apt: &'a Apt,
    hid: &'a mut Hid,
    gfx: &'a Gfx,
    stop: Rc<Stop>,
    shown: Option<View>,
    areas: Vec<Area>,
    drawn_at: u64,
}

/// A text screen being put together, one console row per line.
#[derive(Default)]
struct Page {
    rows: Vec<String>,
    areas: Vec<Area>,
}

impl Page {
    fn text(&mut self, text: &str) {
        for line in wrap(text, COLUMNS - 2) {
            self.rows.push(format!(" {line}"));
        }
    }

    fn blank(&mut self) {
        self.rows.push(String::new());
    }

    /// The whole screen, ready to print: the focused button is inverted.
    fn paint(view: &View) -> (String, Vec<Area>) {
        const INVERT: &str = "\x1b[7m";
        const PLAIN: &str = "\x1b[0m";
        let mut page = Page::default();
        page.text(&view.title);
        page.blank();
        for line in &view.lines {
            page.text(line);
        }
        if let Some(entry) = &view.entry {
            page.blank();
            page.rows.push(format!("{:^COLUMNS$}", entry));
        }
        if let Some((done, total)) = view.progress {
            let width = COLUMNS - 4;
            let full = (done.min(total) * width as u64 / total.max(1)) as usize;
            page.blank();
            page.rows.push(format!(
                " [{}{}]",
                "#".repeat(full),
                "-".repeat(width - full)
            ));
        }
        page.blank();
        let keys = view.keys.min(view.items.len());
        for (r, row) in view.items[..keys].chunks(KEY_COLUMNS).enumerate() {
            let top = page.rows.len();
            let mut text = String::from("  ");
            for (c, item) in row.iter().enumerate() {
                let i = r * KEY_COLUMNS + c;
                let key = format!("[{:^w$}]", item.label, w = KEY_WIDTH - 4);
                if i == view.focus {
                    text += &format!("{INVERT}{key}{PLAIN}  ");
                } else {
                    text += &format!("{key}  ");
                }
                page.areas.push(Area {
                    rows: (top, top + 2),
                    columns: (2 + c * KEY_WIDTH, 2 + (c + 1) * KEY_WIDTH - 1),
                    item: i,
                });
            }
            page.rows.push(text);
            page.blank();
        }
        // What fits in the rest, two rows a button.
        let room = ROWS.saturating_sub(page.rows.len() + 2) / 2;
        let shown = view.visible(room.max(1));
        if shown.start > keys {
            page.rows.push("   (more above)".into());
        }
        for i in shown.clone() {
            let item = &view.items[i];
            let top = page.rows.len();
            let mark = if i == view.focus { '>' } else { ' ' };
            let label = if item.enabled {
                item.label.clone()
            } else {
                format!("({})", item.label)
            };
            for (n, line) in wrap(&label, COLUMNS - 4).iter().take(2).enumerate() {
                let mark = if n == 0 { mark } else { ' ' };
                if i == view.focus {
                    page.rows.push(format!(" {mark} {INVERT}{line}{PLAIN}"));
                } else {
                    page.rows.push(format!(" {mark} {line}"));
                }
            }
            page.blank();
            page.areas.push(Area {
                rows: (top, page.rows.len()),
                columns: (0, COLUMNS),
                item: i,
            });
        }
        if shown.end < view.items.len() {
            page.rows.push("   (more below)".into());
        }
        // The console scrolls if the last row is ended.
        page.rows.truncate(ROWS);
        (page.rows.join("\n"), page.areas)
    }
}

impl Console3ds<'_> {
    fn draw(&mut self, view: &View) {
        if self.shown.as_ref() == Some(view) {
            return;
        }
        let (text, areas) = Page::paint(view);
        // Clear and home (the console understands ANSI codes).
        print!("\x1b[2J\x1b[1;1H{text}");
        let _ = std::io::Write::flush(&mut std::io::stdout());
        self.stop.button.set(
            areas
                .iter()
                .find(|a| view.items.get(a.item).is_some_and(|i| i.label == "Stop"))
                .copied(),
        );
        self.areas = areas;
        self.shown = Some(view.clone());
        self.drawn_at = crate::ticks();
    }
}

impl Platform for Console3ds<'_> {
    type Link = PollLink<Box<dyn FnMut() -> bool>>;

    fn card(&mut self) -> &mut dyn Card {
        &mut self.card
    }

    fn discover(&mut self) -> Vec<Found> {
        let [a, b, c, _] = self.soc.host_address().octets();
        let to = [
            SocketAddrV4::new(Ipv4Addr::BROADCAST, DISCOVERY_PORT),
            // The home network's own broadcast address, nearly always.
            SocketAddrV4::new(Ipv4Addr::new(a, b, c, 255), DISCOVERY_PORT),
        ];
        from_pc::discover(&to, Duration::from_millis(1500))
    }

    fn connect(&mut self, at: Address) -> Result<Self::Link, String> {
        let stream = tcp(at, &self.stop)?;
        let stop = self.stop.clone();
        PollLink::new(
            stream,
            Box::new(move || !stop.poll()) as Box<dyn FnMut() -> bool>,
        )
    }

    fn random(&mut self, out: &mut [u8]) {
        let filled = unsafe {
            ctru_sys::psInit() >= 0 && {
                let rc = ctru_sys::PS_GenerateRandomBytes(out.as_mut_ptr().cast(), out.len());
                ctru_sys::psExit();
                rc >= 0
            }
        };
        if !filled {
            // The client ID only has to differ between consoles.
            let mut x = crate::ticks() | 1;
            for byte in out {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                *byte = (x >> 32) as u8;
            }
        }
    }

    fn frame(&mut self, view: &View) -> Option<Input> {
        self.stop.asked.set(false);
        self.draw(view);
        self.gfx.wait_for_vblank();
        if !self.apt.main_loop() {
            self.stop.closing.set(true);
            return None;
        }
        self.hid.scan_input();
        let down = self.hid.keys_down();
        if down.contains(KeyPad::TOUCH) {
            let at = self.hid.touch_position();
            return self
                .areas
                .iter()
                .find(|a| a.holds(at))
                .map(|a| Input::Pick(a.item));
        }
        [
            (KeyPad::DPAD_UP | KeyPad::CPAD_UP, Input::Up),
            (KeyPad::DPAD_DOWN | KeyPad::CPAD_DOWN, Input::Down),
            (KeyPad::DPAD_LEFT | KeyPad::CPAD_LEFT, Input::Left),
            (KeyPad::DPAD_RIGHT | KeyPad::CPAD_RIGHT, Input::Right),
            (KeyPad::A, Input::Select),
            (KeyPad::B, Input::Back),
        ]
        .into_iter()
        .find(|(key, _)| down.intersects(*key))
        .map(|(_, input)| input)
    }

    fn working(&mut self, view: &View) -> bool {
        // Printing takes a while on an Old 3DS: a few times a second, or at
        // once when the screen changes to something else.
        let new_screen = self
            .shown
            .as_ref()
            .is_none_or(|s| s.title != view.title || s.lines.first() != view.lines.first());
        if new_screen || crate::ticks() - self.drawn_at > crate::TICKS_PER_SEC as u64 / 4 {
            self.draw(view);
        }
        !self.stop.poll()
    }

    fn closing(&self) -> bool {
        self.stop.closing.get()
    }

    fn install_title(&mut self, path: &str) -> Result<(), String> {
        install_cia(&on_card(path))
    }
}

/// A TCP connection, given up after eight seconds or when the player stops
/// it. `std`'s connect with a timeout waits with `poll`, which reports a
/// hang-up here for a connection that is fine, so this asks `connect` again
/// until it says it is done.
fn tcp(at: Address, stop: &Stop) -> Result<TcpStream, String> {
    let failed = || std::io::Error::last_os_error().to_string();
    let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0) };
    if fd < 0 {
        return Err(failed());
    }
    // Owns the socket from here, so every way out closes it.
    let stream = unsafe { TcpStream::from_raw_fd(fd) };
    stream.set_nonblocking(true).map_err(|e| e.to_string())?;
    let mut to = unsafe { std::mem::zeroed::<libc::sockaddr_in>() };
    to.sin_family = libc::AF_INET as libc::sa_family_t;
    to.sin_port = at.port.to_be();
    to.sin_addr.s_addr = u32::from_ne_bytes(at.ip);
    let started = crate::ticks();
    loop {
        let rc = unsafe {
            libc::connect(
                fd,
                std::ptr::from_ref(&to).cast(),
                std::mem::size_of_val(&to) as libc::socklen_t,
            )
        };
        if rc == 0 {
            return Ok(stream);
        }
        match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::EISCONN) => return Ok(stream),
            Some(libc::EINPROGRESS | libc::EALREADY | libc::EAGAIN) => {}
            _ => return Err(failed()),
        }
        if stop.poll() || crate::ticks() - started > 8 * crate::TICKS_PER_SEC as u64 {
            return Err("no answer".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Runs the screens. `leaving`: the game has been left for them, so a new
/// pack waits for the next start. `Err`: there is no network to use.
pub fn offer(
    heading: &str,
    detail: Vec<String>,
    others: Vec<Other>,
    leaving: bool,
    apt: &Apt,
    hid: &mut Hid,
    gfx: &Gfx,
) -> Result<Outcome, String> {
    let soc = Soc::new().map_err(|e| format!("no network: {e}"))?;
    let config = Config {
        target: target(),
        device: if new_model() { "New 3DS" } else { "3DS" },
        pairing_file: PAIRING_FILE.into(),
        heading: heading.into(),
        detail,
        others,
        app: running_app(),
        restart_to_play: leaving,
    };
    let mut console = Console3ds {
        card: StdCard::new(SD, free_space),
        soc,
        apt,
        hid,
        gfx,
        stop: Rc::default(),
        shown: None,
        areas: Vec::new(),
        drawn_at: 0,
    };
    // Sleep would drop the Wi-Fi in the middle of a download.
    unsafe { ctru_sys::aptSetSleepAllowed(false) };
    let outcome = from_pc::run(&mut console, &config);
    unsafe { ctru_sys::aptSetSleepAllowed(true) };
    print!("\x1b[2J\x1b[1;1H");
    Ok(outcome)
}

/// A path the shared screens gave, as the app opens it.
pub fn on_card(path: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("{SD}{path}"))
}

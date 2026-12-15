//! "Get from PC", for a game or a newer app: the shared screens (`c2_core::from_pc`) on the TV and
//! GamePad, with the buttons or touch, over the card and sockets in
//! `from_pc.h`.

use alloc::{format, rc::Rc, string::String, vec::Vec};
use core::cell::Cell;
use core::ffi::c_void;

use c2_core::from_pc::{
    self, Address, Card, Config, Found, Input, Kind, Link, Other, Outcome, Platform, RunningApp,
    Target, View, KEY_COLUMNS,
};
use c2_formats::net::app::{AppForm, STAMP_WIIU};
use c2_formats::net::lan::auth::Entropy;
use c2_formats::net::lan::{decode_announce, encode_discover, DISCOVERY_PORT, DISCOVER_LEN};

use crate::dhc_look::Theme;
use crate::ui::{self, rect, Canvas, Font, Rect};

extern "C" {
    fn c2_sd_rename(from: *const u8, from_len: usize, to: *const u8, to_len: usize) -> i32;
    fn c2_sd_mkdir(path: *const u8, len: usize) -> i32;
    fn c2_sd_remove(path: *const u8, len: usize) -> i32;
    fn c2_card_drop();
    fn c2_card_kind(path: *const u8, len: usize) -> i64;
    fn c2_card_read(path: *const u8, len: usize, offset: u32, out: *mut u8, size: u32) -> i32;
    fn c2_card_create(path: *const u8, len: usize, append: u32) -> i32;
    fn c2_card_write(data: *const u8, size: u32) -> i32;
    fn c2_card_close() -> i32;
    fn c2_card_list_open(path: *const u8, len: usize) -> i32;
    fn c2_card_list_next(name: *mut u8, capacity: u32) -> i32;
    fn c2_card_free() -> i64;
    fn c2_net_address() -> u32;
    fn c2_net_tcp(ip: u32, port: u16, timeout_ms: u32) -> i32;
    fn c2_net_recv(fd: i32, out: *mut u8, size: u32) -> i32;
    fn c2_net_send(fd: i32, data: *const u8, size: u32) -> i32;
    fn c2_net_close(fd: i32);
    fn c2_net_udp() -> i32;
    fn c2_net_udp_send(fd: i32, ip: u32, port: u16, data: *const u8, size: u32);
    fn c2_net_udp_recv(fd: i32, out: *mut u8, size: u32, from_ip: *mut u32) -> i32;
    fn c2_time_ms() -> u64;
    fn c2_time_ticks() -> u64;
    fn c2_noise(out: *mut u8, size: u32) -> u32;
    fn c2_sleep_ms(ms: u32);
    fn c2_screen_pixels(
        surface: u32,
        pitch: *mut u32,
        width: *mut u32,
        height: *mut u32,
    ) -> *mut u8;
    fn c2_screen_show(drawn: u32);
    fn c2_screen_running() -> u32;
    fn c2_screen_input(x: *mut f32, y: *mut f32) -> u32;
    fn c2_checkpoint(message: *const u8, len: usize);
}

/// Shared by every install, so the console pairs once.
const PAIRING_FILE: &str = "wiiu/c2rs-link.txt";
/// `FS_STATUS_NOT_FOUND`.
const NOT_FOUND: i32 = -6;
const CONNECT_MS: u32 = 8000;
/// The PC hashes a build before it first lists it.
const SILENCE_MS: u64 = 120_000;
const POLL_MS: u64 = 50;
/// A redraw takes both displays' pictures in software.
const REDRAW_MS: u64 = 700;

fn now() -> u64 {
    unsafe { c2_time_ms() }
}

/// The SD card, by paths from its root.
struct SdCard;

/// A path as the C side takes it.
fn full(path: &str) -> String {
    format!("card:{path}")
}

fn done(what: &str, status: i32) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("{what}: error {status}"))
    }
}

impl Card for SdCard {
    fn kind(&mut self, path: &str) -> Result<Kind, String> {
        let p = full(path);
        match unsafe { c2_card_kind(p.as_ptr(), p.len()) } {
            -1 => Ok(Kind::Nothing),
            -2 => Ok(Kind::Folder),
            n => u64::try_from(n)
                .map(Kind::File)
                .map_err(|_| format!("{path}: cannot be looked at")),
        }
    }

    fn read_at(&mut self, path: &str, offset: u64, out: &mut [u8]) -> Result<usize, String> {
        let p = full(path);
        let offset = u32::try_from(offset).map_err(|_| format!("{path}: too large"))?;
        let n = unsafe {
            c2_card_read(
                p.as_ptr(),
                p.len(),
                offset,
                out.as_mut_ptr(),
                out.len() as u32,
            )
        };
        usize::try_from(n).map_err(|_| format!("{path}: read error {n}"))
    }

    fn create(&mut self, path: &str, append: bool) -> Result<(), String> {
        let p = full(path);
        done(path, unsafe {
            c2_card_create(p.as_ptr(), p.len(), u32::from(append))
        })
    }

    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        done("writing", unsafe {
            c2_card_write(data.as_ptr(), data.len() as u32)
        })
    }

    fn close(&mut self) -> Result<(), String> {
        done("saving", unsafe { c2_card_close() })
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), String> {
        let (a, b) = (full(from), full(to));
        done(to, unsafe {
            c2_card_drop();
            c2_sd_rename(a.as_ptr(), a.len(), b.as_ptr(), b.len())
        })
    }

    fn remove(&mut self, path: &str) -> Result<(), String> {
        let p = full(path);
        let status = unsafe {
            c2_card_drop();
            c2_sd_remove(p.as_ptr(), p.len())
        };
        if status == NOT_FOUND {
            return Ok(());
        }
        done(path, status)
    }

    fn make_dir(&mut self, path: &str) -> Result<(), String> {
        let ends = path.match_indices('/').map(|(i, _)| i);
        for end in ends.chain([path.len()]) {
            let p = full(&path[..end]);
            done(path, unsafe { c2_sd_mkdir(p.as_ptr(), p.len()) })?;
        }
        Ok(())
    }

    fn list(&mut self, path: &str) -> Result<Vec<(String, bool)>, String> {
        let p = full(path);
        match unsafe { c2_card_list_open(p.as_ptr(), p.len()) } {
            0 => {}
            1 => return Ok(Vec::new()),
            e => return Err(format!("{path}: error {e}")),
        }
        let mut entries = Vec::new();
        let mut name = [0u8; 256];
        loop {
            match unsafe { c2_card_list_next(name.as_mut_ptr(), name.len() as u32) } {
                -1 => return Ok(entries),
                kind @ (0 | 1) => {
                    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                    entries.push((
                        String::from_utf8_lossy(&name[..end]).into_owned(),
                        kind == 1,
                    ));
                }
                e => return Err(format!("{path}: error {e}")),
            }
        }
    }

    fn free(&mut self) -> Option<u64> {
        u64::try_from(unsafe { c2_card_free() }).ok()
    }
}

/// What a wait can be stopped by, shared with the connection.
#[derive(Default)]
struct Stop {
    asked: Cell<bool>,
    closing: Cell<bool>,
    /// The "Stop" button on the screen, in layout units.
    button: Cell<Option<Rect>>,
    polled: Cell<u64>,
}

/// Newly pressed `MENU_*` buttons, and a new touch in layout units.
fn read_input() -> (u32, Option<(f32, f32)>) {
    let (mut x, mut y) = (0.0, 0.0);
    let bits = unsafe { c2_screen_input(&mut x, &mut y) };
    let touch = (bits & 1 << 31 != 0).then(|| (x * ui::WIDTH / 854.0, y * ui::HEIGHT / 480.0));
    (bits, touch)
}

/// `menu.h`'s buttons.
const UP: u32 = 1;
const DOWN: u32 = 2;
const LEFT: u32 = 4;
const RIGHT: u32 = 8;
const A: u32 = 16;
const B: u32 = 32;

impl Stop {
    /// Looks for B, the "Stop" button, or HOME, a few times a second.
    fn poll(&self) -> bool {
        if now().wrapping_sub(self.polled.get()) >= POLL_MS {
            self.polled.set(now());
            if unsafe { c2_screen_running() } == 0 {
                self.closing.set(true);
            }
            let (bits, touch) = read_input();
            let on_button =
                touch.is_some_and(|(x, y)| self.button.get().is_some_and(|b| b.contains(x, y)));
            if bits & B != 0 || on_button {
                self.asked.set(true);
            }
        }
        self.asked.get() || self.closing.get()
    }
}

/// A TCP connection.
struct Socket {
    fd: i32,
    stop: Rc<Stop>,
}

impl Socket {
    /// Tries until bytes move, the player stops it, or the PC goes quiet.
    fn wait(&mut self, mut op: impl FnMut(i32) -> i32) -> Result<usize, ()> {
        let started = now();
        loop {
            match op(self.fd) {
                -1 => {
                    if now().wrapping_sub(started) > SILENCE_MS || self.stop.poll() {
                        return Err(());
                    }
                    unsafe { c2_sleep_ms(2) };
                }
                n => return usize::try_from(n).map_err(|_| ()),
            }
        }
    }
}

impl Link for Socket {
    type Error = ();

    fn read(&mut self, out: &mut [u8]) -> Result<usize, ()> {
        self.wait(|fd| unsafe { c2_net_recv(fd, out.as_mut_ptr(), out.len() as u32) })
    }

    fn write_all(&mut self, mut data: &[u8]) -> Result<(), ()> {
        while !data.is_empty() {
            match self.wait(|fd| unsafe { c2_net_send(fd, data.as_ptr(), data.len() as u32) })? {
                0 => return Err(()),
                n => data = &data[n.min(data.len())..],
            }
        }
        Ok(())
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        unsafe { c2_net_close(self.fd) };
    }
}

/// Where each button is, for touch: its rectangle and its place in the view.
type Buttons = Vec<(Rect, usize)>;

/// Draws `view` on one display (a 1280x720 layout); where the buttons went.
fn draw(canvas: &mut Canvas, font: &Font, view: &View) -> Buttons {
    let theme = Theme::pick(true, 0);
    let mut buttons = Vec::new();
    canvas.fill(rect(0.0, 0.0, ui::WIDTH, ui::HEIGHT), theme.bg);
    canvas.text(font, 60.0, 36.0, 46.0, theme.gold, &view.title);
    canvas.fill(rect(60.0, 96.0, ui::WIDTH - 120.0, 2.0), theme.edge);
    let mut y = 116.0;
    for line in &view.lines {
        y = canvas.paragraph(
            font,
            60.0,
            y,
            ui::WIDTH - 120.0,
            460.0,
            28.0,
            theme.text,
            line,
        ) + 8.0;
    }
    if let Some(entry) = &view.entry {
        let box_ = rect(60.0, y + 4.0, ui::WIDTH - 120.0, 64.0);
        canvas.frame(box_, 2.0, theme.edge);
        canvas.text_centered(font, box_, 46.0, theme.white, entry);
        y += 80.0;
    }
    if let Some((done, total)) = view.progress {
        let bar = rect(60.0, y + 10.0, ui::WIDTH - 120.0, 34.0);
        let part = done.min(total) as f32 / total.max(1) as f32;
        canvas.fill(rect(bar.x, bar.y, bar.w * part, bar.h), theme.gold);
        canvas.frame(bar, 2.0, theme.edge);
        y += 60.0;
    }
    y += 12.0;
    let keys = view.keys.min(view.items.len());
    let mut button = |canvas: &mut Canvas, r: Rect, i: usize| {
        let item = &view.items[i];
        canvas.fill(r, theme.panel);
        let focused = i == view.focus;
        canvas.frame(
            r,
            if focused { 4.0 } else { 1.0 },
            if focused { theme.white } else { theme.edge },
        );
        let color = if item.enabled { theme.white } else { theme.dim };
        canvas.text_centered(font, r, 28.0, color, &item.label);
        buttons.push((r, i));
    };
    // A keypad on the left with its other buttons beside it; else one list.
    let (x, width) = if keys > 0 {
        let rows = keys.div_ceil(KEY_COLUMNS);
        let step = ((ui::HEIGHT - y - 12.0) / rows as f32).min(76.0);
        for i in 0..keys {
            let (column, row) = ((i % KEY_COLUMNS) as f32, (i / KEY_COLUMNS) as f32);
            button(
                canvas,
                rect(220.0 + column * 172.0, y + row * step, 160.0, step - 10.0),
                i,
            );
        }
        (800.0, 360.0)
    } else {
        (140.0, 1000.0)
    };
    let room = ((ui::HEIGHT - y - 8.0) / 64.0).max(1.0) as usize;
    for (row, i) in view.visible(room).enumerate() {
        button(canvas, rect(x, y + row as f32 * 64.0, width, 54.0), i);
    }
    buttons
}

struct WiiU {
    /// Random numbers, stirred on every frame of the screens.
    entropy: Entropy,
    card: SdCard,
    stop: Rc<Stop>,
    font: Font,
    shown: Option<View>,
    buttons: Buttons,
    drawn_at: u64,
}

impl WiiU {
    fn stir(&mut self) {
        let mut noise = [0u8; 256];
        let n = unsafe { c2_noise(noise.as_mut_ptr(), noise.len() as u32) } as usize;
        self.entropy.stir(&noise[..n.min(noise.len())]);
        // The clock alone still counts if the reading did not fit.
        self.entropy.stir(&unsafe { c2_time_ticks() }.to_le_bytes());
    }

    /// Redraws both displays if the view changed; whether it did.
    fn render(&mut self, view: &View) -> bool {
        if self.shown.as_ref() == Some(view) {
            return false;
        }
        for surface in 0..2 {
            let (mut pitch, mut width, mut height) = (0u32, 0u32, 0u32);
            let pixels = unsafe { c2_screen_pixels(surface, &mut pitch, &mut width, &mut height) };
            if pixels.is_null() {
                continue;
            }
            let len = pitch as usize * height as usize * 4;
            let pixels = unsafe { core::slice::from_raw_parts_mut(pixels, len) };
            let mut canvas = Canvas::new(pixels, pitch as usize, width as usize, height as usize);
            self.buttons = draw(&mut canvas, &self.font, view);
        }
        self.stop.button.set(
            self.buttons
                .iter()
                .find(|(_, i)| view.items.get(*i).is_some_and(|i| i.label == "Stop"))
                .map(|(r, _)| *r),
        );
        self.shown = Some(view.clone());
        self.drawn_at = now();
        true
    }
}

impl Platform for WiiU {
    type Link = Socket;

    fn card(&mut self) -> &mut dyn Card {
        &mut self.card
    }

    fn discover(&mut self) -> Vec<Found> {
        let mut found: Vec<Found> = Vec::new();
        let mut ask = [0; DISCOVER_LEN];
        let Some(n) = encode_discover(&mut ask) else {
            return found;
        };
        let own = unsafe { c2_net_address() }.to_be_bytes();
        let udp = unsafe { c2_net_udp() };
        if udp < 0 {
            return found;
        }
        let send = || {
            // Everyone, and the home network's own broadcast address.
            for ip in [[255; 4], [own[0], own[1], own[2], 255]] {
                if ip != [0, 0, 0, 255] {
                    unsafe {
                        c2_net_udp_send(
                            udp,
                            u32::from_be_bytes(ip),
                            DISCOVERY_PORT,
                            ask.as_ptr(),
                            n as u32,
                        )
                    };
                }
            }
        };
        send();
        let started = now();
        let mut again = false;
        let mut reply = [0; 128];
        while now().wrapping_sub(started) < 1500 && found.len() < 8 {
            // Datagrams get lost: ask twice.
            if !again && now().wrapping_sub(started) > 700 {
                again = true;
                send();
            }
            let mut from = 0;
            let len =
                unsafe { c2_net_udp_recv(udp, reply.as_mut_ptr(), reply.len() as u32, &mut from) };
            let Ok(len) = usize::try_from(len) else {
                unsafe { c2_sleep_ms(10) };
                continue;
            };
            let Some(info) = reply.get(..len).and_then(decode_announce) else {
                continue;
            };
            let address = Address {
                ip: from.to_be_bytes(),
                port: info.port,
            };
            if info.port != 0 && !found.iter().any(|f| f.address == address) {
                found.push(Found {
                    address,
                    name: info.name.chars().filter(|c| !c.is_control()).collect(),
                });
            }
        }
        unsafe { c2_net_close(udp) };
        found
    }

    fn connect(&mut self, at: Address) -> Result<Socket, String> {
        let fd = unsafe { c2_net_tcp(u32::from_be_bytes(at.ip), at.port, CONNECT_MS) };
        if fd < 0 {
            return Err("no connection".into());
        }
        Ok(Socket {
            fd,
            stop: self.stop.clone(),
        })
    }

    fn random(&mut self, out: &mut [u8]) -> bool {
        self.stir();
        self.entropy.fill(out);
        true
    }

    fn frame(&mut self, view: &View) -> Option<Input> {
        self.stop.asked.set(false);
        let drawn = self.render(view);
        unsafe { c2_screen_show(u32::from(drawn)) };
        if unsafe { c2_screen_running() } == 0 {
            self.stop.closing.set(true);
            return None;
        }
        let (bits, touch) = read_input();
        self.stir();
        if let Some((x, y)) = touch {
            return self
                .buttons
                .iter()
                .find(|(r, _)| r.contains(x, y))
                .map(|(_, i)| Input::Pick(*i));
        }
        [
            (UP, Input::Up),
            (DOWN, Input::Down),
            (LEFT, Input::Left),
            (RIGHT, Input::Right),
            (A, Input::Select),
            (B, Input::Back),
        ]
        .into_iter()
        .find(|(bit, _)| bits & bit != 0)
        .map(|(_, input)| input)
    }

    fn working(&mut self, view: &View) -> bool {
        let new_screen = self
            .shown
            .as_ref()
            .is_none_or(|s| s.title != view.title || s.lines.first() != view.lines.first());
        if (new_screen || now().wrapping_sub(self.drawn_at) > REDRAW_MS) && self.render(view) {
            unsafe { c2_screen_show(1) };
            self.stir();
        }
        !self.stop.poll()
    }

    fn closing(&self) -> bool {
        self.stop.closing.get()
    }
}

fn target(running: &str) -> Target {
    Target::WiiU {
        running: running.into(),
    }
}

fn log(message: &str) {
    unsafe { c2_checkpoint(message.as_ptr(), message.len()) };
}

/// # Safety
/// `text` must point to `len` readable bytes.
unsafe fn text<'a>(text: *const u8, len: usize) -> &'a str {
    core::str::from_utf8(core::slice::from_raw_parts(text, len)).unwrap_or("")
}

/// This app, for updating it: the file in the install's folder that the
/// launcher wrote, a `.wuhb` (`bundled`) or a `.rpx`. The system does not say
/// which file was started, so a `-previous` copy looks the same.
fn running_app(running: &str, bundled: u32) -> RunningApp {
    let form = if bundled != 0 {
        AppForm::Wuhb
    } else {
        AppForm::Rpx
    };
    RunningApp::from_file(
        form,
        STAMP_WIIU,
        running,
        &format!("wiiu/apps/{running}"),
        &format!("{running}.{}", form.extension()),
    )
}

/// Finishes a download or an app update that stopped while moving into place.
#[no_mangle]
pub extern "C" fn c2_install_recover(running: *const u8, len: usize, bundled: u32) {
    let running = unsafe { text(running, len) };
    if let Err(e) = from_pc::recover(&mut SdCard, &target(running)) {
        log(&format!("Unfinished download: {e}"));
    }
    if let Err(e) = from_pc::recover_app(&mut SdCard, &running_app(running, bundled)) {
        log(&format!("Unfinished app update: {e}"));
    }
    unsafe { c2_card_drop() };
}

/// This version started and drew its menu: an update to it is done.
#[no_mangle]
pub extern "C" fn c2_app_confirm(running: *const u8, len: usize, bundled: u32) {
    let running = unsafe { text(running, len) };
    from_pc::confirm(&mut SdCard, &running_app(running, bundled));
    unsafe { c2_card_drop() };
}

/// Other folders under `wiiu/apps` that hold a game.
fn other_games(card: &mut SdCard, running: &str) -> Vec<Other> {
    let mut games = Vec::new();
    for (name, folder) in card.list("wiiu/apps").unwrap_or_default() {
        if !folder || name.eq_ignore_ascii_case(running) || name.len() > 63 {
            continue;
        }
        let at = format!("wiiu/apps/{name}");
        if !matches!(card.kind(&format!("{at}/FILES.TXT")), Ok(Kind::File(_))) {
            continue;
        }
        let mut info = [0; 2048];
        let n = card
            .read_at(&format!("{at}/INFO.TXT"), 0, &mut info)
            .unwrap_or(0);
        let info = String::from_utf8_lossy(&info[..n]);
        let value = |key: &str| {
            info.lines().find_map(|l| {
                let (k, v) = l.split_once('=')?;
                (k.trim() == key).then(|| v.trim())
            })
        };
        if value("wiiu").is_some() {
            games.push(Other {
                label: value("name").unwrap_or(&name).into(),
                id: name.clone(),
            });
        }
    }
    games
}

/// The screens, either with no game in `running`'s folder (`why`:
/// `c2_install_open`'s answer) or asked for from the menu (`why` 0), after
/// which the app closes. Returns 1 with the folder to open in `out`
/// (nul-terminated), 0 if the app should close. `font` is the system font, for
/// the life of the app.
#[no_mangle]
pub extern "C" fn c2_get_game(
    font: *const c_void,
    font_len: u32,
    running: *const u8,
    running_len: usize,
    bundled: u32,
    why: i32,
    out: *mut u8,
    capacity: u32,
) -> u32 {
    let running = unsafe { text(running, running_len) };
    let font: Option<&'static [u8]> = (!font.is_null() && font_len > 0)
        .then(|| unsafe { core::slice::from_raw_parts(font.cast(), font_len as usize) });
    let from_menu = why == 0;
    let (heading, detail) = match why {
        0 => (
            "Get from your PC",
            alloc::vec![
                "Update this app, or download a game.".into(),
                "Going back closes the app.".into(),
            ],
        ),
        -1 => (
            "No compatible pack found",
            alloc::vec![format!("There is no game in wiiu/apps/{running}.")],
        ),
        _ => (
            "No compatible pack found",
            alloc::vec![format!("The game in wiiu/apps/{running} is incomplete.")],
        ),
    };
    let mut device = WiiU {
        entropy: Entropy::default(),
        card: SdCard,
        stop: Rc::default(),
        font: Font::new(font),
        shown: None,
        buttons: Vec::new(),
        drawn_at: 0,
    };
    let config = Config {
        target: target(running),
        device: "Wii U",
        pairing_file: PAIRING_FILE.into(),
        heading: heading.into(),
        detail,
        others: if from_menu {
            Vec::new()
        } else {
            other_games(&mut device.card, running)
        },
        app: Some(running_app(running, bundled)),
        restart_to_play: from_menu,
    };
    let folder = match from_pc::run(&mut device, &config) {
        Outcome::Installed(done) if !from_menu => done.name,
        Outcome::Other(folder) => folder,
        Outcome::Installed(_) | Outcome::Updated | Outcome::Back | Outcome::Closed => return 0,
    };
    if folder.len() >= capacity as usize {
        log("Install folder name is too long");
        return 0;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(folder.as_ptr(), out, folder.len());
        *out.add(folder.len()) = 0;
    }
    1
}

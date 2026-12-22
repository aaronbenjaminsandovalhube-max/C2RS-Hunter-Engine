//! c2rs for the Nintendo 3DS: opens a pack made by `c2-cook` from
//! `sdmc:/3ds/c2rs/`, then menu -> hunt -> menu.
//!
//! Hunting: the world on the top screen, weapons | map | calls on the
//! bottom. Menu: the picks on the top screen, touch steps on the bottom.

#![feature(alloc_error_hook)]

mod bench;
mod bench_modes;
mod bench_plan;
mod bench_run;
mod benchmark;
mod bodies;
mod budget;
mod classic_end;
mod damaged_screen;
mod debrief;
mod dhc_look;
mod draw2d;
mod draw_log;
mod get;
mod gpu;
mod hunt;
mod indexed;
mod instance_rules;
mod menu;
mod pack_info;
mod perf_ab;
mod rules;
mod save;
mod save_notice;
mod script;
mod settings;
mod shadow;
mod shot;
mod skin_cost;
mod skin_order;
mod sound;
mod stands;
mod ui;
mod world;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use c2_core::dhc::hunt_end::console::Step;
use c2_core::from_pc::{Other, Outcome};
use c2_core::game::GameEvent;
use c2_vfs::{PackBackend, Vfs};
use ctru::console::Console;
use ctru::prelude::*;
use glam::{Mat4, Vec3};

use crate::draw2d::{Canvas, WHITE};
use crate::gpu::Gpu;
use crate::hunt::{Game, PackInfo, Pad, Setup, PACK_OLDEST, PACK_VERSION};
use crate::menu::Menu;
use crate::script::Script;
use crate::ui::{Tap, Ui};
use crate::world::{Poser, World};

/// The app's folder on the SD card: where it was started from
/// (`sdmc:/3ds/<name>/<name>.3dsx`; one put straight in `sdmc:/3ds/` uses
/// `sdmc:/3ds/<name>/` if there is one), or for an installed `.cia` the
/// name the launcher put in it, so installs under different names keep
/// their packs, saves and settings apart; `sdmc:/3ds/c2rs` otherwise.
pub fn dir() -> &'static str {
    static D: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    D.get_or_init(|| {
        std::env::args()
            .next()
            .and_then(|a| from_path(&a))
            .or_else(cia_dir)
            .unwrap_or_else(|| "sdmc:/3ds/c2rs".into())
    })
}

/// The folder for a start path (`sdmc:/3ds/x/x.3dsx`, `/3ds/x/x.3dsx`,
/// `sdmc:/3ds/x.3dsx` with a `sdmc:/3ds/x/` beside it).
fn from_path(start: &str) -> Option<String> {
    let p = start.replace('\\', "/");
    let p = match p.strip_prefix("sdmc:") {
        Some(rest) => rest.to_string(),
        None => p,
    };
    let (d, file) = p.rsplit_once('/')?;
    let d = format!("sdmc:{d}");
    if d.len() > "sdmc:/3ds/".len() && d.starts_with("sdmc:/3ds/") {
        return Some(d);
    }
    // Straight in /3ds/: its own folder, if there.
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let own = format!("sdmc:/3ds/{stem}");
    (d == "sdmc:/3ds" && !stem.is_empty() && std::path::Path::new(&own).is_dir()).then_some(own)
}

/// How [`dir`] decided, for the "no pack" screen.
static DIR_NOTE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// An installed `.cia` has no path to go by: the launcher writes the
/// install name to `name.txt` in its RomFS (a `.3dsx` has none).
fn cia_dir() -> Option<String> {
    let dev = c"romfs";
    let rc = unsafe { ctru_sys::romfsMountSelf(dev.as_ptr()) };
    if rc < 0 {
        let _ = DIR_NOTE.set(format!("no RomFS (0x{rc:08X})"));
        return None;
    }
    let name = std::fs::read_to_string("romfs:/name.txt");
    let _ = unsafe { ctru_sys::romfsUnmount(dev.as_ptr()) };
    let name = match name {
        Ok(n) => n.trim().to_string(),
        Err(e) => {
            let _ = DIR_NOTE.set(format!("RomFS name.txt: {e}"));
            return None;
        }
    };
    let _ = DIR_NOTE.set(format!("RomFS name {name:?}"));
    let safe = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    (!name.is_empty() && name.chars().all(safe)).then(|| format!("sdmc:/3ds/{name}"))
}

fn ticks() -> u64 {
    unsafe { ctru_sys::svcGetSystemTick() }
}

/// ARM11 ticks per second (`SYSCLOCK_ARM11`).
const TICKS_PER_SEC: f64 = 268_111_856.0;

/// Milliseconds for `Hunt::prof`.
fn clock_ms() -> f64 {
    ticks() as f64 / TICKS_PER_SEC * 1000.0
}

/// The hunt's memory plan (`budget.rs`) beside what is on the map: the
/// most picked, secret, ambient and aquatic animals it allows.
fn plan_line(game: &hunt::Game) -> String {
    let p = &game.plan;
    if !p.planned {
        return format!("plan: none, {} animals", game.hunt.herd.chars.len());
    }
    format!(
        "plan: dinos {} secret {} ambient {} aquatic {}; {} animals",
        p.huntables_max(),
        p.secrets(),
        p.ambients_max,
        p.aquatic.iter().map(|a| a.1).sum::<usize>(),
        game.hunt.herd.chars.len()
    )
}

/// The last frame's tick count and each part's mean / worst ms per tick
/// (`c2_core::prof::SECTIONS`, by initial).
fn tick_line(game: &hunt::Game) -> String {
    let p = &game.hunt.prof;
    let parts: Vec<String> = c2_core::prof::SECTIONS
        .iter()
        .zip(p.mean.iter().zip(&p.worst))
        .map(|(n, (m, w))| format!("{}{m:.1}/{w:.0}", &n[..1]))
        .collect();
    format!(
        "{}t {} fp {:x}/{:x}",
        game.ticks_last,
        parts.join(" "),
        FPSCR_BOOT.load(std::sync::atomic::Ordering::Relaxed) >> 22,
        fpscr() >> 22
    )
}

/// The packs in [`dir`], or why the folder can't be read.
fn find_packs() -> Result<Vec<PathBuf>, std::io::Error> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("c2pk"))
        })
        .collect();
    v.sort();
    Ok(v)
}

fn pack_name(pack: &Path) -> String {
    pack.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

enum Chosen {
    Pack(PathBuf),
    /// The last row: get one from the PC.
    FromPc,
    Quit,
}

/// With several packs (say `c2rs.c2pk` and `modded.c2pk`), asks which one
/// to play: D-Pad and A on the bottom screen's text console.
fn choose_pack(packs: &[PathBuf], apt: &Apt, hid: &mut Hid, gfx: &Gfx) -> Chosen {
    if let [only] = packs {
        return Chosen::Pack(only.clone());
    }
    let rows = packs.len() + 1;
    let mut at = 0usize;
    let mut drawn = None;
    while apt.main_loop() {
        if drawn != Some(at) {
            // Clear and home (the console understands ANSI codes).
            print!("\x1b[2J\x1b[1;1H");
            println!("c2rs for 3DS\n\nWhich game? (in {}/)\n", dir());
            for (i, p) in packs.iter().enumerate() {
                let mark = if i == at { '>' } else { ' ' };
                println!(" {mark} {}", pack_name(p));
            }
            let mark = if at == packs.len() { '>' } else { ' ' };
            println!("\n {mark} Get from your PC (packs, updates)...");
            println!("\nD-Pad to choose, A to play, START to quit.");
            let start = std::env::args().next().unwrap_or_else(|| "none".into());
            println!("\n(started as {start})");
            drawn = Some(at);
        }
        hid.scan_input();
        let down = hid.keys_down();
        if down.contains(KeyPad::DPAD_UP) {
            at = (at + rows - 1) % rows;
        } else if down.contains(KeyPad::DPAD_DOWN) {
            at = (at + 1) % rows;
        } else if down.contains(KeyPad::A) {
            return packs.get(at).cloned().map_or(Chosen::FromPc, Chosen::Pack);
        } else if down.contains(KeyPad::START) {
            return Chosen::Quit;
        }
        gfx.wait_for_vblank();
    }
    Chosen::Quit
}

fn wait_for_start(apt: &Apt, hid: &mut Hid, gfx: &Gfx) {
    println!("\nPress START to quit.");
    while apt.main_loop() {
        hid.scan_input();
        if hid.keys_down().contains(KeyPad::START) {
            break;
        }
        gfx.wait_for_vblank();
    }
}

/// libctru: linear (GPU- and DSP-visible) memory to reserve at start; the
/// rest of the app's memory becomes the heap. libctru's default is 32 MiB,
/// which leaves an Old 3DS only ~30 MiB of heap; textures, vertex buffers
/// and sounds need under 16 (`c2-cook` checks each pack).
#[no_mangle]
static mut __ctru_linear_heap_size: u32 = 24 << 20;

/// The text console back on the bottom screen, which may be the GPU's.
fn text_console() {
    unsafe {
        ctru_sys::gfxSetDoubleBuffering(ctru_sys::GFX_BOTTOM, false);
        ctru_sys::consoleInit(ctru_sys::GFX_BOTTOM, std::ptr::null_mut());
    }
}

/// Out of memory: say so and wait, instead of the default abort (which the
/// system shows as a crash and restarts the console).
fn out_of_memory(layout: std::alloc::Layout) {
    // Nothing here may allocate.
    text_console();
    println!(
        "\n\nOut of memory ({} bytes wanted).\nPick fewer animals or weapons,\n\
         or cook the pack with --target o3ds.\n\nPress START to quit.",
        layout.size()
    );
    unsafe {
        loop {
            ctru_sys::hidScanInput();
            if ctru_sys::hidKeysDown() & ctru_sys::KEY_START != 0 {
                break;
            }
            ctru_sys::gspWaitForEvent(ctru_sys::GSPGPU_EVENT_VBlank0, true);
        }
    }
    std::process::exit(1);
}

extern "C" {
    /// libctru: the app heap reserved at start (all the memory left after
    /// the linear heap).
    static __ctru_heap_size: u32;
    /// newlib's allocator statistics.
    fn mallinfo() -> MallInfo;
}

#[repr(C)]
struct MallInfo {
    arena: usize,
    ordblks: usize,
    smblks: usize,
    hblks: usize,
    hblkhd: usize,
    usmblks: usize,
    fsmblks: usize,
    /// Bytes in use.
    uordblks: usize,
    fordblks: usize,
    keepcost: usize,
}

/// Heap in use / reserved, and free linear (GPU-visible) memory.
/// FPSCR as the system started the app (shown on the pause screen).
static FPSCR_BOOT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The VFP status and control register.
fn fpscr() -> u32 {
    let v: u32;
    unsafe { std::arch::asm!("vmrs {}, fpscr", out(reg) v) };
    v
}

/// Flush-to-zero and default-NaN ("RunFast"): the ARM11's VFP otherwise
/// hands every operation on a denormal to slow support code, where a PC
/// pays almost nothing; a decaying value that reaches the denormal range
/// could make a tick many times slower on the 3DS only. Rounding is left
/// as it is. Per thread; the game runs on the main one.
fn run_fast() {
    let v = fpscr() | 1 << 24 | 1 << 25;
    unsafe { std::arch::asm!("vmsr fpscr, {}", in(reg) v) };
}

fn mem_line() -> String {
    unsafe {
        let used = mallinfo().uordblks as f32 / (1024.0 * 1024.0);
        let heap = __ctru_heap_size as f32 / (1024.0 * 1024.0);
        let lin = ctru_sys::linearSpaceFree() as f32 / (1024.0 * 1024.0);
        format!("heap {used:.1}/{heap:.1}M linear free {lin:.1}M")
    }
}

/// A touch in progress: where it started, where it was last frame, and
/// whether it has moved far enough to be a drag (look) rather than a tap.
#[derive(Default)]
struct Touch {
    start: Option<(f32, f32)>,
    last: (f32, f32),
    dragged: bool,
}

/// Keys to the hunt's controls, and a finished tap on the bottom screen.
fn read_pad(hid: &Hid, held: KeyPad, down: KeyPad, touch: &mut Touch) -> (Pad, Option<(f32, f32)>) {
    let (cx, cy) = hid.circlepad_position();
    let mut cs = ctru_sys::circlePosition { dx: 0, dy: 0 };
    unsafe { ctru_sys::irrstCstickRead(&mut cs) };
    let mut look = (f32::from(cs.dx) / 12.0, -f32::from(cs.dy) / 12.0);
    let mut tap = None;
    if held.contains(KeyPad::TOUCH) {
        let (x, y) = hid.touch_position();
        let p = (f32::from(x), f32::from(y));
        match touch.start {
            None => {
                *touch = Touch {
                    start: Some(p),
                    last: p,
                    dragged: false,
                }
            }
            Some(s) => {
                if !touch.dragged && (p.0 - s.0).hypot(p.1 - s.1) > 6.0 {
                    touch.dragged = true;
                }
                if touch.dragged {
                    look.0 += (p.0 - touch.last.0) * 2.0;
                    look.1 += (p.1 - touch.last.1) * 2.0;
                }
                touch.last = p;
            }
        }
    } else {
        if !touch.dragged {
            tap = touch.start;
        }
        *touch = Touch::default();
    }
    let stick = |v: i16| (f32::from(v) / 150.0).clamp(-1.0, 1.0);
    let pad = Pad {
        stick: (stick(cx), stick(cy)),
        look,
        // Face buttons look (a second stick for the Old 3DS); the D-Pad
        // does what they did. A / B still answer the leave prompt.
        turn_left: held.contains(KeyPad::Y),
        turn_right: held.contains(KeyPad::A),
        look_up: held.contains(KeyPad::X),
        look_down: held.contains(KeyPad::B),
        fire: held.contains(KeyPad::R),
        run: down.contains(KeyPad::DPAD_UP),
        jump: held.contains(KeyPad::L),
        crouch: held.contains(KeyPad::ZL),
        crouch_down: down.contains(KeyPad::ZL),
        l_held: held.contains(KeyPad::L),
        l_up: hid.keys_up().contains(KeyPad::L),
        toggle_weapon: down.contains(KeyPad::DPAD_RIGHT),
        next_weapon: down.contains(KeyPad::DPAD_DOWN),
        binoculars: down.contains(KeyPad::DPAD_LEFT),
        call: down.contains(KeyPad::ZR),
        pause: down.contains(KeyPad::SELECT) && !held.contains(KeyPad::L),
        escape: down.contains(KeyPad::START),
        confirm: down.contains(KeyPad::A),
        cancel: down.contains(KeyPad::B),
        restart: down.contains(KeyPad::Y) || down.contains(KeyPad::X),
        l_down: down.contains(KeyPad::L),
        r_down: down.contains(KeyPad::R),
        select_weapon: None,
        select_call: None,
        resupply: false,
        switch_mode: false,
    };
    (pad, tap)
}

/// The camera: the original's yaw/pitch, as the PC view does it.
fn camera(pos: Vec3, alpha: f32, beta: f32) -> (Mat4, Vec3) {
    let (yaw, pitch) = (-alpha, -beta);
    let fwd = Vec3::new(
        -yaw.sin() * pitch.cos(),
        pitch.sin(),
        -yaw.cos() * pitch.cos(),
    );
    (glam::camera::rh::view::look_to_mat4(pos, fwd, Vec3::Y), fwd)
}

/// Input and test-script state shared by the menu and the hunts.
struct Io<'a> {
    apt: &'a Apt,
    /// For the system keyboard (a new hunter's name).
    gfx: &'a Gfx,
    hid: &'a mut Hid,
    script: Option<Script>,
    /// Frames since start (the test script counts these).
    frame: u32,
    touch: Touch,
    shot_n: u32,
    /// The menu was left for the PC screens.
    to_pc: bool,
}

impl Io<'_> {
    /// Next frame's keys (held, pressed), with the test script's.
    fn keys(&mut self) -> (KeyPad, KeyPad) {
        self.hid.scan_input();
        let (mut held, mut down) = (self.hid.keys_held(), self.hid.keys_down());
        if let Some(s) = self.script.as_ref() {
            let (h, d) = shot::keys(s, self.frame);
            held |= h;
            down |= d;
        }
        (held, down)
    }

    fn script_tap(&self) -> Option<(f32, f32)> {
        self.script.as_ref().and_then(|s| s.tap(self.frame))
    }

    fn quit(&self) -> bool {
        self.script.as_ref().is_some_and(|s| s.done(self.frame))
    }

    /// L+SELECT, or the script: save the top screen.
    fn screenshot(&mut self, held: KeyPad, down: KeyPad) -> Option<String> {
        let name = (held.contains(KeyPad::L) && down.contains(KeyPad::SELECT))
            .then(|| {
                self.shot_n += 1;
                format!("shot{:03}", self.shot_n)
            })
            .or_else(|| {
                let s = self.script.as_ref()?;
                s.shot(self.frame).map(str::to_string)
            })?;
        let p = format!("{}/shots/{name}.tga", dir());
        Some(match shot::save_top(&p) {
            Ok(()) => format!("saved {p}"),
            Err(e) => format!("screenshot failed: {e}"),
        })
    }
}

/// The setup menu until a hunt is picked (`None`: quit).
fn menu(
    vfs: &Vfs,
    info: &PackInfo,
    gpu: &mut Gpu,
    io: &mut Io,
    note: Option<String>,
) -> Result<Option<Setup>> {
    // A big pack's menu takes a moment to open on an Old 3DS.
    loading_screen(vfs, gpu, "the menu");
    let mut m = Menu::new(vfs, info.clone())?;
    if let Some(n) = note {
        m.set_message(n);
    }
    // L was used for L+SELECT (a screenshot) while held: its release is
    // not the terminal's Back.
    let mut l_combo = false;
    let mut confirmed = false;
    let mut last = ticks();
    while io.apt.main_loop() {
        let now = ticks();
        save::tick(((now - last) as f64 / TICKS_PER_SEC * 1000.0) as u32);
        last = now;
        let (held, down) = io.keys();
        let (_, mut tap) = read_pad(io.hid, held, down, &mut io.touch);
        if let Some(t) = io.script_tap() {
            tap = Some(t);
        }
        if held.contains(KeyPad::L) && down.contains(KeyPad::SELECT) {
            l_combo = true;
        }
        let l_up = io.hid.keys_up().contains(KeyPad::L);
        let l_back = l_up && !l_combo;
        if l_up {
            l_combo = false;
        }
        let k = menu::Keys {
            up: down.contains(KeyPad::DPAD_UP),
            down: down.contains(KeyPad::DPAD_DOWN),
            left: down.contains(KeyPad::DPAD_LEFT),
            right: down.contains(KeyPad::DPAD_RIGHT),
            a: down.contains(KeyPad::A),
            b: down.contains(KeyPad::B),
            x: down.contains(KeyPad::X),
            y: down.contains(KeyPad::Y),
            l: l_back,
            r: down.contains(KeyPad::R),
            start: down.contains(KeyPad::START),
            select: down.contains(KeyPad::SELECT) && !held.contains(KeyPad::L),
        };
        let pick = if m.terminal_active() || m.terminal_booting() {
            // The DHC OS terminal: lists and pages (`menu::terminal`).
            m.term_input(k, tap)
        } else if m.missions_active() {
            // The Missions tab: rows and the unlock question (`menu::missions`).
            m.missions_input(k, tap)
        } else if m.guide_active() {
            // The Field Guide: lists and files (`menu::guide`).
            m.guide_input(k, tap);
            None
        } else {
            let mut pick = tap.and_then(|(x, y)| m.tap(x, y));
            if down.contains(KeyPad::A) {
                pick = pick.or_else(|| m.next());
            }
            if down.contains(KeyPad::B) {
                m.back();
            }
            if down.contains(KeyPad::START) {
                m.start_button();
            }
            // A grid with pages: the D-Pad turns them.
            if down.contains(KeyPad::DPAD_LEFT) {
                m.flip_page(-1);
            }
            if down.contains(KeyPad::DPAD_RIGHT) {
                m.flip_page(1);
            }
            pick
        };
        // Not on the terminal's pages, where X has its own use.
        if down.contains(KeyPad::X) && !m.terminal_active() && m.pc_button() {
            io.to_pc = true;
            return Ok(None);
        }
        if m.quit || io.quit() {
            return Ok(None);
        }
        if std::mem::take(&mut m.reload) {
            loading_screen(vfs, gpu, "the menu");
            m = Menu::new(vfs, info.clone())?;
        }
        // A new profile: the name on the system keyboard.
        if std::mem::take(&mut m.want_name) {
            use ctru::applets::swkbd::{
                Button, ButtonConfig, Filters, Kind, SoftwareKeyboard, ValidInput,
            };
            let mut kb = SoftwareKeyboard::new(Kind::Normal, ButtonConfig::LeftRight);
            kb.set_hint_text(Some("Profile name"));
            kb.set_max_text_len(20);
            // `set_max_text_len` also asks for exactly that many letters
            // (OK stayed greyed out): any name, up to 20.
            kb.set_validation(ValidInput::NotEmptyNotBlank, Filters::empty());
            if let Ok((name, Button::Right)) = kb.launch(io.apt, io.gfx) {
                m.new_hunter(name.trim());
            }
        }
        m.sync_pics(vfs);
        gpu.begin([0, 0, 0]);
        m.draw(gpu);
        m.draw_save_notice(gpu);
        gpu.end();
        if !std::mem::replace(&mut confirmed, true) {
            get::confirm();
        }
        if let Some(msg) = io.screenshot(held, down) {
            m.set_message(msg);
        }
        io.frame += 1;
        if pick.is_some() {
            return Ok(pick);
        }
    }
    Ok(None)
}

/// The low-memory trophy room's notice, shown on entering it until A,
/// START or a tap.
fn low_memory_notice(vfs: &Vfs, gpu: &mut Gpu, io: &mut Io) {
    const LINES: [&str; 7] = [
        "Sorry, the 3DS has reached a limit",
        "for the trophy room.",
        "",
        "Don't panic: the low-memory trophy room",
        "has been enabled. You can still view",
        "your trophies as 2D pictures instead",
        "of 3D models.",
    ];
    let mut c = Canvas::new(ui::load(vfs, "C2RS/FONT.TX"));
    while io.apt.main_loop() {
        let (_, down) = io.keys();
        let tapped = read_pad(io.hid, KeyPad::empty(), down, &mut io.touch)
            .1
            .is_some();
        if down.intersects(KeyPad::A | KeyPad::START) || tapped {
            return;
        }
        c.new_frame();
        gpu.begin([0, 0, 0]);
        gpu.begin_2d(None);
        c.text_c(gpu, 200.0, 40.0, 2.0, [240, 200, 70, 255], "Trophy room");
        for (k, line) in LINES.iter().enumerate() {
            c.text_c(gpu, 200.0, 84.0 + 14.0 * k as f32, 1.0, WHITE, line);
        }
        c.text_c(
            gpu,
            200.0,
            200.0,
            1.0,
            [150, 150, 150, 255],
            "Press A to continue",
        );
        gpu.begin_2d(Some([0, 0, 0]));
        gpu.end();
        io.frame += 1;
    }
}

/// "Loading..." on both screens while a hunt loads.
fn loading_screen(vfs: &Vfs, gpu: &mut Gpu, what: &str) {
    let mut c = Canvas::new(ui::load(vfs, "C2RS/FONT.TX"));
    // Two frames, so both framebuffers show it.
    for _ in 0..2 {
        c.new_frame();
        gpu.begin([0, 0, 0]);
        gpu.begin_2d(None);
        c.text_c(gpu, 200.0, 112.0, 2.0, WHITE, "Loading...");
        c.text_c(gpu, 200.0, 136.0, 1.0, WHITE, what);
        gpu.begin_2d(Some([0, 0, 0]));
        gpu.end();
    }
}

/// One hunt, until the hunter leaves (saved) or dies (not saved). Returns a
/// line for the menu, or `None` when the player asked for a restart.
fn hunt(
    vfs: &Vfs,
    info: &PackInfo,
    setup: Setup,
    gpu: &mut Gpu,
    io: &mut Io,
) -> Result<Option<String>> {
    loading_screen(vfs, gpu, &setup.area);
    let room0 = save::load(0);
    let t0 = ticks();
    let mut game = Game::load(
        vfs,
        info.clone(),
        setup,
        room0.clone(),
        ticks() as u32,
        &mut |_| {},
    )?;
    game.hunt.prof.clock = Some(clock_ms);
    let mut world = World::new(
        vfs,
        &game.area,
        game.draw.clone(),
        &game.cars,
        &game.keys,
        &game.weapon_cars,
        &game.weapon_models,
    );
    world.stands = stands::Stands::new(vfs, &game);
    if world.stands.is_some() {
        low_memory_notice(vfs, gpu, io);
    }
    let mut ui = Ui::new(vfs, &game);
    // DHC OS: its screens take the pause, the prompt and the hunt's end.
    let mut debrief = game
        .setup
        .dhc_terminal
        .then(|| debrief::Debrief::new(vfs, &game));
    // The test script's `cam` pauses to pose a picture: no menu over it.
    let mut posed = false;
    let (mut sound, sound_err) = match sound::Sound::new(vfs, &game) {
        Ok(s) => (Some(s), None),
        Err(e) => (None, Some(e)),
    };
    game.trim();
    let ready = format!(
        "ready in {:.1} s, {} animals",
        (ticks() - t0) as f64 / TICKS_PER_SEC,
        game.hunt.herd.chars.len()
    );
    let mut message: Option<(String, u32)> = Some((sound_err.unwrap_or(ready), io.frame + 300));
    let mut last = ticks();
    let mut fps = 0.0f32;
    // The last kill: species, points, shown until this frame.
    let mut kill: Option<(String, i32, u32)> = None;
    // Smoothed ms spent simulating, drawing the world, drawing the screens'
    // 2D, and waiting for the GPU / vsync.
    let mut ms = [0.0f32; 4];
    let ms_of = |t0: u64| ((ticks() - t0) as f64 / TICKS_PER_SEC * 1000.0) as f32;
    // Frame times for the test script's `prof` (`bench.rs`).
    let mut frames = bench::Frames::default();
    let mut sequence: Option<bench::Sequence> = None;
    while io.apt.main_loop() {
        let frame = io.frame;
        let (held, down) = io.keys();
        // Paused, X: the bench sequence (`bench.rs`), unpaused.
        if game.hunt.paused && down.contains(KeyPad::X) && sequence.is_none() {
            sequence = Some(bench::Sequence::new(frame));
            game.hunt.paused = false;
        }
        let cmd = io.script.as_ref().and_then(|s| s.bench(frame)).cloned();
        if let Some(cmd) = cmd.or_else(|| sequence.as_mut().and_then(|s| s.poll(frame))) {
            if let Some(m) = bench::run(&cmd, &mut game, &mut frames) {
                message = Some((m, frame + 240));
            }
            if matches!(cmd, bench::Cmd::Done) {
                sequence = None;
            }
            last = ticks();
        }
        if let Some([x, z, a, b]) = io.script.as_ref().and_then(|s| s.cam(frame)) {
            let p = &mut game.hunt.player;
            p.x = x;
            p.z = z;
            p.y = game.area.land_height(x, z);
            p.alpha = a;
            p.beta = b;
            game.hunt.paused = true;
            game.prev_cam = game.hunt.camera().0;
            posed = true;
        }
        posed &= game.hunt.paused;
        let (mut pad, mut tap) = read_pad(io.hid, held, down, &mut io.touch);
        if let Some(t) = io.script_tap() {
            tap = Some(t);
        }
        let now = ticks();
        let dt = ((now - last) as f64 / TICKS_PER_SEC) as f32;
        last = now;
        save::tick((dt * 1000.0) as u32);
        if let Some(d) = debrief.as_mut() {
            let finger = held.contains(KeyPad::TOUCH).then(|| {
                let (x, y) = io.hid.touch_position();
                (f32::from(x), f32::from(y))
            });
            let frame = debrief::Frame {
                held,
                down,
                circle: io.hid.circlepad_position(),
                touch: finger.or_else(|| io.script_tap()),
                tapped: tap.is_some(),
                dt: dt.min(0.1),
            };
            if let Some(step) = d.frame(&mut game, &frame) {
                return Ok(after(step, d, &game));
            }
            if d.blocks_hunt() {
                (pad, tap) = (Pad::default(), None);
            }
        }
        match tap.and_then(|(x, y)| ui.tap(&game, x, y)) {
            Some(Tap::MapPoint(x, z)) => ui.teleport_pick = Some((x, z)),
            Some(Tap::TeleportConfirm) => {
                if let Some((x, z)) = ui.teleport_pick.take() {
                    let m = match game.hunt.request_teleport(&game.area, x, z) {
                        Ok(()) if game.hunt.free_observer() => "Teleporting".to_string(),
                        Ok(()) => "Teleporting in 5 seconds".to_string(),
                        Err(e) => e,
                    };
                    message = Some((m, frame + 120));
                }
            }
            Some(Tap::Weapon(i)) => pad.select_weapon = Some(i),
            Some(Tap::Call(ai)) if ai == game.hunt.target_call => pad.call = true,
            Some(Tap::Call(ai)) => pad.select_call = Some(ai),
            Some(Tap::MapZoom) => ui.map_local = !ui.map_local,
            Some(Tap::Binoculars) => pad.binoculars = true,
            Some(Tap::Pause) => pad.pause = true,
            Some(Tap::Resupply) => pad.resupply = true,
            Some(Tap::LeaveRoom) => pad.escape = true,
            // Over a dead hunter, as B.
            Some(Tap::MainMenu) => pad.cancel = true,
            Some(Tap::MissionHud) => {
                ui.mission_view = ui.mission_view.pressed(game.hunt.mission_hud_shown());
            }
            Some(Tap::MissionBack) => ui.mission_view = ui.mission_view.back(),
            Some(Tap::ModeSwitch) => pad.switch_mode = true,
            Some(Tap::AmmoSwitch) => {
                if let Some(m) = game.hunt.swap_ammo() {
                    message = Some((m.to_string(), frame + 120));
                }
            }
            Some(Tap::Fly) => {
                let m = if game.hunt.toggle_fly() {
                    "Flying"
                } else {
                    "Walking"
                };
                message = Some((m.to_string(), frame + 120));
            }
            Some(Tap::TimeStop) => {
                let m = if game.hunt.toggle_time_stop() {
                    "Time stopped"
                } else {
                    "Time going"
                };
                message = Some((m.to_string(), frame + 120));
            }
            None => {}
        }
        let frame_ms = dt * 1000.0;
        if dt > 0.0 {
            fps = fps * 0.9 + (1.0 / dt) * 0.1;
        }
        let t_upd = ticks();
        if let Some(m) = game.trophy_buttons(&mut pad) {
            message = Some((m, frame + 120));
        }
        if debrief.as_ref().is_some_and(|d| d.blocks_hunt()) {
            game.idle(dt.min(0.1));
        } else {
            game.update(&pad, dt.min(0.1));
        }
        if let Some(s) = sound.as_mut() {
            s.update(&game.events, &game.hunt, dt.min(0.1));
        }
        let m_upd = ms_of(t_upd);
        if frame % 120 == 0 {
            game.hunt.prof.reset_worst();
        }
        for e in game.events.drain(..) {
            match e {
                GameEvent::Message(m) => message = Some((m, frame + 180)),
                GameEvent::Scored { ctype, score, .. } => {
                    let name = game
                        .hunt
                        .herd
                        .species
                        .get(ctype)
                        .map_or_else(String::new, |s| s.info.name.clone());
                    kill = Some((name, score, frame + 240));
                }
                _ => {}
            }
        }
        if let Some(d) = debrief.as_mut() {
            if let Some(step) = d.after_ticks(&mut game) {
                return Ok(after(step, d, &game));
            }
        } else if let Some(end) = classic_end::end(&game.hunt, pad.restart) {
            // Written now, or kept and tried again (`save::hunt_end`).
            let books = game.books(vfs);
            let kept = classic_end::keep(&mut game.hunt, end, &books);
            return Ok(kept.write(save::hunt_end));
        }

        // Interpolated camera.
        let (pos, alpha, beta) = game.hunt.camera();
        let t = game.alpha().clamp(0.0, 1.0);
        let pos = Vec3::from(game.prev_cam).lerp(Vec3::from(pos), t);
        let (view, fwd) = camera(pos, alpha, beta);
        let fovy = 2.0 * (0.6 / game.hunt.zoom().max(0.1)).atan();
        let t_wait = ticks();
        // Dead with the death camera off: black, with the prompt.
        let black = game.hunt.death.is_some() && !game.hunt.opts.death_anim;
        gpu.begin(if black { [0; 3] } else { world.sky });
        let m_wait = ms_of(t_wait);
        let t_draw = ticks();
        let poser = Poser {
            cars: &game.cars,
            weapon_cars: &game.weapon_cars,
        };
        if !black {
            world.draw(gpu, &game.area, &game.hunt, &poser, &view, pos, fwd, fovy);
        }
        let m_draw = ms_of(t_draw);
        let msg = message
            .as_ref()
            .filter(|m| m.1 > frame)
            .map(|m| m.0.clone());
        let debug = format!(
            "{} {fps:.0}fps cmd {:.0}% {}\n{}\nms: sim {:.1} world {:.1} 2d {:.1} wait {:.1}\n{}\n{}",
            game.info.target,
            gpu.cmdbuf_usage() * 100.0,
            mem_line(),
            sound
                .as_ref()
                .map_or("no sound".into(), sound::Sound::status),
            ms[0],
            ms[1],
            ms[2],
            ms[3],
            tick_line(&game),
            plan_line(&game),
        );
        let t_ui = ticks();
        ui.new_frame();
        let shown = kill
            .as_ref()
            .filter(|k| k.2 > frame)
            .map(|k| (k.0.as_str(), k.1));
        let scope = world.aim_point.filter(|_| !black).map(|p| (p, fovy));
        let show = !(posed && game.hunt.paused);
        ui.screen = debrief
            .as_ref()
            .filter(|_| show)
            .and_then(|d| d.scene(&game));
        ui.banner = debrief.as_ref().and_then(|d| d.banner(&game));
        ui.draw_top(gpu, &game, &game.hunt, &debug, shown, scope);
        ui.draw_bottom(gpu, &game, msg.as_deref());
        ui.draw_save_notice(gpu);
        gpu.end();
        let m_ui = ms_of(t_ui);
        // Frozen while paused, so the pause screen shows them running.
        if !game.hunt.paused {
            for (a, b) in ms.iter_mut().zip([m_upd, m_draw, m_ui, m_wait]) {
                *a = *a * 0.95 + b * 0.05;
            }
            frames.add(frame_ms, [m_upd, m_draw, m_ui, m_wait]);
        }

        if let Some(m) = io.screenshot(held, down) {
            message = Some((m, frame + 120));
        }
        if io.quit() {
            return Ok(Some(String::new()));
        }
        io.frame += 1;
    }
    Ok(Some(String::new()))
}

/// What a DHC OS screen's answer makes of [`hunt`]'s result.
fn after(step: Step, d: &debrief::Debrief, game: &Game) -> Option<String> {
    match step {
        Step::Restart => None,
        Step::Menu => Some(d.note(game)),
    }
}

/// A pack this build can play, opened.
fn open_pack(pack: &Path) -> Result<(Vfs, PackInfo)> {
    let mut vfs = Vfs::new();
    vfs.push(
        "pack",
        Box::new(PackBackend::open(pack).with_context(|| format!("opening {}", pack.display()))?),
    );
    let info = PackInfo::parse(&String::from_utf8_lossy(
        &vfs.read("C2RS/INFO.TXT")
            .context("not a c2rs pack (no C2RS/INFO.TXT)")?,
    ));
    if !(PACK_OLDEST..=PACK_VERSION).contains(&info.pack) {
        anyhow::bail!(
            "this pack is version {}, this app reads versions {PACK_OLDEST} to {PACK_VERSION}; cook it again",
            info.pack
        );
    }
    Ok((vfs, info))
}

/// The menu and hunts until the player leaves; `true`: for the PC screens.
fn run(vfs: Vfs, info: PackInfo, apt: &Apt, hid: &mut Hid, gfx: &Gfx) -> Result<bool> {
    let mut gpu = Gpu::new().context("citro3d init failed")?;
    let (script, mut note) = shot::load_script(dir());
    let mut io = Io {
        apt,
        gfx,
        hid,
        script,
        frame: 0,
        touch: Touch::default(),
        shot_n: 0,
        to_pc: false,
    };
    if benchmark::requested() {
        match benchmark::offer(&vfs, &mut gpu, &mut io) {
            benchmark::Choice::Run(modes) => {
                return benchmark::run(&vfs, &info, modes, &mut gpu, &mut io).map(|()| false)
            }
            benchmark::Choice::Play => {}
            benchmark::Choice::Quit => return Ok(false),
        }
    }
    // A save that cannot be read is never written over: delete it, or leave.
    if let Some(path) = save::damaged(settings::Settings::load().hunter) {
        if !damaged_screen::ask(&vfs, &mut gpu, &mut io, &path) {
            return Ok(false);
        }
    }
    loop {
        let Some(setup) = menu(&vfs, &info, &mut gpu, &mut io, note.take())? else {
            return Ok(io.to_pc);
        };
        loop {
            match hunt(&vfs, &info, setup.clone(), &mut gpu, &mut io) {
                Ok(Some(n)) => note = Some(n),
                Ok(None) if !io.quit() && io.apt.main_loop() => continue,
                Ok(None) => {}
                Err(e) => note = Some(format!("{e:#}")),
            }
            break;
        }
        if io.quit() || !io.apt.main_loop() {
            return Ok(false);
        }
    }
}

/// The pack to play, opened. With none that can be played, offers to get one
/// from the PC. `None`: quit.
fn pick_game(apt: &Apt, hid: &mut Hid, gfx: &Gfx) -> Option<(PathBuf, Vfs, PackInfo)> {
    // A pack picked on the PC screens, to open without asking again.
    let mut picked = None;
    while apt.main_loop() {
        let found = find_packs();
        let packs = found.as_ref().cloned().unwrap_or_default();
        let chosen = match picked.take() {
            Some(p) => Chosen::Pack(p),
            None if packs.is_empty() => Chosen::FromPc,
            None => choose_pack(&packs, apt, hid, gfx),
        };
        let (heading, detail, others) = match chosen {
            Chosen::Quit => return None,
            Chosen::Pack(pack) => match open_pack(&pack) {
                Ok((vfs, info)) => return Some((pack, vfs, info)),
                Err(e) => (
                    "No compatible pack found",
                    vec![format!("{}: {e:#}", pack_name(&pack))],
                    others(&packs, Some(&pack)),
                ),
            },
            Chosen::FromPc if packs.is_empty() => {
                // Why, for bug reports.
                let mut detail = vec![format!("There is no pack in {}/.", dir())];
                if let Err(e) = &found {
                    detail.push(format!(
                        "({e}; {})",
                        DIR_NOTE.get().map_or("", String::as_str)
                    ));
                }
                detail.push("Get one from your PC, or copy a .c2pk file there.".into());
                ("No compatible pack found", detail, Vec::new())
            }
            Chosen::FromPc => (
                "Get from your PC",
                vec!["Download a pack the launcher built, or update this app.".into()],
                others(&packs, None),
            ),
        };
        let only_screen = packs.len() < 2;
        match get::offer(heading, detail, others, false, apt, hid, gfx) {
            Ok(Outcome::Installed(done)) => picked = done.pack.as_deref().map(get::on_card),
            Ok(Outcome::Updated) => return None,
            Ok(Outcome::Other(path)) => picked = Some(PathBuf::from(path)),
            // Back to the list of packs, if there is one.
            Ok(Outcome::Back) if !only_screen => {}
            Ok(Outcome::Back | Outcome::Closed) => return None,
            Err(e) => {
                println!("{e}\n\nCopy a .c2pk pack to {}/.", dir());
                wait_for_start(apt, hid, gfx);
                return None;
            }
        }
    }
    None
}

/// The packs besides `not`, to play instead.
fn others(packs: &[PathBuf], not: Option<&PathBuf>) -> Vec<Other> {
    packs
        .iter()
        .filter(|p| Some(*p) != not)
        .map(|p| Other {
            label: pack_name(p),
            id: p.to_string_lossy().into_owned(),
        })
        .collect()
}

fn main() {
    let apt = Apt::new().ok();
    let hid = Hid::new().ok();
    let gfx = Gfx::new().ok();
    let (Some(apt), Some(mut hid), Some(gfx)) = (apt, hid, gfx) else {
        return;
    };
    let _console = Console::new(gfx.bottom_screen.borrow_mut());
    std::alloc::set_alloc_error_hook(out_of_memory);
    unsafe {
        // 804 MHz and the extra cache on New 3DS (no effect on Old 3DS).
        ctru_sys::osSetSpeedupEnable(true);
        // C-Stick and ZL/ZR on New 3DS.
        let _ = ctru_sys::irrstInit();
    }
    FPSCR_BOOT.store(fpscr(), std::sync::atomic::Ordering::Relaxed);
    run_fast();
    println!("c2rs for 3DS (test build)\n");
    get::recover();
    let Some((pack, vfs, info)) = pick_game(&apt, &mut hid, &gfx) else {
        unsafe { ctru_sys::irrstExit() };
        return;
    };
    save::use_pack(&pack);
    println!("pack: {}", pack.display());
    let ran = run(vfs, info, &apt, &mut hid, &gfx);
    // What couldn't be saved is copied elsewhere before it is dropped.
    let unsaved = save::close();
    let to_pc = matches!(ran, Ok(true)) && unsaved.is_empty();
    if ran.is_err() || !unsaved.is_empty() {
        text_console();
        if let Err(e) = ran {
            println!("\nerror: {e:#}");
        }
        for line in &unsaved {
            println!("\n{line}");
        }
        // Closed from the HOME menu, this returns at once.
        wait_for_start(&apt, &mut hid, &gfx);
    }
    // The pack and the graphics are closed, so either can be replaced.
    if to_pc {
        text_console();
        let detail = vec![
            "Update this app, or download a pack.".into(),
            "Going back closes the app.".into(),
        ];
        if let Err(e) = get::offer(
            "Get from your PC",
            detail,
            Vec::new(),
            true,
            &apt,
            &mut hid,
            &gfx,
        ) {
            println!("{e}");
            wait_for_start(&apt, &mut hid, &gfx);
        }
    }
    unsafe { ctru_sys::irrstExit() };
}

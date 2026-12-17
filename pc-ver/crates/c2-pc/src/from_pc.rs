//! "Get from PC": downloading a game from the PC launcher, for the Android
//! app when it has none. The screens are shared with the consoles
//! (`c2_core::from_pc`); here they are drawn and given touches, keys and the
//! gamepad (D-pad, A, B). The flow blocks while it works, so it runs on a
//! thread of its own.

use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{anyhow, Result};
use c2_core::from_pc::{
    self, Address, Card, Config, Found, Input as Press, Platform, PollLink, StdCard, Target, View,
    KEY_COLUMNS,
};
use c2_net::lan::DISCOVERY_PORT;
use winit::keyboard::KeyCode;

use crate::gpu::Gpu;
use crate::hud::{Hud, Sprite};
use crate::input::Input;
use crate::scene::Scene;

/// In the app's files folder.
const PAIRING_FILE: &str = "c2rs-link.txt";

const TITLE: [f32; 4] = [0.95, 0.8, 0.4, 1.0];
const TEXT: [f32; 4] = [0.95, 0.9, 0.75, 1.0];
const DIM: [f32; 4] = [0.5, 0.5, 0.45, 1.0];
const BUTTON: [f32; 4] = [0.13, 0.16, 0.12, 1.0];
const FOCUS: [f32; 4] = [0.3, 0.38, 0.22, 1.0];

#[derive(Default)]
struct Published {
    view: View,
    generation: u64,
}

/// What the screen and the working thread share.
#[derive(Default)]
struct Shared {
    view: Mutex<Published>,
    /// The flow waits for a press; else it works and can only be stopped.
    waiting: AtomicBool,
    stop: Arc<AtomicBool>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The flow's side.
struct Worker {
    card: StdCard,
    shared: Arc<Shared>,
    presses: Receiver<(u64, Press)>,
}

impl Worker {
    fn publish(&self, view: &View, waiting: bool) -> u64 {
        let mut shown = lock(&self.shared.view);
        if shown.view != *view {
            shown.view.clone_from(view);
            shown.generation += 1;
            // Presses made at the screen before are not for this one.
            while self.presses.try_recv().is_ok() {}
        }
        self.shared.waiting.store(waiting, Ordering::Relaxed);
        shown.generation
    }
}

impl Platform for Worker {
    type Link = PollLink<Box<dyn FnMut() -> bool>>;

    fn card(&mut self) -> &mut dyn Card {
        &mut self.card
    }

    fn discover(&mut self) -> Vec<Found> {
        let to = [SocketAddrV4::new(Ipv4Addr::BROADCAST, DISCOVERY_PORT)];
        from_pc::discover(&to, Duration::from_millis(1500))
    }

    fn connect(&mut self, at: Address) -> Result<Self::Link, String> {
        let stop = self.shared.stop.clone();
        from_pc::connect(
            at,
            Box::new(move || !stop.load(Ordering::Relaxed)) as Box<dyn FnMut() -> bool>,
        )
    }

    fn random(&mut self, out: &mut [u8]) -> bool {
        use std::io::Read as _;
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(out))
            .is_ok()
    }

    fn frame(&mut self, view: &View) -> Option<Press> {
        self.shared.stop.store(false, Ordering::Relaxed);
        let generation = self.publish(view, true);
        let deadline = std::time::Instant::now() + Duration::from_millis(50);
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match self.presses.recv_timeout(left) {
                Ok((press_gen, press)) if press_gen == generation => return Some(press),
                Ok(_) => continue,
                Err(_) => return None,
            }
        }
    }

    fn working(&mut self, view: &View) -> bool {
        self.publish(view, false);
        !self.shared.stop.load(Ordering::Relaxed)
    }

    fn closing(&self) -> bool {
        // Android ends the process; a download's parts stay for next time.
        false
    }
}

/// Left, top, width, height in window pixels.
type Area = [f32; 4];

/// Where each shown button goes on a `w` by `h` window, below `top`: a keypad
/// with its other buttons beside it, or one list. Rows are a tenth of the
/// height where there is room, for a finger.
fn layout(view: &View, (w, h): (f32, f32), top: f32) -> Vec<(Area, usize)> {
    let mut out = Vec::new();
    let margin = h * 0.03;
    let room = (h - top - margin).max(1.0);
    let keys = view.keys.min(view.items.len());
    let tall = h * 0.11;
    let (x, width) = if keys > 0 {
        let rows = keys.div_ceil(KEY_COLUMNS);
        let step = (room / rows as f32).min(tall);
        let column = (step * 1.8).min(w * 0.55 / KEY_COLUMNS as f32);
        for i in 0..keys {
            let x = w * 0.06 + (i % KEY_COLUMNS) as f32 * column;
            let y = top + (i / KEY_COLUMNS) as f32 * step;
            out.push(([x, y, column * 0.92, step * 0.88], i));
        }
        let x = w * 0.06 + KEY_COLUMNS as f32 * column + w * 0.04;
        (x, w * 0.94 - x)
    } else {
        (w * 0.15, w * 0.7)
    };
    let list = view.items.len() - keys;
    // Shrink a little before scrolling.
    let step = (room / list.max(1) as f32).clamp(h * 0.085, tall);
    let fit = (room / step).max(1.0) as usize;
    for (row, i) in view.visible(fit).enumerate() {
        out.push(([x, top + row as f32 * step, width, step * 0.88], i));
    }
    out
}

fn hit(buttons: &[(Area, usize)], (x, y): (f32, f32)) -> Option<usize> {
    buttons
        .iter()
        .find(|([l, t, w, h], _)| x >= *l && x < l + w && y >= *t && y < t + h)
        .map(|(_, i)| *i)
}

struct Screen {
    hud: Hud,
    shared: Arc<Shared>,
    presses: Sender<(u64, Press)>,
    flow: Option<JoinHandle<()>>,
    view: View,
    generation: u64,
    /// As last drawn, for touches.
    buttons: Vec<(Area, usize)>,
}

impl Scene for Screen {
    fn title(&self) -> String {
        "c2rs".into()
    }

    fn before_update(&mut self, input: &mut Input) {
        input.pad_nav = true;
    }

    fn update(&mut self, _gpu: &Gpu, _dt: f32, input: &Input) {
        {
            let shown = lock(&self.shared.view);
            self.view.clone_from(&shown.view);
            self.generation = shown.generation;
        }
        let tapped = input
            .cursor
            .filter(|_| input.clicked)
            .and_then(|at| hit(&self.buttons, at));
        let key = [
            (KeyCode::ArrowUp, Press::Up),
            (KeyCode::ArrowDown, Press::Down),
            (KeyCode::ArrowLeft, Press::Left),
            (KeyCode::ArrowRight, Press::Right),
            (KeyCode::Enter, Press::Select),
            (KeyCode::Escape, Press::Back),
        ]
        .into_iter()
        .find(|(k, _)| input.pressed(*k))
        .map(|(_, p)| p);
        let Some(press) = tapped.map(Press::Pick).or(key) else {
            return;
        };
        if self.shared.waiting.load(Ordering::Relaxed) {
            let _ = self.presses.send((self.generation, press));
        } else if !self.view.items.is_empty()
            && matches!(press, Press::Back | Press::Select | Press::Pick(_))
        {
            // The one button of a working screen is "Stop".
            self.shared.stop.store(true, Ordering::Relaxed);
        }
    }

    fn clear_color(&self) -> [f64; 3] {
        [0.05, 0.06, 0.05]
    }

    fn handles_escape(&self) -> bool {
        true
    }

    fn wants_exit(&self) -> bool {
        self.flow.as_ref().is_none_or(JoinHandle::is_finished)
    }

    fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, screen: (u32, u32)) {
        let (w, h) = (screen.0 as f32, screen.1 as f32);
        let px = (h / 18.0).max(16.0);
        let body = (h / 28.0).max(12.0);
        let margin = w * 0.06;
        let mut sprites: Vec<Sprite> = Vec::new();
        let mut y = h * 0.04;
        let view = &self.view;
        sprites.extend(self.hud.label(margin, y, px, TITLE, &view.title));
        y += px * 1.6;
        for line in &view.lines {
            for part in crate::notice::wrap(&self.hud, line, body, w - 2.0 * margin) {
                sprites.extend(self.hud.label(margin, y, body, TEXT, &part));
                y += body * 1.3;
            }
        }
        if let Some(entry) = &view.entry {
            y += body * 0.4;
            let x = (w - self.hud.label_width(px, entry)) * 0.5;
            sprites.extend(self.hud.label(x, y, px, TITLE, entry));
            y += px * 1.3;
        }
        if let Some((done, total)) = view.progress {
            y += body * 0.5;
            let width = w - 2.0 * margin;
            let part = done.min(total) as f32 / total.max(1) as f32;
            sprites.extend(self.hud.rect(margin, y, width, body, BUTTON));
            sprites.extend(self.hud.rect(margin, y, width * part, body, TITLE));
            y += body * 1.5;
        }
        self.buttons = layout(view, (w, h), y + body * 0.5);
        for &([x, y, bw, bh], i) in &self.buttons {
            let Some(item) = view.items.get(i) else {
                continue;
            };
            let focused = i == view.focus;
            let back = if focused { FOCUS } else { BUTTON };
            sprites.extend(self.hud.rect(x, y, bw, bh, back));
            if focused {
                sprites.extend(self.hud.rect(x, y + bh - 4.0, bw, 4.0, TITLE));
            }
            // A long label is made smaller to stay in its button.
            let wide = self.hud.label_width(body, &item.label);
            let size = body * ((bw * 0.94) / wide.max(1.0)).min(1.0);
            let left = x + (bw - self.hud.label_width(size, &item.label)) * 0.5;
            let color = if item.enabled { TEXT } else { DIM };
            sprites.extend(
                self.hud
                    .label(left, y + (bh - size) * 0.5, size, color, &item.label),
            );
        }
        self.hud.draw(gpu, pass, screen, &sprites);
    }
}

/// Finishes a download that stopped while moving into place. Call before
/// looking for the game in `files`.
pub fn finish_download(files: &Path) -> Result<()> {
    let mut card = StdCard::new(files, |_| None);
    from_pc::recover(&mut card, &Target::Android).map_err(|e| anyhow!(e))
}

type FreeSpace = fn(&Path) -> Option<u64>;

static FROM_PC_HOST: std::sync::OnceLock<(PathBuf, FreeSpace)> = std::sync::OnceLock::new();

/// Remembers the Android app's files folder and free-space check so the menu
/// can open the "Get from PC" screen from a working install.
pub fn set_from_pc_host(files: PathBuf, free: FreeSpace) {
    let _ = FROM_PC_HOST.set((files, free));
}

fn make_scene(
    files: PathBuf,
    free: FreeSpace,
    heading: String,
    detail: Vec<String>,
) -> crate::scene::MakeScene {
    let config = Config {
        target: Target::Android,
        device: "Android",
        pairing_file: PAIRING_FILE.into(),
        heading,
        detail,
        others: Vec::new(),
        // The phone's app is updated by installing its APK.
        app: None,
        // The app runs one screen loop per process.
        restart_to_play: true,
    };
    Box::new(move |gpu| {
        let shared = Arc::new(Shared::default());
        let (send, presses) = mpsc::channel();
        let mut worker = Worker {
            card: StdCard::new(files, free),
            shared: shared.clone(),
            presses,
        };
        let flow = std::thread::Builder::new()
            .name("from-pc".into())
            .spawn(move || {
                let outcome = from_pc::run(&mut worker, &config);
                tracing::info!("get from PC: {outcome:?}");
            })?;
        Ok(Box::new(Screen {
            hud: Hud::new(gpu),
            shared,
            presses: send,
            flow: Some(flow),
            view: View::default(),
            generation: 0,
            buttons: Vec::new(),
        }) as Box<dyn Scene>)
    })
}

/// Opens the "Get from PC" screen from an active menu session.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn menu_scene() -> crate::scene::MakeScene {
    let (files, free) = FROM_PC_HOST.get().cloned().unwrap_or_else(|| {
        (
            std::env::current_dir().unwrap_or_default(),
            (|_| None) as FreeSpace,
        )
    });
    make_scene(
        files,
        free,
        "Get from PC".into(),
        vec!["Download a game from the PC launcher on your network.".into()],
    )
}

/// Shows the screens that download a game into `files` (`game/` and what goes
/// beside it), until one is installed or the player leaves. `free` says how
/// much space a folder's volume has; `detail` is why the player is here.
pub fn get_from_pc(
    files: PathBuf,
    free: fn(&Path) -> Option<u64>,
    detail: Vec<String>,
) -> Result<()> {
    crate::app::run(make_scene(files, free, "No game yet".into(), detail))
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_core::from_pc::Item;

    fn view(keys: usize, list: usize) -> View {
        View {
            items: (0..keys + list)
                .map(|i| Item {
                    label: i.to_string(),
                    enabled: true,
                })
                .collect(),
            keys,
            ..View::default()
        }
    }

    #[test]
    fn buttons_stay_on_screen_apart_and_big_enough_to_touch() {
        for size in [(2400.0, 1080.0), (1280.0, 720.0), (1334.0, 750.0)] {
            for (keys, list) in [(12, 2), (12, 3), (0, 3), (0, 40)] {
                let mut v = view(keys, list);
                v.focus = v.items.len() - 1;
                // Under a title and a few lines.
                let buttons = layout(&v, size, size.1 * 0.36);
                for (n, ([x, y, w, h], i)) in buttons.iter().enumerate() {
                    assert!(*x >= 0.0 && x + w <= size.0, "{size:?} {keys} {list}");
                    assert!(y + h <= size.1, "{size:?} {keys} {list}");
                    assert!(*h >= size.1 * 0.07, "{size:?} {keys} {list} {h}");
                    assert_eq!(hit(&buttons, (x + w * 0.5, y + h * 0.5)), Some(*i));
                    for ([ox, oy, ow, oh], _) in &buttons[n + 1..] {
                        let apart = x + w <= *ox || ox + ow <= *x || y + h <= *oy || oy + oh <= *y;
                        assert!(apart, "{size:?} {keys} {list}");
                    }
                }
                // The focused one is always among them.
                assert!(buttons.iter().any(|(_, i)| *i == v.focus));
            }
        }
    }

    #[test]
    fn stale_generation_press_is_discarded() {
        let shared = Arc::new(Shared::default());
        let (send, presses) = mpsc::channel();
        let mut worker = Worker {
            card: StdCard::new(PathBuf::new(), |_| None),
            shared,
            presses,
        };
        let mut first = view(0, 2);
        first.title = "First".into();
        let mut second = view(0, 2);
        second.title = "Second".into();

        let first_gen = worker.publish(&first, true);
        let second_gen = worker.publish(&second, true);
        assert_ne!(first_gen, second_gen);

        // Enqueued after publish's drain, but tagged with the earlier screen's generation.
        send.send((first_gen, Press::Select)).unwrap();
        assert_eq!(worker.frame(&second), None);

        send.send((second_gen, Press::Down)).unwrap();
        assert_eq!(worker.frame(&second), Some(Press::Down));
    }
}

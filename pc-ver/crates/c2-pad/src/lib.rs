//! Gamepads as the game's actions, shared by `c2-pc` and `c2-vr` (docs/DEVELOPMENT.md §4
//! names `gilrs`). The layout is the Wii U plan's (`wiiu-ver/gameplan.md`),
//! so every console-style frontend plays alike. Face buttons go by position,
//! Nintendo style (the Wii U's and a Switch pad's labels; an Xbox pad's
//! labels differ, its positions don't):
//!
//! | Control | Action |
//! | --- | --- |
//! | left stick | move |
//! | right stick | look (VR: snap turn) |
//! | ZL / left trigger | draw or holster the weapon |
//! | ZR / right trigger | fire |
//! | L / left bumper | binoculars |
//! | R / right bumper | map |
//! | A (right) | jump |
//! | B (bottom) | toggle run |
//! | X (top) | use the call |
//! | Y (left) | next weapon |
//! | D-pad up | crouch |
//! | D-pad down | next call |
//! | + / Start | pause |
//! | − / Select | exit prompt (VR: quit) |
//! | right stick click | VR: recenter (standing height here, the menu in front); PC hunt: next light (off, flashlight, night vision) |

//!
//! PC and Android apply [`Frame::pc_layout`] for Xbox-labelled face buttons
//! and left-stick sprint; other frontends retain the table above.
//!
//! `gilrs` reads the pads on PC; it has no Android backend, so the Android
//! app feeds its pads' buttons and sticks in itself ([`Pads::button`],
//! [`Pads::sticks`]).

#[cfg(not(target_os = "android"))]
mod gilrs_pads;

/// A pad button, by position (Nintendo-style names are the table's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Face buttons: bottom, right, left, top.
    South,
    East,
    West,
    North,
    /// Bumpers and triggers.
    L1,
    R1,
    L2,
    R2,
    Select,
    Start,
    LeftThumb,
    RightThumb,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
}

impl Button {
    /// Every button, in the order [`PadMap`] stores them.
    pub const ALL: [Button; BUTTONS] = [
        Button::South,
        Button::East,
        Button::West,
        Button::North,
        Button::L1,
        Button::R1,
        Button::L2,
        Button::R2,
        Button::Select,
        Button::Start,
        Button::LeftThumb,
        Button::RightThumb,
        Button::DPadUp,
        Button::DPadDown,
        Button::DPadLeft,
        Button::DPadRight,
    ];

    /// The position in [`Button::ALL`].
    fn index(self) -> usize {
        Self::ALL.iter().position(|&b| b == self).unwrap_or(0)
    }

    /// The button's Xbox-style label, as the PC and Android menus show it.
    pub fn name(self) -> &'static str {
        match self {
            Button::South => "A",
            Button::East => "B",
            Button::West => "X",
            Button::North => "Y",
            Button::L1 => "LB",
            Button::R1 => "RB",
            Button::L2 => "LT",
            Button::R2 => "RT",
            Button::Select => "Back",
            Button::Start => "Start",
            Button::LeftThumb => "Left stick click",
            Button::RightThumb => "Right stick click",
            Button::DPadUp => "D-pad up",
            Button::DPadDown => "D-pad down",
            Button::DPadLeft => "D-pad left",
            Button::DPadRight => "D-pad right",
        }
    }
}

const BUTTONS: usize = 16;

/// SDL-format mappings for pads `gilrs`'s database lacks (more can come from
/// `SDL_GAMECONTROLLERCONFIG`, which gilrs also reads). Without one, a pad's
/// raw codes are guessed at: the owner's PowerA Nano (Switch layout) came
/// through with its right stick as `LeftZ` / `RightZ` and nameless buttons.
/// Its line is the database's "PowerA Core Controller" (20d6:a711, the same
/// family) under the Nano's id (20d6:a718); its evdev events (2026-10-29)
/// match it: Y B A X L R ZL ZR - + as buttons 0-9, right stick on a2 / a3.
pub const MAPPINGS: &str = "\
03000000d620000018a7000011010000,PowerA NSW Nano Wired controller,a:b1,b:b2,back:b8,dpdown:h0.4,dpleft:h0.8,dpright:h0.2,dpup:h0.1,guide:b12,leftshoulder:b4,leftstick:b10,lefttrigger:b6,leftx:a0,lefty:a1,rightshoulder:b5,rightstick:b11,righttrigger:b7,rightx:a2,righty:a3,start:b9,x:b0,y:b3,platform:Linux,
";

/// A game action a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Action {
    Draw,
    Fire,
    Binoculars,
    Map,
    Jump,
    Run,
    Call,
    NextWeapon,
    Crouch,
    NextCall,
    Pause,
    Exit,
    /// VR only.
    Recenter,
    /// The Modder's Edition's weapons: reload, rack, the firing mode.
    Reload,
    Rack,
    FireMode,
}

const ACTIONS: usize = 16;

impl Action {
    /// Every action, by its number.
    pub const ALL: [Action; ACTIONS] = [
        Action::Draw,
        Action::Fire,
        Action::Binoculars,
        Action::Map,
        Action::Jump,
        Action::Run,
        Action::Call,
        Action::NextWeapon,
        Action::Crouch,
        Action::NextCall,
        Action::Pause,
        Action::Exit,
        Action::Recenter,
        Action::Reload,
        Action::Rack,
        Action::FireMode,
    ];

    /// What the PC and Android menus call the action (`Recenter` is the
    /// lights there).
    pub fn name(self) -> &'static str {
        match self {
            Action::Draw => "Draw / holster",
            Action::Fire => "Fire",
            Action::Binoculars => "Binoculars",
            Action::Map => "Map",
            Action::Jump => "Jump",
            Action::Run => "Sprint",
            Action::Call => "Call (hold: choose)",
            Action::NextWeapon => "Next weapon",
            Action::Crouch => "Crouch",
            Action::NextCall => "Next call",
            Action::Pause => "Pause",
            Action::Exit => "Leave hunt",
            Action::Recenter => "Lights",
            Action::Reload => "Reload",
            Action::Rack => "Rack",
            Action::FireMode => "Firing mode",
        }
    }
}

/// Which button does which action: every button one action and every action
/// one button, so a rebinding swaps two buttons' actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PadMap([u8; BUTTONS]);

impl PadMap {
    /// The PC and Android layout: [`action`] with [`Frame::pc_layout`]'s
    /// face-button changes.
    pub fn pc_default() -> Self {
        let mut map = [0; BUTTONS];
        for b in Button::ALL {
            let mut f = Frame::default();
            if let Some(a) = action(b) {
                f.press(a);
            }
            let f = f.pc_layout();
            if let Some(a) = Action::ALL.into_iter().find(|&a| f.pressed(a)) {
                map[b.index()] = a as u8;
            }
        }
        Self(map)
    }

    pub fn action(&self, b: Button) -> Action {
        Action::ALL[usize::from(self.0[b.index()]).min(ACTIONS - 1)]
    }

    /// The button that does `a`.
    pub fn button_of(&self, a: Action) -> Button {
        Button::ALL
            .into_iter()
            .find(|&b| self.action(b) == a)
            .unwrap_or(Button::South)
    }

    /// Makes `b` do `a`: the button that did `a` takes what `b` did.
    pub fn bind(&mut self, a: Action, b: Button) {
        let (from, to) = (self.button_of(a).index(), b.index());
        self.0.swap(from, to);
    }

    /// The map as a comma-separated list of action numbers, by button.
    pub fn to_text(&self) -> String {
        let n: Vec<String> = self.0.iter().map(u8::to_string).collect();
        n.join(",")
    }

    /// The map `to_text` wrote; none unless it is a whole assignment.
    pub fn from_text(t: &str) -> Option<Self> {
        let mut map = [0u8; BUTTONS];
        let mut seen = [false; ACTIONS];
        let mut n = 0;
        for (i, v) in t.split(',').enumerate() {
            let v: usize = v.trim().parse().ok()?;
            if i >= BUTTONS || v >= ACTIONS || seen[v] {
                return None;
            }
            seen[v] = true;
            map[i] = v as u8;
            n += 1;
        }
        (n == BUTTONS).then_some(Self(map))
    }
}

impl Default for PadMap {
    fn default() -> Self {
        Self::pc_default()
    }
}

/// The buttons' layout set by the PC or Android settings; none: the
/// consoles' [`action`] layout.
static MAP: std::sync::Mutex<Option<PadMap>> = std::sync::Mutex::new(None);

/// Applies the player's layout to every [`Pads`] (`None`: the frontend's
/// own, the console layout).
pub fn set_map(map: Option<PadMap>) {
    if let Ok(mut m) = MAP.lock() {
        *m = map;
    }
}

fn custom_map() -> Option<PadMap> {
    MAP.lock().ok().and_then(|m| *m)
}

/// The layout: which button does what.
fn action(b: Button) -> Option<Action> {
    Some(match b {
        Button::L2 => Action::Draw,
        Button::R2 => Action::Fire,
        Button::L1 => Action::Binoculars,
        Button::R1 => Action::Map,
        Button::East => Action::Jump,
        Button::South => Action::Run,
        Button::North => Action::Call,
        Button::West => Action::NextWeapon,
        Button::DPadUp => Action::Crouch,
        Button::DPadDown => Action::NextCall,
        Button::Start => Action::Pause,
        Button::Select => Action::Exit,
        Button::RightThumb => Action::Recenter,
        Button::DPadLeft => Action::Reload,
        Button::DPadRight => Action::Rack,
        Button::LeftThumb => Action::FireMode,
    })
}

/// Sticks under this are still (worn pads drift).
const DEADZONE: f32 = 0.15;

/// `v` with a round deadzone, rescaled so just past it is near zero.
pub fn dead(v: [f32; 2]) -> [f32; 2] {
    let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if len < DEADZONE {
        return [0.0, 0.0];
    }
    let k = ((len - DEADZONE) / (1.0 - DEADZONE)).min(1.0) / len;
    [v[0] * k, v[1] * k]
}

/// This frame's pad state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    /// Left stick: x right, y forward (up), -1..1.
    pub walk: [f32; 2],
    /// Right stick: x right, y up, -1..1.
    pub look: [f32; 2],
    /// The D-pad held: x right, y up, -1 / 0 / 1 (also read as its actions:
    /// up crouch, down next call; the PC map moves its marker with it).
    pub dpad: [i8; 2],
    held: [bool; ACTIONS],
    pressed: [bool; ACTIONS],
    /// The last button that went down since the previous frame, whatever it
    /// does (the settings' rebinding waits for it).
    pub button: Option<Button>,
    /// The buttons were read through the player's [`PadMap`], which is the
    /// PC layout already.
    mapped: bool,
}

impl Frame {
    /// Xbox-labelled layout used by the PC and Android frontends (a
    /// [`PadMap`] set by the player is that layout already).
    pub fn pc_layout(mut self) -> Self {
        if self.mapped {
            return self;
        }
        for values in [&mut self.held, &mut self.pressed] {
            let old = *values;
            for (to, from) in [
                (Action::Jump, Action::Run),
                (Action::FireMode, Action::Jump),
                (Action::Call, Action::NextWeapon),
                (Action::NextWeapon, Action::Call),
                (Action::Run, Action::FireMode),
            ] {
                values[to as usize] = old[from as usize];
            }
        }
        self
    }

    /// `a` held, and pressed if it wasn't (on-screen buttons acting as a pad).
    pub fn hold(&mut self, a: Action, down: bool) {
        let i = a as usize;
        self.pressed[i] |= down && !self.held[i];
        self.held[i] |= down;
    }

    /// `a` pressed this frame (a tap), held for the frame too.
    pub fn press(&mut self, a: Action) {
        self.pressed[a as usize] = true;
        self.held[a as usize] = true;
    }

    /// `other`'s buttons too, and its sticks where they are pushed further.
    pub fn merge(&mut self, other: &Frame) {
        for i in 0..ACTIONS {
            self.held[i] |= other.held[i];
            self.pressed[i] |= other.pressed[i];
        }
        for (mine, theirs) in [(&mut self.walk, other.walk), (&mut self.look, other.look)] {
            if theirs[0].abs() + theirs[1].abs() > mine[0].abs() + mine[1].abs() {
                *mine = theirs;
            }
        }
    }

    pub fn held(&self, a: Action) -> bool {
        self.held[a as usize]
    }

    /// Went down this frame.
    pub fn pressed(&self, a: Action) -> bool {
        self.pressed[a as usize]
    }

    /// Any button down (the sticks aside).
    pub fn any_held(&self) -> bool {
        self.held.iter().any(|&h| h)
    }

    /// Anything pushed or pressed (to tell a pad is in use).
    pub fn active(&self) -> bool {
        self.held.iter().any(|&h| h)
            || self.walk != [0.0; 2]
            || self.look != [0.0; 2]
            || self.dpad != [0; 2]
    }
}

/// Every connected pad, read as one.
pub struct Pads {
    #[cfg(not(target_os = "android"))]
    gilrs: gilrs_pads::GilrsPads,
    held: [bool; ACTIONS],
    /// Went down since the last poll.
    pressed: [bool; ACTIONS],
    /// D-pad left, right, down, up held.
    dpad: [bool; 4],
    /// Sticks fed in by the frontend (Android), before the deadzone.
    walk: [f32; 2],
    look: [f32; 2],
    /// The last button that went down since the last poll.
    last: Option<Button>,
}

impl Default for Pads {
    fn default() -> Self {
        Self::new()
    }
}

impl Pads {
    /// No pad support (no input devices, no udev) means no pads, not an
    /// error: the game plays on without them.
    pub fn new() -> Self {
        Self {
            #[cfg(not(target_os = "android"))]
            gilrs: gilrs_pads::GilrsPads::new(),
            held: [false; ACTIONS],
            pressed: [false; ACTIONS],
            dpad: [false; 4],
            walk: [0.0; 2],
            look: [0.0; 2],
            last: None,
        }
    }

    /// The connected pads' names.
    pub fn names(&self) -> Vec<String> {
        #[cfg(not(target_os = "android"))]
        return self.gilrs.names();
        #[cfg(target_os = "android")]
        Vec::new()
    }

    /// A button went down or up.
    pub fn button(&mut self, b: Button, down: bool) {
        let d = match b {
            Button::DPadLeft => Some(0),
            Button::DPadRight => Some(1),
            Button::DPadDown => Some(2),
            Button::DPadUp => Some(3),
            _ => None,
        };
        if let Some(d) = d {
            self.dpad[d] = down;
        }
        if down {
            self.last = Some(b);
        }
        let layout = custom_map().map(|m| m.action(b));
        if let Some(a) = layout.or_else(|| action(b)) {
            let i = a as usize;
            self.pressed[i] |= down && !self.held[i];
            self.held[i] = down;
        }
    }

    /// The sticks now (x right, y up, -1..1), from the frontend.
    pub fn sticks(&mut self, walk: [f32; 2], look: [f32; 2]) {
        self.walk = walk;
        self.look = look;
    }

    /// This frame's state: the buttons since the last call, the sticks now.
    pub fn poll(&mut self) -> Frame {
        #[cfg(not(target_os = "android"))]
        let (walk, look) = {
            let mut events = Vec::new();
            let sticks = self.gilrs.poll(&mut events);
            for (b, down) in events {
                self.button(b, down);
            }
            sticks
        };
        #[cfg(target_os = "android")]
        let (walk, look) = ([0.0; 2], [0.0; 2]);
        let mut f = Frame {
            held: self.held,
            pressed: std::mem::take(&mut self.pressed),
            button: self.last.take(),
            mapped: custom_map().is_some(),
            ..Frame::default()
        };
        let axis = |neg: bool, pos: bool| i8::from(pos) - i8::from(neg);
        f.dpad = [
            axis(self.dpad[0], self.dpad[1]),
            axis(self.dpad[2], self.dpad[3]),
        ];
        let stronger = |a: [f32; 2], b: [f32; 2]| {
            if b[0].abs() + b[1].abs() > a[0].abs() + a[1].abs() {
                b
            } else {
                a
            }
        };
        f.walk = stronger(walk, dead(self.walk));
        f.look = stronger(look, dead(self.look));
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pc_layout_matches_xbox_labels_without_changing_the_console_frame() {
        for (button, original, pc) in [
            (Button::South, Action::Run, Action::Jump),
            (Button::East, Action::Jump, Action::FireMode),
            (Button::West, Action::NextWeapon, Action::Call),
            (Button::North, Action::Call, Action::NextWeapon),
            (Button::LeftThumb, Action::FireMode, Action::Run),
        ] {
            let mut f = Frame::default();
            f.press(action(button).unwrap());
            let mapped = f.pc_layout();
            assert!(f.pressed(original));
            assert!(mapped.pressed(pc) && mapped.held(pc));
            assert!(!mapped.pressed(original));
        }
        let mut f = Frame::default();
        f.press(Action::Reload);
        assert!(f.pc_layout().pressed(Action::Reload));
    }

    #[test]
    fn the_pc_default_map_is_the_pc_layout_and_rebinding_swaps() {
        let mut map = PadMap::pc_default();
        assert_eq!(map.action(Button::South), Action::Jump);
        assert_eq!(map.action(Button::R2), Action::Fire);
        map.bind(Action::Fire, Button::South);
        assert_eq!(map.action(Button::South), Action::Fire);
        // R2 took what A did.
        assert_eq!(map.action(Button::R2), Action::Jump);
        assert_eq!(map.button_of(Action::Fire), Button::South);
        assert_eq!(PadMap::from_text(&map.to_text()), Some(map));
        assert_eq!(PadMap::from_text("1,2,3"), None);
        assert_eq!(PadMap::from_text(&"0,".repeat(16)), None);
    }

    #[test]
    fn deadzone_is_round_and_rescaled() {
        assert_eq!(dead([0.1, 0.1]), [0.0, 0.0]);
        let [x, y] = dead([1.0, 0.0]);
        assert!((x - 1.0).abs() < 1e-6 && y == 0.0);
        let [x, _] = dead([0.2, 0.0]);
        assert!(x > 0.0 && x < 0.1);
    }

    #[test]
    fn fed_buttons_press_once_and_hold() {
        let mut p = Pads::new();
        p.button(Button::R2, true);
        let f = p.poll();
        assert!(f.pressed(Action::Fire) && f.held(Action::Fire));
        let f = p.poll();
        assert!(!f.pressed(Action::Fire) && f.held(Action::Fire));
        p.button(Button::R2, false);
        p.button(Button::DPadUp, true);
        let f = p.poll();
        assert!(!f.held(Action::Fire) && f.dpad == [0, 1] && f.held(Action::Crouch));
    }

    #[test]
    fn every_action_has_a_button() {
        let buttons = [
            Button::L2,
            Button::R2,
            Button::L1,
            Button::R1,
            Button::East,
            Button::South,
            Button::North,
            Button::West,
            Button::DPadUp,
            Button::DPadDown,
            Button::Start,
            Button::Select,
            Button::RightThumb,
            Button::DPadLeft,
            Button::DPadRight,
            Button::LeftThumb,
        ];
        let mut seen = [false; ACTIONS];
        for b in buttons {
            if let Some(a) = action(b) {
                seen[a as usize] = true;
            }
        }
        assert!(seen.iter().all(|&s| s));
    }
}

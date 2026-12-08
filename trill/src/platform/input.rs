//! Configurable input mapping for the live emulator sessions.
//!
//! - [`PhysicalInput`] describes a single binding source: keyboard
//!   key (iced's physical [`Code`], serialized as its Debug name,
//!   e.g. `"KeyZ"` / `"ArrowLeft"` / `"ShiftLeft"`), gamepad
//!   button, or gamepad axis past a threshold.
//! - [`Mapping`] is the per-GBA-key list of `PhysicalInput`s the
//!   user has assigned (so one GBA key can have multiple
//!   bindings — keyboard *and* controller).
//! - [`HeldState`] tracks what's currently pressed from keyboard +
//!   gamepad event streams. The session main loop combines
//!   `Mapping` + `HeldState` into the joyflags it pushes to the
//!   session.
//!
//! Keyboard bindings are layout-independent: we match on the
//! physical key's [`Code`] rather than the logical character it
//! produces, so a binding placed on the QWERTY `Z` position keeps
//! working on AZERTY (where that physical key types `W`).
//!
//! [`Code`]: iced::keyboard::key::Code

use gamepad_facade::Id as GamepadId;
use iced::keyboard::key::{Code, NativeCode, Physical};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Threshold past which an analog axis counts as "pressed" for a
/// d-pad binding. Matches the legacy app's `AXIS_THRESHOLD`
/// (i16 0x4000 → ~0.5 normalized).
pub const AXIS_THRESHOLD: f32 = 0.5;

/// A single binding source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
#[serde(rename_all = "snake_case")]
pub enum PhysicalInput {
    Key(KeyPhysical),
    Button(GamepadButton),
    Axis { axis: GamepadAxis, dir: AxisDir },
}

/// Thin wrapper around iced's [`Physical`] that adds serde
/// support — iced doesn't ship a `serde` feature. Serializes as
/// the `Code` Debug name (`"KeyZ"`, `"ArrowLeft"`, …) for known
/// codes, or `"<Platform>:<n>"` (e.g. `"Windows:42"`) for
/// unidentified scancodes so users can still bind exotic keys
/// we don't have a `Code` for.
///
/// [`Physical`]: iced::keyboard::key::Physical
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyPhysical(pub Physical);

impl Serialize for KeyPhysical {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        physical_to_string(&self.0).serialize(s)
    }
}

impl<'de> Deserialize<'de> for KeyPhysical {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        string_to_physical(&s)
            .map(KeyPhysical)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown physical key: {s}")))
    }
}

fn physical_to_string(p: &Physical) -> String {
    match p {
        Physical::Code(c) => format!("{c:?}"),
        Physical::Unidentified(NativeCode::Unidentified) => "Unidentified".into(),
        Physical::Unidentified(NativeCode::Android(n)) => format!("Android:{n}"),
        Physical::Unidentified(NativeCode::MacOS(n)) => format!("MacOS:{n}"),
        Physical::Unidentified(NativeCode::Windows(n)) => format!("Windows:{n}"),
        Physical::Unidentified(NativeCode::Xkb(n)) => format!("Xkb:{n}"),
    }
}

fn string_to_physical(s: &str) -> Option<Physical> {
    if s == "Unidentified" {
        return Some(Physical::Unidentified(NativeCode::Unidentified));
    }
    if let Some((platform, n)) = s.split_once(':') {
        let native = match platform {
            "Android" => NativeCode::Android(n.parse().ok()?),
            "MacOS" => NativeCode::MacOS(n.parse().ok()?),
            "Windows" => NativeCode::Windows(n.parse().ok()?),
            "Xkb" => NativeCode::Xkb(n.parse().ok()?),
            _ => return None,
        };
        return Some(Physical::Unidentified(native));
    }
    string_to_code(s).map(Physical::Code)
}

/// Parse a `Code` Debug-name back to the enum. Limited to the
/// subset users would actually bind for a GBA emulator.
fn string_to_code(s: &str) -> Option<Code> {
    Some(match s {
        // Letters
        "KeyA" => Code::KeyA,
        "KeyB" => Code::KeyB,
        "KeyC" => Code::KeyC,
        "KeyD" => Code::KeyD,
        "KeyE" => Code::KeyE,
        "KeyF" => Code::KeyF,
        "KeyG" => Code::KeyG,
        "KeyH" => Code::KeyH,
        "KeyI" => Code::KeyI,
        "KeyJ" => Code::KeyJ,
        "KeyK" => Code::KeyK,
        "KeyL" => Code::KeyL,
        "KeyM" => Code::KeyM,
        "KeyN" => Code::KeyN,
        "KeyO" => Code::KeyO,
        "KeyP" => Code::KeyP,
        "KeyQ" => Code::KeyQ,
        "KeyR" => Code::KeyR,
        "KeyS" => Code::KeyS,
        "KeyT" => Code::KeyT,
        "KeyU" => Code::KeyU,
        "KeyV" => Code::KeyV,
        "KeyW" => Code::KeyW,
        "KeyX" => Code::KeyX,
        "KeyY" => Code::KeyY,
        "KeyZ" => Code::KeyZ,
        // Digits
        "Digit0" => Code::Digit0,
        "Digit1" => Code::Digit1,
        "Digit2" => Code::Digit2,
        "Digit3" => Code::Digit3,
        "Digit4" => Code::Digit4,
        "Digit5" => Code::Digit5,
        "Digit6" => Code::Digit6,
        "Digit7" => Code::Digit7,
        "Digit8" => Code::Digit8,
        "Digit9" => Code::Digit9,
        // Arrows / navigation
        "ArrowLeft" => Code::ArrowLeft,
        "ArrowRight" => Code::ArrowRight,
        "ArrowUp" => Code::ArrowUp,
        "ArrowDown" => Code::ArrowDown,
        "Home" => Code::Home,
        "End" => Code::End,
        "PageUp" => Code::PageUp,
        "PageDown" => Code::PageDown,
        "Insert" => Code::Insert,
        "Delete" => Code::Delete,
        // Modifiers (physical: left/right are distinct)
        "ShiftLeft" => Code::ShiftLeft,
        "ShiftRight" => Code::ShiftRight,
        "ControlLeft" => Code::ControlLeft,
        "ControlRight" => Code::ControlRight,
        "AltLeft" => Code::AltLeft,
        "AltRight" => Code::AltRight,
        "SuperLeft" => Code::SuperLeft,
        "SuperRight" => Code::SuperRight,
        "CapsLock" => Code::CapsLock,
        // Misc
        "Enter" => Code::Enter,
        "Space" => Code::Space,
        "Tab" => Code::Tab,
        "Escape" => Code::Escape,
        "Backspace" => Code::Backspace,
        // Punctuation
        "Backquote" => Code::Backquote,
        "Minus" => Code::Minus,
        "Equal" => Code::Equal,
        "BracketLeft" => Code::BracketLeft,
        "BracketRight" => Code::BracketRight,
        "Backslash" => Code::Backslash,
        "Semicolon" => Code::Semicolon,
        "Quote" => Code::Quote,
        "Comma" => Code::Comma,
        "Period" => Code::Period,
        "Slash" => Code::Slash,
        // Function keys
        "F1" => Code::F1,
        "F2" => Code::F2,
        "F3" => Code::F3,
        "F4" => Code::F4,
        "F5" => Code::F5,
        "F6" => Code::F6,
        "F7" => Code::F7,
        "F8" => Code::F8,
        "F9" => Code::F9,
        "F10" => Code::F10,
        "F11" => Code::F11,
        "F12" => Code::F12,
        // Numpad
        "Numpad0" => Code::Numpad0,
        "Numpad1" => Code::Numpad1,
        "Numpad2" => Code::Numpad2,
        "Numpad3" => Code::Numpad3,
        "Numpad4" => Code::Numpad4,
        "Numpad5" => Code::Numpad5,
        "Numpad6" => Code::Numpad6,
        "Numpad7" => Code::Numpad7,
        "Numpad8" => Code::Numpad8,
        "Numpad9" => Code::Numpad9,
        "NumpadEnter" => Code::NumpadEnter,
        "NumpadAdd" => Code::NumpadAdd,
        "NumpadSubtract" => Code::NumpadSubtract,
        "NumpadMultiply" => Code::NumpadMultiply,
        "NumpadDivide" => Code::NumpadDivide,
        "NumpadDecimal" => Code::NumpadDecimal,
        _ => return None,
    })
}

/// Sign for an analog-axis binding (e.g. "left stick X past
/// negative threshold" = "left").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisDir {
    Positive,
    Negative,
}

/// Gamepad buttons we expose for binding — the full set SDL3 can
/// report, mapped from [`gamepad_facade::Button`] in [`Self::from_gamepad`].
/// This mirror carries the serde representation of the on-disk config
/// and the localized display labels, which the SDL-facing crate
/// deliberately doesn't. Beyond the standard Xbox/PS face/shoulder/d-pad
/// layout this covers the extras on fancier pads: the `Misc*`
/// share/capture-style buttons, the four back paddles, and the touchpad
/// click. Triggers aren't buttons here — SDL3 reports them as axes, so
/// bind them through [`GamepadAxis::TriggerLeft`] /
/// [`GamepadAxis::TriggerRight`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GamepadButton {
    South,  // A on Xbox, X on PS
    East,   // B on Xbox, Circle on PS
    West,   // X on Xbox, Square on PS
    North,  // Y on Xbox, Triangle on PS
    Select, // Back / Share
    Start,  // Start / Options
    Mode,   // Guide / PS button
    LeftThumb,
    RightThumb,
    LeftShoulder,
    RightShoulder,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
    Misc1,
    Misc2,
    Misc3,
    Misc4,
    Misc5,
    Misc6,
    RightPaddle1,
    LeftPaddle1,
    RightPaddle2,
    LeftPaddle2,
    Touchpad,
}

impl GamepadButton {
    pub fn from_gamepad(b: gamepad_facade::Button) -> Self {
        use gamepad_facade::Button as B;
        match b {
            B::South => Self::South,
            B::East => Self::East,
            B::West => Self::West,
            B::North => Self::North,
            B::Back => Self::Select,
            B::Start => Self::Start,
            B::Guide => Self::Mode,
            B::LeftStick => Self::LeftThumb,
            B::RightStick => Self::RightThumb,
            B::LeftShoulder => Self::LeftShoulder,
            B::RightShoulder => Self::RightShoulder,
            B::DPadUp => Self::DPadUp,
            B::DPadDown => Self::DPadDown,
            B::DPadLeft => Self::DPadLeft,
            B::DPadRight => Self::DPadRight,
            B::Misc1 => Self::Misc1,
            B::Misc2 => Self::Misc2,
            B::Misc3 => Self::Misc3,
            B::Misc4 => Self::Misc4,
            B::Misc5 => Self::Misc5,
            B::Misc6 => Self::Misc6,
            B::RightPaddle1 => Self::RightPaddle1,
            B::LeftPaddle1 => Self::LeftPaddle1,
            B::RightPaddle2 => Self::RightPaddle2,
            B::LeftPaddle2 => Self::LeftPaddle2,
            B::Touchpad => Self::Touchpad,
        }
    }

    /// Fluent key for this button's display label, resolved against
    /// the active locale by [`describe`]. (`Button` itself can't be
    /// localized in isolation — it doesn't carry a `lang`.)
    pub fn label_key(&self) -> &'static str {
        match self {
            Self::South => "input-gamepad-south",
            Self::East => "input-gamepad-east",
            Self::West => "input-gamepad-west",
            Self::North => "input-gamepad-north",
            Self::Select => "input-gamepad-select",
            Self::Start => "input-gamepad-start",
            Self::Mode => "input-gamepad-mode",
            Self::LeftThumb => "input-gamepad-left-thumb",
            Self::RightThumb => "input-gamepad-right-thumb",
            Self::LeftShoulder => "input-gamepad-left-shoulder",
            Self::RightShoulder => "input-gamepad-right-shoulder",
            Self::DPadUp => "input-gamepad-dpad-up",
            Self::DPadDown => "input-gamepad-dpad-down",
            Self::DPadLeft => "input-gamepad-dpad-left",
            Self::DPadRight => "input-gamepad-dpad-right",
            Self::Misc1 => "input-gamepad-misc1",
            Self::Misc2 => "input-gamepad-misc2",
            Self::Misc3 => "input-gamepad-misc3",
            Self::Misc4 => "input-gamepad-misc4",
            Self::Misc5 => "input-gamepad-misc5",
            Self::Misc6 => "input-gamepad-misc6",
            Self::RightPaddle1 => "input-gamepad-right-paddle1",
            Self::LeftPaddle1 => "input-gamepad-left-paddle1",
            Self::RightPaddle2 => "input-gamepad-right-paddle2",
            Self::LeftPaddle2 => "input-gamepad-left-paddle2",
            Self::Touchpad => "input-gamepad-touchpad",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GamepadAxis {
    LeftStickX,
    LeftStickY,
    RightStickX,
    RightStickY,
    TriggerLeft,
    TriggerRight,
}

impl GamepadAxis {
    /// Map a raw [`gamepad_facade::Axis`] to our binding-facing axis.
    pub fn from_gamepad(a: gamepad_facade::Axis) -> Self {
        use gamepad_facade::Axis as A;
        match a {
            A::LeftX => Self::LeftStickX,
            A::LeftY => Self::LeftStickY,
            A::RightX => Self::RightStickX,
            A::RightY => Self::RightStickY,
            A::TriggerLeft => Self::TriggerLeft,
            A::TriggerRight => Self::TriggerRight,
        }
    }

    /// Fluent key for this axis's display label, resolved against
    /// the active locale by [`describe`]. The `+`/`−` direction
    /// sign is prepended separately by the caller.
    pub fn label_key(&self) -> &'static str {
        match self {
            Self::LeftStickX => "input-gamepad-axis-left-stick-x",
            Self::LeftStickY => "input-gamepad-axis-left-stick-y",
            Self::RightStickX => "input-gamepad-axis-right-stick-x",
            Self::RightStickY => "input-gamepad-axis-right-stick-y",
            Self::TriggerLeft => "input-gamepad-axis-trigger-left",
            Self::TriggerRight => "input-gamepad-axis-trigger-right",
        }
    }
}

/// Per-GBA-key list of `PhysicalInput`. Each key can have
/// multiple bindings (kbd + gamepad simultaneously); pressing
/// any one of them counts as the GBA key being held.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mapping {
    pub up: Vec<PhysicalInput>,
    pub down: Vec<PhysicalInput>,
    pub left: Vec<PhysicalInput>,
    pub right: Vec<PhysicalInput>,
    pub a: Vec<PhysicalInput>,
    pub b: Vec<PhysicalInput>,
    /// DS only — GBA engines mask the bit off.
    pub x: Vec<PhysicalInput>,
    /// DS only — GBA engines mask the bit off.
    pub y: Vec<PhysicalInput>,
    pub l: Vec<PhysicalInput>,
    pub r: Vec<PhysicalInput>,
    pub start: Vec<PhysicalInput>,
    pub select: Vec<PhysicalInput>,
    /// DS only — holds white noise on the console's microphone, which
    /// is what a cart asking to be blown into hears. GBA engines mask
    /// the bit off like they do X and Y.
    pub mic: Vec<PhysicalInput>,
    pub speed_up: Vec<PhysicalInput>,
    /// User-defined macros: timelines of console keys that play when
    /// the macro's trigger input is pressed, optionally limited to one
    /// game. Managed from the Input settings' macro dialog.
    pub macros: Vec<Macro>,
    /// In GBA games, Y (a DS-only key the GBA ignores) presses B and
    /// Left together. Has no effect in DS games.
    pub y_as_b_left: bool,
}

impl Default for Mapping {
    fn default() -> Self {
        // Matches the legacy app's defaults: arrows + WASD-ish
        // for L/R, Z/X for A/B, Enter/Space for Start/Select.
        // Speed-up = LShift. Controller defaults track the
        // legacy app's Xbox-layout bindings.
        let key = |c| PhysicalInput::Key(KeyPhysical(Physical::Code(c)));
        let btn = PhysicalInput::Button;
        let axis = |axis, dir| PhysicalInput::Axis { axis, dir };
        Self {
            up: vec![
                key(Code::ArrowUp),
                btn(GamepadButton::DPadUp),
                axis(GamepadAxis::LeftStickY, AxisDir::Negative),
            ],
            down: vec![
                key(Code::ArrowDown),
                btn(GamepadButton::DPadDown),
                axis(GamepadAxis::LeftStickY, AxisDir::Positive),
            ],
            left: vec![
                key(Code::ArrowLeft),
                btn(GamepadButton::DPadLeft),
                axis(GamepadAxis::LeftStickX, AxisDir::Negative),
            ],
            right: vec![
                key(Code::ArrowRight),
                btn(GamepadButton::DPadRight),
                axis(GamepadAxis::LeftStickX, AxisDir::Positive),
            ],
            a: vec![key(Code::KeyZ), btn(GamepadButton::South)],
            b: vec![key(Code::KeyX), btn(GamepadButton::East)],
            // DS face pair; pad positions complete the diamond (DS X
            // on top, Y on the left).
            x: vec![key(Code::KeyQ), btn(GamepadButton::North)],
            y: vec![key(Code::KeyW), btn(GamepadButton::West)],
            l: vec![key(Code::KeyA), btn(GamepadButton::LeftShoulder)],
            r: vec![key(Code::KeyS), btn(GamepadButton::RightShoulder)],
            start: vec![key(Code::Enter), btn(GamepadButton::Start)],
            select: vec![key(Code::Space), btn(GamepadButton::Select)],
            // No pad default: the DS's mic has no button to inherit, and
            // a face button spent on it would be one a DS player can't
            // spare.
            mic: vec![key(Code::KeyE)],
            speed_up: vec![key(Code::ShiftLeft)],
            macros: Vec::new(),
            y_as_b_left: false,
        }
    }
}

impl Mapping {
    /// The binding list for one mapped key. Used by the settings
    /// editor's console view to look up each key it draws.
    pub fn slot(&self, key: MappedKey) -> &Vec<PhysicalInput> {
        match key {
            MappedKey::Up => &self.up,
            MappedKey::Down => &self.down,
            MappedKey::Left => &self.left,
            MappedKey::Right => &self.right,
            MappedKey::A => &self.a,
            MappedKey::B => &self.b,
            MappedKey::X => &self.x,
            MappedKey::Y => &self.y,
            MappedKey::L => &self.l,
            MappedKey::R => &self.r,
            MappedKey::Start => &self.start,
            MappedKey::Select => &self.select,
            MappedKey::Mic => &self.mic,
            MappedKey::SpeedUp => &self.speed_up,
        }
    }

    pub fn slot_mut(&mut self, key: MappedKey) -> &mut Vec<PhysicalInput> {
        match key {
            MappedKey::Up => &mut self.up,
            MappedKey::Down => &mut self.down,
            MappedKey::Left => &mut self.left,
            MappedKey::Right => &mut self.right,
            MappedKey::A => &mut self.a,
            MappedKey::B => &mut self.b,
            MappedKey::X => &mut self.x,
            MappedKey::Y => &mut self.y,
            MappedKey::L => &mut self.l,
            MappedKey::R => &mut self.r,
            MappedKey::Start => &mut self.start,
            MappedKey::Select => &mut self.select,
            MappedKey::Mic => &mut self.mic,
            MappedKey::SpeedUp => &mut self.speed_up,
        }
    }

    /// Compute the joyflag bitmask for the supplied held state — the
    /// pad plus the DS's mic, which is a bit of the same word because
    /// everything downstream carries that word and nothing else.
    /// Speed-up is not in it: it is the host's own knob, not the
    /// console's input, so check it separately via
    /// [`Self::speed_up_held`].
    pub fn to_joyflags(&self, state: &HeldState) -> u32 {
        self.to_joyflags_without(state, &[])
    }

    /// [`Self::to_joyflags`], ignoring the inputs in `skip`: the inputs of
    /// a held combination trigger, so its keys don't also press the
    /// console keys they're bound to.
    pub fn to_joyflags_without(&self, state: &HeldState, skip: &[PhysicalInput]) -> u32 {
        use trill_session::keys;
        let bit_if = |slot: &Vec<PhysicalInput>, bit: u32| -> u32 {
            if slot
                .iter()
                .any(|p| state.is_active(p) && !skip.iter().any(|s| same_source(s, p)))
            {
                bit
            } else {
                0
            }
        };
        bit_if(&self.up, keys::UP)
            | bit_if(&self.down, keys::DOWN)
            | bit_if(&self.left, keys::LEFT)
            | bit_if(&self.right, keys::RIGHT)
            | bit_if(&self.a, keys::A)
            | bit_if(&self.b, keys::B)
            | bit_if(&self.x, keys::X)
            | bit_if(&self.y, keys::Y)
            | bit_if(&self.l, keys::L)
            | bit_if(&self.r, keys::R)
            | bit_if(&self.start, keys::START)
            | bit_if(&self.select, keys::SELECT)
            | bit_if(&self.mic, keys::MIC)
    }

    /// Apply the Y-as-B+Left option to the final joyflags for the game
    /// whose family id is `family`. DS games keep Y as it is.
    pub fn remap_y(&self, keys: u32, family: &str) -> u32 {
        use trill_session::keys as k;
        if self.y_as_b_left && !is_ds_family(family) && keys & k::Y != 0 {
            (keys & !k::Y) | k::B | k::LEFT
        } else {
            keys
        }
    }

    /// Whether any macro, or the Y-as-B+Left remap, would play in the
    /// game whose family id is `family`. This is what the netplay lobby
    /// announces to the opponent.
    pub fn macros_active(&self, family: &str) -> bool {
        let macro_plays = self
            .macros
            .iter()
            .any(|m| !m.trigger.is_empty() && !m.steps.is_empty() && m.game.applies_to(family));
        macro_plays || (self.y_as_b_left && !is_ds_family(family))
    }

    pub fn speed_up_held(&self, state: &HeldState) -> bool {
        self.speed_up.iter().any(|p| state.is_active(p))
    }
}

/// The console inputs the user can rebind, plus the host's own
/// speed-up. Drives the settings UI layout + the per-key add/remove
/// flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MappedKey {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    L,
    R,
    Start,
    Select,
    /// DS only: white noise on the microphone.
    Mic,
    SpeedUp,
}

impl MappedKey {
    /// Console keys a macro can press, in the order the settings UI
    /// lists them. Leaves out the mic (a held noise, not a button) and
    /// the host-side keys.
    pub const COMBO: [MappedKey; 12] = [
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::A,
        Self::B,
        Self::X,
        Self::Y,
        Self::L,
        Self::R,
        Self::Start,
        Self::Select,
    ];

    /// The joyflag bit for a console key; `None` for the mic and
    /// speed-up, which a macro cannot press.
    pub fn joyflag(self) -> Option<u32> {
        use trill_session::keys;
        Some(match self {
            Self::Up => keys::UP,
            Self::Down => keys::DOWN,
            Self::Left => keys::LEFT,
            Self::Right => keys::RIGHT,
            Self::A => keys::A,
            Self::B => keys::B,
            Self::X => keys::X,
            Self::Y => keys::Y,
            Self::L => keys::L,
            Self::R => keys::R,
            Self::Start => keys::START,
            Self::Select => keys::SELECT,
            Self::Mic | Self::SpeedUp => return None,
        })
    }
}

/// Atomic input event fed to the held-state tracker. Carries the raw
/// key/button/axis info so both consumers — the session's joyflag
/// pipeline and the input settings pane's live binding highlight —
/// share one normalized stream (see
/// [`crate::platform::input_capture::Input::to_event`]).
///
/// Gamepad events are tagged with the source [`GamepadId`]: the
/// [`gamepad_facade`] crate emits per-device now, and [`HeldState`]
/// coalesces every pad into one logical controller (see its docs).
#[derive(Debug, Clone)]
pub enum Event {
    Key {
        physical: Physical,
        pressed: bool,
    },
    Button {
        id: GamepadId,
        button: GamepadButton,
        pressed: bool,
    },
    Axis {
        id: GamepadId,
        axis: GamepadAxis,
        value: f32,
    },
    /// Controller dropped — drop that pad's held state so its
    /// disconnected buttons don't read as still-held (other pads
    /// stay put).
    GamepadDisconnected {
        id: GamepadId,
    },
}

/// Live held-input state combined from keyboard + every connected
/// gamepad. The session loop updates this on every key/gamepad
/// event then asks the Mapping to compute the resulting joyflags.
///
/// Gamepad state is tracked per device: the [`gamepad_facade`] crate
/// reports each pad's buttons/axes separately, and this type does the
/// coalescing — a binding counts as held if *any* connected pad holds
/// it. Keeping the pads separate is what lets one controller unplug
/// (dropping just its entry) without wiping another's held buttons.
#[derive(Default)]
pub struct HeldState {
    keys: HashSet<Physical>,
    gamepads: HashMap<GamepadId, GamepadHeld>,
}

/// One connected pad's held buttons + last-known axis values.
#[derive(Default)]
struct GamepadHeld {
    buttons: HashSet<GamepadButton>,
    /// Per-axis last-known normalized value in [-1, 1]. Bindings
    /// trigger when |value| crosses [`AXIS_THRESHOLD`].
    axes: HashMap<GamepadAxis, f32>,
}

impl HeldState {
    /// Fold one event into the held sets.
    pub fn apply(&mut self, ev: &Event) {
        match *ev {
            Event::Key { physical, pressed } => self.set_key(physical, pressed),
            Event::Button { id, button, pressed } => self.set_button(id, button, pressed),
            Event::Axis { id, axis, value } => self.set_axis(id, axis, value),
            Event::GamepadDisconnected { id } => self.remove_gamepad(id),
        }
    }

    pub fn set_key(&mut self, physical: Physical, pressed: bool) {
        if pressed {
            self.keys.insert(physical);
        } else {
            self.keys.remove(&physical);
        }
    }

    pub fn set_button(&mut self, id: GamepadId, b: GamepadButton, pressed: bool) {
        let pad = self.gamepads.entry(id).or_default();
        if pressed {
            pad.buttons.insert(b);
        } else {
            pad.buttons.remove(&b);
        }
    }

    pub fn set_axis(&mut self, id: GamepadId, a: GamepadAxis, value: f32) {
        self.gamepads.entry(id).or_default().axes.insert(a, value);
    }

    /// Drop a disconnected pad's held state so stuck-pressed buttons
    /// don't leak across reconnects. Other connected pads are untouched.
    pub fn remove_gamepad(&mut self, id: GamepadId) {
        self.gamepads.remove(&id);
    }

    /// Whether every input of a trigger combination is held. A modifier
    /// key matches either side, so a trigger recorded as Left Ctrl + D
    /// also fires with Right Ctrl + D. An empty combination never is.
    pub fn chord_active(&self, chord: &[PhysicalInput]) -> bool {
        !chord.is_empty()
            && chord.iter().all(|p| match p {
                PhysicalInput::Key(KeyPhysical(Physical::Code(c))) => match other_side(*c) {
                    Some(twin) => self.keys.contains(&Physical::Code(*c)) || self.keys.contains(&Physical::Code(twin)),
                    None => self.is_active(p),
                },
                _ => self.is_active(p),
            })
    }

    pub fn is_active(&self, p: &PhysicalInput) -> bool {
        match p {
            PhysicalInput::Key(c) => self.keys.contains(&c.0),
            // Coalesce across pads: held on any connected controller counts.
            PhysicalInput::Button(b) => self.gamepads.values().any(|pad| pad.buttons.contains(b)),
            PhysicalInput::Axis { axis, dir } => self.gamepads.values().any(|pad| {
                let v = pad.axes.get(axis).copied().unwrap_or(0.0);
                match dir {
                    AxisDir::Positive => v > AXIS_THRESHOLD,
                    AxisDir::Negative => v < -AXIS_THRESHOLD,
                }
            }),
        }
    }
}

/// The same modifier on the other side of the keyboard.
fn other_side(c: Code) -> Option<Code> {
    Some(match c {
        Code::ControlLeft => Code::ControlRight,
        Code::ControlRight => Code::ControlLeft,
        Code::ShiftLeft => Code::ShiftRight,
        Code::ShiftRight => Code::ShiftLeft,
        Code::AltLeft => Code::AltRight,
        Code::AltRight => Code::AltLeft,
        Code::SuperLeft => Code::SuperRight,
        Code::SuperRight => Code::SuperLeft,
        _ => return None,
    })
}

/// Whether two inputs come from the same physical source: equal, the
/// same modifier on either side, or the same analog axis in either
/// direction.
pub fn same_source(a: &PhysicalInput, b: &PhysicalInput) -> bool {
    match (a, b) {
        (PhysicalInput::Key(KeyPhysical(Physical::Code(x))), PhysicalInput::Key(KeyPhysical(Physical::Code(y)))) => {
            x == y || other_side(*x) == Some(*y)
        }
        (PhysicalInput::Axis { axis: x, .. }, PhysicalInput::Axis { axis: y, .. }) => x == y,
        _ => a == b,
    }
}

/// A trigger combination for display, e.g. `Ctrl + KeyD` or
/// `West + D-Pad Up`. Modifiers read as their plain names.
pub fn describe_chord(lang: &unic_langid::LanguageIdentifier, chord: &[PhysicalInput]) -> String {
    chord
        .iter()
        .map(|p| match p {
            PhysicalInput::Key(KeyPhysical(Physical::Code(c))) => match c {
                Code::ControlLeft | Code::ControlRight => "Ctrl".to_string(),
                Code::ShiftLeft | Code::ShiftRight => "Shift".to_string(),
                Code::AltLeft | Code::AltRight => "Alt".to_string(),
                Code::SuperLeft | Code::SuperRight => "Super".to_string(),
                _ => describe(lang, p).1,
            },
            _ => describe(lang, p).1,
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// What kind of physical source produced a binding. Used by the
/// settings UI to pick the right Lucide glyph for the chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescribeKind {
    Keyboard,
    Gamepad,
}

/// Pretty-print a binding for the settings UI. Returns the source
/// kind (for the chip's Lucide glyph) and a label. Gamepad button
/// names are localized via the active locale; keyboard key names
/// are physical [`Code`] identifiers and stay as-is.
pub fn describe(lang: &unic_langid::LanguageIdentifier, p: &PhysicalInput) -> (DescribeKind, String) {
    match p {
        PhysicalInput::Key(c) => (DescribeKind::Keyboard, physical_to_string(&c.0)),
        PhysicalInput::Button(b) => (DescribeKind::Gamepad, crate::i18n::t(lang, b.label_key())),
        PhysicalInput::Axis { axis, dir } => {
            let sign = match dir {
                AxisDir::Positive => "+",
                AxisDir::Negative => "−",
            };
            let name = crate::i18n::t(lang, axis.label_key());
            (DescribeKind::Gamepad, format!("{sign}{name}"))
        }
    }
}

/// Whether a game family runs on the DS rather than the GBA.
fn is_ds_family(family: &str) -> bool {
    matches!(family, "bn5ds" | "exe5ds" | "exeoss")
}

/// Which games a macro plays in. Each Exe variant also covers that
/// game's Battle Network release and related editions, so a macro
/// recorded for one reads the same on its siblings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroGame {
    #[default]
    All,
    Exe1,
    Exe2,
    Exe3,
    Exe4,
    Exe5,
    Exe6,
}

impl MacroGame {
    pub const ALL: [MacroGame; 7] = [
        Self::All,
        Self::Exe1,
        Self::Exe2,
        Self::Exe3,
        Self::Exe4,
        Self::Exe5,
        Self::Exe6,
    ];

    /// Family ids (see `trill_gamesupport::Family::id`) this choice
    /// covers. Empty for [`Self::All`], which covers every game.
    fn family_ids(self) -> &'static [&'static str] {
        match self {
            Self::All => &[],
            Self::Exe1 => &["exe1", "bn1", "exeoss"],
            Self::Exe2 => &["exe2", "bn2"],
            Self::Exe3 => &["exe3", "bn3"],
            Self::Exe4 => &["exe4", "bn4", "exe45"],
            Self::Exe5 => &["exe5", "bn5", "exe5ds", "bn5ds"],
            Self::Exe6 => &["exe6", "bn6"],
        }
    }

    /// Whether a macro with this setting plays in the game whose
    /// family id is `family`.
    pub fn applies_to(self, family: &str) -> bool {
        self == Self::All || self.family_ids().contains(&family)
    }

    /// Display name for a specific game choice; `None` for
    /// [`Self::All`], whose label is localized by the caller.
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Exe1 => Some("EXE1 (BN1, OSS)"),
            Self::Exe2 => Some("EXE2 (BN2)"),
            Self::Exe3 => Some("EXE3 (BN3)"),
            Self::Exe4 => Some("EXE4 (BN4, EXE4.5)"),
            Self::Exe5 => Some("EXE5 (BN5, EXE5DS)"),
            Self::Exe6 => Some("EXE6 (BN6)"),
        }
    }
}

/// Longest a single macro step may hold, in milliseconds.
pub const MAX_STEP_MS: u32 = 60_000;
/// Shortest a macro step may hold, in milliseconds: the minimum input
/// latency, below which the game would not see the step.
pub const MIN_STEP_MS: u32 = 30;

/// One slice of a macro's timeline: hold exactly `keys` for `hold_ms`.
/// An empty `keys` is a pause.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacroStep {
    pub keys: Vec<MappedKey>,
    pub hold_ms: u32,
}

impl MacroStep {
    /// How long the step lasts when played: never below [`MIN_STEP_MS`],
    /// even for a config edited by hand.
    pub fn effective_ms(&self) -> u32 {
        self.hold_ms.max(MIN_STEP_MS)
    }
}

/// Most inputs one trigger combination may have.
pub const MAX_TRIGGER_INPUTS: usize = 4;

/// Reads a macro trigger written either as a combination (a list) or by
/// an older build as a single input or `null`.
fn de_trigger<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<PhysicalInput>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Repr {
        Many(Vec<PhysicalInput>),
        One(PhysicalInput),
    }
    Ok(match Option::<Repr>::deserialize(d)? {
        None => Vec::new(),
        Some(Repr::One(p)) => vec![p],
        Some(Repr::Many(v)) => v,
    })
}

/// A user-defined key sequence started by pressing `trigger`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Macro {
    pub name: String,
    /// The inputs that start the macro when all are held together: one
    /// key or button, or a combination such as Ctrl + D or X + Up. A
    /// macro without any never plays.
    #[serde(deserialize_with = "de_trigger")]
    pub trigger: Vec<PhysicalInput>,
    pub game: MacroGame,
    pub steps: Vec<MacroStep>,
}

impl Macro {
    /// Total length of the timeline in milliseconds.
    pub fn duration_ms(&self) -> u64 {
        self.steps.iter().map(|s| u64::from(s.effective_ms())).sum()
    }

    /// The joyflags the macro holds `elapsed_ms` after it started, or
    /// `None` once the timeline has finished.
    pub fn flags_at(&self, elapsed_ms: u64) -> Option<u32> {
        let mut end = 0u64;
        for step in &self.steps {
            end += u64::from(step.effective_ms());
            if elapsed_ms < end {
                return Some(step.keys.iter().fold(0, |acc, k| acc | k.joyflag().unwrap_or(0)));
            }
        }
        None
    }
}

/// Runs a session's macros: starts one on the rising edge of its
/// trigger and reports the joyflags every running macro holds.
#[derive(Default)]
pub struct MacroPlayer {
    /// Macro index and start time of every macro now playing.
    running: Vec<(usize, std::time::Instant)>,
    /// Whether each macro's trigger was held at the last update.
    was_down: Vec<bool>,
    /// Inputs of the combination triggers held right now; see
    /// [`Self::suppressed`].
    suppressed: Vec<PhysicalInput>,
}

impl MacroPlayer {
    /// True while a macro is mid-timeline, so the caller keeps ticking
    /// [`Self::update`] even without input events.
    pub fn is_running(&self) -> bool {
        !self.running.is_empty()
    }

    /// Inputs that make up a fully held combination trigger, as of the
    /// last [`Self::update`]. The caller leaves them out of the player's
    /// own input so X + Up starts the macro without also pressing Up.
    /// Single-input triggers are not included: they keep whatever
    /// console key they are also bound to, as before.
    pub fn suppressed(&self) -> &[PhysicalInput] {
        &self.suppressed
    }

    /// Advance to `now`. `family` is the active game's family id, or
    /// `None` when no game is running (nothing starts then). Returns
    /// the joyflags to OR into the player's own input.
    pub fn update(&mut self, macros: &[Macro], held: &HeldState, family: Option<&str>, now: std::time::Instant) -> u32 {
        self.was_down.resize(macros.len(), false);
        self.running.retain(|(i, _)| *i < macros.len());
        self.suppressed.clear();
        for (i, m) in macros.iter().enumerate() {
            let down = held.chord_active(&m.trigger);
            let applies = family.is_some_and(|f| m.game.applies_to(f));
            if down && applies && m.trigger.len() > 1 {
                self.suppressed.extend(m.trigger.iter().copied());
            }
            if down && !self.was_down[i] && applies && !m.steps.is_empty() {
                // Pressing again restarts the macro from the top.
                self.running.retain(|(j, _)| *j != i);
                self.running.push((i, now));
            }
            self.was_down[i] = down;
        }
        let mut flags = 0;
        self.running.retain(|(i, start)| {
            let elapsed = now.saturating_duration_since(*start).as_millis() as u64;
            match macros[*i].flags_at(elapsed) {
                Some(f) => {
                    flags |= f;
                    true
                }
                None => false,
            }
        });
        flags
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn key_f() -> PhysicalInput {
        PhysicalInput::Key(KeyPhysical(Physical::Code(Code::KeyF)))
    }

    fn sample() -> Macro {
        Macro {
            name: "AB".into(),
            trigger: vec![key_f()],
            game: MacroGame::Exe6,
            steps: vec![
                MacroStep {
                    keys: vec![MappedKey::A, MappedKey::B],
                    hold_ms: 100,
                },
                MacroStep {
                    keys: vec![],
                    hold_ms: 50,
                },
                MacroStep {
                    keys: vec![MappedKey::L],
                    hold_ms: 100,
                },
            ],
        }
    }

    #[test]
    fn timeline_flags() {
        use trill_session::keys;
        let m = sample();
        assert_eq!(m.duration_ms(), 250);
        assert_eq!(m.flags_at(0), Some(keys::A | keys::B));
        assert_eq!(m.flags_at(99), Some(keys::A | keys::B));
        assert_eq!(m.flags_at(100), Some(0));
        assert_eq!(m.flags_at(150), Some(keys::L));
        assert_eq!(m.flags_at(250), None);
    }

    #[test]
    fn steps_never_play_shorter_than_the_minimum() {
        let m = Macro {
            steps: vec![
                MacroStep {
                    keys: vec![MappedKey::A],
                    hold_ms: 1,
                },
                MacroStep {
                    keys: vec![],
                    hold_ms: 0,
                },
            ],
            ..Macro::default()
        };
        assert_eq!(m.duration_ms(), u64::from(2 * MIN_STEP_MS));
        assert!(m.flags_at(u64::from(MIN_STEP_MS) - 1).is_some());
        assert_eq!(m.flags_at(u64::from(MIN_STEP_MS)), Some(0));
    }

    #[test]
    fn game_scopes() {
        assert!(MacroGame::All.applies_to("bcc"));
        assert!(MacroGame::Exe1.applies_to("exeoss"));
        assert!(MacroGame::Exe4.applies_to("exe45"));
        assert!(MacroGame::Exe5.applies_to("bn5ds"));
        assert!(!MacroGame::Exe6.applies_to("exe5"));
    }

    #[test]
    fn player_starts_on_trigger_in_matching_game_only() {
        use trill_session::keys;
        let macros = vec![sample()];
        let mut held = HeldState::default();
        let mut player = MacroPlayer::default();
        let t0 = Instant::now();

        // Wrong game: the trigger does nothing.
        held.set_key(Physical::Code(Code::KeyF), true);
        assert_eq!(player.update(&macros, &held, Some("exe5"), t0), 0);
        assert!(!player.is_running());
        held.set_key(Physical::Code(Code::KeyF), false);
        player.update(&macros, &held, Some("exe6"), t0);

        // Right game: plays through, even after the trigger is released.
        held.set_key(Physical::Code(Code::KeyF), true);
        assert_eq!(player.update(&macros, &held, Some("exe6"), t0), keys::A | keys::B);
        held.set_key(Physical::Code(Code::KeyF), false);
        let t1 = t0 + Duration::from_millis(160);
        assert_eq!(player.update(&macros, &held, Some("exe6"), t1), keys::L);
        let t2 = t0 + Duration::from_millis(300);
        assert_eq!(player.update(&macros, &held, Some("exe6"), t2), 0);
        assert!(!player.is_running());
    }

    #[test]
    fn y_as_b_left_only_in_gba_games() {
        use trill_session::keys;
        let mut mapping = Mapping::default();
        assert_eq!(mapping.remap_y(keys::Y, "exe6"), keys::Y);
        mapping.y_as_b_left = true;
        assert_eq!(
            mapping.remap_y(keys::Y | keys::A, "exe6"),
            keys::A | keys::B | keys::LEFT
        );
        assert_eq!(mapping.remap_y(keys::Y, "bn5ds"), keys::Y);
        assert_eq!(mapping.remap_y(keys::Y, "exeoss"), keys::Y);
        assert_eq!(mapping.remap_y(keys::A, "exe6"), keys::A);
    }

    #[test]
    fn macros_active_follows_scope_and_trigger() {
        let mut mapping = Mapping::default();
        assert!(!mapping.macros_active("exe6"));
        mapping.y_as_b_left = true;
        assert!(mapping.macros_active("exe6"));
        assert!(!mapping.macros_active("exeoss"));
        mapping.y_as_b_left = false;
        let mut m = sample();
        mapping.macros.push(m.clone());
        assert!(mapping.macros_active("bn6"));
        assert!(!mapping.macros_active("exe5"));
        // A macro without a trigger can never play.
        m.trigger = Vec::new();
        mapping.macros = vec![m];
        assert!(!mapping.macros_active("exe6"));
    }

    #[test]
    fn combination_trigger_needs_every_input_and_hides_them() {
        use trill_session::keys;
        let mut m = sample();
        m.trigger = vec![
            PhysicalInput::Key(KeyPhysical(Physical::Code(Code::ControlLeft))),
            PhysicalInput::Key(KeyPhysical(Physical::Code(Code::ArrowUp))),
        ];
        let mut mapping = Mapping::default();
        mapping.macros = vec![m];
        let mut held = HeldState::default();
        let mut player = MacroPlayer::default();
        let t0 = Instant::now();

        // Up alone is the console's Up, and starts nothing.
        held.set_key(Physical::Code(Code::ArrowUp), true);
        assert_eq!(player.update(&mapping.macros, &held, Some("exe6"), t0), 0);
        assert_eq!(mapping.to_joyflags_without(&held, player.suppressed()), keys::UP);

        // Right Ctrl completes the combination recorded with Left Ctrl.
        held.set_key(Physical::Code(Code::ControlRight), true);
        assert_eq!(
            player.update(&mapping.macros, &held, Some("exe6"), t0),
            keys::A | keys::B
        );
        assert_eq!(mapping.to_joyflags_without(&held, player.suppressed()), 0);
    }

    #[test]
    fn old_single_input_triggers_still_load() {
        let one: Macro = serde_json::from_str(r#"{"trigger":{"kind":"key","value":"KeyF"}}"#).unwrap();
        assert_eq!(one.trigger, vec![key_f()]);
        let none: Macro = serde_json::from_str(r#"{"trigger":null}"#).unwrap();
        assert!(none.trigger.is_empty());
        let missing: Macro = serde_json::from_str("{}").unwrap();
        assert!(missing.trigger.is_empty());
    }

    #[test]
    fn mapping_without_macros_still_loads() {
        let mapping: Mapping = serde_json::from_str("{}").unwrap();
        assert!(mapping.macros.is_empty());
    }
}

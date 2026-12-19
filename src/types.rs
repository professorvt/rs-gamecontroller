//! Shared types of the gamepad engine.

use std::collections::HashMap;

/// One of the 17 buttons. The order is the evaluation order and the default raw index (W3C standard layout).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Button {
    /// Bottom face button (Cross).
    A,
    /// Right face button (Circle).
    B,
    /// Left face button (Square).
    X,
    /// Top face button (Triangle).
    Y,
    /// Left shoulder.
    L1,
    /// Right shoulder.
    R1,
    /// Left trigger.
    L2,
    /// Right trigger.
    R2,
    /// Select, Back or Share.
    Select,
    /// Start or Options.
    Start,
    /// Left stick click.
    L3,
    /// Right stick click.
    R3,
    /// D-Pad up.
    Up,
    /// D-Pad down.
    Down,
    /// D-Pad left.
    Left,
    /// D-Pad right.
    Right,
    /// Guide, Home or PS button.
    Menu,
}

impl Button {
    /// All buttons in evaluation order.
    pub const ALL: [Button; 17] = [
        Button::A,
        Button::B,
        Button::X,
        Button::Y,
        Button::L1,
        Button::R1,
        Button::L2,
        Button::R2,
        Button::Select,
        Button::Start,
        Button::L3,
        Button::R3,
        Button::Up,
        Button::Down,
        Button::Left,
        Button::Right,
        Button::Menu,
    ];

    /// The position of the button in [`Button::ALL`] (also the default raw button index).
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }
}

/// An analog stick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stick {
    /// The left stick.
    Left,
    /// The right stick.
    Right,
}

impl Stick {
    pub(crate) fn index(self) -> usize {
        self as usize
    }
}

/// A button or a stick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Input {
    /// A button.
    Button(Button),
    /// A stick.
    Stick(Stick),
}

impl From<Button> for Input {
    fn from(button: Button) -> Self {
        Input::Button(button)
    }
}

impl From<Stick> for Input {
    fn from(stick: Stick) -> Self {
        Input::Stick(stick)
    }
}

/// The filtered position of a stick. Up is negative `y`, like the W3C Gamepad API.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StickValue {
    /// Horizontal position, -1.0 to 1.0.
    pub x: f64,
    /// Vertical position, -1.0 to 1.0.
    pub y: f64,
}

/// A platform-neutral raw input frame. Indexes follow the gamepad's button and axis mapping.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// Pressed states.
    pub buttons: Vec<bool>,
    /// Axis values.
    pub axes: Vec<f64>,
}

/// Maps the logical sticks to raw axis indexes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AxisMap {
    /// Raw index of the left stick X axis.
    pub left_x: usize,
    /// Raw index of the left stick Y axis.
    pub left_y: usize,
    /// Raw index of the right stick X axis.
    pub right_x: usize,
    /// Raw index of the right stick Y axis.
    pub right_y: usize,
}

impl Default for AxisMap {
    fn default() -> Self {
        AxisMap {
            left_x: 0,
            left_y: 1,
            right_x: 2,
            right_y: 3,
        }
    }
}

/// Customizes how raw snapshots are interpreted (for example PS2 and PS3 USB adapters).
#[derive(Debug, Clone, Default)]
pub struct Mapping {
    /// Overrides the raw index of logical buttons.
    pub buttons: HashMap<Button, usize>,
    /// Replaces the axis map.
    pub axes: Option<AxisMap>,
    /// Replaces the per-axis deadzone.
    pub deadzone: Option<f64>,
}

/// Logical input for simulated and external gamepads. Omitted values keep their previous state.
#[derive(Debug, Clone, Default)]
pub struct NamedState {
    /// Button states to change.
    pub buttons: HashMap<Button, bool>,
    /// New left stick position.
    pub left_stick: Option<StickValue>,
    /// New right stick position.
    pub right_stick: Option<StickValue>,
}

/// The identity an adapter reports for a connected gamepad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamepadInfo {
    /// Display name.
    pub id: String,
    /// Unique index.
    pub index: usize,
}

/// Performs the actual vibration of a gamepad: `(intensity, duration_ms)`.
pub type VibrationHandler = Box<dyn FnMut(f64, u32) + Send>;

/// Identifies a registered hook so it can be removed with [`crate::Gamepad::remove`].
pub type HookId = u64;

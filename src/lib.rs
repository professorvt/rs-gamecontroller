//! A zero-dependency gamepad library with a platform-neutral state engine.
//!
//! It offers before/on/after hooks for 17 buttons and two analog sticks, deadzone filtering, custom button
//! and axis remapping, an external input bridge, a hardware-free virtual simulator and a key-code driven
//! keyboard simulator. Operating system adapters are provided for the Linux joystick API and for Windows
//! `XInput`.
//!
//! ```
//! use rs_gamecontroller::{Button, Manager, NamedState};
//!
//! let mut manager = Manager::new(None);
//! let index = manager.simulate_connect("Test Pad");
//! let pad = manager.gamepad_mut(index).unwrap();
//! pad.before(Button::A, || println!("A pressed"));
//! pad.press_virtual_button(Button::A, true);
//! manager.poll();
//! # let _ = NamedState::default();
//! ```

/// Compiles and runs the code blocks of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

pub mod adapters;
mod gamepad;
mod keyboard;
mod manager;
mod types;

pub use gamepad::{ButtonHook, Gamepad, Source, StickHook};
pub use keyboard::KeyboardSimulator;
pub use manager::{Adapter, AdapterEvent, ExternalOptions, ListenerId, Manager, ManagerError};
pub use types::{
    AxisMap, Button, GamepadInfo, HookId, Input, Mapping, NamedState, Snapshot, Stick, StickValue,
    VibrationHandler,
};

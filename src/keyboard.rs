//! A key-code driven keyboard simulator.

use std::collections::HashSet;

use crate::gamepad::Gamepad;
use crate::types::{Button, Stick};

const KEY_MAP: [(&str, Button); 17] = [
    ("ArrowUp", Button::Up),
    ("ArrowDown", Button::Down),
    ("ArrowLeft", Button::Left),
    ("ArrowRight", Button::Right),
    ("KeyZ", Button::A),
    ("KeyX", Button::B),
    ("KeyC", Button::X),
    ("KeyV", Button::Y),
    ("KeyQ", Button::L1),
    ("KeyE", Button::R1),
    ("Digit1", Button::L2),
    ("Digit3", Button::R2),
    ("KeyF", Button::L3),
    ("KeyG", Button::R3),
    ("ShiftRight", Button::Select),
    ("Enter", Button::Start),
    ("Escape", Button::Menu),
];

const STICK_KEYS: [&str; 4] = ["KeyW", "KeyA", "KeyS", "KeyD"];

fn button_for(code: &str) -> Option<Button> {
    KEY_MAP
        .iter()
        .find(|(key, _)| *key == code)
        .map(|(_, button)| *button)
}

/// Translates DOM-style key codes into input of a simulated or external gamepad.
/// Your application delivers the key events; the simulator only translates them.
#[derive(Debug, Default)]
pub struct KeyboardSimulator {
    held: HashSet<&'static str>,
}

impl KeyboardSimulator {
    /// Creates a simulator with no keys held.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Handles a key press and reports whether the key is mapped.
    pub fn key_down(&mut self, pad: &mut Gamepad, code: &str) -> bool {
        if let Some(button) = button_for(code) {
            pad.press_virtual_button(button, true);
            return true;
        }
        if let Some(key) = STICK_KEYS.iter().find(|key| **key == code) {
            self.held.insert(key);
            self.update_stick(pad);
            return true;
        }
        false
    }

    /// Handles a key release and reports whether the key is mapped.
    pub fn key_up(&mut self, pad: &mut Gamepad, code: &str) -> bool {
        if let Some(button) = button_for(code) {
            pad.press_virtual_button(button, false);
            return true;
        }
        if let Some(key) = STICK_KEYS.iter().find(|key| **key == code) {
            self.held.remove(key);
            self.update_stick(pad);
            return true;
        }
        false
    }

    /// Releases every simulated key, for example when your window loses focus.
    pub fn release_all(&mut self, pad: &mut Gamepad) {
        for (_, button) in KEY_MAP {
            pad.press_virtual_button(button, false);
        }
        self.held.clear();
        self.update_stick(pad);
    }

    fn update_stick(&self, pad: &mut Gamepad) {
        let axis = |positive: &str, negative: &str| {
            f64::from(u8::from(self.held.contains(positive)))
                - f64::from(u8::from(self.held.contains(negative)))
        };
        let (mut x, mut y) = (axis("KeyD", "KeyA"), axis("KeyS", "KeyW"));
        if x != 0.0 && y != 0.0 {
            x *= std::f64::consts::FRAC_1_SQRT_2;
            y *= std::f64::consts::FRAC_1_SQRT_2;
        }
        pad.move_virtual_stick(Stick::Left, x, y);
    }
}

//! The platform-neutral gamepad engine.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::types::{
    AxisMap, Button, HookId, Input, Mapping, NamedState, Snapshot, Stick, StickValue,
    VibrationHandler,
};

/// A hook without arguments (`before`, `after` and button `on`).
pub type ButtonHook = Box<dyn FnMut() + Send>;
/// A hook that receives the filtered stick position.
pub type StickHook = Box<dyn FnMut(StickValue) + Send>;

static NEXT_HOOK_ID: AtomicU64 = AtomicU64::new(1);

enum HookFn {
    Button(ButtonHook),
    Stick(StickHook),
}

struct Hook {
    id: HookId,
    run: HookFn,
}

#[derive(Default)]
struct HookSet {
    before: Vec<Hook>,
    on: Vec<Hook>,
    after: Vec<Hook>,
}

/// Which input source feeds a gamepad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Raw snapshots from a platform adapter.
    Hardware,
    /// The virtual simulator.
    Simulated,
    /// The host application through the external bridge.
    External,
}

/// One controller. Hooks run synchronously inside [`Gamepad::update`]; a panicking hook is caught, reported
/// through the error handler and never stops the other hooks.
pub struct Gamepad {
    id: String,
    index: usize,
    source: Source,
    deadzone: f64,
    button_map: [usize; 17],
    axis_map: AxisMap,
    hooks: HashMap<Input, HookSet>,
    button_states: [bool; 17],
    stick_active: [bool; 2],
    virtual_buttons: [bool; 17],
    virtual_sticks: [StickValue; 2],
    vibration: Option<VibrationHandler>,
    error_handler: Box<dyn Fn(&str) + Send>,
}

impl std::fmt::Debug for Gamepad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gamepad")
            .field("id", &self.id)
            .field("index", &self.index)
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

impl Gamepad {
    /// Creates a gamepad that is fed through [`Gamepad::update`] with raw snapshots.
    #[must_use]
    pub fn new(id: impl Into<String>, index: usize) -> Self {
        Self::with_source(id, index, Source::Hardware)
    }

    pub(crate) fn with_source(id: impl Into<String>, index: usize, source: Source) -> Self {
        let mut button_map = [0; 17];
        for (i, slot) in button_map.iter_mut().enumerate() {
            *slot = i;
        }
        Gamepad {
            id: id.into(),
            index,
            source,
            deadzone: 0.1,
            button_map,
            axis_map: AxisMap::default(),
            hooks: HashMap::new(),
            button_states: [false; 17],
            stick_active: [false; 2],
            virtual_buttons: [false; 17],
            virtual_sticks: [StickValue::default(); 2],
            vibration: None,
            error_handler: Box::new(|message| eprintln!("[rs-gamecontroller] {message}")),
        }
    }

    /// The display name.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The unique index.
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }

    /// The input source of this gamepad.
    #[must_use]
    pub fn source(&self) -> Source {
        self.source
    }

    /// Whether the virtual simulator drives this gamepad.
    #[must_use]
    pub fn is_simulated(&self) -> bool {
        self.source == Source::Simulated
    }

    /// Whether the host application feeds this gamepad.
    #[must_use]
    pub fn is_external(&self) -> bool {
        self.source == Source::External
    }

    fn uses_named_state(&self) -> bool {
        self.source != Source::Hardware
    }

    /// Replaces the function that receives messages about panicking hooks. The default prints to stderr.
    pub fn set_error_handler(&mut self, handler: impl Fn(&str) + Send + 'static) {
        self.error_handler = Box::new(handler);
    }

    pub(crate) fn report_error(&self, message: &str) {
        (self.error_handler)(message);
    }

    /// Applies a custom button, axis and deadzone mapping.
    pub fn set_mapping(&mut self, mapping: &Mapping) -> &mut Self {
        for (button, index) in &mapping.buttons {
            self.button_map[button.index()] = *index;
        }
        if let Some(axes) = mapping.axes {
            self.axis_map = axes;
        }
        if let Some(deadzone) = mapping.deadzone {
            self.deadzone = deadzone;
        }
        self
    }

    /// Sets the function that performs vibration for this gamepad.
    pub fn set_vibration_handler(&mut self, handler: impl FnMut(f64, u32) + Send + 'static) {
        self.vibration = Some(Box::new(handler));
    }

    /// Vibrates through the handler. Does nothing without one. Hardware vibration goes through
    /// [`crate::Manager::vibrate`] instead.
    pub fn vibrate(&mut self, intensity: f64, duration_ms: u32) {
        if let Some(handler) = self.vibration.as_mut() {
            let result = catch_unwind(AssertUnwindSafe(|| handler(intensity, duration_ms)));
            if let Err(payload) = result {
                (self.error_handler)(&format!(
                    "a vibration handler on gamepad {:?} panicked: {}",
                    self.id,
                    panic_message(&payload)
                ));
            }
        }
    }

    fn next_id() -> HookId {
        NEXT_HOOK_ID.fetch_add(1, Ordering::Relaxed)
    }

    /// Registers a hook that fires once when the input becomes active.
    pub fn before(
        &mut self,
        input: impl Into<Input>,
        hook: impl FnMut() + Send + 'static,
    ) -> HookId {
        let id = Self::next_id();
        self.hooks
            .entry(input.into())
            .or_default()
            .before
            .push(Hook {
                id,
                run: HookFn::Button(Box::new(hook)),
            });
        id
    }

    /// Registers a hook that fires once when the input is released.
    pub fn after(
        &mut self,
        input: impl Into<Input>,
        hook: impl FnMut() + Send + 'static,
    ) -> HookId {
        let id = Self::next_id();
        self.hooks
            .entry(input.into())
            .or_default()
            .after
            .push(Hook {
                id,
                run: HookFn::Button(Box::new(hook)),
            });
        id
    }

    /// Registers a hook that fires on every update while the button is held.
    pub fn on_button(&mut self, button: Button, hook: impl FnMut() + Send + 'static) -> HookId {
        let id = Self::next_id();
        self.hooks
            .entry(Input::Button(button))
            .or_default()
            .on
            .push(Hook {
                id,
                run: HookFn::Button(Box::new(hook)),
            });
        id
    }

    /// Registers a hook that fires on every update while the stick is outside the deadzone.
    pub fn on_stick(
        &mut self,
        stick: Stick,
        hook: impl FnMut(StickValue) + Send + 'static,
    ) -> HookId {
        let id = Self::next_id();
        self.hooks
            .entry(Input::Stick(stick))
            .or_default()
            .on
            .push(Hook {
                id,
                run: HookFn::Stick(Box::new(hook)),
            });
        id
    }

    /// Removes every hook of an input.
    pub fn off(&mut self, input: impl Into<Input>) -> &mut Self {
        self.hooks.remove(&input.into());
        self
    }

    /// Removes a single hook by id and reports whether it was found.
    pub fn remove(&mut self, id: HookId) -> bool {
        let mut removed = false;
        for set in self.hooks.values_mut() {
            for list in [&mut set.before, &mut set.on, &mut set.after] {
                let before = list.len();
                list.retain(|hook| hook.id != id);
                removed |= list.len() != before;
            }
        }
        removed
    }

    /// Sets a button of a simulated or external gamepad.
    pub fn press_virtual_button(&mut self, button: Button, pressed: bool) -> &mut Self {
        self.virtual_buttons[button.index()] = pressed;
        self
    }

    /// Sets a stick of a simulated or external gamepad.
    pub fn move_virtual_stick(&mut self, stick: Stick, x: f64, y: f64) -> &mut Self {
        self.virtual_sticks[stick.index()] = StickValue { x, y };
        self
    }

    /// Merges logical input into a simulated or external gamepad.
    pub fn set_named_state(&mut self, state: &NamedState) -> &mut Self {
        for (button, pressed) in &state.buttons {
            self.virtual_buttons[button.index()] = *pressed;
        }
        if let Some(value) = state.left_stick {
            self.virtual_sticks[Stick::Left.index()] = value;
        }
        if let Some(value) = state.right_stick {
            self.virtual_sticks[Stick::Right.index()] = value;
        }
        self
    }

    /// Processes one frame. Hardware gamepads need a snapshot; simulated and external gamepads ignore it.
    pub fn update(&mut self, snapshot: Option<&Snapshot>) {
        let named = self.uses_named_state();
        for button in Button::ALL {
            let i = button.index();
            let pressed = if named {
                self.virtual_buttons[i]
            } else {
                snapshot
                    .and_then(|s| s.buttons.get(self.button_map[i]).copied())
                    .unwrap_or(false)
            };
            let was = self.button_states[i];
            self.button_states[i] = pressed;
            if let Some(set) = self.hooks.get_mut(&Input::Button(button)) {
                if pressed && !was {
                    run_all(&mut set.before, None, &self.id, &*self.error_handler);
                }
                if pressed {
                    run_all(&mut set.on, None, &self.id, &*self.error_handler);
                }
                if !pressed && was {
                    run_all(&mut set.after, None, &self.id, &*self.error_handler);
                }
            }
        }

        let axis = |index: usize| {
            snapshot
                .and_then(|s| s.axes.get(index).copied())
                .unwrap_or(0.0)
        };
        let raw = if named {
            let (left, right) = (self.virtual_sticks[0], self.virtual_sticks[1]);
            [left.x, left.y, right.x, right.y]
        } else {
            let map = self.axis_map;
            [
                axis(map.left_x),
                axis(map.left_y),
                axis(map.right_x),
                axis(map.right_y),
            ]
        };
        self.process_stick(Stick::Left, raw[0], raw[1]);
        self.process_stick(Stick::Right, raw[2], raw[3]);
    }

    fn filter(&self, value: f64) -> f64 {
        if value.abs() > self.deadzone {
            (value * 1000.0).round() / 1000.0
        } else {
            0.0
        }
    }

    fn process_stick(&mut self, stick: Stick, raw_x: f64, raw_y: f64) {
        let value = StickValue {
            x: self.filter(raw_x),
            y: self.filter(raw_y),
        };
        let moving = value.x != 0.0 || value.y != 0.0;
        let i = stick.index();
        let was = self.stick_active[i];
        self.stick_active[i] = moving;
        if let Some(set) = self.hooks.get_mut(&Input::Stick(stick)) {
            if moving && !was {
                run_all(&mut set.before, None, &self.id, &*self.error_handler);
            }
            if moving {
                run_all(&mut set.on, Some(value), &self.id, &*self.error_handler);
            }
            if !moving && was {
                run_all(&mut set.after, None, &self.id, &*self.error_handler);
            }
        }
    }

    /// Fires `after` hooks for every held button and active stick, then resets the input state.
    pub fn release_all(&mut self) {
        for button in Button::ALL {
            let i = button.index();
            if !self.button_states[i] {
                continue;
            }
            self.button_states[i] = false;
            if let Some(set) = self.hooks.get_mut(&Input::Button(button)) {
                run_all(&mut set.after, None, &self.id, &*self.error_handler);
            }
        }
        for stick in [Stick::Left, Stick::Right] {
            let i = stick.index();
            if !self.stick_active[i] {
                continue;
            }
            self.stick_active[i] = false;
            if let Some(set) = self.hooks.get_mut(&Input::Stick(stick)) {
                run_all(&mut set.after, None, &self.id, &*self.error_handler);
            }
        }
        self.virtual_buttons = [false; 17];
        self.virtual_sticks = [StickValue::default(); 2];
    }
}

fn panic_message(payload: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "unknown panic".to_string()
    }
}

fn run_all(hooks: &mut [Hook], stick: Option<StickValue>, gamepad_id: &str, report: &dyn Fn(&str)) {
    for hook in hooks.iter_mut() {
        let result = catch_unwind(AssertUnwindSafe(|| match (&mut hook.run, stick) {
            (HookFn::Button(run), _) => run(),
            (HookFn::Stick(run), Some(value)) => run(value),
            (HookFn::Stick(_), None) => {}
        }));
        if let Err(payload) = result {
            report(&format!(
                "a hook on gamepad {gamepad_id:?} panicked: {}",
                panic_message(&payload)
            ));
        }
    }
}

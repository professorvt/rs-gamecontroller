//! Registry of all gamepads and the polling entry point.

use std::collections::BTreeMap;
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::gamepad::{Gamepad, Source};
use crate::types::{GamepadInfo, Mapping, NamedState, Snapshot};

const SIMULATED_INDEX: usize = 99;
const EXTERNAL_INDEX_START: usize = 100;

/// What an [`Adapter`] reports to the manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterEvent {
    /// A hardware gamepad appeared.
    Connected(GamepadInfo),
    /// The hardware gamepad with this index disappeared.
    Disconnected(usize),
}

/// Connects the platform-neutral core to a concrete input source.
pub trait Adapter: Send {
    /// Starts discovery and returns the gamepads that are already present.
    fn attach(&mut self) -> Vec<AdapterEvent>;
    /// Refreshes state and returns connects and disconnects. Called on every [`Manager::poll`].
    fn poll(&mut self) -> Vec<AdapterEvent>;
    /// Returns the latest raw input of a connected hardware gamepad.
    fn read_snapshot(&self, index: usize) -> Option<Snapshot>;
    /// Plays a vibration effect on a connected hardware gamepad.
    fn vibrate(&mut self, index: usize, intensity: f64, duration_ms: u32);
    /// Stops discovery and releases the devices.
    fn detach(&mut self) {}
}

/// Errors of the manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerError {
    /// A gamepad with this index is already registered.
    IndexInUse(usize),
}

impl fmt::Display for ManagerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManagerError::IndexInUse(index) => {
                write!(f, "a gamepad with index {index} is already registered")
            }
        }
    }
}

impl std::error::Error for ManagerError {}

/// Options of [`Manager::create_external_gamepad`].
#[derive(Default)]
pub struct ExternalOptions {
    /// Display name. Defaults to `External Gamepad <index>`.
    pub id: Option<String>,
    /// Unique index. Defaults to the first free index from 100.
    pub index: Option<usize>,
    /// Stick deadzone. Defaults to 0.1.
    pub deadzone: Option<f64>,
    /// Lets the host drive its own haptics.
    pub on_vibrate: Option<Box<dyn FnMut(f64, u32) + Send>>,
}

/// Identifies a connect or disconnect listener.
pub type ListenerId = u64;

type Listener = Box<dyn FnMut(&mut Gamepad) + Send>;

/// Owns the gamepads. There is no background thread: call [`Manager::poll`] from your loop.
pub struct Manager {
    pads: BTreeMap<usize, Gamepad>,
    connect: Vec<(ListenerId, Listener)>,
    disconnect: Vec<(ListenerId, Listener)>,
    next_listener: ListenerId,
    adapter: Option<Box<dyn Adapter>>,
}

impl Default for Manager {
    fn default() -> Self {
        Manager::new(None)
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        if let Some(adapter) = self.adapter.as_mut() {
            adapter.detach();
        }
    }
}

fn notify(listeners: &mut [(ListenerId, Listener)], pad: &mut Gamepad) {
    for (_, listener) in listeners.iter_mut() {
        let result = catch_unwind(AssertUnwindSafe(|| listener(pad)));
        if result.is_err() {
            pad.report_error("a connect or disconnect listener panicked");
        }
    }
}

impl Manager {
    /// Creates a manager. Pass `None` when you only use simulated and external gamepads.
    #[must_use]
    pub fn new(adapter: Option<Box<dyn Adapter>>) -> Self {
        let mut manager = Manager {
            pads: BTreeMap::new(),
            connect: Vec::new(),
            disconnect: Vec::new(),
            next_listener: 1,
            adapter,
        };
        let events = manager
            .adapter
            .as_mut()
            .map(|adapter| adapter.attach())
            .unwrap_or_default();
        manager.handle_events(events);
        manager
    }

    /// Creates a manager with the adapter of the current operating system (Linux joystick API or Windows
    /// `XInput`). On other systems no hardware adapter is used.
    #[must_use]
    pub fn with_default_adapter() -> Self {
        Manager::new(crate::adapters::default_adapter())
    }

    fn handle_events(&mut self, events: Vec<AdapterEvent>) {
        for event in events {
            match event {
                AdapterEvent::Connected(info) => {
                    if self.pads.contains_key(&info.index) {
                        continue;
                    }
                    let mut pad = Gamepad::new(info.id, info.index);
                    notify(&mut self.connect, &mut pad);
                    self.pads.insert(info.index, pad);
                }
                AdapterEvent::Disconnected(index) => {
                    if let Some(mut pad) = self.pads.remove(&index) {
                        pad.release_all();
                        notify(&mut self.disconnect, &mut pad);
                    }
                }
            }
        }
    }

    fn add_listener(&mut self, listener: Listener, connect: bool) -> ListenerId {
        let id = self.next_listener;
        self.next_listener += 1;
        if connect {
            self.connect.push((id, listener));
        } else {
            self.disconnect.push((id, listener));
        }
        id
    }

    /// Registers a connect listener. It is also called immediately for gamepads that are already connected.
    pub fn on_connect(
        &mut self,
        listener: impl FnMut(&mut Gamepad) + Send + 'static,
    ) -> ListenerId {
        let id = self.add_listener(Box::new(listener), true);
        if let Some((_, registered)) = self
            .connect
            .iter_mut()
            .find(|(candidate, _)| *candidate == id)
        {
            for pad in self.pads.values_mut() {
                let result = catch_unwind(AssertUnwindSafe(|| registered(pad)));
                if result.is_err() {
                    pad.report_error("a connect listener panicked");
                }
            }
        }
        id
    }

    /// Registers a disconnect listener.
    pub fn on_disconnect(
        &mut self,
        listener: impl FnMut(&mut Gamepad) + Send + 'static,
    ) -> ListenerId {
        self.add_listener(Box::new(listener), false)
    }

    /// Removes a listener and reports whether it was found.
    pub fn remove_listener(&mut self, id: ListenerId) -> bool {
        let before = self.connect.len() + self.disconnect.len();
        self.connect.retain(|(candidate, _)| *candidate != id);
        self.disconnect.retain(|(candidate, _)| *candidate != id);
        before != self.connect.len() + self.disconnect.len()
    }

    /// Returns the gamepad with the given index.
    #[must_use]
    pub fn gamepad(&self, index: usize) -> Option<&Gamepad> {
        self.pads.get(&index)
    }

    /// Returns the gamepad with the given index for registering hooks or feeding it.
    pub fn gamepad_mut(&mut self, index: usize) -> Option<&mut Gamepad> {
        self.pads.get_mut(&index)
    }

    /// The indexes of all connected gamepads in ascending order.
    #[must_use]
    pub fn indexes(&self) -> Vec<usize> {
        self.pads.keys().copied().collect()
    }

    /// Registers a gamepad that your application feeds with [`Manager::push_external_state`].
    /// Returns its index.
    pub fn create_external_gamepad(
        &mut self,
        options: ExternalOptions,
    ) -> Result<usize, ManagerError> {
        let index = match options.index {
            Some(index) if self.pads.contains_key(&index) => {
                return Err(ManagerError::IndexInUse(index))
            }
            Some(index) => index,
            None => (EXTERNAL_INDEX_START..usize::MAX)
                .find(|candidate| !self.pads.contains_key(candidate))
                .unwrap_or(EXTERNAL_INDEX_START),
        };
        let id = options
            .id
            .unwrap_or_else(|| format!("External Gamepad {index}"));
        let mut pad = Gamepad::with_source(id, index, Source::External);
        if let Some(deadzone) = options.deadzone {
            pad.set_mapping(&Mapping {
                deadzone: Some(deadzone),
                ..Mapping::default()
            });
        }
        if let Some(handler) = options.on_vibrate {
            pad.set_vibration_handler(handler);
        }
        notify(&mut self.connect, &mut pad);
        self.pads.insert(index, pad);
        Ok(index)
    }

    /// Merges logical input into an external gamepad. Hooks fire on the next [`Manager::poll`].
    /// Returns `false` when `index` is not a registered external gamepad.
    pub fn push_external_state(&mut self, index: usize, state: &NamedState) -> bool {
        match self.pads.get_mut(&index) {
            Some(pad) if pad.is_external() => {
                pad.set_named_state(state);
                true
            }
            _ => false,
        }
    }

    /// Releases held inputs, disconnects an external gamepad and notifies the listeners.
    pub fn remove_external_gamepad(&mut self, index: usize) -> bool {
        if !self.pads.get(&index).is_some_and(Gamepad::is_external) {
            return false;
        }
        self.remove_pad(index)
    }

    fn remove_pad(&mut self, index: usize) -> bool {
        match self.pads.remove(&index) {
            Some(mut pad) => {
                pad.release_all();
                notify(&mut self.disconnect, &mut pad);
                true
            }
            None => false,
        }
    }

    /// Connects a virtual gamepad (index 99), replacing a previous one. Returns its index.
    pub fn simulate_connect(&mut self, name: &str) -> usize {
        self.simulate_disconnect();
        let mut pad = Gamepad::with_source(name, SIMULATED_INDEX, Source::Simulated);
        notify(&mut self.connect, &mut pad);
        self.pads.insert(SIMULATED_INDEX, pad);
        SIMULATED_INDEX
    }

    /// Removes the virtual gamepad.
    pub fn simulate_disconnect(&mut self) {
        if self
            .pads
            .get(&SIMULATED_INDEX)
            .is_some_and(Gamepad::is_simulated)
        {
            self.remove_pad(SIMULATED_INDEX);
        }
    }

    /// Vibrates a gamepad: hardware gamepads through the adapter, others through their vibration handler.
    pub fn vibrate(&mut self, index: usize, intensity: f64, duration_ms: u32) {
        let Some(pad) = self.pads.get_mut(&index) else {
            return;
        };
        if pad.source() == Source::Hardware {
            if let Some(adapter) = self.adapter.as_mut() {
                adapter.vibrate(index, intensity, duration_ms);
            }
        } else {
            pad.vibrate(intensity, duration_ms);
        }
    }

    /// Runs one update of every gamepad. Call it once per frame.
    pub fn poll(&mut self) {
        let events = self
            .adapter
            .as_mut()
            .map(|adapter| adapter.poll())
            .unwrap_or_default();
        self.handle_events(events);
        for (index, pad) in &mut self.pads {
            if pad.source() == Source::Hardware {
                if let Some(snapshot) = self
                    .adapter
                    .as_ref()
                    .and_then(|adapter| adapter.read_snapshot(*index))
                {
                    pad.update(Some(&snapshot));
                }
            } else {
                pad.update(None);
            }
        }
    }

    /// Silently drops every gamepad and listener and detaches the adapter.
    pub fn close(&mut self) {
        if let Some(adapter) = self.adapter.as_mut() {
            adapter.detach();
        }
        self.adapter = None;
        for pad in self.pads.values_mut() {
            pad.release_all();
        }
        self.pads.clear();
        self.connect.clear();
        self.disconnect.clear();
    }
}

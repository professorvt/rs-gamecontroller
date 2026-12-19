//! Adapter for the Linux joystick API (`/dev/input/js*`).

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::manager::{Adapter, AdapterEvent};
use crate::types::{GamepadInfo, Snapshot};

const JS_EVENT_BUTTON: u8 = 0x01;
const JS_EVENT_AXIS: u8 = 0x02;
const JS_EVENT_INIT: u8 = 0x80;
const JS_EVENT_SIZE: usize = 8;

/// One event of the Linux joystick API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsEvent {
    /// Event timestamp in milliseconds.
    pub time: u32,
    /// Button state or axis value.
    pub value: i16,
    /// Event type (`0x01` button, `0x02` axis, `0x80` init flag).
    pub kind: u8,
    /// Button or axis number.
    pub number: u8,
}

/// Decodes as many complete events as the buffer holds and returns them with the unused remainder.
#[must_use]
pub fn parse_js_events(buffer: &[u8]) -> (Vec<JsEvent>, &[u8]) {
    let events = buffer
        .chunks_exact(JS_EVENT_SIZE)
        .map(|chunk| JsEvent {
            time: u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
            value: i16::from_le_bytes([chunk[4], chunk[5]]),
            kind: chunk[6],
            number: chunk[7],
        })
        .collect::<Vec<_>>();
    let consumed = events.len() * JS_EVENT_SIZE;
    (events, &buffer[consumed..])
}

/// Accumulated joystick state in the common xpad (Xbox) numbering.
///
/// Buttons: 0 A, 1 B, 2 X, 3 Y, 4 LB, 5 RB, 6 Back, 7 Start, 8 Guide, 9 L3, 10 R3.
/// Axes: 0 LX, 1 LY, 2 LT, 3 RX, 4 RY, 5 RT, 6 hat X, 7 hat Y. Other controllers report other numbers;
/// remap them with `Gamepad::set_mapping` or write your own adapter.
#[derive(Debug, Clone, PartialEq)]
pub struct JoystickState {
    buttons: [bool; 32],
    axes: [f64; 16],
}

impl Default for JoystickState {
    fn default() -> Self {
        JoystickState {
            buttons: [false; 32],
            axes: [0.0; 16],
        }
    }
}

impl JoystickState {
    /// Updates the state with one event.
    pub fn apply(&mut self, event: JsEvent) {
        match event.kind & !JS_EVENT_INIT {
            JS_EVENT_BUTTON => {
                if let Some(slot) = self.buttons.get_mut(usize::from(event.number)) {
                    *slot = event.value != 0;
                }
            }
            JS_EVENT_AXIS => {
                if let Some(slot) = self.axes.get_mut(usize::from(event.number)) {
                    *slot = (f64::from(event.value) / 32767.0).clamp(-1.0, 1.0);
                }
            }
            _ => {}
        }
    }

    /// Converts the state to the standard layout (button indexes 0 to 16, axes LX LY RX RY).
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let (b, a) = (&self.buttons, &self.axes);
        Snapshot {
            buttons: vec![
                b[0],
                b[1],
                b[2],
                b[3],
                b[4],
                b[5],
                // xpad triggers rest at -1: more than half travel counts as pressed.
                a[2] > 0.0,
                a[5] > 0.0,
                b[6],
                b[7],
                b[9],
                b[10],
                a[7] < -0.5,
                a[7] > 0.5,
                a[6] < -0.5,
                a[6] > 0.5,
                b[8],
            ],
            axes: vec![a[0], a[1], a[3], a[4]],
        }
    }
}

struct Device {
    state: Arc<Mutex<JoystickState>>,
    gone: Arc<AtomicBool>,
}

/// Reads `/dev/input/js*` devices on one reader thread per device.
pub struct LinuxJoystickAdapter {
    dir: PathBuf,
    sys_class_dir: PathBuf,
    rescan_every: u32,
    polls: u32,
    devices: HashMap<usize, Device>,
}

impl Default for LinuxJoystickAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxJoystickAdapter {
    /// Reads `/dev/input`.
    #[must_use]
    pub fn new() -> Self {
        Self::with_dirs("/dev/input", "/sys/class/input")
    }

    /// Reads another device directory, which is useful for tests.
    #[must_use]
    pub fn with_dirs(dir: impl Into<PathBuf>, sys_class_dir: impl Into<PathBuf>) -> Self {
        LinuxJoystickAdapter {
            dir: dir.into(),
            sys_class_dir: sys_class_dir.into(),
            rescan_every: 60,
            polls: 0,
            devices: HashMap::new(),
        }
    }

    /// Sets the number of polls between device directory scans (default 60, minimum 1).
    #[must_use]
    pub fn rescan_every(mut self, polls: u32) -> Self {
        self.rescan_every = polls.max(1);
        self
    }

    fn device_name(&self, index: usize) -> String {
        let path = self
            .sys_class_dir
            .join(format!("js{index}"))
            .join("device")
            .join("name");
        std::fs::read_to_string(path)
            .ok()
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| format!("Linux Joystick {index}"))
    }

    fn scan(&mut self) -> Vec<AdapterEvent> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut found: Vec<(usize, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let index = name.strip_prefix("js")?.parse::<usize>().ok()?;
                Some((index, entry.path()))
            })
            .collect();
        found.sort();
        let mut events = Vec::new();
        for (index, path) in found {
            if self.devices.contains_key(&index) {
                continue;
            }
            let Ok(file) = File::open(&path) else {
                continue;
            };
            self.devices.insert(index, spawn_reader(file));
            events.push(AdapterEvent::Connected(GamepadInfo {
                id: self.device_name(index),
                index,
            }));
        }
        events
    }
}

fn spawn_reader(mut file: File) -> Device {
    let state = Arc::new(Mutex::new(JoystickState::default()));
    let gone = Arc::new(AtomicBool::new(false));
    let (thread_state, thread_gone) = (Arc::clone(&state), Arc::clone(&gone));
    thread::spawn(move || {
        let mut buffer = [0_u8; JS_EVENT_SIZE];
        while file.read_exact(&mut buffer).is_ok() {
            let (events, _) = parse_js_events(&buffer);
            if let Ok(mut guard) = thread_state.lock() {
                for event in events {
                    guard.apply(event);
                }
            }
        }
        thread_gone.store(true, Ordering::SeqCst);
    });
    Device { state, gone }
}

impl Adapter for LinuxJoystickAdapter {
    fn attach(&mut self) -> Vec<AdapterEvent> {
        self.scan()
    }

    fn poll(&mut self) -> Vec<AdapterEvent> {
        let mut events = Vec::new();
        let gone: Vec<usize> = self
            .devices
            .iter()
            .filter(|(_, device)| device.gone.load(Ordering::SeqCst))
            .map(|(index, _)| *index)
            .collect();
        for index in gone {
            self.devices.remove(&index);
            events.push(AdapterEvent::Disconnected(index));
        }
        self.polls += 1;
        if self.polls % self.rescan_every == 0 {
            events.extend(self.scan());
        }
        events
    }

    fn read_snapshot(&self, index: usize) -> Option<Snapshot> {
        let device = self.devices.get(&index)?;
        let state = device.state.lock().ok()?;
        Some(state.snapshot())
    }

    fn vibrate(&mut self, _index: usize, _intensity: f64, _duration_ms: u32) {
        // The Linux joystick API has no force feedback.
    }

    fn detach(&mut self) {
        // Reader threads end when their device closes or disappears.
        self.devices.clear();
    }
}

/// The directory a [`LinuxJoystickAdapter`] reads.
impl AsRef<Path> for LinuxJoystickAdapter {
    fn as_ref(&self) -> &Path {
        &self.dir
    }
}

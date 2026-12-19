//! Windows `XInput`: the pure state conversion everywhere, the adapter itself on Windows.

use crate::types::Snapshot;

/// Mirrors the `XINPUT_GAMEPAD` structure of Windows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct XInputGamepad {
    /// Button bit mask.
    pub buttons: u16,
    /// Left trigger, 0 to 255.
    pub left_trigger: u8,
    /// Right trigger, 0 to 255.
    pub right_trigger: u8,
    /// Left stick X.
    pub thumb_lx: i16,
    /// Left stick Y (positive is up).
    pub thumb_ly: i16,
    /// Right stick X.
    pub thumb_rx: i16,
    /// Right stick Y (positive is up).
    pub thumb_ry: i16,
}

/// D-Pad up.
pub const DPAD_UP: u16 = 0x0001;
/// D-Pad down.
pub const DPAD_DOWN: u16 = 0x0002;
/// D-Pad left.
pub const DPAD_LEFT: u16 = 0x0004;
/// D-Pad right.
pub const DPAD_RIGHT: u16 = 0x0008;
/// Start.
pub const START: u16 = 0x0010;
/// Back.
pub const BACK: u16 = 0x0020;
/// Left stick click.
pub const LEFT_THUMB: u16 = 0x0040;
/// Right stick click.
pub const RIGHT_THUMB: u16 = 0x0080;
/// Left shoulder.
pub const LEFT_SHOULDER: u16 = 0x0100;
/// Right shoulder.
pub const RIGHT_SHOULDER: u16 = 0x0200;
/// A.
pub const BUTTON_A: u16 = 0x1000;
/// B.
pub const BUTTON_B: u16 = 0x2000;
/// X.
pub const BUTTON_X: u16 = 0x4000;
/// Y.
pub const BUTTON_Y: u16 = 0x8000;
/// `XINPUT_GAMEPAD_TRIGGER_THRESHOLD` from `xinput.h`.
pub const TRIGGER_THRESHOLD: u8 = 30;

fn thumb(value: i16) -> f64 {
    (f64::from(value) / 32767.0).max(-1.0)
}

/// Converts an `XInput` state to the standard layout. `XInput` reports up as positive Y, so the Y axes are
/// inverted to match the W3C convention (up is negative).
#[must_use]
pub fn xinput_to_snapshot(pad: &XInputGamepad) -> Snapshot {
    let has = |mask: u16| pad.buttons & mask != 0;
    Snapshot {
        buttons: vec![
            has(BUTTON_A),
            has(BUTTON_B),
            has(BUTTON_X),
            has(BUTTON_Y),
            has(LEFT_SHOULDER),
            has(RIGHT_SHOULDER),
            pad.left_trigger >= TRIGGER_THRESHOLD,
            pad.right_trigger >= TRIGGER_THRESHOLD,
            has(BACK),
            has(START),
            has(LEFT_THUMB),
            has(RIGHT_THUMB),
            has(DPAD_UP),
            has(DPAD_DOWN),
            has(DPAD_LEFT),
            has(DPAD_RIGHT),
            false, // `XInputGetState` does not report the Guide button.
        ],
        axes: vec![
            thumb(pad.thumb_lx),
            -thumb(pad.thumb_ly),
            thumb(pad.thumb_rx),
            -thumb(pad.thumb_ry),
        ],
    }
}

#[cfg(windows)]
pub use windows_impl::XInputAdapter;

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_impl {
    use std::ffi::c_void;
    use std::thread;
    use std::time::Duration;

    use super::{xinput_to_snapshot, XInputGamepad};
    use crate::manager::{Adapter, AdapterEvent};
    use crate::types::{GamepadInfo, Snapshot};

    const MAX_CONTROLLERS: usize = 4;
    const ERROR_SUCCESS: u32 = 0;

    #[repr(C)]
    struct RawGamepad {
        buttons: u16,
        left_trigger: u8,
        right_trigger: u8,
        thumb_lx: i16,
        thumb_ly: i16,
        thumb_rx: i16,
        thumb_ry: i16,
    }

    #[repr(C)]
    struct RawState {
        packet_number: u32,
        gamepad: RawGamepad,
    }

    #[repr(C)]
    struct RawVibration {
        left_motor_speed: u16,
        right_motor_speed: u16,
    }

    type GetState = unsafe extern "system" fn(u32, *mut RawState) -> u32;
    type SetState = unsafe extern "system" fn(u32, *mut RawVibration) -> u32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryA(name: *const u8) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }

    /// Reads up to four Xbox-compatible controllers through `xinput1_4.dll`.
    pub struct XInputAdapter {
        get_state: GetState,
        set_state: SetState,
        connected: [bool; MAX_CONTROLLERS],
        snapshots: [Option<Snapshot>; MAX_CONTROLLERS],
    }

    impl XInputAdapter {
        /// Loads `xinput1_4.dll`. Fails when the library is not available.
        pub fn new() -> Result<Self, std::io::Error> {
            // SAFETY: the library and symbol names are NUL-terminated, and the returned pointers are
            // checked for null before they are used. The function types match the XInput headers.
            unsafe {
                let module = LoadLibraryA(b"xinput1_4.dll\0".as_ptr());
                if module.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                let get = GetProcAddress(module, b"XInputGetState\0".as_ptr());
                let set = GetProcAddress(module, b"XInputSetState\0".as_ptr());
                if get.is_null() || set.is_null() {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(XInputAdapter {
                    get_state: std::mem::transmute::<*mut c_void, GetState>(get),
                    set_state: std::mem::transmute::<*mut c_void, SetState>(set),
                    connected: [false; MAX_CONTROLLERS],
                    snapshots: [None, None, None, None],
                })
            }
        }

        fn read(&self, index: usize) -> Option<XInputGamepad> {
            let mut state = RawState {
                packet_number: 0,
                gamepad: RawGamepad {
                    buttons: 0,
                    left_trigger: 0,
                    right_trigger: 0,
                    thumb_lx: 0,
                    thumb_ly: 0,
                    thumb_rx: 0,
                    thumb_ry: 0,
                },
            };
            // SAFETY: `state` is a valid, writable XINPUT_STATE and the index is below four.
            let result = unsafe { (self.get_state)(u32::try_from(index).ok()?, &mut state) };
            (result == ERROR_SUCCESS).then_some(XInputGamepad {
                buttons: state.gamepad.buttons,
                left_trigger: state.gamepad.left_trigger,
                right_trigger: state.gamepad.right_trigger,
                thumb_lx: state.gamepad.thumb_lx,
                thumb_ly: state.gamepad.thumb_ly,
                thumb_rx: state.gamepad.thumb_rx,
                thumb_ry: state.gamepad.thumb_ry,
            })
        }
    }

    impl Adapter for XInputAdapter {
        fn attach(&mut self) -> Vec<AdapterEvent> {
            self.poll()
        }

        fn poll(&mut self) -> Vec<AdapterEvent> {
            let mut events = Vec::new();
            for index in 0..MAX_CONTROLLERS {
                let state = self.read(index);
                if let Some(pad) = state {
                    self.snapshots[index] = Some(xinput_to_snapshot(&pad));
                }
                if state.is_some() != self.connected[index] {
                    self.connected[index] = state.is_some();
                    events.push(if state.is_some() {
                        AdapterEvent::Connected(GamepadInfo {
                            id: "XInput Controller".to_string(),
                            index,
                        })
                    } else {
                        AdapterEvent::Disconnected(index)
                    });
                }
            }
            events
        }

        fn read_snapshot(&self, index: usize) -> Option<Snapshot> {
            if index < MAX_CONTROLLERS && self.connected[index] {
                self.snapshots[index].clone()
            } else {
                None
            }
        }

        fn vibrate(&mut self, index: usize, intensity: f64, duration_ms: u32) {
            let Ok(slot) = u32::try_from(index) else {
                return;
            };
            if index >= MAX_CONTROLLERS {
                return;
            }
            let set_state = self.set_state;
            // The intensity is clamped to 0.0..=1.0 first, so the product always fits into a `u16`.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let speed = (intensity.clamp(0.0, 1.0) * 65535.0) as u16;
            let apply = move |value: u16| {
                let mut vibration = RawVibration {
                    left_motor_speed: value,
                    right_motor_speed: value,
                };
                // SAFETY: `vibration` is a valid XINPUT_VIBRATION and `slot` is below four.
                unsafe {
                    set_state(slot, &mut vibration);
                }
            };
            apply(speed);
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(u64::from(duration_ms)));
                apply(0);
            });
        }
    }
}

mod common;

use common::temp_dir;
use rs_gamecontroller::adapters::linux::{
    parse_js_events, JoystickState, JsEvent, LinuxJoystickAdapter,
};
use rs_gamecontroller::{Button, Manager};

fn js(value: i16, kind: u8, number: u8, time: u32) -> [u8; 8] {
    let mut bytes = [0_u8; 8];
    bytes[0..4].copy_from_slice(&time.to_le_bytes());
    bytes[4..6].copy_from_slice(&value.to_le_bytes());
    bytes[6] = kind;
    bytes[7] = number;
    bytes
}

#[test]
fn parse_keeps_a_partial_remainder() {
    let mut data = js(-5, 0x02, 3, 7).to_vec();
    data.extend_from_slice(&js(1, 0x01, 2, 0));
    data.extend_from_slice(&[1, 2, 3]);

    let (events, rest) = parse_js_events(&data);

    assert_eq!(events.len(), 2);
    assert_eq!(rest, &[1, 2, 3]);
    assert_eq!(
        events[0],
        JsEvent {
            time: 7,
            value: -5,
            kind: 0x02,
            number: 3
        }
    );
}

#[test]
fn xbox_layout_maps_to_the_standard_layout() {
    let mut state = JoystickState::default();
    for (kind, number, value) in [
        (0x01_u8, 0_u8, 1_i16), // A
        (0x01, 7, 1),           // Start
        (0x01, 6, 1),           // Back -> select
        (0x81, 9, 1),           // L3, delivered as an init event
        (0x02, 0, 32767),       // LX
        (0x02, 4, -32767),      // RY
        (0x02, 2, 32767),       // LT fully pressed
        (0x02, 5, -32767),      // RT released
        (0x02, 7, -32767),      // hat up
        (0x02, 6, 32767),       // hat right
    ] {
        state.apply(JsEvent {
            time: 0,
            value,
            kind,
            number,
        });
    }

    let snapshot = state.snapshot();
    let pressed = |button: Button| snapshot.buttons[button.index()];
    for button in [
        Button::A,
        Button::Start,
        Button::Select,
        Button::L3,
        Button::L2,
        Button::Up,
        Button::Right,
    ] {
        assert!(pressed(button), "{button:?} should be pressed");
    }
    for button in [
        Button::B,
        Button::R2,
        Button::Down,
        Button::Left,
        Button::Menu,
    ] {
        assert!(!pressed(button), "{button:?} should not be pressed");
    }
    assert_eq!(snapshot.axes, vec![1.0, 0.0, 0.0, -1.0]);
}

#[test]
fn adapter_ignores_a_missing_directory() {
    let missing = temp_dir("missing").join("does-not-exist");
    let mut manager = Manager::new(Some(Box::new(LinuxJoystickAdapter::with_dirs(
        missing,
        "/nonexistent",
    ))));
    manager.poll();
    assert!(manager.indexes().is_empty());
}

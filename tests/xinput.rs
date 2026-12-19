use rs_gamecontroller::adapters::xinput::{
    xinput_to_snapshot, XInputGamepad, BACK, BUTTON_A, BUTTON_B, BUTTON_X, BUTTON_Y, DPAD_DOWN,
    DPAD_LEFT, DPAD_RIGHT, DPAD_UP, LEFT_SHOULDER, LEFT_THUMB, RIGHT_SHOULDER, RIGHT_THUMB, START,
};
use rs_gamecontroller::Button;

#[test]
fn every_xinput_button_maps_to_exactly_one_standard_button() {
    let cases = [
        (BUTTON_A, Button::A),
        (BUTTON_B, Button::B),
        (BUTTON_X, Button::X),
        (BUTTON_Y, Button::Y),
        (LEFT_SHOULDER, Button::L1),
        (RIGHT_SHOULDER, Button::R1),
        (BACK, Button::Select),
        (START, Button::Start),
        (LEFT_THUMB, Button::L3),
        (RIGHT_THUMB, Button::R3),
        (DPAD_UP, Button::Up),
        (DPAD_DOWN, Button::Down),
        (DPAD_LEFT, Button::Left),
        (DPAD_RIGHT, Button::Right),
    ];
    for (mask, expected) in cases {
        let snapshot = xinput_to_snapshot(&XInputGamepad {
            buttons: mask,
            ..XInputGamepad::default()
        });
        let pressed: Vec<Button> = Button::ALL
            .into_iter()
            .filter(|button| snapshot.buttons[button.index()])
            .collect();
        assert_eq!(pressed, vec![expected], "mask {mask:#06x}");
    }
}

#[test]
fn triggers_thumbs_and_guide() {
    let snapshot = xinput_to_snapshot(&XInputGamepad {
        left_trigger: 30,
        right_trigger: 29,
        thumb_lx: 32767,
        thumb_ly: 32767,
        thumb_rx: -32768,
        thumb_ry: -32768,
        ..XInputGamepad::default()
    });
    assert!(snapshot.buttons[Button::L2.index()] && !snapshot.buttons[Button::R2.index()]);
    assert!(
        !snapshot.buttons[Button::Menu.index()],
        "the Guide button is not reported"
    );
    assert_eq!(snapshot.axes, vec![1.0, -1.0, -1.0, 1.0]);
}

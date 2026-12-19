mod common;

use common::{count, counter, recorder};
use rs_gamecontroller::{Button, KeyboardSimulator, Manager, Stick, StickValue};

fn setup() -> (Manager, usize) {
    let mut manager = Manager::new(None);
    let index = manager.simulate_connect("Sim");
    (manager, index)
}

#[test]
fn diagonal_is_normalised_and_release_keeps_the_other_key() {
    let (mut manager, index) = setup();
    let (values, hook) = recorder::<StickValue>();
    manager
        .gamepad_mut(index)
        .unwrap()
        .on_stick(Stick::Left, hook);
    let mut keyboard = KeyboardSimulator::new();

    keyboard.key_down(manager.gamepad_mut(index).unwrap(), "KeyW");
    keyboard.key_down(manager.gamepad_mut(index).unwrap(), "KeyD");
    manager.poll();
    let diagonal = *values.lock().unwrap().last().unwrap();
    assert!(
        (diagonal.x - 0.707).abs() < 0.0005 && (diagonal.y + 0.707).abs() < 0.0005,
        "{diagonal:?}"
    );

    keyboard.key_up(manager.gamepad_mut(index).unwrap(), "KeyW");
    manager.poll();
    assert_eq!(
        *values.lock().unwrap().last().unwrap(),
        StickValue { x: 1.0, y: 0.0 }
    );
}

#[test]
fn buttons_and_unmapped_keys() {
    let (mut manager, index) = setup();
    let (before, before_hook) = counter();
    let (after, after_hook) = counter();
    let pad = manager.gamepad_mut(index).unwrap();
    pad.before(Button::A, before_hook);
    pad.after(Button::A, after_hook);
    let mut keyboard = KeyboardSimulator::new();

    assert!(keyboard.key_down(manager.gamepad_mut(index).unwrap(), "KeyZ"));
    assert!(!keyboard.key_down(manager.gamepad_mut(index).unwrap(), "KeyP"));
    assert!(!keyboard.key_up(manager.gamepad_mut(index).unwrap(), "KeyP"));
    manager.poll();
    keyboard.key_up(manager.gamepad_mut(index).unwrap(), "KeyZ");
    manager.poll();

    assert_eq!((count(&before), count(&after)), (1, 1));
}

#[test]
fn release_all_releases_buttons_and_the_stick() {
    let (mut manager, index) = setup();
    let (button_after, button_hook) = counter();
    let (stick_after, stick_hook) = counter();
    let pad = manager.gamepad_mut(index).unwrap();
    pad.after(Button::A, button_hook);
    pad.after(Stick::Left, stick_hook);
    let mut keyboard = KeyboardSimulator::new();
    keyboard.key_down(manager.gamepad_mut(index).unwrap(), "KeyZ");
    keyboard.key_down(manager.gamepad_mut(index).unwrap(), "KeyW");
    manager.poll();

    keyboard.release_all(manager.gamepad_mut(index).unwrap());
    manager.poll();

    assert_eq!((count(&button_after), count(&stick_after)), (1, 1));
}

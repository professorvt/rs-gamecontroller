//! Runs without a controller: connects a virtual gamepad, presses a button and prints the hooks.

use rs_gamecontroller::{Button, KeyboardSimulator, Manager, Stick};

fn main() {
    let mut manager = Manager::new(None);
    let index = manager.simulate_connect("Test Pad");

    let pad = manager
        .gamepad_mut(index)
        .expect("the simulated gamepad exists");
    pad.before(Button::A, || println!("A pressed"));
    pad.after(Button::A, || println!("A released"));
    pad.on_stick(Stick::Left, |value| {
        println!("left stick {:.3} {:.3}", value.x, value.y);
    });

    let mut keyboard = KeyboardSimulator::new();
    keyboard.key_down(manager.gamepad_mut(index).unwrap(), "KeyZ");
    keyboard.key_down(manager.gamepad_mut(index).unwrap(), "KeyW");
    manager.poll();
    keyboard.release_all(manager.gamepad_mut(index).unwrap());
    manager.poll();
}

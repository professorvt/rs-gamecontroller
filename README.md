# rs-gamecontroller

Zero-dependency Rust gamepad library with a platform-neutral state engine: `before` / `on` / `after` hooks for **17 buttons** and **two analog sticks**, deadzone filtering, PS2 and PS3 remapping, an external input bridge and a hardware-free virtual simulator.

```toml
[dependencies]
rs-gamecontroller = "0.1"
```

The library name is `rs_gamecontroller`. Rust 1.75 or newer. There are no dependencies.

## Quick start

```rust,no_run
use rs_gamecontroller::{Button, Manager, Stick};

fn main() {
    let mut manager = Manager::with_default_adapter(); // Linux joystick API or Windows XInput

    manager.on_connect(|pad| {
        pad.before(Button::A, || println!("A pressed"));
        pad.on_button(Button::L1, || println!("L1 held"));
        pad.after(Button::A, || println!("A released"));
        pad.on_stick(Stick::Left, |value| println!("left stick {} {}", value.x, value.y));
    });

    loop {
        manager.poll(); // once per frame
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
}
```

There is no background thread: call `manager.poll()` from your game loop. Hook order for a button: `before` fires once when it is pressed, `on_button` fires on every poll while it is held, and `after` fires once when it is released. A stick behaves the same way, where "pressed" means it moved outside the deadzone. A panic inside a hook is caught and reported through the gamepad's error handler; it never stops the other hooks.

`on_connect` is also called immediately for gamepads that are already connected. Hooks are registered through `gamepad_mut(index)` or inside the `on_connect` closure, and every registration returns a `HookId` for `Gamepad::remove`.

## Test without a controller

```rust
use rs_gamecontroller::{Button, Manager};

let mut manager = Manager::new(None);
let index = manager.simulate_connect("Test Pad");
manager.gamepad_mut(index).unwrap().before(Button::A, || println!("A pressed"));

manager.gamepad_mut(index).unwrap().press_virtual_button(Button::A, true);
manager.poll();
```

`KeyboardSimulator` translates key codes (`key_down(pad, "KeyZ")`) into input. Your application delivers the key events. Run `cargo run --example simulator` to see it work.

| Key | Control |
| :--- | :--- |
| `W` `A` `S` `D` | Left stick (two keys give a normalized diagonal) |
| Arrow keys | D-Pad |
| `Z` `X` `C` `V` | `A` `B` `X` `Y` |
| `Q` `E` | `L1` `R1` |
| `1` `3` | `L2` `R2` |
| `F` `G` | `L3` `R3` |
| Right Shift, Enter, Escape | `Select`, `Start`, `Menu` |

## Feed input from your own source

```rust
use rs_gamecontroller::{Button, ExternalOptions, Manager, NamedState, StickValue};
use std::collections::HashMap;

let mut manager = Manager::new(None);
let index = manager.create_external_gamepad(ExternalOptions::default()).unwrap();
manager.push_external_state(index, &NamedState {
    buttons: HashMap::from([(Button::A, true)]),
    left_stick: Some(StickValue { x: 0.5, y: -1.0 }),
    right_stick: None,
});
manager.poll(); // hooks fire on the next poll
```

Omitted buttons and sticks keep their previous value.

## PS2 and PS3 USB adapters

Adapters in DirectInput mode usually report a non-standard layout. Remap it once:

```rust
use rs_gamecontroller::{AxisMap, Button, Gamepad, Mapping};
use std::collections::HashMap;

let mut pad = Gamepad::new("PS2 USB adapter", 0);
pad.set_mapping(&Mapping {
    buttons: HashMap::from([(Button::A, 2), (Button::B, 1)]), // logical button -> raw index
    axes: Some(AxisMap { left_x: 0, left_y: 1, right_x: 5, right_y: 4 }),
    deadzone: Some(0.15),
});
```

## Platform support

| Platform | Adapter | Notes |
| :--- | :--- | :--- |
| Linux | `adapters::linux::LinuxJoystickAdapter` (`/dev/input/js*`) | Xbox (xpad) numbering. Other controllers need `set_mapping` or your own `Adapter`. |
| Windows | `adapters::xinput::XInputAdapter` | Up to four Xbox-compatible controllers with vibration. Loads `xinput1_4.dll` at run time, so nothing is linked. |
| macOS and others | none built in | Use the external bridge or the simulator, or implement the `Adapter` trait. |

The Linux adapter is tested with synthetic joystick events through a FIFO. The Windows adapter's state conversion is unit tested and the adapter itself is built and smoke-tested on a Windows runner; none of it is tested with a physical controller. The connection type (USB, Bluetooth) is invisible to the library: any controller the operating system exposes as a gamepad works.

## API summary

| Type | Members |
| :--- | :--- |
| `Manager` | `new`, `with_default_adapter`, `on_connect`, `on_disconnect`, `remove_listener`, `gamepad`, `gamepad_mut`, `indexes`, `create_external_gamepad`, `push_external_state`, `remove_external_gamepad`, `simulate_connect`, `simulate_disconnect`, `vibrate`, `poll`, `close` |
| `Gamepad` | `before`, `on_button`, `on_stick`, `after`, `off`, `remove`, `set_mapping`, `vibrate`, `set_vibration_handler`, `press_virtual_button`, `move_virtual_stick`, `set_named_state`, `release_all`, `update`, `set_error_handler` |
| `Adapter` (trait) | `attach`, `poll`, `read_snapshot`, `vibrate`, `detach` |

## License

ISC. See the [LICENSE](./LICENSE) file.

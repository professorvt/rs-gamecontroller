mod common;

use common::{count, counter, recorder};
use rs_gamecontroller::{
    AxisMap, Button, Gamepad, Mapping, NamedState, Snapshot, Source, Stick, StickValue,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[test]
fn there_are_seventeen_buttons_with_consecutive_indexes() {
    assert_eq!(Button::ALL.len(), 17);
    for (i, button) in Button::ALL.iter().enumerate() {
        assert_eq!(button.index(), i);
    }
}

#[test]
fn every_button_fires_before_on_after() {
    for button in Button::ALL {
        let mut manager = rs_gamecontroller::Manager::new(None);
        let index = manager.simulate_connect("sim");
        let log: Arc<Mutex<Vec<&'static str>>> = Arc::default();
        let pad = manager.gamepad_mut(index).unwrap();
        for (phase, name) in [(0, "before"), (1, "on"), (2, "after")] {
            let log = Arc::clone(&log);
            let push = move || log.lock().unwrap().push(name);
            match phase {
                0 => pad.before(button, push),
                1 => pad.on_button(button, push),
                _ => pad.after(button, push),
            };
        }
        for pressed in [true, true, false, false] {
            manager
                .gamepad_mut(index)
                .unwrap()
                .press_virtual_button(button, pressed);
            manager.poll();
        }
        assert_eq!(
            *log.lock().unwrap(),
            vec!["before", "on", "on", "after"],
            "{button:?}"
        );
    }
}

#[test]
fn stick_deadzone_and_rounding() {
    let mut pad = Gamepad::new("hw", 0);
    let (values, record) = recorder::<StickValue>();
    let (before, before_hook) = counter();
    let (after, after_hook) = counter();
    pad.before(Stick::Left, before_hook);
    pad.on_stick(Stick::Left, record);
    pad.after(Stick::Left, after_hook);

    assert_eq!(pad.source(), Source::Hardware);
    pad.update(Some(&Snapshot {
        buttons: vec![],
        axes: vec![0.05, -0.09, 0.0, 0.0],
    }));
    assert!(values.lock().unwrap().is_empty());
    pad.update(Some(&Snapshot {
        buttons: vec![],
        axes: vec![0.123_456, -0.9, 0.0, 0.0],
    }));
    pad.update(Some(&Snapshot::default()));

    assert_eq!(
        *values.lock().unwrap(),
        vec![StickValue { x: 0.123, y: -0.9 }]
    );
    assert_eq!((count(&before), count(&after)), (1, 1));
}

#[test]
fn hardware_mapping_and_deadzone() {
    let mut pad = Gamepad::new("ps2 adapter", 0);
    pad.set_mapping(&Mapping {
        buttons: HashMap::from([(Button::A, 5)]),
        axes: Some(AxisMap {
            left_x: 3,
            left_y: 4,
            right_x: 0,
            right_y: 1,
        }),
        deadzone: Some(0.5),
    });
    let (pressed, pressed_hook) = counter();
    let (left, left_hook) = recorder::<StickValue>();
    pad.before(Button::A, pressed_hook);
    pad.on_stick(Stick::Left, left_hook);

    let mut buttons = vec![false; 17];
    buttons[5] = true;
    pad.update(Some(&Snapshot {
        buttons: buttons.clone(),
        axes: vec![0.0, 0.0, 0.0, 0.4, 0.3],
    }));
    assert_eq!(count(&pressed), 1);
    assert!(
        left.lock().unwrap().is_empty(),
        "0.4 is inside the 0.5 deadzone"
    );

    pad.update(Some(&Snapshot {
        buttons,
        axes: vec![0.0, 0.0, 0.0, 0.8, 0.3],
    }));
    assert_eq!(*left.lock().unwrap(), vec![StickValue { x: 0.8, y: 0.0 }]);
}

#[test]
fn deadzone_boundary_is_exclusive() {
    let mut pad = Gamepad::new("hw", 0);
    pad.set_mapping(&Mapping {
        deadzone: Some(0.5),
        ..Mapping::default()
    });
    let (values, hook) = recorder::<StickValue>();
    pad.on_stick(Stick::Left, hook);

    pad.update(Some(&Snapshot {
        buttons: vec![],
        axes: vec![0.5, -0.5, 0.0, 0.0],
    }));
    assert!(values.lock().unwrap().is_empty());
    pad.update(Some(&Snapshot {
        buttons: vec![],
        axes: vec![0.5001, 0.0, 0.0, 0.0],
    }));
    assert_eq!(*values.lock().unwrap(), vec![StickValue { x: 0.5, y: 0.0 }]);
}

#[test]
fn hardware_update_without_snapshot_releases() {
    let mut pad = Gamepad::new("hw", 0);
    let (after, hook) = counter();
    pad.after(Button::B, hook);
    let mut buttons = vec![false; 17];
    buttons[1] = true;
    pad.update(Some(&Snapshot {
        buttons,
        axes: vec![],
    }));
    pad.update(None);
    assert_eq!(count(&after), 1);
}

#[test]
fn panicking_hooks_are_isolated_and_reported() {
    let mut manager = rs_gamecontroller::Manager::new(None);
    let index = manager.simulate_connect("sim");
    let pad = manager.gamepad_mut(index).unwrap();
    let (reports, record) = recorder::<String>();
    let record = Mutex::new(record);
    pad.set_error_handler(move |message| (record.lock().unwrap())(message.to_string()));
    let (second, second_hook) = counter();
    pad.before(Button::A, || panic!("boom"));
    pad.before(Button::A, second_hook);
    pad.press_virtual_button(Button::A, true);

    manager.poll();

    assert_eq!(count(&second), 1);
    let reports = reports.lock().unwrap();
    assert_eq!(reports.len(), 1);
    assert!(reports[0].contains("boom"), "{reports:?}");
}

#[test]
fn off_and_remove() {
    let mut manager = rs_gamecontroller::Manager::new(None);
    let index = manager.simulate_connect("sim");
    let pad = manager.gamepad_mut(index).unwrap();
    let (removed, removed_hook) = counter();
    let (kept, kept_hook) = counter();
    let (gone, gone_hook) = counter();
    let id = pad.on_button(Button::A, removed_hook);
    pad.on_button(Button::A, kept_hook);
    pad.on_button(Button::B, gone_hook);

    assert!(pad.remove(id));
    assert!(!pad.remove(id));
    pad.off(Button::B);
    pad.press_virtual_button(Button::A, true)
        .press_virtual_button(Button::B, true);
    manager.poll();

    assert_eq!((count(&removed), count(&kept), count(&gone)), (0, 1, 0));
}

#[test]
fn release_all_fires_after_and_resets() {
    let mut manager = rs_gamecontroller::Manager::new(None);
    let index = manager.simulate_connect("sim");
    let pad = manager.gamepad_mut(index).unwrap();
    let (button_after, button_hook) = counter();
    let (stick_after, stick_hook) = counter();
    pad.after(Button::X, button_hook);
    pad.after(Stick::Right, stick_hook);
    pad.press_virtual_button(Button::X, true)
        .move_virtual_stick(Stick::Right, 0.9, 0.9);
    manager.poll();

    let pad = manager.gamepad_mut(index).unwrap();
    pad.release_all();
    assert_eq!(
        (count(&button_after), count(&stick_after)),
        (1, 1),
        "release_all must fire the hooks itself"
    );

    manager.poll();
    assert_eq!(
        (count(&button_after), count(&stick_after)),
        (1, 1),
        "nothing may fire twice"
    );
}

#[test]
fn named_state_merges() {
    let mut manager = rs_gamecontroller::Manager::new(None);
    let index = manager.simulate_connect("sim");
    let pad = manager.gamepad_mut(index).unwrap();
    let (a, a_hook) = counter();
    let (b, b_hook) = counter();
    let (stick, stick_hook) = recorder::<StickValue>();
    pad.on_button(Button::A, a_hook);
    pad.on_button(Button::B, b_hook);
    pad.on_stick(Stick::Left, stick_hook);

    pad.set_named_state(&NamedState {
        buttons: HashMap::from([(Button::A, true)]),
        ..NamedState::default()
    });
    pad.set_named_state(&NamedState {
        buttons: HashMap::from([(Button::B, true)]),
        left_stick: Some(StickValue { x: 0.5, y: -0.5 }),
        right_stick: None,
    });
    manager.poll();

    assert_eq!((count(&a), count(&b)), (1, 1));
    assert_eq!(*stick.lock().unwrap(), vec![StickValue { x: 0.5, y: -0.5 }]);
}

#[test]
fn vibrate_uses_the_handler_and_isolates_panics() {
    let mut pad = Gamepad::new("hw", 0);
    pad.vibrate(0.5, 100); // no handler: a no-op
    let (calls, record) = recorder::<(f64, u32)>();
    let record = Mutex::new(record);
    pad.set_vibration_handler(move |intensity, duration| {
        (record.lock().unwrap())((intensity, duration));
    });
    pad.vibrate(0.7, 120);
    assert_eq!(*calls.lock().unwrap(), vec![(0.7, 120)]);

    let (reports, report) = recorder::<String>();
    let report = Mutex::new(report);
    pad.set_error_handler(move |message| (report.lock().unwrap())(message.to_string()));
    pad.set_vibration_handler(|_, _| panic!("haptics"));
    pad.vibrate(1.0, 1);
    assert_eq!(reports.lock().unwrap().len(), 1);
}

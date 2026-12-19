mod common;

use common::{count, counter, recorder};
use rs_gamecontroller::{
    Adapter, AdapterEvent, Button, ExternalOptions, GamepadInfo, Manager, ManagerError, NamedState,
    Snapshot, Stick, StickValue,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

fn press(button: Button, pressed: bool) -> NamedState {
    NamedState {
        buttons: HashMap::from([(button, pressed)]),
        ..NamedState::default()
    }
}

#[test]
fn external_gamepad_indexes_and_errors() {
    let mut manager = Manager::new(None);
    let first = manager
        .create_external_gamepad(ExternalOptions::default())
        .unwrap();
    let second = manager
        .create_external_gamepad(ExternalOptions {
            id: Some("Second".into()),
            ..ExternalOptions::default()
        })
        .unwrap();
    let custom = manager
        .create_external_gamepad(ExternalOptions {
            index: Some(5),
            ..ExternalOptions::default()
        })
        .unwrap();

    assert_eq!((first, second, custom), (100, 101, 5));
    assert_eq!(manager.gamepad(first).unwrap().id(), "External Gamepad 100");
    assert_eq!(manager.gamepad(second).unwrap().id(), "Second");
    assert!(manager.gamepad(first).unwrap().is_external());
    assert!(!manager.gamepad(first).unwrap().is_simulated());
    let error = manager
        .create_external_gamepad(ExternalOptions {
            index: Some(5),
            ..ExternalOptions::default()
        })
        .unwrap_err();
    assert_eq!(error, ManagerError::IndexInUse(5));
    assert!(error.to_string().contains("already registered"));
    assert_eq!(manager.indexes(), vec![5, 100, 101]);
}

#[test]
fn push_applies_on_the_next_poll() {
    let mut manager = Manager::new(None);
    let index = manager
        .create_external_gamepad(ExternalOptions {
            deadzone: Some(0.3),
            ..ExternalOptions::default()
        })
        .unwrap();
    let (before, before_hook) = counter();
    let (on, on_hook) = counter();
    let (after, after_hook) = counter();
    let (stick, stick_hook) = recorder::<StickValue>();
    let pad = manager.gamepad_mut(index).unwrap();
    pad.before(Button::A, before_hook);
    pad.on_button(Button::A, on_hook);
    pad.after(Button::A, after_hook);
    pad.on_stick(Stick::Left, stick_hook);

    assert!(manager.push_external_state(index, &press(Button::A, true)));
    assert_eq!(count(&before), 0, "hooks fire on poll, not on push");
    manager.poll();
    let inside = NamedState {
        left_stick: Some(StickValue { x: 0.2, y: 0.1 }),
        ..NamedState::default()
    };
    manager.push_external_state(index, &inside);
    manager.poll();
    let outside = NamedState {
        left_stick: Some(StickValue { x: 0.9, y: -0.4 }),
        ..NamedState::default()
    };
    manager.push_external_state(index, &outside);
    manager.poll();
    manager.push_external_state(index, &press(Button::A, false));
    manager.poll();

    assert_eq!((count(&before), count(&on), count(&after)), (1, 3, 1));
    assert_eq!(
        *stick.lock().unwrap(),
        vec![StickValue { x: 0.9, y: -0.4 }; 2]
    );
}

#[test]
fn push_rejects_unknown_and_non_external_gamepads() {
    let mut manager = Manager::new(None);
    let sim = manager.simulate_connect("Sim");
    let external = manager
        .create_external_gamepad(ExternalOptions::default())
        .unwrap();

    assert!(!manager.push_external_state(sim, &NamedState::default()));
    assert!(!manager.push_external_state(4242, &NamedState::default()));
    assert!(manager.remove_external_gamepad(external));
    assert!(!manager.remove_external_gamepad(external));
    assert!(!manager.remove_external_gamepad(sim));
    assert!(!manager.push_external_state(external, &NamedState::default()));
}

#[test]
fn remove_external_releases_and_notifies() {
    let mut manager = Manager::new(None);
    let (disconnected, record) = recorder::<usize>();
    let record = Mutex::new(record);
    manager.on_disconnect(move |pad| (record.lock().unwrap())(pad.index()));
    let index = manager
        .create_external_gamepad(ExternalOptions::default())
        .unwrap();
    let (after, after_hook) = counter();
    manager
        .gamepad_mut(index)
        .unwrap()
        .after(Button::X, after_hook);
    manager.push_external_state(index, &press(Button::X, true));
    manager.poll();

    manager.remove_external_gamepad(index);

    assert_eq!(count(&after), 1);
    assert_eq!(*disconnected.lock().unwrap(), vec![index]);
    assert!(manager.gamepad(index).is_none());
}

#[test]
fn on_connect_replays_and_listeners_can_be_removed() {
    let mut manager = Manager::new(None);
    let index = manager
        .create_external_gamepad(ExternalOptions::default())
        .unwrap();
    let (seen, record) = recorder::<usize>();
    let record = Arc::new(Mutex::new(record));
    let sink = Arc::clone(&record);
    let id = manager.on_connect(move |pad| (sink.lock().unwrap())(pad.index()));
    assert_eq!(
        *seen.lock().unwrap(),
        vec![index],
        "replayed for the existing gamepad"
    );

    assert!(manager.remove_listener(id));
    assert!(!manager.remove_listener(id));
    manager.simulate_connect("later");
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[test]
fn a_connect_listener_can_register_hooks() {
    let mut manager = Manager::new(None);
    let (pressed, hook) = counter();
    let hook = Arc::new(Mutex::new(Some(hook)));
    manager.on_connect(move |pad| {
        if let Some(hook) = hook.lock().unwrap().take() {
            pad.before(Button::A, hook);
        }
    });
    let index = manager.simulate_connect("Sim");
    manager
        .gamepad_mut(index)
        .unwrap()
        .press_virtual_button(Button::A, true);
    manager.poll();
    assert_eq!(count(&pressed), 1);
}

#[test]
fn a_panicking_listener_does_not_break_registration() {
    let mut manager = Manager::new(None);
    manager.on_connect(|_| panic!("listener failure"));
    let index = manager
        .create_external_gamepad(ExternalOptions::default())
        .unwrap();
    assert!(manager.gamepad(index).is_some());
}

#[test]
fn simulator_connect_replace_and_disconnect() {
    let mut manager = Manager::new(None);
    let (events, record) = recorder::<&'static str>();
    let record = Arc::new(Mutex::new(record));
    let (on_connect, on_disconnect) = (Arc::clone(&record), Arc::clone(&record));
    manager.on_connect(move |_| (on_connect.lock().unwrap())("connect"));
    manager.on_disconnect(move |_| (on_disconnect.lock().unwrap())("disconnect"));

    let first = manager.simulate_connect("First");
    let (after, after_hook) = counter();
    manager
        .gamepad_mut(first)
        .unwrap()
        .after(Button::A, after_hook);
    manager
        .gamepad_mut(first)
        .unwrap()
        .press_virtual_button(Button::A, true);
    manager.poll();
    manager.simulate_connect("Second");

    assert_eq!(
        *events.lock().unwrap(),
        vec!["connect", "disconnect", "connect"]
    );
    assert_eq!(count(&after), 1);
    assert_eq!(manager.gamepad(99).unwrap().id(), "Second");
    manager.simulate_disconnect();
    manager.simulate_disconnect();
    assert!(manager.gamepad(99).is_none());
}

#[derive(Default)]
struct FakeState {
    attach: Vec<AdapterEvent>,
    pending: Vec<AdapterEvent>,
    snapshots: HashMap<usize, Snapshot>,
    vibrated: Vec<(usize, f64, u32)>,
    detached: bool,
}

struct FakeAdapter(Arc<Mutex<FakeState>>);

impl Adapter for FakeAdapter {
    fn attach(&mut self) -> Vec<AdapterEvent> {
        std::mem::take(&mut self.0.lock().unwrap().attach)
    }
    fn poll(&mut self) -> Vec<AdapterEvent> {
        std::mem::take(&mut self.0.lock().unwrap().pending)
    }
    fn read_snapshot(&self, index: usize) -> Option<Snapshot> {
        self.0.lock().unwrap().snapshots.get(&index).cloned()
    }
    fn vibrate(&mut self, index: usize, intensity: f64, duration_ms: u32) {
        self.0
            .lock()
            .unwrap()
            .vibrated
            .push((index, intensity, duration_ms));
    }
    fn detach(&mut self) {
        self.0.lock().unwrap().detached = true;
    }
}

#[test]
fn manager_reads_snapshots_through_an_adapter() {
    let state = Arc::new(Mutex::new(FakeState::default()));
    state
        .lock()
        .unwrap()
        .attach
        .push(AdapterEvent::Connected(GamepadInfo {
            id: "Fake".into(),
            index: 2,
        }));
    let mut manager = Manager::new(Some(Box::new(FakeAdapter(Arc::clone(&state)))));
    assert_eq!(
        manager.gamepad(2).unwrap().id(),
        "Fake",
        "attach events are processed on creation"
    );

    let (pressed, hook) = counter();
    manager.gamepad_mut(2).unwrap().before(Button::A, hook);
    let mut buttons = vec![false; 17];
    buttons[0] = true;
    state.lock().unwrap().snapshots.insert(
        2,
        Snapshot {
            buttons,
            axes: vec![],
        },
    );
    state
        .lock()
        .unwrap()
        .pending
        .push(AdapterEvent::Connected(GamepadInfo {
            id: "Duplicate".into(),
            index: 2,
        }));
    manager.poll();
    assert_eq!(count(&pressed), 1);
    assert_eq!(
        manager.gamepad(2).unwrap().id(),
        "Fake",
        "a duplicate connect is ignored"
    );

    manager.vibrate(2, 0.4, 250);
    assert_eq!(state.lock().unwrap().vibrated, vec![(2, 0.4, 250)]);

    let (released, released_hook) = counter();
    manager
        .gamepad_mut(2)
        .unwrap()
        .after(Button::A, released_hook);
    state
        .lock()
        .unwrap()
        .pending
        .push(AdapterEvent::Disconnected(2));
    state
        .lock()
        .unwrap()
        .pending
        .push(AdapterEvent::Disconnected(7));
    manager.poll();
    assert_eq!(count(&released), 1);
    assert!(manager.gamepad(2).is_none());

    manager.close();
    assert!(state.lock().unwrap().detached);
}

#[test]
fn vibrate_on_a_non_hardware_gamepad_uses_its_handler() {
    let mut manager = Manager::new(None);
    let (calls, record) = recorder::<(f64, u32)>();
    let record = Mutex::new(record);
    let index = manager
        .create_external_gamepad(ExternalOptions {
            on_vibrate: Some(Box::new(move |intensity, duration| {
                (record.lock().unwrap())((intensity, duration));
            })),
            ..ExternalOptions::default()
        })
        .unwrap();

    manager.vibrate(index, 0.6, 200);
    manager.vibrate(4242, 1.0, 1); // unknown gamepads are ignored

    assert_eq!(*calls.lock().unwrap(), vec![(0.6, 200)]);
}

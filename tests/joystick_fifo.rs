//! The Linux adapter against a real named pipe. Unix only: Windows has no `mkfifo`.
#![cfg(unix)]

mod common;

use common::{count, counter, temp_dir, wait_until};
use rs_gamecontroller::adapters::linux::LinuxJoystickAdapter;
use rs_gamecontroller::{Button, Manager, Stick};
use std::fs::OpenOptions;
use std::io::Write;
use std::process::Command;

fn js(value: i16, kind: u8, number: u8, time: u32) -> [u8; 8] {
    let mut bytes = [0_u8; 8];
    bytes[0..4].copy_from_slice(&time.to_le_bytes());
    bytes[4..6].copy_from_slice(&value.to_le_bytes());
    bytes[6] = kind;
    bytes[7] = number;
    bytes
}

#[test]
fn adapter_reads_a_fifo_device_names_it_and_detects_removal() {
    let root = temp_dir("fifo");
    let devices = root.join("input");
    let sys = root.join("sys");
    std::fs::create_dir_all(&devices).unwrap();
    std::fs::create_dir_all(sys.join("js0/device")).unwrap();
    std::fs::write(sys.join("js0/device/name"), "Fake Xbox Pad\n").unwrap();
    let fifo = devices.join("js0");
    assert!(Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap()
        .success());

    // Opening a FIFO for reading blocks until a writer exists, so open the writer concurrently.
    let writer_path = fifo.clone();
    let writer =
        std::thread::spawn(move || OpenOptions::new().write(true).open(writer_path).unwrap());
    let mut manager = Manager::new(Some(Box::new(
        LinuxJoystickAdapter::with_dirs(&devices, &sys).rescan_every(1),
    )));
    let mut writer = writer.join().unwrap();

    assert_eq!(manager.gamepad(0).unwrap().id(), "Fake Xbox Pad");
    let (pressed, pressed_hook) = counter();
    let (moved, mut moved_hook) = counter();
    let pad = manager.gamepad_mut(0).unwrap();
    pad.before(Button::A, pressed_hook);
    pad.on_stick(Stick::Left, move |_| moved_hook());

    let mut data = js(1, 0x01, 0, 0).to_vec();
    data.extend_from_slice(&js(32767, 0x02, 0, 0));
    writer.write_all(&data).unwrap();
    wait_until("the events to be applied", || {
        manager.poll();
        count(&pressed) == 1 && count(&moved) > 0
    });

    drop(writer); // end of stream means the device is gone
    std::fs::remove_file(&fifo).unwrap();
    wait_until("the disconnect to be detected", || {
        manager.poll();
        manager.gamepad(0).is_none()
    });
    let _ = std::fs::remove_dir_all(root);
}

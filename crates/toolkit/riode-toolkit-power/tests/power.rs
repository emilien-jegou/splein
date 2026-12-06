// Responsibility: Hermetic tests for the UPower head — no engine, no bus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_dbus::PropertyEvent;
use riode_toolkit_power::{Power, PowerEvent, PowerState};
use std::collections::HashMap;
use std::cell::RefCell;
use std::rc::Rc;

fn detached_power() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop, Power) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    let power = Power::new(Rc::clone(&runtime));
    (runtime, ambient, power)
}

#[test]
fn the_head_starts_empty_and_unavailable() {
    let (_rt, _ambient, power) = detached_power();
    assert!(!power.availability().available().get());
    assert!(power.display_device().get().is_none());
    assert!(power.devices().get().is_empty());
    assert!(!power.on_battery().get());
}

#[test]
fn the_display_device_and_devices_resolve_from_events() {
    let (_rt, _ambient, power) = detached_power();
    power.handle(&PowerEvent::DisplayDevice("/display".into()));
    power.handle(&PowerEvent::Devices(vec![
        "/battery0".into(),
        "/battery1".into(),
    ]));
    assert_eq!(
        power.display_device().get().as_ref().map(|d| d.path().to_string()),
        Some("/display".to_string())
    );
    let devices = power.devices().get();
    assert_eq!(
        devices.iter().map(|d| d.path().to_string()).collect::<Vec<_>>(),
        vec!["/battery0".to_string(), "/battery1".to_string()]
    );
}

#[test]
fn the_same_path_resolves_to_one_device_state() {
    let (_rt, _ambient, power) = detached_power();
    power.handle(&PowerEvent::Devices(vec!["/battery0".into()]));
    power
        .devices()
        .get()[0]
        .group()
        .handle(&riode_toolkit_dbus::PropertyEvent::Sync(std::collections::HashMap::from(
            [(
                "State".to_string(),
                zbus::zvariant::Value::from(1u32).try_to_owned().expect("owned"),
            )],
        )));
    assert_eq!(
        power.devices().get()[0].state().get(),
        PowerState::Charging
    );
}

#[test]
fn a_repeat_added_device_never_duplicates() {
    let (_rt, _ambient, power) = detached_power();
    power.handle(&PowerEvent::Devices(vec!["/battery0".into()]));
    // the enumeration and the hot-plug signal race: the same path arrives twice
    power.handle(&PowerEvent::DeviceAdded("/battery0".into()));
    assert_eq!(power.devices().get().len(), 1);
    assert_eq!(power.devices().get()[0].path(), "/battery0");
}

#[test]
fn a_removed_device_leaves_the_lists() {
    let (_rt, _ambient, power) = detached_power();
    power.handle(&PowerEvent::DisplayDevice("/display".into()));
    power.handle(&PowerEvent::Devices(vec!["/battery0".into(), "/battery1".into()]));
    power.handle(&PowerEvent::DeviceRemoved("/battery0".into()));
    assert_eq!(power.devices().get().len(), 1);
    assert_eq!(power.devices().get()[0].path(), "/battery1");
    assert!(power.display_device().get().is_some());

    power.handle(&PowerEvent::DeviceRemoved("/display".into()));
    assert!(power.display_device().get().is_none());
}

#[test]
fn a_gone_service_degrades_and_empties_the_head() {
    let (_rt, _ambient, power) = detached_power();
    power.handle(&PowerEvent::DisplayDevice("/display".into()));
    power.handle(&PowerEvent::Devices(vec!["/battery0".into()]));
    power.handle(&PowerEvent::Gone);
    assert!(!power.availability().available().get());
    assert!(power.display_device().get().is_none());
    assert!(power.devices().get().is_empty());
}

#[test]
fn on_battery_follows_the_service_property_group() {
    let (_rt, _ambient, power) = detached_power();
    assert!(!power.on_battery().get());
    power.service_group().handle(&riode_toolkit_dbus::PropertyEvent::Sync(
        std::collections::HashMap::from([(
            "OnBattery".to_string(),
            zbus::zvariant::Value::from(true).try_to_owned().expect("owned"),
        )]),
    ));
    assert!(power.on_battery().get());
}

#[test]
fn a_gone_service_disposes_every_device_group() {
    let (_rt, _ambient, power) = detached_power();
    power.handle(&PowerEvent::Devices(vec![
        "/battery0".into(),
        "/battery1".into(),
    ]));
    let devices = power.devices().get();
    assert_eq!(devices.len(), 2);

    // A synced group is ready; only a disposal takes that back down, so `ready`
    // is how a test sees the collector stop.
    for device in &devices {
        device.group().handle(&PropertyEvent::Sync(HashMap::new()));
        assert!(device.group().availability().ready().get());
    }

    power.handle(&PowerEvent::Gone);

    assert!(power.devices().get().is_empty());
    assert!(!power.availability().available().get());
    assert!(
        !power.availability().ready().get(),
        "a gone service is not a synced one"
    );
    for device in &devices {
        assert!(
            !device.group().availability().ready().get(),
            "the device group was disposed with the service"
        );
    }

    // Idempotent: a second loss finds an empty set and nothing to dispose.
    power.handle(&PowerEvent::Gone);
    assert!(power.devices().get().is_empty());
}

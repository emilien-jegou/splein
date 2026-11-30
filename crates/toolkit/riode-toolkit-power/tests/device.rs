// Responsibility: Hermetic tests for the UPower device view — no engine, no bus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_dbus::{PropertyEvent, PropertyGroup};
use riode_toolkit_power::{DeviceKind, PowerState, UpDevice};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;
use zbus::zvariant::{OwnedValue, Value};

fn device_with(entries: &[(&str, Value)]) -> (Rc<RefCell<ReactiveRuntime>>, impl Drop, UpDevice) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    let group = PropertyGroup::detached(Rc::clone(&runtime));
    group.handle(&PropertyEvent::Sync(map(entries)));
    let device = UpDevice::new(Rc::clone(&runtime), "/device".into(), group);
    (runtime, ambient, device)
}

fn map(entries: &[(&str, Value)]) -> HashMap<String, OwnedValue> {
    entries
        .iter()
        .map(|(name, value)| (name.to_string(), value.try_to_owned().expect("owned")))
        .collect()
}

#[test]
fn the_percentage_normalizes_to_a_fraction() {
    let (_rt, _ambient, device) =
        device_with(&[("Percentage", Value::F64(64.0)), ("State", Value::U32(2))]);
    assert_eq!(device.percentage().get(), 0.64);
    assert_eq!(device.state().get(), PowerState::Discharging);
}

#[test]
fn an_empty_device_reads_as_documented_fallbacks() {
    let (_rt, _ambient, device) = device_with(&[]);
    assert_eq!(device.percentage().get(), 0.0);
    assert_eq!(device.state().get(), PowerState::Unknown);
    assert_eq!(device.kind().get(), DeviceKind::Unknown);
    assert_eq!(device.icon_name().get(), "");
    // UPower sends 0 while the estimate is not applicable → None.
    assert_eq!(device.time_to_empty().get(), None);
}

#[test]
fn time_estimates_map_zero_to_none_and_keep_durations() {
    let (_rt, _ambient, device) =
        device_with(&[("TimeToEmpty", Value::I64(3600)), ("TimeToFull", Value::I64(0))]);
    assert_eq!(device.time_to_empty().get(), Some(Duration::from_secs(3600)));
    assert_eq!(device.time_to_full().get(), None);
}

#[test]
fn a_change_lands_through_the_computed_views() {
    let (_rt, _ambient, device) =
        device_with(&[("Percentage", Value::F64(20.0)), ("State", Value::U32(2))]);
    device.group().handle(&PropertyEvent::Changed(map(&[
        ("Percentage", Value::F64(21.5)),
        ("State", Value::U32(1)),
    ])));
    assert_eq!(device.percentage().get(), 0.215);
    assert_eq!(device.state().get(), PowerState::Charging);
}

#[test]
fn laptop_battery_requires_battery_type_and_power_supply() {
    let (_rt, _ambient, device) = device_with(&[
        ("Type", Value::U32(2)),
        ("PowerSupply", Value::Bool(true)),
    ]);
    assert!(device.is_laptop_battery().get());

    let (_rt, _ambient, mouse) = device_with(&[
        ("Type", Value::U32(5)),
        ("PowerSupply", Value::Bool(false)),
    ]);
    assert!(!mouse.is_laptop_battery().get());
}

#[test]
fn health_reads_capacity_when_it_is_a_fraction_of_original() {
    let (_rt, _ambient, healthy) = device_with(&[("Capacity", Value::F64(87.5))]);
    assert_eq!(healthy.health().get(), Some(0.875));

    let (_rt, _ambient, unsupported) = device_with(&[("Capacity", Value::F64(0.0))]);
    assert_eq!(unsupported.health().get(), None);
}

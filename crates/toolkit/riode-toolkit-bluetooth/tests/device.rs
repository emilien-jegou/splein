// Responsibility: Hermetic tests for the BlueZ typed views — no engine, no bus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_bluetooth::{BtDevice, DeviceState};
use riode_toolkit_dbus::{ManagedObject, ManagedObjects, ObjectEvent, ObjectManager};
use std::cell::RefCell;
use std::rc::Rc;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

fn owned(value: Value) -> OwnedValue {
    value.try_to_owned().expect("owned")
}

fn tree_with_device(
    entries: &[(&str, Value)],
) -> (
    Rc<RefCell<ReactiveRuntime>>,
    impl Drop,
    ObjectManager,
    BtDevice,
) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    let objects = ObjectManager::detached(Rc::clone(&runtime));
    let mut device = std::collections::HashMap::new();
    let mut battery = std::collections::HashMap::new();
    device.insert("Name".to_string(), owned(Value::from("Headphones")));
    for (key, value) in entries {
        // BlueZ publishes Percentage on org.bluez.Battery1, everything else on
        // Device1.
        if *key == "Percentage" {
            battery.insert(key.to_string(), owned(value.clone()));
        } else {
            device.insert(key.to_string(), owned(value.clone()));
        }
    }
    let mut tree = ManagedObjects::new();
    let mut interfaces = std::collections::HashMap::new();
    interfaces.insert("org.bluez.Device1".to_string(), device);
    if !battery.is_empty() {
        interfaces.insert("org.bluez.Battery1".to_string(), battery);
    }
    tree.insert(
        OwnedObjectPath::try_from("/org/bluez/hci0/dev_0").expect("path"),
        interfaces,
    );
    objects.handle(&ObjectEvent::Sync(tree));
    let object = ManagedObject::builder()
        .runtime(Rc::clone(&runtime))
        .objects(objects.clone())
        .path("/org/bluez/hci0/dev_0".to_string())
        .interface("org.bluez.Device1")
        .build();
    (runtime, ambient, objects, BtDevice::new(object))
}

#[test]
fn a_device_reads_its_flags() {
    let (_rt, _ambient, _objects, device) = tree_with_device(&[
        ("Connected", Value::from(true)),
        ("Paired", Value::from(true)),
    ]);
    assert_eq!(device.name().get(), "Headphones");
    assert!(device.connected().get());
    assert!(device.paired().get());
    assert_eq!(device.state().get(), DeviceState::Connected);
}

#[test]
fn an_unpaired_device_reads_as_disconnected() {
    let (_rt, _ambient, _objects, device) = tree_with_device(&[]);
    assert_eq!(device.state().get(), DeviceState::Disconnected);
}

#[test]
fn a_paired_but_disconnected_device_is_paired() {
    let (_rt, _ambient, _objects, device) = tree_with_device(&[("Paired", Value::from(true))]);
    assert_eq!(device.state().get(), DeviceState::Paired);
}

#[test]
fn battery_reads_the_battery_interface_fraction() {
    let (_rt, _ambient, _objects, device) = tree_with_device(&[("Percentage", Value::from(42u8))]);
    assert_eq!(device.battery().get(), Some(0.42));
}

#[test]
fn battery_absent_reads_none() {
    let (_rt, _ambient, _objects, device) = tree_with_device(&[]);
    assert_eq!(device.battery().get(), None);
}

#[test]
fn the_head_starts_empty_and_degrades() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let bt = riode_toolkit_bluetooth::Bluetooth::new(Rc::clone(&runtime));
    assert!(bt.devices().get().is_empty());
    assert!(bt.default_adapter().get().is_none());
    bt.handle(&riode_toolkit_bluetooth::BluezEvent::Gone);
    assert!(!bt.availability().available().get());
}

#[test]
fn commands_are_jobs_on_a_bounded_queue_that_refuses_a_burst() {
    use riode_toolkit_common::{executor_of, set_executor, Executor};
    use std::sync::mpsc;

    let (runtime, _ambient, _objects, device) = tree_with_device(&[]);
    set_executor(&runtime, Executor::new(1, 1));
    let executor = executor_of(&runtime);

    // Gate the one worker, then fill the one queue slot: the queue is full and
    // nothing the worker picks up can reach a bus.
    let (release, gated) = mpsc::channel::<()>();
    let (started, running) = mpsc::channel::<()>();
    executor
        .submit(move || {
            started.send(()).ok();
            gated.recv().ok();
        })
        .expect("the worker takes the first job");
    running.recv().expect("the worker is gated");
    executor.submit(|| {}).expect("the one queue slot");
    let full = executor.handle().pending();
    assert_eq!(full, 2, "one running, one queued");

    // Five commands against a full queue: every one is refused, none blocks,
    // none spawns a thread of its own.
    device.connect();
    device.pair();
    device.set_trusted(true);
    device.set_blocked(false);
    device.forget();

    assert_eq!(
        executor.handle().pending(),
        full,
        "a full queue refuses the command instead of growing an unbounded thread count"
    );
    release.send(()).ok();
}

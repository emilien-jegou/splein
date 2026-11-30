// Responsibility: Hermetic tests for the network head — no engine, no bus.

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_dbus::{ManagedObjects, ObjectEvent};
use riode_toolkit_network::{Connectivity, Network, NetworkEvent, SavedProfile, WifiSecurity};
use std::cell::RefCell;
use std::rc::Rc;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const WIFI: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const AP: &str = "org.freedesktop.NetworkManager.AccessPoint";

fn detached_network() -> (Rc<RefCell<ReactiveRuntime>>, impl Drop, Network) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let ambient = ambient_guard(&runtime);
    let network = Network::new(Rc::clone(&runtime));
    (runtime, ambient, network)
}

/// A tree with one wifi device listing one AP.
fn tree_with_wifi() -> ManagedObjects {
    let mut map = ManagedObjects::new();
    let mut device = std::collections::HashMap::new();
    let mut props = std::collections::HashMap::new();
    props.insert("Interface".to_string(), owned(Value::from("wlan0")));
    props.insert(
        "AccessPoints".to_string(),
        owned(Value::from(vec!["/ap0".to_string()])),
    );
    device.insert(WIFI.to_string(), props);
    let mut ap = std::collections::HashMap::new();
    let mut ap_props = std::collections::HashMap::new();
    ap_props.insert("Ssid".to_string(), owned(Value::from(vec![0x6Bu8, 0x69]))); // "ki"
    ap_props.insert("Strength".to_string(), owned(Value::from(87u8)));
    ap_props.insert("Flags".to_string(), owned(Value::from(1u32)));
    ap_props.insert("WpaFlags".to_string(), owned(Value::from(0u32)));
    ap_props.insert("RsnFlags".to_string(), owned(Value::from(0x100u32)));
    ap.insert(AP.to_string(), ap_props);
    map.insert(
        OwnedObjectPath::try_from("/dev0".to_string()).expect("path"),
        device,
    );
    map.insert(
        OwnedObjectPath::try_from("/ap0".to_string()).expect("path"),
        ap,
    );
    map
}

fn owned(value: Value) -> OwnedValue {
    value.try_to_owned().expect("owned")
}

#[test]
fn the_head_starts_empty() {
    let (_rt, _ambient, network) = detached_network();
    assert_eq!(network.connectivity().get(), Connectivity::Unknown);
    assert!(!network.wifi_enabled().get());
    assert!(network.wifi_devices().get().is_empty());
}

#[test]
fn devices_are_derived_from_the_object_tree() {
    let (_rt, _ambient, network) = detached_network();
    network
        .objects()
        .handle(&ObjectEvent::Sync(tree_with_wifi()));
    let devices = network.wifi_devices().get();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name().get(), "wlan0");
    // The tree's single AP, strongest-first, with normalized strength.
    let networks = devices[0].networks().get();
    assert_eq!(networks.len(), 1);
    assert_eq!(networks[0].name().get(), "ki");
    assert_eq!(networks[0].strength().get(), 0.87);
    assert_eq!(networks[0].security().get(), WifiSecurity::Wpa2Psk);
    assert!(!networks[0].connected().get());
}

#[test]
fn connectivity_follows_the_manager_group() {
    let (_rt, _ambient, network) = detached_network();
    network.manager().handle(&riode_toolkit_dbus::PropertyEvent::Sync(
        std::collections::HashMap::from([(
            "Connectivity".to_string(),
            owned(Value::from(4u32)),
        )]),
    ));
    assert_eq!(network.connectivity().get(), Connectivity::Full);
}

#[test]
fn saved_profiles_land_through_events() {
    let (_rt, _ambient, network) = detached_network();
    let profile = SavedProfile {
        id: "home".into(),
        uuid: "u-1".into(),
        kind: "802-11-wireless".into(),
        path: "/settings/0".into(),
    };
    network.handle(&NetworkEvent::SavedProfiles(vec![profile.clone()]));
    assert_eq!(network.saved_profiles().get(), vec![profile]);
}

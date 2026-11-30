// Responsibility: Hermetic tests for the NM type mappings — no engine, no bus.

use riode_toolkit_network::security_from_flags as security;
use riode_toolkit_network::{Connectivity, DeviceState, FailReason, WifiSecurity};

#[test]
fn connectivity_maps_nm_wire_values() {
    assert_eq!(Connectivity::from_wire(1), Connectivity::None);
    assert_eq!(Connectivity::from_wire(2), Connectivity::Portal);
    assert_eq!(Connectivity::from_wire(3), Connectivity::Limited);
    assert_eq!(Connectivity::from_wire(4), Connectivity::Full);
    // Out-of-band values degrade to Unknown, never panic.
    assert_eq!(Connectivity::from_wire(9), Connectivity::Unknown);
}

#[test]
fn device_state_buckets_nm_ranges() {
    // nm-dbus-types NMDeviceState: 10 unmanaged, 20 unavailable, 30
    // disconnected, 40..=90 the connecting walk, 100 activated, 110
    // deactivating, 120 failed.
    assert_eq!(DeviceState::from_wire(100), DeviceState::Connected);
    assert_eq!(DeviceState::from_wire(30), DeviceState::Disconnected);
    assert_eq!(DeviceState::from_wire(50), DeviceState::Connecting);
    assert_eq!(DeviceState::from_wire(90), DeviceState::Connecting);
    assert_eq!(DeviceState::from_wire(110), DeviceState::Disconnecting);
    assert_eq!(DeviceState::from_wire(120), DeviceState::Disconnected);
    // Out-of-band values degrade to Unknown, never panic.
    assert_eq!(DeviceState::from_wire(5), DeviceState::Unknown);
}

#[test]
fn security_reads_the_flag_sets() {
    // Privacy flag clear → open, whatever the other flags say.
    assert_eq!(WifiSecurity::Open, security(false, 0, 0));
    // NM's RSN key-management SAE flag is 0x400 (nm-dbus-interface.h
    // `NM_802_11_AP_SEC_KEY_MGMT_SAE`); 0x800 names no flag.
    assert_eq!(WifiSecurity::Sae, security(true, 0, 0x400));
    assert_eq!(WifiSecurity::Wep, security(true, 0, 0x800));
    assert_eq!(
        WifiSecurity::Wpa2Eap,
        security(true, 0x200, 0)
    );
    assert_eq!(
        WifiSecurity::Wpa2Psk,
        security(true, 0, 0x100)
    );
    assert_eq!(
        WifiSecurity::WpaPsk,
        security(true, 0x100, 0)
    );
    assert_eq!(
        WifiSecurity::Wep,
        security(true, 0, 0)
    );
}

#[test]
fn fail_reasons_have_defaults() {
    assert_eq!(FailReason::default(), FailReason::Unknown);
}

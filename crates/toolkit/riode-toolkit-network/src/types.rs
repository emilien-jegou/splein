// Responsibility: Wire-to-native types for NetworkManager.

/// NM connectivity state (`Connectivity`, wire u32).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Connectivity {
    #[default]
    Unknown,
    None,
    /// Behind a captive portal.
    Portal,
    Limited,
    Full,
}

impl Connectivity {
    /// Parses the wire representation into this value; unrecognized values fall back to the documented default.
    pub fn from_wire(wire: u32) -> Self {
        match wire {
            1 => Self::None,
            2 => Self::Portal,
            3 => Self::Limited,
            4 => Self::Full,
            _ => Self::Unknown,
        }
    }
}

/// A device's connection state (`State`, wire u32).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceState {
    #[default]
    Unknown,
    Connecting,
    Connected,
    Disconnecting,
    Disconnected,
}

impl DeviceState {
    /// Parses the wire representation (nm-dbus-types `NMDeviceState`:
    /// 10 unmanaged, 20 unavailable, 30 disconnected, 40..=90 the connecting
    /// walk, 100 activated, 110 deactivating, 120 failed); unrecognized values
    /// fall back to the documented default.
    pub fn from_wire(wire: u32) -> Self {
        match wire {
            30 => Self::Disconnected,
            40..=90 => Self::Connecting,
            100 => Self::Connected,
            110 => Self::Disconnecting,
            120..=130 => Self::Disconnected,
            _ => Self::Unknown,
        }
    }
}

/// Why the last connection attempt failed (quickshell's mapping of NM's
/// `StateReason` / active-connection failure paths).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FailReason {
    #[default]
    Unknown,
    /// The secrets were missing or wrong.
    NoSecrets,
    /// The client left the network mid-attempt.
    ClientDisconnected,
    /// The association or auth step failed.
    ClientFailed,
    /// The AP never answered the auth.
    AuthTimeout,
    /// The network disappeared during the attempt.
    NetworkLost,
}

/// A network's security posture, derived from the AP's privacy flag and the
/// WPA/RSN flag sets (quickshell's `security` derivation, coarser here).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WifiSecurity {
    #[default]
    Open,
    /// WPA3 SAE (RSN key-management flag 0x400 in NM's terms).
    Sae,
    /// WPA2 enterprise (802.1X in the RSN key management).
    Wpa2Eap,
    /// WPA2 personal.
    Wpa2Psk,
    WpaPsk,
    Wep,
    Unknown,
}

/// The AP security posture from the raw flags: `privacy` set means secured;
/// RSN SAE beats enterprise beats WPA2 beats WPA beats WEP.
pub fn security_from_flags(privacy: bool, wpa: u32, rsn: u32) -> WifiSecurity {
    if !privacy {
        return WifiSecurity::Open;
    }
    // NM key-management flags (nm-dbus-api): SAE 0x400, EAP 0x200, PSK 0x100.
    const SAE: u32 = 0x400;
    const EAP: u32 = 0x200;
    const PSK: u32 = 0x100;
    if rsn & SAE != 0 {
        WifiSecurity::Sae
    } else if wpa & EAP != 0 || rsn & EAP != 0 {
        WifiSecurity::Wpa2Eap
    } else if rsn & PSK != 0 {
        WifiSecurity::Wpa2Psk
    } else if wpa & PSK != 0 {
        WifiSecurity::WpaPsk
    } else {
        WifiSecurity::Wep
    }
}

/// NM SSIDs are byte arrays; UTF-8 is best-effort (quickshell does the same).
pub(crate) fn ssid_from_bytes(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).into_owned()
}

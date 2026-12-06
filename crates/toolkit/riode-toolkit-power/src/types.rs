// Responsibility: Wire-to-native types for UPower and power-profiles-daemon.

use std::time::Duration;

/// Charge state of a UPower device (`State`, wire u32).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PowerState {
    #[default]
    Unknown,
    Charging,
    Discharging,
    Empty,
    FullyCharged,
    /// Waiting to be charged after being plugged in.
    PendingCharge,
    /// Waiting to be discharged after being unplugged.
    PendingDischarge,
}

impl PowerState {
    /// Parses the wire representation into this value; unrecognized values fall back to the documented default.
    pub fn from_wire(wire: u32) -> Self {
        match wire {
            1 => Self::Charging,
            2 => Self::Discharging,
            3 => Self::Empty,
            4 => Self::FullyCharged,
            5 => Self::PendingCharge,
            6 => Self::PendingDischarge,
            _ => Self::Unknown,
        }
    }
}

/// Kind of a UPower device (`Type`, wire u32).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeviceKind {
    #[default]
    Unknown,
    LinePower,
    Battery,
    Ups,
    Monitor,
    Mouse,
    Keyboard,
    Phone,
    MediaPlayer,
    Tablet,
    Computer,
    Headset,
    Headphones,
    Printer,
    Camera,
    Wearable,
}

impl DeviceKind {
    /// Parses the wire representation into this value; unrecognized values fall back to the documented default.
    pub fn from_wire(wire: u32) -> Self {
        match wire {
            1 => Self::LinePower,
            2 => Self::Battery,
            3 => Self::Ups,
            4 => Self::Monitor,
            5 => Self::Mouse,
            6 => Self::Keyboard,
            8 => Self::Phone,
            9 => Self::MediaPlayer,
            10 => Self::Tablet,
            11 => Self::Computer,
            17 => Self::Headset,
            19 => Self::Headphones,
            23 => Self::Printer,
            25 => Self::Camera,
            26 => Self::Wearable,
            _ => Self::Unknown,
        }
    }
}

/// A profile of power-profiles-daemon (`ActiveProfile`, wire string).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PowerProfile {
    PowerSaver,
    #[default]
    Balanced,
    Performance,
}

impl PowerProfile {
    /// Parses the wire representation into this value; unrecognized values fall back to the documented default.
    pub fn from_wire(wire: &str) -> Self {
        match wire {
            "power-saver" => Self::PowerSaver,
            "performance" => Self::Performance,
            _ => Self::Balanced,
        }
    }

    /// The wire representation of this value.
    pub fn to_wire(self) -> &'static str {
        match self {
            Self::PowerSaver => "power-saver",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }
}

/// Why the performance profile is degraded (`PerformanceDegraded`, wire string).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Degradation {
    #[default]
    None,
    LapDetected,
    HighTemperature,
}

impl Degradation {
    /// Parses the wire representation into this value; unrecognized values fall back to the documented default.
    pub fn from_wire(wire: &str) -> Self {
        match wire {
            "lap-detected" => Self::LapDetected,
            "high-operating-temperature" => Self::HighTemperature,
            _ => Self::None,
        }
    }
}

/// UPower's time estimates are seconds; `0` means "not applicable" (quickshell
/// maps that to no estimate — the property is 0 while charging and vice versa).
pub(crate) fn seconds_to_duration(seconds: i64) -> Option<Duration> {
    // `try_from` is the whole check: a negative or zero estimate is not one.
    u64::try_from(seconds)
        .ok()
        .filter(|seconds| *seconds > 0)
        .map(Duration::from_secs)
}

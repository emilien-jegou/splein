// Responsibility: A UPower device as typed reactive state over a property group.

use crate::types::{seconds_to_duration, DeviceKind, PowerState};
use riode_core::reactive::Computed;
use riode_core::reactive::ReactiveRuntime;
use riode_toolkit_common::Availability;
use riode_toolkit_dbus::{OwnedValue, PropertyGroup};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// A UPower device's properties as typed reactive state.
///
/// Each accessor is a [`Computed`] over the underlying property map: `get()`
/// is cheap and recomputes when the daemon pushes a `PropertiesChanged`.
/// Missing or unparseable properties read as their documented fallback
/// (zero energy, `Unknown` state) rather than panicking.
#[derive(Clone)]
pub struct UpDevice {
    /// The DBus object path — device identity across add/remove events.
    path: String,
    /// The raw property group backing every computed value.
    group: PropertyGroup,
    /// Charge level 0.0..1.0.
    percentage: Computed<f64>,
    /// Charging/discharging state.
    state: Computed<PowerState>,
    /// What kind of device this is.
    kind: Computed<DeviceKind>,
    /// Whether the battery is present in its bay.
    is_present: Computed<bool>,
    /// Current energy in watt-hours.
    energy: Computed<f64>,
    /// Maximum capacity in watt-hours.
    energy_capacity: Computed<f64>,
    /// Charge/discharge rate in watts.
    change_rate: Computed<f64>,
    /// Seconds until empty, as a duration.
    time_to_empty: Computed<Option<Duration>>,
    /// Seconds until full, as a duration.
    time_to_full: Computed<Option<Duration>>,
    /// Battery health percentage (0..100).
    capacity: Computed<f64>,
    /// Whether this is a laptop battery (battery type + power supply).
    is_laptop_battery: Computed<bool>,
    /// Icon name from the daemon.
    icon_name: Computed<String>,
    /// This device's own availability head.
    availability: Availability,
}

/// A property as a typed `Computed` through `convert` (fallback: `Default`).
fn mapped<W, T>(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    group: &PropertyGroup,
    name: &str,
    convert: impl Fn(W) -> T + 'static,
) -> Computed<T>
where
    W: TryFrom<OwnedValue> + Clone + Default + 'static,
    T: Clone + Default + 'static,
    W::Error: std::fmt::Debug,
{
    let group = group.clone();
    let name = name.to_string();
    let convert = Rc::new(convert);
    Computed::new(Rc::clone(runtime), move || {
        group
            .get::<W>(&name)
            .map(|wire| (convert.clone())(wire))
            .unwrap_or_default()
    })
}

impl UpDevice {
    /// A device handle over one UPower object. Not constructed directly; see [`Power::devices`].
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>, path: String, group: PropertyGroup) -> Self {
        let is_laptop_battery = {
            // Not a DBus property: quickshell derives it (type == Battery
            // && power supply). Derived here over the raw property map.
            let group = group.clone();
            Computed::new(Rc::clone(&runtime), move || {
                let Some(map) = group.properties().get() else {
                    return false;
                };
                let ty = map.get("Type").cloned().and_then(|v| v.try_into().ok());
                let supply = map
                    .get("PowerSupply")
                    .cloned()
                    .and_then(|v| v.try_into().ok());
                ty == Some(2u32) && supply == Some(true)
            })
        };
        Self {
            path,
            percentage: mapped(&runtime, &group, "Percentage", |v: f64| v / 100.0),
            state: mapped(&runtime, &group, "State", PowerState::from_wire),
            kind: mapped(&runtime, &group, "Type", DeviceKind::from_wire),
            is_present: mapped(&runtime, &group, "IsPresent", |v: bool| v),
            energy: mapped(&runtime, &group, "Energy", |v: f64| v),
            energy_capacity: mapped(&runtime, &group, "EnergyFull", |v: f64| v),
            change_rate: mapped(&runtime, &group, "EnergyRate", |v: f64| v),
            time_to_empty: mapped(&runtime, &group, "TimeToEmpty", seconds_to_duration),
            time_to_full: mapped(&runtime, &group, "TimeToFull", seconds_to_duration),
            capacity: mapped(&runtime, &group, "Capacity", |v: f64| v),
            is_laptop_battery,
            icon_name: mapped(&runtime, &group, "IconName", |v: String| v),
            availability: group.availability(),
            group,
        }
    }

    /// The DBus object path of this device.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Charge level, 0.0..1.0 (UPower's 0..100 percentage normalized).
    pub fn percentage(&self) -> Computed<f64> {
        self.percentage.clone()
    }

    /// Charging/discharging state, `Unknown` until the daemon reports.
    pub fn state(&self) -> Computed<PowerState> {
        self.state.clone()
    }

    /// What kind of device this is (battery, mouse, UPS, ...), `Unknown` until reported.
    pub fn kind(&self) -> Computed<DeviceKind> {
        self.kind.clone()
    }

    /// In the bay/slot (hot-removable batteries can report false).
    pub fn is_present(&self) -> Computed<bool> {
        self.is_present.clone()
    }

    /// Current energy, watt-hours.
    pub fn energy(&self) -> Computed<f64> {
        self.energy.clone()
    }

    /// Maximum energy capacity, watt-hours.
    pub fn energy_capacity(&self) -> Computed<f64> {
        self.energy_capacity.clone()
    }

    /// Rate of energy change, watts (positive charging, negative discharging).
    pub fn change_rate(&self) -> Computed<f64> {
        self.change_rate.clone()
    }

    /// Time until fully discharged; `None` while charging (UPower sends 0).
    pub fn time_to_empty(&self) -> Computed<Option<Duration>> {
        self.time_to_empty.clone()
    }

    /// Time until fully charged; `None` while discharging.
    pub fn time_to_full(&self) -> Computed<Option<Duration>> {
        self.time_to_full.clone()
    }

/// A daemon capacity in `0..=100` as the fraction the model publishes.
///
/// The daemon reports whole percent; the model publishes `0..=1` as `f32`, and the one
/// narrowing is here.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a percentage is a `f32` fraction and this is the one door into it"
)]
fn percent(capacity: f64) -> f32 {
    (capacity / 100.0) as f32
}

    /// Battery health as a fraction of original capacity (`Capacity`, 0..100
    /// normalized). `None` until the daemon reports a usable value.
    pub fn health(&self) -> Computed<Option<f32>> {
        self.capacity.map(|capacity| {
            if capacity > 0.0 && capacity <= 100.0 {
                Some(Self::percent(capacity))
            } else {
                None
            }
        })
    }

    /// A laptop battery (type `Battery` and a power supply) — the valid
    /// battery check from quickshell.
    pub fn is_laptop_battery(&self) -> Computed<bool> {
        self.is_laptop_battery.clone()
    }

    /// Icon name for the current state, empty when the daemon gives none.
    pub fn icon_name(&self) -> Computed<String> {
        self.icon_name.clone()
    }

    /// This device's own availability head (per-device sync, not global).
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// The raw property group (custom properties, tests).
    pub fn group(&self) -> &PropertyGroup {
        &self.group
    }
}

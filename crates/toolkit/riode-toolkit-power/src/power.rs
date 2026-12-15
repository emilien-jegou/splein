// Responsibility: The UPower head — display device, all batteries, on-battery — as reactive state.

use crate::device::UpDevice;
use riode_core::reactive::Computed;
use riode_core::reactive::ReactiveRuntime;
use riode_core::reactive::Signal;
use riode_toolkit_common::Availability;
use riode_toolkit_dbus::{DBusConnection, DBusObject, GroupSet, PropertyGroup};
use std::cell::RefCell;
use std::rc::Rc;

/// Backend events, applied on the reactive thread via [`Power::handle`].
#[derive(Clone, Debug)]
pub enum PowerEvent {
    /// The aggregate system device resolved.
    DisplayDevice(String),
    /// The initial device enumeration.
    Devices(Vec<String>),
    /// A device appeared (hot-plug).
    DeviceAdded(String),
    /// A device went away.
    DeviceRemoved(String),
    /// The daemon (or the bus) is gone; the head degrades.
    Gone,
}

/// The UPower head. Built detached (no bus — tests, degraded start), then
/// optionally attached to a connection; the backend feeds [`PowerEvent`]s in.
#[derive(Clone)]
pub struct Power {
    /// The reactive runtime every signal belongs to.
    runtime: Rc<RefCell<ReactiveRuntime>>,
    /// The service-level property group (`OnBattery`, `WarningLevel`, ...).
    service_group: PropertyGroup,
    /// The aggregate display device, once resolved.
    display_device: Signal<Option<UpDevice>>,
    /// Every enumerated device.
    batteries: Signal<Vec<UpDevice>>,
    /// One property group per known device path: removing one disposes it.
    device_groups: GroupSet<String>,
    /// The attached connection, if any.
    conn: Option<DBusConnection>,
    /// Whether the backing service is present and synced.
    availability: Availability,
    /// The pump registration, held for its `Drop`: the registration
    /// ends when the head does.
    _lease: Option<riode_toolkit_common::Subscription>,
}

impl Power {
    /// Takes the lease on this head's pump: the registration ends with the head.
    pub(crate) fn with_lease(mut self, lease: riode_toolkit_common::Subscription) -> Self {
        self._lease = Some(lease);
        self
    }

    /// The detached head: nothing synced. Chain [`Power::on_connection`] to go live.
    pub fn new(runtime: Rc<RefCell<ReactiveRuntime>>) -> Self {
        let availability = Availability::new(Rc::clone(&runtime));
        let service_group = PropertyGroup::detached(Rc::clone(&runtime));
        Self {
            service_group,
            display_device: Signal::new(Rc::clone(&runtime), None),
            batteries: Signal::new(Rc::clone(&runtime), Vec::new()),
            device_groups: GroupSet::new(),
            conn: None,
            runtime,
            availability,
            _lease: None,
        }
    }

    /// Attaches the shared system-bus connection: device property groups
    /// subscribe live; `on_battery` tracks the service property.
    pub fn on_connection(mut self, conn: DBusConnection) -> Self {
        self.service_group = PropertyGroup::subscribe_conn(
            Rc::clone(&self.runtime),
            &conn,
            DBusObject::new("org.freedesktop.UPower", "/org/freedesktop/UPower")
                .interface("org.freedesktop.UPower"),
        );
        self.conn = Some(conn);
        self
    }

    /// The service property group (`OnBattery`, `WarningLevel`, …).
    pub fn service_group(&self) -> &PropertyGroup {
        &self.service_group
    }

    /// Whether the system as a whole is running on battery (the service's
    /// `OnBattery`); `false` until the service syncs.
    pub fn on_battery(&self) -> Computed<bool> {
        let group = self.service_group.clone();
        Computed::new(Rc::clone(&self.runtime), move || {
            group.get::<bool>("OnBattery").unwrap_or(false)
        })
    }

    /// The aggregate display device (what a battery widget shows).
    pub fn display_device(&self) -> Signal<Option<UpDevice>> {
        self.display_device
    }

    /// Every enumerated device (batteries, line power, peripherals, …).
    pub fn devices(&self) -> Signal<Vec<UpDevice>> {
        self.batteries
    }

    /// Whether the backing service is present and synced.
    pub fn availability(&self) -> Availability {
        self.availability.clone()
    }

    /// Resolves (or creates) the reactive device for `path`, subscribing
    /// through the attached connection when there is one.
    fn device_for(&self, path: &str) -> UpDevice {
        if let Some(existing) = self.device_groups.get(&path.to_string()) {
            return UpDevice::new(Rc::clone(&self.runtime), path.to_string(), existing);
        }
        let group = match &self.conn {
            Some(conn) => PropertyGroup::subscribe_conn(
                Rc::clone(&self.runtime),
                conn,
                DBusObject::new("org.freedesktop.UPower", path)
                    .interface("org.freedesktop.UPower.Device"),
            ),
            None => PropertyGroup::detached(Rc::clone(&self.runtime)),
        };
        self.device_groups.insert(path.to_string(), group.clone());
        UpDevice::new(Rc::clone(&self.runtime), path.to_string(), group)
    }

    /// The service went away: every collector behind it stops and the visible
    /// state is wiped.
    ///
    /// One sequence because it is one event — the device groups, the service
    /// group, the lists and both availability flags. `Gone` and a caller that
    /// wants to give up early both go through here.
    pub fn dispose(&self) {
        self.availability.lost();
        self.service_group.dispose();
        self.device_groups.clear();
        self.batteries.set(Vec::new());
        self.display_device.set(None);
    }

    /// Applies one backend event. Runs on the reactive thread (bridge pump).
    pub fn handle(&self, event: &PowerEvent) {
        match event {
            PowerEvent::DisplayDevice(path) => {
                self.availability.set_available(true);
                self.display_device.set(Some(self.device_for(path)));
            }
            PowerEvent::Devices(paths) => {
                self.availability.set_available(true);
                self.batteries
                    .set(paths.iter().map(|p| self.device_for(p)).collect());
            }
            PowerEvent::DeviceAdded(path) => {
                // Replace-or-push: the initial enumeration and the add signal
                // race, so a path can arrive twice (never duplicate a widget).
                let device = self.device_for(path);
                self.batteries.update(|devices| {
                    devices.retain(|d| d.path() != path);
                    devices.push(device);
                });
            }
            PowerEvent::DeviceRemoved(path) => {
                // The set disposes the group, so the collector cannot be left
                // blocking on a dead path's stream (one thread and one match
                // rule per device).
                self.device_groups.remove(path);
                self.batteries
                    .set(self.batteries.get().into_iter().filter(|d| d.path() != path).collect());
                if self.display_device.get().as_ref().is_some_and(|d| d.path() == path) {
                    self.display_device.set(None);
                }
            }
            PowerEvent::Gone => self.dispose(),
        }
    }
}

#[cfg(test)]
mod live_tests {
    /// Live test, `#[ignore]`d by default (rule 2: mock-first, live-second):
    /// `cargo test -p riode-toolkit-power -- --ignored` in a devenv shell
    /// with UPower installed.
    #[test]
    #[ignore = "needs a real system bus with UPower"]
    fn upower_is_on_the_system_bus() {
        let conn = riode_toolkit_dbus::DBusConnection::connect(
            riode_toolkit_dbus::BusKind::System,
        )
        .expect("system bus");
        assert!(
            conn.name_available("org.freedesktop.UPower")
                .expect("ListNames"),
            "UPower not installed on this system"
        );
    }
}

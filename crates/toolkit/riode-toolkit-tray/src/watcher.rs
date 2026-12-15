// Responsibility: The StatusNotifierWatcher fallback — we ARE the tray watcher when no one else is.

use parking_lot::Mutex;
use std::sync::Arc;

/// The watcher's bookkeeping: registered items (qualified `bus/path`
/// addresses) and hosts. Pure logic, so the spec's edge cases are testable
/// without a bus.
#[derive(Default)]
pub struct WatcherState {
    pub items: Vec<String>,
    pub hosts: Vec<String>,
}

impl WatcherState {
    /// Qualifies a `RegisterStatusNotifierItem` argument. Registrations often
    /// miss either the bus name or the path (the spec's usual looseness):
    /// a bare object path is prefixed with the sender's unique name, and a
    /// missing path gets the default.
    pub fn qualify(sender: &str, item: &str) -> String {
        let mut address = if item.starts_with('/') {
            format!("{sender}{item}")
        } else {
            item.to_string()
        };
        if !address.contains('/') {
            address.push_str(crate::DEFAULT_PATH);
        }
        address
    }

    /// Registers an item; returns true when it is new.
    pub fn register_item(&mut self, address: String) -> bool {
        if self.items.contains(&address) {
            return false;
        }
        self.items.push(address);
        true
    }

    /// Registers a host; returns true when it is new.
    pub fn register_host(&mut self, host: String) -> bool {
        if self.hosts.contains(&host) {
            return false;
        }
        self.hosts.push(host);
        true
    }

    /// Removes everything owned by a bus name that went away: items whose
    /// address starts with the name (item names are per-app unique names),
    /// and the host itself. Returns the dropped item addresses and whether
    /// the name was a host.
    pub fn remove_for_owner(&mut self, owner: &str) -> (Vec<String>, bool) {
        let items: Vec<String> = self
            .items
            .iter()
            .filter(|item| item_startswith(item, owner))
            .cloned()
            .collect();
        self.items.retain(|item| !item_startswith(item, owner));
        let before = self.hosts.len();
        self.hosts.retain(|host| host != owner);
        (items, self.hosts.len() != before)
    }
}

fn item_startswith(item: &str, owner: &str) -> bool {
    item == owner
        || item
            .strip_prefix(owner)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Serves `org.kde.StatusNotifierWatcher` on the connection: takes the name
/// (false when a watcher already exists — the normal case on desktop
/// sessions), registers the object, and watches `NameOwnerChanged` to drop
/// dead items. Blocks forever; call on a daemon thread.
pub fn serve_fallback_watcher(conn: &riode_toolkit_dbus::DBusConnection) -> bool {
    match conn.request_name(crate::WATCHER_NAME) {
        Ok(true) => {}
        Ok(false) => {
            tracing::debug!(target: "riode::toolkit", "tray: a watcher already exists");
            return false;
        }
        Err(error) => {
            tracing::warn!(target: "riode::toolkit", "tray: cannot claim the watcher name: {error}");
            return false;
        }
    }
    let state = Arc::new(Mutex::new(WatcherState::default()));
    if let Err(error) = conn.serve(
        crate::WATCHER_PATH,
        WatcherIface {
            state: Arc::clone(&state),
        },
    ) {
        // The name is ours but the object would not register: a tray daemon with
        // nothing to serve is a `false`, not a crash.
        tracing::warn!(target: "riode::toolkit", "tray: cannot serve the watcher object: {error}");
        return false;
    }
    let owned = conn.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("riode-tray-watcher-reaper".into())
        .spawn(move || watch_name_owner_changes(owned, state))
    {
        tracing::warn!(target: "riode::toolkit", "tray: cannot spawn the watcher reaper: {error}");
        return false;
    }
    true
}

/// Watches `NameOwnerChanged` and reaps items/hosts whose owner left.
fn watch_name_owner_changes(
    conn: riode_toolkit_dbus::DBusConnection,
    state: Arc<Mutex<WatcherState>>,
) {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")
        .expect("valid sender")
        .interface("org.freedesktop.DBus")
        .expect("valid interface")
        .member("NameOwnerChanged")
        .expect("valid member")
        .build();
    let Ok(stream) = conn.message_iter(rule) else {
        return;
    };
    for message in stream {
        let Ok(message) = message else { continue };
        let Ok((name, _old, new_owner)): Result<(String, String, String), _> =
            message.body().deserialize()
        else {
            continue;
        };
        if !new_owner.is_empty() {
            continue; // a name was ACQUIRED, not lost
        }
        reap(&conn, &state, &name);
    }
}

fn reap(conn: &riode_toolkit_dbus::DBusConnection, state: &Mutex<WatcherState>, owner: &str) {
    let (items, was_host) = state.lock().remove_for_owner(owner);
    for item in items {
        tracing::debug!(target: "riode::toolkit", "tray: reaped item {item}");
        emit_watcher_signal(conn, "StatusNotifierItemUnregistered", &item);
    }
    if was_host {
        emit_watcher_signal(conn, "StatusNotifierHostUnregistered", &());
    }
}

fn emit_watcher_signal<B>(conn: &riode_toolkit_dbus::DBusConnection, member: &str, body: &B)
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    if let Err(error) = conn
        .emit_signal()
        .path(crate::WATCHER_PATH)
        .interface(crate::WATCHER_INTERFACE)
        .member(member)
        .body(body)
        .call()
    {
        tracing::warn!(target: "riode::toolkit", "watcher signal {member}: {error}");
    }
}

struct WatcherIface {
    state: Arc<Mutex<WatcherState>>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl WatcherIface {
    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        // no point ever returning false (quickshell's rule: hosts queue up)
        true
    }

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.state.lock().items.clone()
    }

    async fn register_status_notifier_host(
        &self,
        #[zbus(signal_context)] ctx: zbus::object_server::SignalEmitter<'_>,
        host: String,
    ) -> zbus::fdo::Result<()> {
        if self.state.lock().register_host(host) {
            Self::status_notifier_host_registered(ctx).await?;
        }
        Ok(())
    }

    async fn register_status_notifier_item(
        &self,
        #[zbus(signal_context)] ctx: zbus::object_server::SignalEmitter<'_>,
        #[zbus(header)] header: zbus::message::Header<'_>,
        item: String,
    ) -> zbus::fdo::Result<()> {
        let sender = header.sender().map(|s| s.to_string()).unwrap_or_default();
        let address = WatcherState::qualify(&sender, &item);
        if self.state.lock().register_item(address.clone()) {
            Self::status_notifier_item_registered(ctx, address).await?;
        }
        Ok(())
    }

    #[zbus(signal)]
    async fn status_notifier_host_registered(
        ctx: zbus::object_server::SignalEmitter<'_>,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        ctx: zbus::object_server::SignalEmitter<'_>,
        item: String,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(
        ctx: zbus::object_server::SignalEmitter<'_>,
        item: String,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_unregistered(
        ctx: zbus::object_server::SignalEmitter<'_>,
    ) -> zbus::Result<()>;
}

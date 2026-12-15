// Responsibility: A DBus connection owned by a toolkit backend thread.

use riode_toolkit_common::HookError;
use zbus::zvariant::OwnedValue;
/// Which bus a toolkit hook talks to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusKind {
    Session,
    System,
}

/// A blocking DBus connection for a toolkit backend thread.
///
/// Blocking on purpose: the hook's backend thread is allowed to block — that is
/// what backend threads are for — and `zbus::blocking` keeps the conversation
/// in straight-line code instead of executor plumbing. Every call here happens
/// on a backend thread; nothing on the reactive thread touches this type.
pub struct DBusConnection {
    inner: zbus::blocking::Connection,
    p2p: bool,
}

impl Clone for DBusConnection {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            p2p: self.p2p,
        }
    }
}

#[bon::bon]
impl DBusConnection {
    /// Connects to the session or system bus.
    pub fn connect(kind: BusKind) -> Result<Self, HookError> {
        let inner = match kind {
            BusKind::Session => zbus::blocking::Connection::session(),
            BusKind::System => zbus::blocking::Connection::system(),
        }
        .map_err(|e| HookError::Backend(format!("bus connect: {e}")))?;
        Ok(Self { inner, p2p: false })
    }

    /// Builds a peer-to-peer connection over an established stream (test
    /// fixtures and embedded brokers; no bus daemon involved).
    pub fn connect_p2p(stream: std::os::unix::net::UnixStream) -> Result<Self, HookError> {
        let inner = zbus::blocking::connection::Builder::async_io_unix_stream(stream)
            .p2p()
            .build()
            .map_err(|e| HookError::Backend(format!("p2p connect: {e}")))?;
        Ok(Self { inner, p2p: true })
    }

    /// Whether this connection skips bus-level name lookups (p2p).
    pub fn is_p2p(&self) -> bool {
        self.p2p
    }

    /// The blocking connection itself, for this crate's collectors.
    ///
    /// Crate-only on purpose. Handing a `&zbus::Connection` to every consumer
    /// let any of them issue arbitrary calls on either bus, which is how a
    /// hand-rolled write bypasses the collector that keeps a service's state
    /// coherent — a direct `Set` on a manager's proxy leaves the object tree's
    /// signals describing something else. What a consumer actually needs from a
    /// bus is one of three things: a *proxy* to call, a *match rule* to watch,
    /// or an *interface* to serve. Those are the three doors below.
    pub(crate) fn connection(&self) -> &zbus::blocking::Connection {
        &self.inner
    }

    /// A proxy for one object of one service — the way to reach a peer.
    ///
    /// Owned, so the proxy can be kept beside the handler that uses it instead
    /// of borrowing the connection. Presence questions belong to
    /// [`DBusConnection::name_available`], not to a proxy's constructor.
    pub fn proxy(
        &self,
        destination: &str,
        path: &str,
        interface: &str,
    ) -> Result<zbus::blocking::Proxy<'static>, HookError> {
        blocking_proxy(self, destination, path, interface)
    }

    /// A blocking iterator over the messages one match rule selects.
    ///
    /// The rule is the caller's — a hook watches what its service emits — and
    /// the connection only decides which bus that watch happens on.
    pub fn message_iter(
        &self,
        rule: zbus::MatchRule<'_>,
    ) -> Result<zbus::blocking::MessageIterator, HookError> {
        zbus::blocking::MessageIterator::for_match_rule(rule, &self.inner, None).map_err(dbus_error)
    }

    /// Claims `name` on this bus, answering whether this process now owns it.
    ///
    /// The other power a proxy cannot give: a hook that must *be* the service —
    /// the fallback status-notifier watcher on a session with no daemon.
    /// `Ok(false)` means the name belongs to someone else, which on a desktop
    /// session is the normal case rather than a failure.
    pub fn request_name(&self, name: &str) -> Result<bool, HookError> {
        match self.inner.request_name(name) {
            Ok(()) => Ok(true),
            // Someone else owns the name — on a desktop session that is a real
            // watcher already running, which is the normal case, not a failure.
            Err(zbus::Error::NameTaken) => Ok(false),
            Err(error) => Err(dbus_error(error)),
        }
    }

    /// Emits a signal from an object this connection serves.
    ///
    /// The third power serving needs: an object that registered something has to
    /// be able to say it went away.
    #[builder]
    pub fn emit_signal<B>(
        &self,
        path: &str,
        interface: &str,
        member: &str,
        body: &B,
    ) -> Result<(), HookError>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        self.inner
            .emit_signal(None::<&str>, path, interface, member, body)
            .map_err(dbus_error)
    }

    /// Hosts an interface at `path` on this connection.
    ///
    /// The one power a proxy cannot give: a service that must *answer* — the
    /// polkit agent, which the authority calls back — has to serve an object.
    /// Expressed as "serve this interface here" rather than "here is the
    /// object server", so the object tree still has one way in.
    pub fn serve<I>(&self, path: &str, iface: I) -> Result<(), HookError>
    where
        I: zbus::object_server::Interface,
    {
        self.inner
            .object_server()
            .at(path, iface)
            .map(|_| ())
            .map_err(dbus_error)
    }

    /// Whether a service currently owns its name on this bus.
    ///
    /// Reads the bus's `ListNames` — a cheap, race-free answer for the
    /// availability head; a daemon that starts later is picked up by
    /// [`DBusConnection::wait_for_name`].
    pub fn name_available(&self, name: &str) -> Result<bool, HookError> {
        let dbus = zbus::blocking::Proxy::new(
            &self.inner,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
        )
        .map_err(dbus_error)?;
        let names: Vec<String> = dbus.call("ListNames", &()).map_err(dbus_error)?;
        Ok(names.iter().any(|owned| owned == name))
    }

    /// Blocks until `name` is owned on this bus (p2p: always true — there is no
    /// name space to consult).
    ///
    /// Returns immediately when the name is already owned; otherwise it watches
    /// the bus's `NameOwnerChanged` for that name and re-probes on an owner
    /// appearing. A daemon that starts after the hook is picked up here — the
    /// quickshell availability rule — instead of a single probe reporting the
    /// daemon permanently gone. Returns `false` only when the connection itself
    /// is gone. Runs on a backend thread; it blocks by design.
    pub fn wait_for_name(&self, name: &str) -> bool {
        if self.p2p {
            return true;
        }
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.DBus")
            .expect("valid sender")
            .path("/org/freedesktop/DBus")
            .expect("valid path")
            .interface("org.freedesktop.DBus")
            .expect("valid interface")
            .member("NameOwnerChanged")
            .expect("valid member")
            .add_arg(name)
            .expect("valid arg")
            .build();
        let Ok(stream) = self.message_iter(rule) else {
            return false;
        };
        // Subscribe first, then probe. If ownership changes between the probe
        // and match installation, NameOwnerChanged would otherwise be missed.
        if self.name_available(name).unwrap_or(false) {
            return true;
        }
        for message in stream {
            let Ok(message) = message else { continue };
            let Ok((_, _, new_owner)) = message.body().deserialize::<(String, String, String)>()
            else {
                continue;
            };
            if !new_owner.is_empty() && self.name_available(name).unwrap_or(false) {
                return true;
            }
        }
        false // the connection is gone
    }
}

fn dbus_error(e: zbus::Error) -> HookError {
    tracing::warn!(target: "riode::toolkit", "dbus error: {e}");
    let _ = e; // every DBus failure degrades the same way: Backend detail
    HookError::Backend(format!("dbus: {e}"))
}

/// Reads one property through `org.freedesktop.DBus.Properties.Get`.
pub(crate) fn fetch_one(
    conn: &DBusConnection,
    destination: &str,
    path: &str,
    interface: &str,
    name: &str,
) -> Option<OwnedValue> {
    let proxy = blocking_proxy(conn, destination, path, "org.freedesktop.DBus.Properties").ok()?;
    proxy
        .call::<_, _, OwnedValue>("Get", &(interface, name))
        .ok()
}

pub(crate) fn blocking_proxy(
    conn: &DBusConnection,
    destination: &str,
    path: &str,
    interface: &str,
) -> Result<zbus::blocking::Proxy<'static>, HookError> {
    zbus::blocking::Proxy::new_owned(
        conn.connection().clone(),
        destination.to_string(),
        path.to_string(),
        interface.to_string(),
    )
    .map_err(|e| {
        tracing::warn!(target: "riode::toolkit", "proxy: {e}");
        HookError::Backend(format!("proxy: {e}"))
    })
}

/// Reads one property through `org.freedesktop.DBus.Properties.Get`.
pub(crate) fn fetch_property(
    conn: &DBusConnection,
    destination: &str,
    path: &str,
    interface: &str,
    name: &str,
) -> Option<OwnedValue> {
    let properties = "org.freedesktop.DBus.Properties".to_string();
    let proxy = zbus::blocking::Proxy::new_owned(
        conn.connection().clone(),
        destination.to_string(),
        path.to_string(),
        properties,
    )
    .ok()?;
    proxy
        .call::<_, _, OwnedValue>("Get", &(interface, name))
        .ok()
}

pub(crate) fn manager_proxy(
    conn: &DBusConnection,
    destination: &str,
    path: &str,
) -> Result<zbus::blocking::Proxy<'static>, HookError> {
    let manager = "org.freedesktop.DBus.ObjectManager".to_string();
    zbus::blocking::Proxy::new_owned(
        conn.connection().clone(),
        destination.to_string(),
        path.to_string(),
        manager,
    )
    .map_err(|e| {
        tracing::warn!(target: "riode::toolkit", "object manager proxy: {e}");
        HookError::Backend(format!("object manager proxy: {e}"))
    })
}

#[cfg(test)]
mod live_tests {
    use super::*;

    /// Live tests, `#[ignore]`d by default (rule 2: mock-first, live-second):
    /// run in a devenv shell with `cargo test -p riode-toolkit-dbus -- --ignored`.
    #[test]
    #[ignore = "needs a real session bus"]
    fn the_session_bus_lists_itself() {
        let conn = DBusConnection::connect(BusKind::Session).expect("session bus");
        assert!(conn
            .name_available("org.freedesktop.DBus")
            .expect("ListNames"));
    }

    #[test]
    #[ignore = "needs a real system bus"]
    fn the_system_bus_answers_list_names() {
        let conn = DBusConnection::connect(BusKind::System).expect("system bus");
        // The bus itself is always listed; UPower only when installed.
        assert!(conn
            .name_available("org.freedesktop.DBus")
            .expect("ListNames"));
    }
}

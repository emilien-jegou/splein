// Responsibility: A fake DBus peer for transport tests — an in-process service on a socketpair.
//
// The toolkit's other DBus tests build `detached` heads and feed events, which pins the state
// machines and never the conversation: a `Proxy` call, a `GetAll`, a `PropertiesChanged` signal that
// misbehaves is only found in the field. This fixture is the other half — a real zbus connection over
// `UnixStream::pair()`, in both directions, with no bus daemon and no desktop needed.
//
// Two facts the first attempt at this file did not have, recorded because each cost a hang:
//
// - A p2p server's `build()` does not return until its peer's authentication handshake arrives, so
//   building it on the test's own thread before the client exists deadlocks the fixture. It is built
//   on a thread, and the thread lives as long as the peer does.
// - A p2p peer has no name space: the server half's `unique_name()` is `None`, and zbus's object
//   server never reads a message's destination before dispatching it. So the address below is a
//   label on the envelope, not something resolved — but it must be *some* name, because a call with
//   no destination is what hangs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use riode_core::reactive::{ambient_guard, ReactiveRuntime};
use riode_toolkit_common::pump_all;
use riode_toolkit_dbus::{DBusConnection, DBusObject, ManagedObjects, ObjectManager, PropertyGroup};
use zbus::blocking;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

/// The label a fixture service is addressed by. See the header: p2p resolves nothing.
const PEER: &str = "org.riode.Fake";
/// The object path every fixture serves.
const PATH: &str = "/org/riode/Device";
/// The watched interface — the one whose properties the collectors read.
const INTERFACE: &str = "org.riode.Test";

/// One running fake peer: the server half of a socketpair.
struct FakePeer {
    server: blocking::Connection,
    /// Dropped with the peer; the thread that built the server half exits when this channel closes.
    _shutdown: std::sync::mpsc::Sender<()>,
}

impl FakePeer {
    /// The label a client addresses this peer by — see [`PEER`].
    fn address(&self) -> &'static str {
        PEER
    }

    /// Serves a device with two typed properties.
    fn serve_device(&self, level: u8) {
        self.server
            .object_server()
            .at(
                PATH,
                Device {
                    level,
                    name: "battery".to_string(),
                },
            )
            .expect("the interface is served");
    }

    /// Serves a BlueZ-shaped object tree: one object, one interface, one property.
    fn serve_tree(&self) {
        let mut objects = ManagedObjects::new();
        objects.insert(
            path("/org/riode/Device"),
            HashMap::from([(
                INTERFACE.to_string(),
                HashMap::from([("Level".to_string(), owned(7u8))]),
            )]),
        );
        self.server
            .object_server()
            .at("/org/riode", Tree { objects })
            .expect("the object manager is served");
    }

    /// Announces a new object the way a daemon adding a device does.
    fn announce_added(&self, at: &str, level: u8) {
        let interfaces = HashMap::from([(
            INTERFACE.to_string(),
            HashMap::from([("Level".to_string(), owned(level))]),
        )]);
        self.server
            .emit_signal(
                None::<&str>,
                "/org/riode",
                "org.freedesktop.DBus.ObjectManager",
                "InterfacesAdded",
                &(path(at), interfaces),
            )
            .expect("the peer emits");
    }

    /// Announces `level` the way a real service does, on the interface the spec puts it on.
    fn announce_level(&self, level: u8) {
        let mut changed: HashMap<String, OwnedValue> = HashMap::new();
        changed.insert("Level".to_string(), OwnedValue::try_from(level).expect("a u8"));
        self.server
            .emit_signal(
                None::<&str>,
                PATH,
                "org.freedesktop.DBus.Properties",
                "PropertiesChanged",
                &(INTERFACE, changed, Vec::<String>::new()),
            )
            .expect("the peer emits");
    }
}

/// A socketpair with a zbus server on one end and a toolkit connection on the other.
fn fake_peer() -> (FakePeer, DBusConnection) {
    let (client, server) = UnixStream::pair().expect("a socketpair");
    let (ready, built) = std::sync::mpsc::channel();
    let (shutdown, held) = std::sync::mpsc::channel::<()>();
    thread::spawn(move || {
        let Ok(server) = blocking::connection::Builder::async_io_unix_stream(server)
            .server(zbus::Guid::generate())
            .expect("a fresh guid")
            .p2p()
            .build()
        else {
            return;
        };
        if ready.send(server).is_err() {
            return;
        }
        // The peer lives as long as the test holds it: closing the channel ends the thread, and the
        // connection goes with it.
        let _ = held.recv();
    });
    let conn = DBusConnection::connect_p2p(client).expect("the client half builds");
    let server = built
        .recv()
        .expect("the server half finishes its handshake against this client");
    (
        FakePeer {
            server,
            _shutdown: shutdown,
        },
        conn,
    )
}

/// The one thing a fake service has to be able to show: a typed property set.
struct Device {
    level: u8,
    name: String,
}

#[zbus::interface(name = "org.riode.Test")]
impl Device {
    #[zbus(property)]
    fn level(&self) -> u8 {
        self.level
    }

    #[zbus(property)]
    fn name(&self) -> String {
        self.name.clone()
    }
}

/// The whole object tree of a service, as `GetManagedObjects` returns it.
struct Tree {
    objects: ManagedObjects,
}

#[zbus::interface(name = "org.freedesktop.DBus.ObjectManager")]
impl Tree {
    fn get_managed_objects(&self) -> ManagedObjects {
        self.objects.clone()
    }
}

fn path(at: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(at).expect("a valid object path")
}

fn owned<T: Into<OwnedValue>>(value: T) -> OwnedValue {
    value.into()
}

/// Pumps the reactive registry until the backend has answered, or fails the test.
///
/// The collector runs on a backend thread and reports through a bridge the pump drains, so a test
/// waits for the fact rather than for a sleep: a fixture that answers nothing fails here instead of
/// hanging forever, which is what the previous shape of this file did.
fn pump_until(runtime: &Rc<RefCell<ReactiveRuntime>>, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        pump_all(runtime);
        if done() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the fake peer never answered");
}

#[test]
fn a_peer_answers_the_two_calls_the_collectors_make() {
    let (peer, conn) = fake_peer();
    peer.serve_device(7);

    // `collect_sync`'s call: the whole property set of the watched interface, one round trip. The
    // interface whose properties are wanted is the *argument*; the call belongs to
    // `org.freedesktop.DBus.Properties`, and addressing it to the watched interface is the spelling
    // a strict peer refuses.
    let properties = conn
        .proxy(peer.address(), PATH, "org.freedesktop.DBus.Properties")
        .expect("a properties proxy");
    let all: HashMap<String, OwnedValue> = properties
        .call("GetAll", &(INTERFACE))
        .expect("the peer answers GetAll for a served interface");
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(u8::try_from(all["Level"].clone()).expect("a u8"), 7);

    // `fetch_one`'s call, for one invalidated name.
    let one: OwnedValue = properties
        .call("Get", &(INTERFACE, "Name"))
        .expect("the peer answers Get");
    assert_eq!(String::try_from(one).expect("a string"), "battery");
}

#[test]
fn a_signal_reaches_a_match_rule() {
    let (peer, conn) = fake_peer();
    let stream = conn
        .message_iter(
            zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface("org.freedesktop.DBus.Properties")
                .expect("a valid interface")
                .member("PropertiesChanged")
                .expect("a valid member")
                .path(PATH)
                .expect("a valid path")
                .build(),
        )
        .expect("a stream for the rule");

    peer.announce_level(9);

    let message = stream
        .into_iter()
        .next()
        .expect("one message")
        .expect("a signal");
    let (_interface, changed, _invalidated) = message
        .body()
        .deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
        .expect("the documented PropertiesChanged body");
    assert_eq!(u8::try_from(changed["Level"].clone()).expect("a u8"), 9);
}

#[test]
fn the_collector_syncs_then_follows_a_change() {
    let (peer, conn) = fake_peer();
    peer.serve_device(7);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let group = PropertyGroup::subscribe_conn(
        Rc::clone(&runtime),
        &conn,
        DBusObject::new(peer.address(), PATH).interface(INTERFACE),
    );

    pump_until(&runtime, || group.availability().ready().get());
    assert_eq!(group.get::<u8>("Level"), Some(7), "the sync landed as state");

    // A change after the sync is a `PropertiesChanged` on the Properties interface, which the
    // collector's stream selects and relay applies.
    peer.announce_level(9);
    pump_until(&runtime, || group.get::<u8>("Level") == Some(9));
    assert!(group.availability().ready().get(), "still live after a change");
}

#[test]
fn the_object_manager_syncs_then_follows_the_tree() {
    let (peer, conn) = fake_peer();
    peer.serve_tree();
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let manager = ObjectManager::subscribe_conn(
        Rc::clone(&runtime),
        &conn,
        DBusObject::new(peer.address(), "/org/riode"),
    );

    pump_until(&runtime, || manager.availability().ready().get());
    assert!(
        manager.objects().get().contains_key(&path("/org/riode/Device")),
        "the initial GetManagedObjects landed as state"
    );

    // A device appears the way a daemon says it does: InterfacesAdded under the manager's
    // namespace, which is the rule the collector watches.
    peer.announce_added("/org/riode/Device2", 12);
    pump_until(&runtime, || {
        manager.objects().get().contains_key(&path("/org/riode/Device2"))
    });
}

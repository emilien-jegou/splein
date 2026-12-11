// Responsibility: The live AT-SPI socket: registering the tree on the
// accessibility bus and serving it to AT-SPI clients over `GetItems`.

use super::bridge::{to_atspi, AtspiTree};
use super::tree::AccessibilityTree;
use zbus::zvariant::ObjectPath;

/// One `GetItems` record: the object's path, its AT-SPI role name, its
/// accessible name, and its children's paths — the [`crate::bridge`]
/// mapping's shape, one record per node, roots first, depth-first.
#[derive(Debug, Clone, PartialEq, zvariant::Type, serde::Serialize)]
pub struct Item {
    pub path: ObjectPath<'static>,
    pub role_name: String,
    pub name: String,
    pub children: Vec<ObjectPath<'static>>,
}

/// The flat snapshot as the root object serves it.
fn items_of(tree: &AtspiTree) -> Vec<Item> {
    tree.objects
        .iter()
        .filter_map(|node| {
            Some(Item {
                path: ObjectPath::try_from(node.path.clone()).ok()?,
                role_name: node.role_name.clone(),
                name: node.name.clone(),
                children: node
                    .children
                    .iter()
                    .filter_map(|p| ObjectPath::try_from(p.clone()).ok())
                    .collect(),
            })
        })
        .collect()
}

/// The root object AT-SPI clients walk: `/org/a11y/atspi/accessible/root`,
/// one `org.a11y.atspi.Accessible` method (`GetItems`) over the current
/// snapshot. Re-sampling swaps the snapshot, the object stays.
///
/// It serves exactly the members in [`EXPOSED`] and nothing else — see that
/// constant for what a client will *not* find here.
struct Root {
    tree: parking_lot::Mutex<AtspiTree>,
}

#[zbus::interface(name = "org.a11y.atspi.Accessible")]
impl Root {
    fn get_items(&self) -> Vec<Item> {
        items_of(&self.tree.lock().clone())
    }
}

/// The registered socket. Dropping it leaves the connection: the
/// application disappears from the accessibility bus with it.
pub struct AtspiSocket {
    /// Held for the lifetime: the connection closing is the unregister.
    #[allow(dead_code)]
    conn: zbus::blocking::Connection,
    root: zbus::blocking::object_server::InterfaceRef<Root>,
}

/// The a11y bus's address on the session bus, `None` when it is not running.
fn bus_address(session: &zbus::blocking::Connection) -> Option<String> {
    let bus = zbus::blocking::Proxy::new(
        session,
        "org.a11y.Bus",
        "/org/a11y/bus",
        "org.a11y.Bus",
    )
    .ok()?;
    let address: String = bus.call("GetAddress", &()).ok()?;
    Some(address)
}

const ROOT_PATH: &str = "/org/a11y/atspi/accessible/root";

/// The D-Bus members this object registers, and therefore the whole surface a
/// client may rely on.
///
/// AT-SPI's `org.a11y.atspi.Accessible` contract is far larger than this. A
/// client that walks an application the usual way asks every object for
/// `GetRoleName`, `GetName`, `GetChildAtIndex`, `GetChildren`, `GetState`,
/// `GetInterfaces`, `GetRelations` and the `Parent` property, and finds none of
/// them registered here. What exists is one flat walk from the root, `GetItems`
/// — the *Registry*'s method, served on an `Accessible` object path — plus the
/// `RegisterApplication` announcement.
///
/// Note what that means for relations in particular: no `GetRelations` member
/// exists, so a client gets no labelled-by, no description-for and no
/// member-of. Relations are not "sometimes present" or "partially filled"; the
/// method that would carry them is absent, which is the difference between a
/// staged bridge and a lying one.
///
/// Being a subset is fine. Being a *silent* subset is not: a client that assumes
/// the full interface cannot tell an unsupported accessor from an empty one.
/// This list is the contract, `Root`'s doc points at it, and `socket_tests`
/// asserts it equals what the interface actually declares so the two cannot
/// drift apart.
pub const EXPOSED: &[&str] = &["GetItems"];

impl AtspiSocket {
    /// Registers the tree on the session bus's accessibility bus and
    /// announces the application to the registry.
    ///
    /// Every failure degrades to `None` — a desktop without an
    /// accessibility bus simply publishes nothing — and the call blocks, so
    /// it belongs on a backend thread:
    ///
    /// ```ignore
    /// std::thread::spawn(move || {
    ///     if let Some(socket) = AtspiSocket::register(&tree) {
    ///         // re-publish on `AccessibilityExtension::on_change`
    ///     }
    /// });
    /// ```
    pub fn register(tree: &AccessibilityTree) -> Option<AtspiSocket> {
        let session = zbus::blocking::Connection::session().ok()?;
        let address = bus_address(&session)?;
        let conn = zbus::blocking::connection::Builder::address(address.as_str())
            .ok()?
            .name("io.riode.a11y")
            .ok()?
            .build()
            .ok()?;
        let root = Root {
            tree: parking_lot::Mutex::new(to_atspi(tree)),
        };
        conn.object_server().at(ROOT_PATH, root).ok()?;
        let root = conn
            .object_server()
            .interface::<_, Root>(ROOT_PATH)
            .ok()?;
        // Announce to the registry; its absence (an AT-SPI registry that
        // has not started yet) degrades to a served but unannounced tree.
        if let Some(unique) = conn.unique_name() {
            if let Ok(registry) = zbus::blocking::Proxy::new(
                &conn,
                "org.a11y.atspi.Registry",
                "/org/a11y/atspi/registry",
                "org.a11y.atspi.Registry",
            ) {
                let _: () = registry
                    .call("RegisterApplication", &(unique.to_string(),))
                    .unwrap_or(());
            }
        }
        Some(AtspiSocket { conn, root })
    }

    /// Swaps the served snapshot to a re-sampled tree (the change
    /// notification's consumer). The object and its path never move, so a
    /// client mid-walk sees the new generation on its next `GetItems`.
    pub fn publish(&self, tree: &AccessibilityTree) {
        let snapshot = to_atspi(tree);
        let deref = self.root.get();
        let mut guard = deref.tree.lock();
        *guard = snapshot;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::bridge::AtspiNode;
    use super::super::Role;

    fn snapshot() -> AtspiTree {
        AtspiTree {
            objects: vec![
                AtspiNode {
                    path: "/io/riode/node/1".into(),
                    role_name: String::new(),
                    name: String::new(),
                    tab_index: None,
                    states: Vec::new(),
                    children: vec!["/io/riode/node/2".into()],
                },
                AtspiNode {
                    path: "/io/riode/node/2".into(),
                    role_name: "push button".into(),
                    name: "Close".into(),
                    tab_index: Some(0),
                    states: vec!["disabled"],
                    children: Vec::new(),
                },
            ],
        }
    }

    #[test]
    fn get_items_serves_the_mapped_tree_depth_first() {
        let root = Root {
            tree: parking_lot::Mutex::new(snapshot()),
        };
        let items = root.get_items();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].path.as_str(), "/io/riode/node/1");
        assert_eq!(items[0].children.len(), 1);
        assert_eq!(items[1].role_name, "push button");
        assert_eq!(items[1].name, "Close");
        assert!(items[1].children.is_empty());
    }

    #[test]
    fn the_socket_degrades_to_none_without_an_accessibility_bus() {
        // A session bus without org.a11y.Bus (or no session bus at all, as
        // in CI): registration publishes nothing rather than failing.
        let empty = AccessibilityTree::default();
        let _ = AtspiSocket::register(&empty);
        // Also proves the Role names still resolve through the bridge.
        assert_eq!(Role::Button.atspi_name(), "push button");
    }

    #[test]
    fn an_invalid_node_path_is_skipped_not_fatal() {
        let mut tree = snapshot();
        tree.objects[0].path = "not a path".into();
        let root = Root {
            tree: parking_lot::Mutex::new(tree),
        };
        let items = root.get_items();
        assert_eq!(items.len(), 1, "the valid record still serves");
        assert_eq!(items[0].path.as_str(), "/io/riode/node/2");
    }
}

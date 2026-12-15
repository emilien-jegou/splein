// Responsibility: One StatusNotifierItem as typed reactive state, plus its verbs.

use crate::types::{TrayCategory, TrayPixmap, TrayStatus, TrayToolTip};
use riode_core::reactive::{Computed, ReactiveRuntime};
use riode_toolkit_dbus::{BusKind, DBusConnection, DBusObject, PropertyGroup};
use std::cell::RefCell;
use std::rc::Rc;
use zbus::zvariant::OwnedValue;

/// The SNI interface every item serves.
pub const ITEM_INTERFACE: &str = "org.kde.StatusNotifierItem";
/// The object path when the watcher registered a bare bus name (spec hole;
/// quickshell handles the same default).
pub const DEFAULT_PATH: &str = "/StatusNotifierItem";

/// Splits a watcher item address into (bus name, object path). The spec is
/// unclear on the exact shape, so both `<bus>/<path>` and bare `<bus>` work.
pub fn parse_address(address: &str) -> (String, String) {
    match address.split_once('/') {
        Some((bus, path)) => (bus.to_string(), format!("/{path}")),
        None => (address.to_string(), DEFAULT_PATH.to_string()),
    }
}

/// One tray item: an item's properties as reactive state over its own
/// `org.kde.StatusNotifierItem` object, plus the interaction verbs.
///
/// SNI items do not emit `PropertiesChanged` — they emit `New*` signals and
/// expect the host to re-read the properties (the spec's rule). The
/// collector thread does exactly that: one `GetAll` per signal.
#[derive(Clone)]
pub struct TrayItem {
    runtime: Rc<RefCell<ReactiveRuntime>>,
    group: PropertyGroup,
    address: String,
    bus: String,
    path: String,
    /// The group's watch, stopped when the last clone of this item drops.
    _stop: Rc<ItemWatch>,
}

/// Ends an item's watch when the last clone of it goes.
///
/// The item's accessors are `Computed`s that capture a group clone, and the
/// runtime keeps them — so dropping the item never disposes the group, and the
/// collector thread and its match rule would keep watching an address the
/// watcher has unregistered. This is the owner that ends them, in the same drop
/// as the item.
struct ItemWatch(PropertyGroup);

impl Drop for ItemWatch {
    fn drop(&mut self) {
        // `stop_watch`, not `dispose`: this drop runs inside the head's own
        // signal write (the item leaving `Signal<Vec<TrayItem>>`), where clearing
        // another signal would panic on the runtime borrow. The watch is the
        // leak; this ends it.
        self.0.stop_watch();
    }
}

#[bon::bon]
impl TrayItem {
    /// Builds the typed view over an already-subscribed property group
    /// (tests feed events through `group` directly).
    #[builder]
    pub fn new(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        group: PropertyGroup,
        address: String,
        bus: String,
        path: String,
    ) -> Self {
        Self {
            runtime,
            _stop: Rc::new(ItemWatch(group.clone())),
            group,
            address,
            bus,
            path,
        }
    }

    /// Subscribes to the item at a watcher address over an existing
    /// connection: initial `GetAll`, then a refetch on every `New*` signal.
    pub fn subscribe(
        runtime: Rc<RefCell<ReactiveRuntime>>,
        conn: &DBusConnection,
        address: &str,
    ) -> TrayItem {
        let (bus, path) = parse_address(address);
        let group = PropertyGroup::subscribe_conn(
            Rc::clone(&runtime),
            conn,
            DBusObject::new(&bus, &path).interface(ITEM_INTERFACE),
        );
        Self::builder()
            .runtime(runtime)
            .group(group)
            .address(address.to_string())
            .bus(bus)
            .path(path)
            .build()
    }

    /// The degraded item for an address the bus cannot serve yet.
    pub fn degraded(runtime: Rc<RefCell<ReactiveRuntime>>, address: String) -> TrayItem {
        let (bus, path) = parse_address(&address);
        let group = PropertyGroup::detached(Rc::clone(&runtime));
        Self::builder()
            .runtime(runtime)
            .group(group)
            .address(address)
            .bus(bus)
            .path(path)
            .build()
    }

    /// The watcher address this item was registered under.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// The item's bus name.
    pub fn bus(&self) -> &str {
        &self.bus
    }

    /// The item's object path.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The live property head (tests feed [`PropertyEvent`]s here).
    pub fn group(&self) -> &PropertyGroup {
        &self.group
    }

    /// The item's identity (`Id`) — stable across updates.
    pub fn id(&self) -> Computed<String> {
        self.text("Id")
    }

    /// The human-facing title (`Title`).
    pub fn title(&self) -> Computed<String> {
        self.text("Title")
    }

    /// The theme icon name (`IconName`); empty when the item ships pixmaps.
    pub fn icon_name(&self) -> Computed<String> {
        self.text("IconName")
    }

    /// The attention-state icon name (`AttentionIconName`).
    pub fn attention_icon_name(&self) -> Computed<String> {
        self.text("AttentionIconName")
    }

    /// The item's attention state (`Status`).
    pub fn status(&self) -> Computed<TrayStatus> {
        let group = self.group.clone();
        Computed::new(Rc::clone(&self.runtime), move || {
            group
                .get::<String>("Status")
                .map(|wire| TrayStatus::from_wire(&wire))
                .unwrap_or_default()
        })
    }

    /// What kind of thing the item is (`Category`).
    pub fn category(&self) -> Computed<TrayCategory> {
        let group = self.group.clone();
        Computed::new(Rc::clone(&self.runtime), move || {
            group
                .get::<String>("Category")
                .map(|wire| TrayCategory::from_wire(&wire))
                .unwrap_or_default()
        })
    }

    /// The menu's object path, when the item ships a DBusMenu.
    pub fn menu(&self) -> Computed<Option<String>> {
        let group = self.group.clone();
        Computed::new(Rc::clone(&self.runtime), move || {
            group
                .get::<zbus::zvariant::OwnedObjectPath>("Menu")
                .map(|path| path.to_string())
        })
    }

    /// Whether the item IS a menu (KDE extension): left-click should open
    /// the menu, not `Activate`.
    pub fn item_is_menu(&self) -> Computed<bool> {
        let group = self.group.clone();
        Computed::new(Rc::clone(&self.runtime), move || {
            group.get::<bool>("ItemIsMenu").unwrap_or(false)
        })
    }

    /// The fallback pixmaps for the main icon (`IconPixmap`).
    pub fn icon_pixmap(&self) -> Computed<Vec<TrayPixmap>> {
        self.pixmap_list("IconPixmap")
    }

    /// The text of the item's tooltip (`ToolTip`).
    pub fn tooltip(&self) -> Computed<TrayToolTip> {
        let group = self.group.clone();
        Computed::new(Rc::clone(&self.runtime), move || {
            group
                .get::<OwnedValue>("ToolTip")
                .and_then(|owned| crate::types::parse_tooltip(&owned))
                .unwrap_or_default()
        })
    }

    fn text(&self, key: &str) -> Computed<String> {
        let group = self.group.clone();
        let key = key.to_string();
        Computed::new(Rc::clone(&self.runtime), move || {
            group.get::<String>(&key).unwrap_or_default()
        })
    }

    fn pixmap_list(&self, key: &str) -> Computed<Vec<TrayPixmap>> {
        let group = self.group.clone();
        let key = key.to_string();
        Computed::new(Rc::clone(&self.runtime), move || {
            group
                .get::<OwnedValue>(&key)
                .and_then(|owned| crate::types::parse_pixmaps(&owned))
                .unwrap_or_default()
        })
    }

    /// Left-click equivalent (`Activate`, i32 i32).
    pub fn activate(&self, x: i32, y: i32) {
        self.call("Activate", (x, y));
    }

    /// Right-click equivalent (`SecondaryActivate`, i32 i32).
    pub fn secondary_activate(&self, x: i32, y: i32) {
        self.call("SecondaryActivate", (x, y));
    }

    /// Asks the item to show its context menu (`ContextMenu`, i32 i32).
    pub fn context_menu(&self, x: i32, y: i32) {
        self.call("ContextMenu", (x, y));
    }

    /// Scroll on the item (`Scroll`, i32 s — delta and "horizontal"/"vertical").
    pub fn scroll(&self, delta: i32, orientation: &str) {
        self.call("Scroll", (delta, orientation.to_string()));
    }

    /// One-shot verb call on a backend thread; fire-and-forget by design.
    /// The bus connect happens on that thread too — never on the reactive
    /// thread (a busy bus would freeze the caller).
    fn call<T>(&self, method: &str, body: T)
    where
        T: serde::Serialize + zbus::zvariant::DynamicType + Send + Sync + 'static,
    {
        let bus = self.bus.clone();
        let path = self.path.clone();
        let method = method.to_string();
        std::thread::spawn(move || {
            let Ok(conn) = DBusConnection::connect(BusKind::Session) else {
                return;
            };
            let Ok(proxy) = conn.proxy(&bus, &path, ITEM_INTERFACE) else {
                return;
            };
            if let Err(error) = proxy.call_noreply(method.as_str(), &body) {
                tracing::warn!(target: "riode::toolkit", "{method}: {error}");
            }
        });
    }
}
